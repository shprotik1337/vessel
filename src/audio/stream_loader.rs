use std::{
    collections::HashSet,
    error::Error,
    fmt,
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use crossbeam_channel::{Receiver, Sender, unbounded};

use super::storage::{StorageError, TrackStorage};

/// Токен отмены для асинхронных и потоковых сетевых операций.
#[derive(Debug, Clone, Default)]
pub struct CancellationToken {
    cancelled: Arc<AtomicBool>,
    parent: Option<Arc<CancellationToken>>,
}

impl CancellationToken {
    /// Создаёт новый неотменённый токен.
    pub fn new() -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
            parent: None,
        }
    }

    /// Создаёт дочерний токен, который отменяется при отмене родителя или самого себя.
    pub fn child(&self) -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
            parent: Some(Arc::new(self.clone())),
        }
    }

    /// Помечает операцию как отменённую.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    /// Проверяет, была ли запрошена отмена.
    pub fn is_cancelled(&self) -> bool {
        if self.cancelled.load(Ordering::SeqCst) {
            return true;
        }
        if let Some(parent) = &self.parent {
            return parent.is_cancelled();
        }
        false
    }
}

/// Запрос диапазона данных у источника.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchRequest {
    /// Начальное смещение в байтах.
    pub offset: u64,
    /// Желаемая длина диапазона в байтах.
    pub length: usize,
    /// Идентификатор поколения сессии (generation fencing).
    pub generation: u64,
}

/// Ответ от источника данных.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchResponse {
    /// Фактическое начальное смещение полученных данных.
    pub actual_offset: u64,
    /// Полученные байты.
    pub data: Vec<u8>,
    /// Признак достижения конца потока (EOF).
    pub is_eof: bool,
    /// Общая известная длина файла (если предоставлена источником).
    pub total_length: Option<u64>,
    /// Идентификатор поколения запроса, на который сформирован ответ.
    pub source_generation: u64,
}

/// Ошибки при получении диапазона данных.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    /// Операция отменена.
    Cancelled,
    /// Фактический offset не совпадает с запрошенным.
    OffsetMismatch { expected: u64, actual: u64 },
    /// Полученная длина превышает запрошенный диапазон.
    ExceedsRequestedRange { requested: usize, received: usize },
    /// Ответ неожиданно пуст (при условии, что это не EOF).
    UnexpectedEmptyResponse { offset: u64 },
    /// Метаданные общей длины противоречат ранее известной длине.
    ContradictoryTotalLength { previous: u64, received: u64 },
    /// Ошибка сетевого уровня.
    Network(String),
    /// Ошибка записи в хранилище (например, конфликт данных).
    Storage(StorageError),
    /// Несовпадение поколения сессии (устаревший запрос).
    GenerationMismatch { expected: u64, received: u64 },
    /// Ошибка HTTP-статуса (4xx, 5xx и др.).
    HttpStatus { status: u16, message: String },
    /// Сервер не поддерживает HTTP Range.
    RangeUnsupported(String),
    /// Некорректный или отсутствующий заголовок Content-Range.
    InvalidContentRange(String),
    /// Длина тела ответа не совпадает с заявленной в диапазоне.
    LengthMismatch { expected: usize, received: usize },
    /// Источник изменился в процессе скачивания (ETag / Last-Modified не совпадают).
    SourceChanged { expected: String, received: String },
    /// Превышено время ожидания (таймаут).
    Timeout,
}

impl FetchError {
    /// Проверяет, является ли ошибка временной (пригодной для повторной попытки).
    pub fn is_retryable(&self) -> bool {
        match self {
            Self::Cancelled => false,
            Self::OffsetMismatch { .. } => false,
            Self::ExceedsRequestedRange { .. } => false,
            Self::UnexpectedEmptyResponse { .. } => false,
            Self::ContradictoryTotalLength { .. } => false,
            Self::SourceChanged { .. } => false,
            Self::RangeUnsupported(_) => false,
            Self::InvalidContentRange(_) => false,
            Self::LengthMismatch { .. } => false,
            Self::HttpStatus { status, .. } => *status == 408 || *status == 429 || *status >= 500,
            Self::Timeout => true,
            Self::Network(_) => true,
            Self::Storage(_) => false,
            Self::GenerationMismatch { .. } => false,
        }
    }
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => write!(f, "операция загрузки отменена"),
            Self::OffsetMismatch { expected, actual } => {
                write!(
                    f,
                    "смещение ответа {actual} не совпадает с ожидаемым {expected}"
                )
            }
            Self::ExceedsRequestedRange {
                requested,
                received,
            } => {
                write!(
                    f,
                    "длина ответа {received} превышает запрошенные {requested} байт"
                )
            }
            Self::UnexpectedEmptyResponse { offset } => {
                write!(f, "неожиданный пустой ответ на смещении {offset}")
            }
            Self::ContradictoryTotalLength { previous, received } => {
                write!(
                    f,
                    "полученная длина файла {received} противоречит ранее известной {previous}"
                )
            }
            Self::Network(msg) => write!(f, "сетевая ошибка: {msg}"),
            Self::Storage(err) => write!(f, "ошибка хранилища: {err}"),
            Self::GenerationMismatch { expected, received } => {
                write!(
                    f,
                    "устаревшее поколение запроса (получено {received}, активно {expected})"
                )
            }
            Self::HttpStatus { status, message } => {
                write!(f, "HTTP {status}: {message}")
            }
            Self::RangeUnsupported(msg) => {
                write!(f, "источник не поддерживает HTTP Range: {msg}")
            }
            Self::InvalidContentRange(msg) => {
                write!(f, "некорректный заголовок Content-Range: {msg}")
            }
            Self::LengthMismatch { expected, received } => {
                write!(
                    f,
                    "длина тела ответа {received} не соответствует диапазону {expected}"
                )
            }
            Self::SourceChanged { expected, received } => {
                write!(
                    f,
                    "источник изменился в процессе загрузки (валидатор {received} != {expected})"
                )
            }
            Self::Timeout => write!(f, "превышено время ожидания ответа от сервера (timeout)"),
        }
    }
}

impl Error for FetchError {}

/// Абстракция источника для получения диапазонов данных (RangeFetcher).
pub trait RangeFetcher: Send + Sync {
    /// Запрашивает диапазон данных у источника.
    fn fetch(
        &self,
        request: &FetchRequest,
        cancel: &CancellationToken,
    ) -> Result<FetchResponse, FetchError>;
}

/// Состояние загрузчика аудиопотока.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoaderState {
    /// Ожидание запуска.
    Idle,
    /// Активная последовательная загрузка данных.
    Loading,
    /// Фоновая загрузка приостановлена.
    Paused,
    /// Весь трек полностью загружен в хранилище.
    Completed,
    /// Фатальная ошибка загрузки.
    Failed,
    /// Загрузка отменена.
    Cancelled,
}

/// Типизированные события загрузчика потока.
#[derive(Debug, Clone, PartialEq)]
pub enum LoaderEvent {
    // Данные
    /// В хранилище записаны новые доступные байты.
    DataAvailable { offset: u64, len: usize },
    /// Полностью загружен непрерывный диапазон.
    RangeLoaded { start: u64, end: u64 },
    /// Весь трек полностью загружен в кэш.
    TrackFullyLoaded { total_bytes: u64 },
    /// Источник данных сообщил о завершении потока (EOF).
    EndOfStream,

    // Состояние процесса
    /// Загрузка начата.
    LoadingStarted,
    /// Прогресс уникальных загруженных байтов.
    LoadingProgress {
        loaded_bytes: u64,
        total_bytes: Option<u64>,
        percentage: Option<f32>,
    },
    /// Фоновая загрузка приостановлена.
    LoadingPaused,
    /// Фоновая загрузка возобновлена.
    LoadingResumed,
    /// Загрузка успешно завершена.
    LoadingCompleted,
    /// Сбой загрузки.
    LoadingFailed { reason: String, fatal: bool },
    /// Загрузка отменена.
    LoadingCancelled,

    // Сетевые события
    /// Неудачная попытка получения диапазона.
    RangeRequestFailed {
        offset: u64,
        error: String,
        retry_count: usize,
    },
    /// Ссылка на источник истекла (заготовка под обновление токенов CDN).
    SourceExpired,
    /// Ссылка на источник обновлена.
    SourceRefreshed,
    /// Сеть недоступна.
    NetworkUnavailable,
}

/// Параметры и лимиты загрузчика.
#[derive(Debug, Clone)]
pub struct LoaderConfig {
    /// Размер чанка для последовательной фоновой загрузки (по умолчанию 512 КБ = 2 блока storage).
    pub chunk_size: usize,
    /// Псевдоним для chunk_size (для обратной совместимости со старыми конфигурациями).
    pub sequential_chunk_size: usize,
    /// Максимальное число повторных попыток при ошибке получения чанка.
    pub max_retries: usize,
}

impl Default for LoaderConfig {
    fn default() -> Self {
        Self {
            chunk_size: 512 * 1024,
            sequential_chunk_size: 512 * 1024,
            max_retries: 3,
        }
    }
}

impl LoaderConfig {
    /// Создаёт конфигурацию с указанным размером чанка.
    pub fn new(chunk_size: usize) -> Self {
        Self {
            chunk_size,
            sequential_chunk_size: chunk_size,
            max_retries: 3,
        }
    }

    /// Эффективный размер чанка с учётом обоих полей.
    pub fn effective_chunk_size(&self) -> usize {
        if self.chunk_size != 512 * 1024 {
            self.chunk_size
        } else {
            self.sequential_chunk_size
        }
    }
}

/// Компонент последовательной фоновой загрузки трека.
///
/// Отслеживает ошибки получения диапазонов и определяет следующий чанк
/// строго на границе contiguous download frontier (`first_unloaded_byte`),
/// гарантируя отсутствие наложения на существующие диапазоны данных.
#[derive(Debug, Default)]
pub struct SequentialPreloader {
    retry_count: usize,
    last_error_offset: Option<u64>,
}

impl SequentialPreloader {
    pub fn new() -> Self {
        Self {
            retry_count: 0,
            last_error_offset: None,
        }
    }

    /// Сбрасывает состояние счетчиков повторов.
    pub fn reset(&mut self) {
        self.retry_count = 0;
        self.last_error_offset = None;
    }

    /// Определяет следующий диапазон для последовательной загрузки.
    ///
    /// Использует `storage.next_missing_chunk(chunk_size)`, что гарантирует:
    /// 1. Запрос начинается строго с `storage.first_unloaded_byte()`.
    /// 2. Размер чанка ограничивается началом следующего уже загруженного островка данных
    ///    (предотвращает повторную загрузку).
    /// 3. Размер чанка не выходит за границы `total_length` (если известна).
    pub fn next_chunk(&self, storage: &TrackStorage, chunk_size: usize) -> Option<(u64, usize)> {
        if storage.is_complete() {
            return None;
        }
        storage.next_missing_chunk(chunk_size)
    }

    /// Регистрирует ошибку получения диапазона. Возвращает `true`, если превышен лимит попыток.
    pub fn record_error(&mut self, offset: u64, max_retries: usize) -> bool {
        if self.last_error_offset == Some(offset) {
            self.retry_count += 1;
        } else {
            self.last_error_offset = Some(offset);
            self.retry_count = 1;
        }
        self.retry_count > max_retries
    }

    /// Регистрирует успешную загрузку чанка.
    pub fn record_success(&mut self) {
        self.retry_count = 0;
        self.last_error_offset = None;
    }

    /// Текущее количество повторных попыток для текущего смещения.
    pub fn retry_count(&self) -> usize {
        self.retry_count
    }
}

/// Внутренние команды управления координатором `StreamLoader`.
enum LoaderCommand {
    Start,
    PauseBackground,
    ResumeBackground,
    Cancel,
    SwitchTrack { generation: u64 },
    Shutdown,
}

/// Единый координатор последовательной фоновой загрузки аудиопотока.
///
/// Работает по строгой последовательной модели:
/// - Один фоновый поток-загрузчик.
/// - Непрерывный download frontier: чанки запрашиваются строго подряд от 0 к концу трека.
/// - Перемотка (Seek) управляется исключительно читателем (`BlockingSharedStreamAdapter`),
///   не прерывая последовательную фоновую загрузку и не создавая разрозненных сетевых запросов.
/// - Полная защита от повторной загрузки ранее полученных байтов.
/// - Безопасная смена трека через generation fencing.
pub struct StreamLoader {
    storage: Arc<RwLock<Arc<TrackStorage>>>,
    fetcher: Arc<RwLock<Arc<dyn RangeFetcher>>>,
    config: LoaderConfig,
    state: Arc<RwLock<LoaderState>>,
    generation: Arc<AtomicU64>,
    cmd_tx: Sender<LoaderCommand>,
    subscribers: Arc<Mutex<Vec<Sender<LoaderEvent>>>>,
    worker_handle: Mutex<Option<JoinHandle<()>>>,
    cancel_token: CancellationToken,
    active_fetch_cancel: Arc<Mutex<Option<CancellationToken>>>,
}

impl StreamLoader {
    /// Создаёт новый координатор загрузки со стандартным неотменённым корневым токеном.
    pub fn new(
        storage: Arc<TrackStorage>,
        fetcher: Arc<dyn RangeFetcher>,
        config: LoaderConfig,
    ) -> Self {
        Self::with_cancellation_token(storage, fetcher, config, &CancellationToken::new())
    }

    /// Создаёт новый координатор загрузки, связывая его токен с родительским токеном отмены сессии.
    pub fn with_cancellation_token(
        storage: Arc<TrackStorage>,
        fetcher: Arc<dyn RangeFetcher>,
        config: LoaderConfig,
        parent_cancel: &CancellationToken,
    ) -> Self {
        let cancel_token = parent_cancel.child();
        let active_fetch_cancel = Arc::new(Mutex::new(None));
        let (cmd_tx, cmd_rx) = unbounded();
        let subscribers = Arc::new(Mutex::new(Vec::new()));
        let state = Arc::new(RwLock::new(LoaderState::Idle));
        let generation = Arc::new(AtomicU64::new(1));

        let storage_holder = Arc::new(RwLock::new(storage));
        let fetcher_holder = Arc::new(RwLock::new(fetcher));

        let worker_storage_holder = storage_holder.clone();
        let worker_fetcher_holder = fetcher_holder.clone();
        let worker_subscribers = subscribers.clone();
        let worker_state = state.clone();
        let worker_generation = generation.clone();
        let worker_config = config.clone();
        let worker_cancel = cancel_token.clone();
        let worker_active_fetch_cancel = Arc::clone(&active_fetch_cancel);

        let worker_handle = thread::Builder::new()
            .name("vessel-stream-loader".to_string())
            .spawn(move || {
                Self::run_worker_loop(
                    cmd_rx,
                    worker_storage_holder,
                    worker_fetcher_holder,
                    worker_subscribers,
                    worker_state,
                    worker_generation,
                    worker_config,
                    worker_cancel,
                    worker_active_fetch_cancel,
                );
            })
            .expect("не удалось запустить рабочий поток stream-loader");

        Self {
            storage: storage_holder,
            fetcher: fetcher_holder,
            config,
            state,
            generation,
            cmd_tx,
            subscribers,
            worker_handle: Mutex::new(Some(worker_handle)),
            cancel_token,
            active_fetch_cancel,
        }
    }

    /// Запускает процесс загрузки.
    pub fn start(&self) {
        let _ = self.cmd_tx.send(LoaderCommand::Start);
    }

    /// Приостанавливает фоновую последовательную загрузку.
    /// (Воспроизведение при этом не останавливается).
    pub fn pause_background(&self) {
        let _ = self.cmd_tx.send(LoaderCommand::PauseBackground);
    }

    /// Возобновляет фоновую последовательную загрузку.
    pub fn resume_background(&self) {
        let _ = self.cmd_tx.send(LoaderCommand::ResumeBackground);
    }

    /// Отменяет текущую загрузку и пробуждает ожидающие потоки.
    pub fn cancel(&self) {
        self.cancel_token.cancel();
        if let Ok(guard) = self.active_fetch_cancel.lock() {
            if let Some(ref token) = *guard {
                token.cancel();
            }
        }
        let _ = self.cmd_tx.send(LoaderCommand::Cancel);
        self.storage.read().unwrap().notify_all();
    }

    /// Переключает загрузчик на новый трек с новым хранилищем и источником.
    /// Предыдущие незавершённые задачи инвалидируются через generation fencing.
    pub fn switch_track(&self, new_storage: Arc<TrackStorage>, new_fetcher: Arc<dyn RangeFetcher>) {
        if let Ok(guard) = self.active_fetch_cancel.lock() {
            if let Some(ref token) = *guard {
                token.cancel();
            }
        }
        let next_gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let old_storage = self.storage.read().unwrap().clone();
        old_storage.notify_all();

        *self.storage.write().unwrap() = new_storage;
        *self.fetcher.write().unwrap() = new_fetcher;

        let _ = self.cmd_tx.send(LoaderCommand::SwitchTrack {
            generation: next_gen,
        });
    }

    /// Токен отмены данного координатора загрузки.
    pub fn cancel_token(&self) -> &CancellationToken {
        &self.cancel_token
    }

    /// Подписывается на поток типизированных событий загрузчика.
    pub fn subscribe(&self) -> Receiver<LoaderEvent> {
        let (tx, rx) = unbounded();
        self.subscribers.lock().unwrap().push(tx);
        rx
    }

    /// Текущее состояние загрузчика.
    pub fn state(&self) -> LoaderState {
        *self.state.read().unwrap()
    }

    /// Текущее активное хранилище `TrackStorage`.
    pub fn storage(&self) -> Arc<TrackStorage> {
        self.storage.read().unwrap().clone()
    }

    /// Текущее поколение сессии.
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    /// Конфигурация загрузчика.
    pub fn config(&self) -> &LoaderConfig {
        &self.config
    }

    /// Проверяет, загружено ли указанное смещение в активном хранилище.
    pub fn is_offset_loaded(&self, offset: u64) -> bool {
        self.storage
            .read()
            .unwrap()
            .ranges()
            .contains_offset(offset)
    }

    /// Возвращает количество непрерывных байт, доступных начиная с `offset`.
    pub fn contiguous_bytes_available(&self, offset: u64) -> usize {
        let storage = self.storage.read().unwrap();
        Self::calculate_contiguous_bytes(&storage, offset)
    }

    /// Завершает работу загрузчика и ожидает остановки рабочего потока.
    pub fn shutdown(&self) {
        self.cancel_token.cancel();
        if let Ok(guard) = self.active_fetch_cancel.lock() {
            if let Some(ref token) = *guard {
                token.cancel();
            }
        }
        let _ = self.cmd_tx.send(LoaderCommand::Shutdown);
        self.storage.read().unwrap().notify_all();
        let mut handle = self.worker_handle.lock().unwrap();
        if let Some(h) = handle.take() {
            let _ = h.join();
        }
    }

    /// Вспомогательный метод рассылки события всем активным подписчикам.
    fn dispatch_event(subscribers: &Arc<Mutex<Vec<Sender<LoaderEvent>>>>, event: LoaderEvent) {
        let mut subs = subscribers.lock().unwrap();
        subs.retain(|sender| sender.send(event.clone()).is_ok());
    }

    /// Вычисляет непрерывные доступные байты, начиная с `offset`.
    fn calculate_contiguous_bytes(storage: &TrackStorage, offset: u64) -> usize {
        let ranges = storage.ranges();
        for &(s, e) in ranges.ranges() {
            if s <= offset && offset < e {
                let available = e - offset;
                if let Some(total) = storage.total_length() {
                    return (total.saturating_sub(offset).min(available)) as usize;
                }
                return available as usize;
            }
        }
        0
    }

    /// Обработка одной команды изменения состояния.
    #[allow(clippy::too_many_arguments)]
    fn process_single_command(
        cmd: LoaderCommand,
        current_gen: &mut u64,
        bg_paused: &mut bool,
        current_cancel: &mut CancellationToken,
        preloader: &mut SequentialPreloader,
        subscribers: &Arc<Mutex<Vec<Sender<LoaderEvent>>>>,
        state: &Arc<RwLock<LoaderState>>,
        loader_cancel: &CancellationToken,
    ) -> bool {
        macro_rules! emit {
            ($ev:expr) => {
                Self::dispatch_event(subscribers, $ev);
            };
        }

        match cmd {
            LoaderCommand::Start => {
                let cur = *state.read().unwrap();
                if cur == LoaderState::Idle || cur == LoaderState::Cancelled {
                    *current_cancel = loader_cancel.child();
                    *state.write().unwrap() = LoaderState::Loading;
                    emit!(LoaderEvent::LoadingStarted);
                }
            }
            LoaderCommand::PauseBackground => {
                *bg_paused = true;
                if *state.read().unwrap() == LoaderState::Loading {
                    *state.write().unwrap() = LoaderState::Paused;
                    emit!(LoaderEvent::LoadingPaused);
                }
            }
            LoaderCommand::ResumeBackground => {
                *bg_paused = false;
                if *state.read().unwrap() == LoaderState::Paused {
                    *state.write().unwrap() = LoaderState::Loading;
                    emit!(LoaderEvent::LoadingResumed);
                }
            }
            LoaderCommand::Cancel => {
                current_cancel.cancel();
                *current_cancel = loader_cancel.child();
                preloader.reset();
                *state.write().unwrap() = LoaderState::Cancelled;
                emit!(LoaderEvent::LoadingCancelled);
            }
            LoaderCommand::SwitchTrack {
                generation: new_gen,
            } => {
                current_cancel.cancel();
                *current_cancel = loader_cancel.child();
                *current_gen = new_gen;
                preloader.reset();
                *bg_paused = false;
                *state.write().unwrap() = LoaderState::Loading;
                emit!(LoaderEvent::LoadingStarted);
            }
            LoaderCommand::Shutdown => {
                current_cancel.cancel();
                return false;
            }
        }
        true
    }

    /// Основной цикл рабочего потока единого последовательного загрузчика.
    #[allow(clippy::too_many_arguments)]
    fn run_worker_loop(
        cmd_rx: Receiver<LoaderCommand>,
        storage_holder: Arc<RwLock<Arc<TrackStorage>>>,
        fetcher_holder: Arc<RwLock<Arc<dyn RangeFetcher>>>,
        subscribers: Arc<Mutex<Vec<Sender<LoaderEvent>>>>,
        state: Arc<RwLock<LoaderState>>,
        generation: Arc<AtomicU64>,
        config: LoaderConfig,
        loader_cancel: CancellationToken,
        active_fetch_cancel: Arc<Mutex<Option<CancellationToken>>>,
    ) {
        let mut preloader = SequentialPreloader::new();
        let mut current_gen = generation.load(Ordering::SeqCst);
        let mut bg_paused = false;
        let mut current_cancel = loader_cancel.child();

        macro_rules! emit {
            ($ev:expr) => {
                Self::dispatch_event(&subscribers, $ev);
            };
        }

        macro_rules! set_state {
            ($st:expr) => {
                *state.write().unwrap() = $st;
            };
        }

        loop {
            // 1. Неблокирующая обработка всех накопившихся команд
            while let Ok(cmd) = cmd_rx.try_recv() {
                if !Self::process_single_command(
                    cmd,
                    &mut current_gen,
                    &mut bg_paused,
                    &mut current_cancel,
                    &mut preloader,
                    &subscribers,
                    &state,
                    &loader_cancel,
                ) {
                    return; // Shutdown
                }
            }

            let cur_state = *state.read().unwrap();

            // Если не в состоянии активной загрузки — блокируемся до следующей команды
            if cur_state != LoaderState::Loading {
                match cmd_rx.recv() {
                    Ok(cmd) => {
                        if !Self::process_single_command(
                            cmd,
                            &mut current_gen,
                            &mut bg_paused,
                            &mut current_cancel,
                            &mut preloader,
                            &subscribers,
                            &state,
                            &loader_cancel,
                        ) {
                            return; // Shutdown
                        }
                        continue;
                    }
                    Err(_) => return, // Канал закрыт
                }
            }

            // 2. Определение следующего последовательного чанка
            let storage = storage_holder.read().unwrap().clone();
            let fetcher = fetcher_holder.read().unwrap().clone();

            if storage.is_complete() {
                set_state!(LoaderState::Completed);
                let total = storage.total_length().unwrap_or(0);
                emit!(LoaderEvent::TrackFullyLoaded { total_bytes: total });
                emit!(LoaderEvent::LoadingCompleted);
                continue;
            }

            let chunk_opt = if !bg_paused {
                preloader.next_chunk(&storage, config.effective_chunk_size())
            } else {
                None
            };

            let (req_offset, req_len) = match chunk_opt {
                Some((offset, len)) => (offset, len),
                None => {
                    // Если свободных чанков нет (например, ждем завершения потока или пауза)
                    if let Ok(cmd) = cmd_rx.recv_timeout(Duration::from_millis(50)) {
                        if !Self::process_single_command(
                            cmd,
                            &mut current_gen,
                            &mut bg_paused,
                            &mut current_cancel,
                            &mut preloader,
                            &subscribers,
                            &state,
                            &loader_cancel,
                        ) {
                            return; // Shutdown
                        }
                    }
                    continue;
                }
            };

            // 3. Выполнение сетевого запроса диапазона
            let request = FetchRequest {
                offset: req_offset,
                length: req_len,
                generation: current_gen,
            };

            let fetch_cancel = current_cancel.child();
            if let Ok(mut guard) = active_fetch_cancel.lock() {
                *guard = Some(fetch_cancel.clone());
            }

            let fetch_res = fetcher.fetch(&request, &fetch_cancel);

            if let Ok(mut guard) = active_fetch_cancel.lock() {
                *guard = None;
            }

            // Проверка смены поколения сессии (generation fence) или отмены
            if current_gen != generation.load(Ordering::SeqCst)
                || loader_cancel.is_cancelled()
                || current_cancel.is_cancelled()
            {
                // Сессия устарела или отменена — отбрасываем результат и НЕ пишем в storage
                continue;
            }

            match fetch_res {
                Ok(response) => {
                    // Валидация ответа
                    if response.source_generation != current_gen {
                        continue;
                    }

                    if response.actual_offset != req_offset {
                        let err_msg = format!(
                            "offset mismatch: ожидался {req_offset}, получен {}",
                            response.actual_offset
                        );
                        emit!(LoaderEvent::RangeRequestFailed {
                            offset: req_offset,
                            error: err_msg,
                            retry_count: 1,
                        });
                        continue;
                    }

                    if response.data.len() > req_len {
                        let err_msg = format!(
                            "длина ответа {} превышает запрошенные {}",
                            response.data.len(),
                            req_len
                        );
                        emit!(LoaderEvent::RangeRequestFailed {
                            offset: req_offset,
                            error: err_msg,
                            retry_count: 1,
                        });
                        continue;
                    }

                    if response.data.is_empty() && !response.is_eof {
                        let err_msg = "неожиданный пустой ответ без флага EOF".to_string();
                        emit!(LoaderEvent::RangeRequestFailed {
                            offset: req_offset,
                            error: err_msg,
                            retry_count: 1,
                        });
                        continue;
                    }

                    // Проверка на противоречивую общую длину
                    if let Some(resp_total) = response.total_length {
                        if let Some(prev_total) = storage.total_length() {
                            if prev_total != resp_total {
                                let reason = format!(
                                    "противоречие общей длины файла: ранее {prev_total}, получено {resp_total}"
                                );
                                set_state!(LoaderState::Failed);
                                emit!(LoaderEvent::LoadingFailed {
                                    reason,
                                    fatal: true,
                                });
                                continue;
                            }
                        } else {
                            storage.set_total_length(resp_total);
                        }
                    }

                    // Запись в TrackStorage (автоматически отправляет notify_all() на condvar)
                    let write_res = storage.write(response.actual_offset, &response.data);
                    match write_res {
                        Ok(_) => {
                            preloader.record_success();

                            if !response.data.is_empty() {
                                let written_len = response.data.len();
                                let end_offset = response.actual_offset + written_len as u64;

                                emit!(LoaderEvent::DataAvailable {
                                    offset: response.actual_offset,
                                    len: written_len,
                                });
                                emit!(LoaderEvent::RangeLoaded {
                                    start: response.actual_offset,
                                    end: end_offset,
                                });
                            }

                            // Обработка EOF
                            if response.is_eof {
                                let actual_end =
                                    response.actual_offset + response.data.len() as u64;
                                storage.set_total_length(actual_end);
                                emit!(LoaderEvent::EndOfStream);
                            }

                            // Обновление прогресса уникальных байтов
                            let loaded_unique = storage.loaded_bytes();
                            let total_opt = storage.total_length();
                            let percentage = total_opt.map(|tot| {
                                if tot > 0 {
                                    ((loaded_unique as f64 / tot as f64) * 100.0) as f32
                                } else {
                                    100.0
                                }
                            });

                            emit!(LoaderEvent::LoadingProgress {
                                loaded_bytes: loaded_unique,
                                total_bytes: total_opt,
                                percentage,
                            });

                            if storage.is_complete() {
                                set_state!(LoaderState::Completed);
                                let total = storage.total_length().unwrap_or(0);
                                emit!(LoaderEvent::TrackFullyLoaded { total_bytes: total });
                                emit!(LoaderEvent::LoadingCompleted);
                            }
                        }
                        Err(err) => {
                            let reason = format!("ошибка записи в TrackStorage: {err}");
                            emit!(LoaderEvent::LoadingFailed {
                                reason,
                                fatal: false,
                            });
                        }
                    }
                }
                Err(FetchError::Cancelled) => {
                    // Запрос чанка отменен
                }
                Err(err) => {
                    let should_retry = err.is_retryable();
                    let is_fatal = if !should_retry {
                        true
                    } else {
                        preloader.record_error(req_offset, config.max_retries)
                    };
                    emit!(LoaderEvent::RangeRequestFailed {
                        offset: req_offset,
                        error: err.to_string(),
                        retry_count: preloader.retry_count(),
                    });

                    if is_fatal {
                        set_state!(LoaderState::Failed);
                        emit!(LoaderEvent::LoadingFailed {
                            reason: format!(
                                "ошибка загрузки диапазона для смещения {req_offset}: {err}"
                            ),
                            fatal: true,
                        });
                    } else {
                        // Небольшая задержка перед повторной попыткой
                        thread::sleep(Duration::from_millis(10));
                    }
                }
            }
        }
    }
}

impl Drop for StreamLoader {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Тестовый mock-источник для детерминированного тестирования загрузчика.
#[derive(Clone)]
pub struct MockRangeFetcher {
    data: Arc<RwLock<Vec<u8>>>,
    total_length: Arc<RwLock<Option<u64>>>,
    fail_offsets: Arc<Mutex<HashSet<u64>>>,
    permanent_error: Arc<Mutex<Option<String>>>,
    call_count: Arc<AtomicUsize>,
    cancelled_count: Arc<AtomicUsize>,
    delay_ms: Arc<AtomicU64>,
    max_chunk_size: Arc<AtomicUsize>,
    generation_override: Arc<AtomicU64>,
    corrupt_offset: Arc<AtomicBool>,
    empty_response: Arc<AtomicBool>,
    contradictory_total: Arc<Mutex<Option<u64>>>,
    requests: Arc<Mutex<Vec<FetchRequest>>>,
}

impl MockRangeFetcher {
    /// Создаёт `MockRangeFetcher` с заданными байтами данных.
    pub fn new(data: Vec<u8>) -> Self {
        let total = data.len() as u64;
        Self {
            data: Arc::new(RwLock::new(data)),
            total_length: Arc::new(RwLock::new(Some(total))),
            fail_offsets: Arc::new(Mutex::new(HashSet::new())),
            permanent_error: Arc::new(Mutex::new(None)),
            call_count: Arc::new(AtomicUsize::new(0)),
            cancelled_count: Arc::new(AtomicUsize::new(0)),
            delay_ms: Arc::new(AtomicU64::new(0)),
            max_chunk_size: Arc::new(AtomicUsize::new(usize::MAX)),
            generation_override: Arc::new(AtomicU64::new(0)),
            corrupt_offset: Arc::new(AtomicBool::new(false)),
            empty_response: Arc::new(AtomicBool::new(false)),
            contradictory_total: Arc::new(Mutex::new(None)),
            requests: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Создаёт mock с неизвестной начальной длиной файла.
    pub fn new_unknown_length(data: Vec<u8>) -> Self {
        Self {
            data: Arc::new(RwLock::new(data)),
            total_length: Arc::new(RwLock::new(None)),
            fail_offsets: Arc::new(Mutex::new(HashSet::new())),
            permanent_error: Arc::new(Mutex::new(None)),
            call_count: Arc::new(AtomicUsize::new(0)),
            cancelled_count: Arc::new(AtomicUsize::new(0)),
            delay_ms: Arc::new(AtomicU64::new(0)),
            max_chunk_size: Arc::new(AtomicUsize::new(usize::MAX)),
            generation_override: Arc::new(AtomicU64::new(0)),
            corrupt_offset: Arc::new(AtomicBool::new(false)),
            empty_response: Arc::new(AtomicBool::new(false)),
            contradictory_total: Arc::new(Mutex::new(None)),
            requests: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Возвращает список всех зарегистрированных запросов.
    pub fn requests(&self) -> Vec<FetchRequest> {
        self.requests.lock().unwrap().clone()
    }

    /// Возвращает число вызовов `fetch`.
    pub fn call_count(&self) -> usize {
        self.call_count.load(Ordering::SeqCst)
    }

    /// Задаёт задержку перед ответом.
    pub fn set_delay_ms(&self, ms: u64) {
        self.delay_ms.store(ms, Ordering::SeqCst);
    }

    /// Задаёт ошибку для указанного смещения.
    pub fn set_fail_offset(&self, offset: u64) {
        self.fail_offsets.lock().unwrap().insert(offset);
    }

    /// Задаёт постоянную ошибку сети.
    pub fn set_permanent_error(&self, error: &str) {
        *self.permanent_error.lock().unwrap() = Some(error.to_string());
    }

    /// Задаёт противоречивую общую длину файла.
    pub fn set_contradictory_total(&self, total: u64) {
        *self.contradictory_total.lock().unwrap() = Some(total);
    }

    /// Включает искажение смещения в ответе.
    pub fn set_corrupt_offset(&self, corrupt: bool) {
        self.corrupt_offset.store(corrupt, Ordering::SeqCst);
    }

    /// Включает пустой ответ без флага EOF.
    pub fn set_empty_response(&self, empty: bool) {
        self.empty_response.store(empty, Ordering::SeqCst);
    }

    /// Устанавливает принудительное поколение ответа.
    pub fn set_generation_override(&self, gen_val: u64) {
        self.generation_override.store(gen_val, Ordering::SeqCst);
    }
}

impl RangeFetcher for MockRangeFetcher {
    fn fetch(
        &self,
        request: &FetchRequest,
        cancel: &CancellationToken,
    ) -> Result<FetchResponse, FetchError> {
        self.requests.lock().unwrap().push(request.clone());
        self.call_count.fetch_add(1, Ordering::SeqCst);

        let delay = self.delay_ms.load(Ordering::SeqCst);
        if delay > 0 {
            let step = Duration::from_millis(5);
            let steps = (delay / 5).max(1);
            for _ in 0..steps {
                if cancel.is_cancelled() {
                    self.cancelled_count.fetch_add(1, Ordering::SeqCst);
                    return Err(FetchError::Cancelled);
                }
                thread::sleep(step);
            }
        }

        if cancel.is_cancelled() {
            self.cancelled_count.fetch_add(1, Ordering::SeqCst);
            return Err(FetchError::Cancelled);
        }

        if let Some(err) = self.permanent_error.lock().unwrap().as_ref() {
            return Err(FetchError::Network(err.clone()));
        }

        if self.fail_offsets.lock().unwrap().remove(&request.offset) {
            return Err(FetchError::Network(format!(
                "симулированный сбой на offset {}",
                request.offset
            )));
        }

        if self.empty_response.load(Ordering::SeqCst) {
            return Ok(FetchResponse {
                actual_offset: request.offset,
                data: Vec::new(),
                is_eof: false,
                total_length: *self.total_length.read().unwrap(),
                source_generation: request.generation,
            });
        }

        let data_lock = self.data.read().unwrap();
        let total_data_len = data_lock.len() as u64;

        if request.offset >= total_data_len {
            return Ok(FetchResponse {
                actual_offset: request.offset,
                data: Vec::new(),
                is_eof: true,
                total_length: Some(total_data_len),
                source_generation: request.generation,
            });
        }

        let start = request.offset as usize;
        let max_chunk = self.max_chunk_size.load(Ordering::SeqCst);
        let desired = request.length.min(max_chunk);
        let end = (start + desired).min(data_lock.len());
        let chunk_data = data_lock[start..end].to_vec();

        let is_eof = end >= data_lock.len();

        let actual_offset = if self.corrupt_offset.load(Ordering::SeqCst) {
            request.offset + 999
        } else {
            request.offset
        };

        let total_len = if let Some(contradictory) = *self.contradictory_total.lock().unwrap() {
            Some(contradictory)
        } else {
            *self.total_length.read().unwrap()
        };

        let source_gen = {
            let over = self.generation_override.load(Ordering::SeqCst);
            if over != 0 { over } else { request.generation }
        };

        Ok(FetchResponse {
            actual_offset,
            data: chunk_data,
            is_eof,
            total_length: total_len,
            source_generation: source_gen,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::blocking_stream::BlockingSharedStreamAdapter;
    use std::io::{Read, Seek, SeekFrom};

    fn generate_test_data(size: usize) -> Vec<u8> {
        (0..size).map(|i| (i % 251) as u8).collect()
    }

    fn wait_for_event<F>(rx: &Receiver<LoaderEvent>, timeout: Duration, mut predicate: F) -> bool
    where
        F: FnMut(&LoaderEvent) -> bool,
    {
        let start = std::time::Instant::now();
        while start.elapsed() < timeout {
            if let Ok(ev) = rx.recv_timeout(Duration::from_millis(20)) {
                if predicate(&ev) {
                    return true;
                }
            }
        }
        false
    }

    #[test]
    fn test_cancellation_token_child_hierarchy() {
        let parent = CancellationToken::new();
        let child1 = parent.child();
        let child2 = parent.child();

        assert!(!parent.is_cancelled());
        assert!(!child1.is_cancelled());
        assert!(!child2.is_cancelled());

        // Отмена child1 не отменяет parent или child2
        child1.cancel();
        assert!(child1.is_cancelled());
        assert!(!parent.is_cancelled());
        assert!(!child2.is_cancelled());

        // Отмена parent отменяет и child2
        parent.cancel();
        assert!(parent.is_cancelled());
        assert!(child2.is_cancelled());
    }

    // 1. Начало загрузки с нулевого offset
    #[test]
    fn test_scenario_01_starts_from_zero() {
        let data = generate_test_data(512 * 1024);
        let storage = Arc::new(TrackStorage::new());
        let fetcher = Arc::new(MockRangeFetcher::new(data));
        let config = LoaderConfig::new(128 * 1024);
        let loader = StreamLoader::new(storage.clone(), fetcher.clone(), config);
        let rx = loader.subscribe();

        loader.start();

        assert!(wait_for_event(&rx, Duration::from_secs(2), |ev| matches!(
            ev,
            LoaderEvent::DataAvailable { offset: 0, .. }
        )));

        let reqs = fetcher.requests();
        assert!(!reqs.is_empty());
        assert_eq!(reqs[0].offset, 0);
    }

    // 2. Последовательная загрузка нескольких чанков
    #[test]
    fn test_scenario_02_sequential_chunks_order() {
        let total_size = 1024 * 1024; // 1 МБ
        let chunk_size = 256 * 1024; // 256 КБ
        let data = generate_test_data(total_size);
        let storage = Arc::new(TrackStorage::new());
        let fetcher = Arc::new(MockRangeFetcher::new(data));
        let config = LoaderConfig::new(chunk_size);
        let loader = StreamLoader::new(storage.clone(), fetcher.clone(), config);
        let rx = loader.subscribe();

        loader.start();

        assert!(wait_for_event(&rx, Duration::from_secs(3), |ev| matches!(
            ev,
            LoaderEvent::TrackFullyLoaded { .. }
        )));

        let reqs = fetcher.requests();
        assert_eq!(reqs.len(), 4);
        assert_eq!(reqs[0].offset, 0);
        assert_eq!(reqs[0].length, chunk_size);
        assert_eq!(reqs[1].offset, chunk_size as u64);
        assert_eq!(reqs[2].offset, 2 * chunk_size as u64);
        assert_eq!(reqs[3].offset, 3 * chunk_size as u64);
        assert_eq!(storage.loaded_bytes(), total_size as u64);
    }

    // 3. Продолжение после частично заполненного первого чанка
    #[test]
    fn test_scenario_03_resume_partially_filled_storage() {
        let total_size = 512 * 1024;
        let data = generate_test_data(total_size);
        let storage = Arc::new(TrackStorage::new());

        // Предварительно заполняем 100 КБ
        storage.write(0, &data[0..100 * 1024]).unwrap();

        let fetcher = Arc::new(MockRangeFetcher::new(data));
        let config = LoaderConfig::new(128 * 1024);
        let loader = StreamLoader::new(storage.clone(), fetcher.clone(), config);
        let rx = loader.subscribe();

        loader.start();

        assert!(wait_for_event(
            &rx,
            Duration::from_secs(2),
            |ev| matches!(ev, LoaderEvent::DataAvailable { offset, .. } if *offset == 100 * 1024)
        ));

        let reqs = fetcher.requests();
        assert_eq!(reqs[0].offset, 100 * 1024);
    }

    // 4. Продолжение после внешней записи данных в TrackStorage
    #[test]
    fn test_scenario_04_advances_after_external_storage_write() {
        let total_size = 1024 * 1024;
        let data = generate_test_data(total_size);
        let storage = Arc::new(TrackStorage::new());
        let fetcher = Arc::new(MockRangeFetcher::new(data.clone()));
        fetcher.set_delay_ms(30);

        let config = LoaderConfig::new(256 * 1024);
        let loader = StreamLoader::new(storage.clone(), fetcher.clone(), config);
        let rx = loader.subscribe();

        loader.start();

        // Дожидаемся первого чанка [0, 256K)
        assert!(wait_for_event(&rx, Duration::from_secs(2), |ev| {
            matches!(ev, LoaderEvent::DataAvailable { offset: 0, .. })
        }));

        // Внешний источник записывает [256K, 512K)
        storage
            .write(256 * 1024, &data[256 * 1024..512 * 1024])
            .unwrap();

        // Загрузчик должен определить, что следующий незагруженный байт — 512K
        assert!(wait_for_event(&rx, Duration::from_secs(2), |ev| {
            matches!(ev, LoaderEvent::DataAvailable { offset, .. } if *offset == 512 * 1024)
        }));
    }

    // 5. Наличие заранее загруженного островка после непрерывного префикса
    #[test]
    fn test_scenario_05_ahead_island_without_duplicate_fetch() {
        let total_size = 1024 * 1024;
        let data = generate_test_data(total_size);
        let storage = Arc::new(TrackStorage::with_total_length(total_size as u64));

        // Префикс [0, 256K) и островок [512K, 768K)
        storage.write(0, &data[0..256 * 1024]).unwrap();
        storage
            .write(512 * 1024, &data[512 * 1024..768 * 1024])
            .unwrap();

        let fetcher = Arc::new(MockRangeFetcher::new(data));
        let config = LoaderConfig::new(256 * 1024);
        let loader = StreamLoader::new(storage.clone(), fetcher.clone(), config);
        let rx = loader.subscribe();

        loader.start();

        // Загрузчик должен заполнить дыру [256K, 512K), а затем пойти на [768K, 1024K)
        assert!(wait_for_event(&rx, Duration::from_secs(3), |ev| matches!(
            ev,
            LoaderEvent::TrackFullyLoaded { .. }
        )));

        let reqs = fetcher.requests();
        // Должно быть строго 2 запроса: 256K..512K и 768K..1024K
        assert_eq!(reqs.len(), 2);
        assert_eq!(reqs[0].offset, 256 * 1024);
        assert_eq!(reqs[0].length, 256 * 1024);
        assert_eq!(reqs[1].offset, 768 * 1024);
        assert_eq!(reqs[1].length, 256 * 1024);
    }

    // 6. Отсутствие повторной загрузки уже имеющихся байтов
    #[test]
    fn test_scenario_06_no_duplicate_bytes_requested() {
        let total_size = 512 * 1024;
        let data = generate_test_data(total_size);
        let storage = Arc::new(TrackStorage::with_total_length(total_size as u64));

        storage.write(0, &data[0..128 * 1024]).unwrap();
        storage
            .write(256 * 1024, &data[256 * 1024..384 * 1024])
            .unwrap();

        let fetcher = Arc::new(MockRangeFetcher::new(data));
        let config = LoaderConfig::new(128 * 1024);
        let loader = StreamLoader::new(storage.clone(), fetcher.clone(), config);
        let rx = loader.subscribe();

        loader.start();

        assert!(wait_for_event(&rx, Duration::from_secs(3), |ev| matches!(
            ev,
            LoaderEvent::TrackFullyLoaded { .. }
        )));

        let reqs = fetcher.requests();
        for r in &reqs {
            // Ни один запрос не должен касаться [0, 128K) или [256K, 384K)
            assert!(
                r.offset != 0 && r.offset != 256 * 1024,
                "повторный запрос уже существующего смещения: {}",
                r.offset
            );
        }
    }

    // 7. Ограничение размера запроса перед следующим существующим диапазоном
    #[test]
    fn test_scenario_07_request_clamped_before_next_island() {
        let total_size = 1024 * 1024;
        let data = generate_test_data(total_size);
        let storage = Arc::new(TrackStorage::with_total_length(total_size as u64));

        // Префикс [0, 256K) и близкий островок [384K, 512K). Дыра между ними = 128K.
        storage.write(0, &data[0..256 * 1024]).unwrap();
        storage
            .write(384 * 1024, &data[384 * 1024..512 * 1024])
            .unwrap();

        let fetcher = Arc::new(MockRangeFetcher::new(data));
        // Размер чанка = 256 КБ (> 128 КБ дыры)
        let config = LoaderConfig::new(256 * 1024);
        let loader = StreamLoader::new(storage.clone(), fetcher.clone(), config);
        let rx = loader.subscribe();

        loader.start();

        // Ждем первого запроса
        assert!(wait_for_event(&rx, Duration::from_secs(2), |ev| {
            matches!(ev, LoaderEvent::DataAvailable { offset, len } if *offset == 256 * 1024 && *len == 128 * 1024)
        }));

        let reqs = fetcher.requests();
        // Первый запрос ОБЯЗАН быть ограничен ровно до 128 КБ, чтобы не наложиться на 384K
        assert_eq!(reqs[0].offset, 256 * 1024);
        assert_eq!(reqs[0].length, 128 * 1024);
    }

    // 8. Перемотка вперёд без отдельного сетевого запроса
    #[test]
    fn test_scenario_08_forward_seek_without_isolated_fetch() {
        let total_size = 1024 * 1024;
        let data = generate_test_data(total_size);
        let storage = Arc::new(TrackStorage::with_total_length(total_size as u64));
        let fetcher = Arc::new(MockRangeFetcher::new(data.clone()));
        fetcher.set_delay_ms(15);

        let config = LoaderConfig::new(256 * 1024);
        let loader = StreamLoader::new(storage.clone(), fetcher.clone(), config);
        let mut adapter = BlockingSharedStreamAdapter::new(storage.clone());

        loader.start();

        // Читатель перематывает вперед на 768 КБ (чанк 3, когда чанки 0, 1, 2 еще грузятся)
        adapter.seek(SeekFrom::Start(768 * 1024)).unwrap();

        // Читатель блокируется на чтении
        let mut read_buf = vec![0u8; 1024];
        let handle = thread::spawn(move || {
            adapter.read_exact(&mut read_buf).unwrap();
            read_buf
        });

        // Ждем получения данных
        let read_result = handle.join().unwrap();
        assert_eq!(read_result, data[768 * 1024..768 * 1024 + 1024]);

        // Проверяем, что сетевые запросы шли СТРОГО ПОСЛЕДОВАТЕЛЬНО: 0, 256K, 512K, 768K!
        let reqs = fetcher.requests();
        assert!(reqs.len() >= 4);
        assert_eq!(reqs[0].offset, 0);
        assert_eq!(reqs[1].offset, 256 * 1024);
        assert_eq!(reqs[2].offset, 512 * 1024);
        assert_eq!(reqs[3].offset, 768 * 1024);
    }

    // 9. Перемотка назад без изменения download frontier
    #[test]
    fn test_scenario_09_backward_seek_frontier_preserved() {
        let total_size = 1024 * 1024;
        let data = generate_test_data(total_size);
        let storage = Arc::new(TrackStorage::with_total_length(total_size as u64));
        let fetcher = Arc::new(MockRangeFetcher::new(data.clone()));
        fetcher.set_delay_ms(15);

        let config = LoaderConfig::new(256 * 1024);
        let loader = StreamLoader::new(storage.clone(), fetcher.clone(), config);
        let mut adapter = BlockingSharedStreamAdapter::new(storage.clone());
        let rx = loader.subscribe();

        loader.start();

        // Ждем, пока скачается 0..512 КБ
        assert!(wait_for_event(&rx, Duration::from_secs(3), |ev| {
            matches!(ev, LoaderEvent::DataAvailable { offset, .. } if *offset == 256 * 1024)
        }));

        // Читатель перематывается НАЗАД на 50 КБ
        adapter.seek(SeekFrom::Start(50 * 1024)).unwrap();
        let mut buf = vec![0u8; 1024];
        adapter.read_exact(&mut buf).unwrap();
        assert_eq!(buf, data[50 * 1024..50 * 1024 + 1024]);

        // Ждем завершения загрузки всего файла
        assert!(wait_for_event(&rx, Duration::from_secs(3), |ev| matches!(
            ev,
            LoaderEvent::TrackFullyLoaded { .. }
        )));

        // Сетевой загрузчик НЕ должен был откатываться назад на 50 КБ!
        let reqs = fetcher.requests();
        for r in &reqs {
            assert!(
                r.offset % (256 * 1024) == 0,
                "фронтир сбился на произвольный offset: {}",
                r.offset
            );
        }
    }

    // 10. Несколько быстрых перемоток
    #[test]
    fn test_scenario_10_multiple_rapid_seeks() {
        let total_size = 1024 * 1024;
        let data = generate_test_data(total_size);
        let storage = Arc::new(TrackStorage::with_total_length(total_size as u64));
        let fetcher = Arc::new(MockRangeFetcher::new(data.clone()));
        fetcher.set_delay_ms(15);

        let config = LoaderConfig::new(256 * 1024);
        let loader = StreamLoader::new(storage.clone(), fetcher.clone(), config);
        let mut adapter = BlockingSharedStreamAdapter::new(storage.clone());

        loader.start();

        // Быстрые перемотки адаптера
        adapter.seek(SeekFrom::Start(600 * 1024)).unwrap();
        adapter.seek(SeekFrom::Start(750 * 1024)).unwrap();
        adapter.seek(SeekFrom::Start(900 * 1024)).unwrap();

        let mut buf = vec![0u8; 512];
        adapter.read_exact(&mut buf).unwrap();
        assert_eq!(buf, data[900 * 1024..900 * 1024 + 512]);

        // Все запросы обязаны оставаться строго последовательными
        let reqs = fetcher.requests();
        assert_eq!(reqs[0].offset, 0);
        assert_eq!(reqs[1].offset, 256 * 1024);
        assert_eq!(reqs[2].offset, 512 * 1024);
        assert_eq!(reqs[3].offset, 768 * 1024);
    }

    // 11. Перемотка назад во время ожидания предыдущей перемотки
    #[test]
    fn test_scenario_11_backward_seek_while_waiting() {
        let total_size = 1024 * 1024;
        let data = generate_test_data(total_size);
        let storage = Arc::new(TrackStorage::with_total_length(total_size as u64));

        // Сразу есть первые 256 КБ
        storage.write(0, &data[0..256 * 1024]).unwrap();

        let fetcher = Arc::new(MockRangeFetcher::new(data.clone()));
        fetcher.set_delay_ms(40);

        let config = LoaderConfig::new(256 * 1024);
        let loader = StreamLoader::new(storage.clone(), fetcher.clone(), config);
        let adapter1 = BlockingSharedStreamAdapter::new(storage.clone());

        loader.start();

        // Перемотка на 800 КБ с коротким таймаутом
        let mut adapter_waiter = adapter1.with_total_timeout(Duration::from_millis(150));
        adapter_waiter.seek(SeekFrom::Start(800 * 1024)).unwrap();
        let mut buf_wait = vec![0u8; 100];
        let _ = adapter_waiter.read(&mut buf_wait); // таймаут или прерывание

        // Перемотка назад на 10 КБ (где данные уже есть)
        adapter_waiter.seek(SeekFrom::Start(10 * 1024)).unwrap();
        let mut buf_instant = vec![0u8; 100];
        let read_bytes = adapter_waiter.read(&mut buf_instant).unwrap();
        assert_eq!(read_bytes, 100);
        assert_eq!(buf_instant, data[10 * 1024..10 * 1024 + 100]);
    }

    // 12. Продолжение загрузки после того, как декодер получил нужные данные
    #[test]
    fn test_scenario_12_loading_continues_after_decoder_satisfied() {
        let total_size = 1024 * 1024;
        let data = generate_test_data(total_size);
        let storage = Arc::new(TrackStorage::with_total_length(total_size as u64));
        let fetcher = Arc::new(MockRangeFetcher::new(data.clone()));
        let config = LoaderConfig::new(256 * 1024);
        let loader = StreamLoader::new(storage.clone(), fetcher.clone(), config);
        let mut adapter = BlockingSharedStreamAdapter::new(storage.clone());
        let rx = loader.subscribe();

        loader.start();

        // Декодер читает только первые 100 байт
        let mut buf = vec![0u8; 100];
        adapter.read_exact(&mut buf).unwrap();
        assert_eq!(buf, data[0..100]);

        // Загрузчик должен докачать весь оставшийся трек до конца
        assert!(wait_for_event(&rx, Duration::from_secs(3), |ev| matches!(
            ev,
            LoaderEvent::TrackFullyLoaded { .. }
        )));
        assert!(storage.is_complete());
    }

    // 13. Загрузка во время паузы
    #[test]
    fn test_scenario_13_loading_continues_during_pause() {
        let total_size = 512 * 1024;
        let data = generate_test_data(total_size);
        let storage = Arc::new(TrackStorage::with_total_length(total_size as u64));
        let fetcher = Arc::new(MockRangeFetcher::new(data));
        let config = LoaderConfig::new(128 * 1024);
        let loader = StreamLoader::new(storage.clone(), fetcher, config);
        let rx = loader.subscribe();

        // Потребитель вообще не читает данные (эмуляция паузы плеера)
        loader.start();

        assert!(wait_for_event(&rx, Duration::from_secs(3), |ev| matches!(
            ev,
            LoaderEvent::TrackFullyLoaded { .. }
        )));
        assert!(storage.is_complete());
    }

    // 14. Отмена загрузки
    #[test]
    fn test_scenario_14_cancel_loading() {
        let data = generate_test_data(1024 * 1024);
        let storage = Arc::new(TrackStorage::new());
        let fetcher = Arc::new(MockRangeFetcher::new(data));
        fetcher.set_delay_ms(100);

        let config = LoaderConfig::new(128 * 1024);
        let loader = StreamLoader::new(storage, fetcher, config);
        let rx = loader.subscribe();

        loader.start();
        thread::sleep(Duration::from_millis(20));

        loader.cancel();

        assert!(wait_for_event(&rx, Duration::from_secs(2), |ev| matches!(
            ev,
            LoaderEvent::LoadingCancelled
        )));
        assert_eq!(loader.state(), LoaderState::Cancelled);
    }

    // 15. Смена трека
    #[test]
    fn test_scenario_15_switch_track_generation_fence() {
        let data1 = generate_test_data(512 * 1024);
        let data2 = vec![77u8; 512 * 1024];

        let storage1 = Arc::new(TrackStorage::new());
        let storage2 = Arc::new(TrackStorage::new());

        let fetcher1 = Arc::new(MockRangeFetcher::new(data1));
        let fetcher2 = Arc::new(MockRangeFetcher::new(data2));

        fetcher1.set_delay_ms(50);

        let config = LoaderConfig::new(128 * 1024);
        let loader = StreamLoader::new(storage1.clone(), fetcher1, config);

        loader.start();
        thread::sleep(Duration::from_millis(10));

        // Переключаем трек на storage2
        loader.switch_track(storage2.clone(), fetcher2);

        let rx = loader.subscribe();
        assert!(wait_for_event(&rx, Duration::from_secs(3), |ev| matches!(
            ev,
            LoaderEvent::TrackFullyLoaded { .. }
        )));

        // Storage2 заполнен байтами нового трека
        assert_eq!(storage2.loaded_bytes(), 512 * 1024);
        let mut check_buf = vec![0u8; 128];
        storage2.read(0, &mut check_buf).unwrap();
        assert_eq!(check_buf, vec![77u8; 128]);
    }

    // 16. Полное завершение загрузки
    #[test]
    fn test_scenario_16_track_fully_loaded_event() {
        let total_size = 256 * 1024;
        let data = generate_test_data(total_size);
        let storage = Arc::new(TrackStorage::with_total_length(total_size as u64));
        let fetcher = Arc::new(MockRangeFetcher::new(data));
        let config = LoaderConfig::new(128 * 1024);
        let loader = StreamLoader::new(storage.clone(), fetcher, config);
        let rx = loader.subscribe();

        loader.start();

        assert!(wait_for_event(
            &rx,
            Duration::from_secs(2),
            |ev| matches!(ev, LoaderEvent::TrackFullyLoaded { total_bytes } if *total_bytes == total_size as u64)
        ));
        assert_eq!(loader.state(), LoaderState::Completed);
    }

    // 17. Отсутствие сетевых запросов после полного заполнения хранилища
    #[test]
    fn test_scenario_17_no_network_requests_after_completion() {
        let total_size = 256 * 1024;
        let data = generate_test_data(total_size);
        let storage = Arc::new(TrackStorage::with_total_length(total_size as u64));
        let fetcher = Arc::new(MockRangeFetcher::new(data));
        let config = LoaderConfig::new(128 * 1024);
        let loader = StreamLoader::new(storage.clone(), fetcher.clone(), config);
        let rx = loader.subscribe();

        loader.start();

        assert!(wait_for_event(&rx, Duration::from_secs(2), |ev| matches!(
            ev,
            LoaderEvent::LoadingCompleted
        )));

        let initial_count = fetcher.call_count();
        thread::sleep(Duration::from_millis(50));
        assert_eq!(
            fetcher.call_count(),
            initial_count,
            "лишние вызовы fetch после завершения загрузки"
        );
    }

    // 18. Неизвестная начальная длина (EOF определяет размер)
    #[test]
    fn test_scenario_18_unknown_length_eof() {
        let total_size = 300 * 1024;
        let data = generate_test_data(total_size);
        let storage = Arc::new(TrackStorage::new());
        let fetcher = Arc::new(MockRangeFetcher::new_unknown_length(data));
        let config = LoaderConfig::new(128 * 1024);
        let loader = StreamLoader::new(storage.clone(), fetcher, config);
        let rx = loader.subscribe();

        loader.start();

        assert!(wait_for_event(&rx, Duration::from_secs(2), |ev| matches!(
            ev,
            LoaderEvent::EndOfStream
        )));
        assert!(storage.is_complete());
        assert_eq!(storage.total_length(), Some(total_size as u64));
    }

    // 19. Отклонение искаженного offset
    #[test]
    fn test_scenario_19_corrupt_offset_rejected() {
        let data = generate_test_data(256 * 1024);
        let storage = Arc::new(TrackStorage::new());
        let fetcher = Arc::new(MockRangeFetcher::new(data));
        fetcher.set_corrupt_offset(true);

        let config = LoaderConfig::new(128 * 1024);
        let loader = StreamLoader::new(storage, fetcher, config);
        let rx = loader.subscribe();

        loader.start();

        assert!(wait_for_event(&rx, Duration::from_secs(2), |ev| matches!(
            ev,
            LoaderEvent::RangeRequestFailed { .. }
        )));
    }

    // 20. Превышение лимита повторов при постоянной ошибке
    #[test]
    fn test_scenario_20_persistent_error_stops() {
        let data = generate_test_data(256 * 1024);
        let storage = Arc::new(TrackStorage::new());
        let fetcher = Arc::new(MockRangeFetcher::new(data));
        fetcher.set_permanent_error("DNS failure");

        let config = LoaderConfig {
            chunk_size: 128 * 1024,
            sequential_chunk_size: 128 * 1024,
            max_retries: 2,
        };
        let loader = StreamLoader::new(storage, fetcher, config);
        let rx = loader.subscribe();

        loader.start();

        assert!(wait_for_event(&rx, Duration::from_secs(2), |ev| {
            matches!(ev, LoaderEvent::LoadingFailed { fatal: true, .. })
        }));
        assert_eq!(loader.state(), LoaderState::Failed);
    }

    // 21. Пауза и возобновление фоновой загрузки
    #[test]
    fn test_scenario_21_pause_and_resume_background() {
        let data = generate_test_data(512 * 1024);
        let storage = Arc::new(TrackStorage::new());
        let fetcher = Arc::new(MockRangeFetcher::new(data));
        fetcher.set_delay_ms(30);

        let config = LoaderConfig::new(128 * 1024);
        let loader = StreamLoader::new(storage, fetcher, config);
        let rx = loader.subscribe();

        loader.start();
        thread::sleep(Duration::from_millis(15));

        loader.pause_background();
        assert!(wait_for_event(&rx, Duration::from_secs(2), |ev| matches!(
            ev,
            LoaderEvent::LoadingPaused
        )));
        assert_eq!(loader.state(), LoaderState::Paused);

        loader.resume_background();
        assert!(wait_for_event(&rx, Duration::from_secs(2), |ev| matches!(
            ev,
            LoaderEvent::LoadingResumed
        )));
        assert_eq!(loader.state(), LoaderState::Loading);
    }
}
