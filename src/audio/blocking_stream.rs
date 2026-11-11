use std::{
    io::{self, Read, Seek, SeekFrom},
    sync::Arc,
    time::Duration,
};

use symphonia::core::io::MediaSource;

use super::{
    storage::{StorageError, TrackStorage},
    stream_loader::CancellationToken,
};

/// Дефолтный таймаут для одного шага ожидания condvar (для периодической проверки отмены).
const DEFAULT_WAIT_STEP: Duration = Duration::from_millis(100);

/// Блокирующий адаптер потокового чтения аудиоданных поверх `TrackStorage`.
///
/// Специально разработан для интеграции с синхронными декодерами (в частности, Symphonia),
/// которые не поддерживают неблокирующий опрос и аварийно завершают декодирование
/// при получении ошибки `ErrorKind::WouldBlock`.
///
/// # Ключевые свойства:
/// - **Блокирующее ожидание**: если запрошенный байт ещё не загружен, адаптер засыпает на condvar
///   и возобновляет чтение сразу при поступлении новых данных в `TrackStorage`.
/// - **Защита от lost wakeup**: перед проверкой наличия данных фиксируется номер поколения уведомлений;
///   если запись произошла между проверкой и вызовом wait, ожидание не блокируется.
/// - **Поддержка отмены**: проверяет `CancellationToken` и возвращает `ErrorKind::Interrupted`
///   при смене трека, остановке воспроизведения или выключении движка.
/// - **Строгое разделение EOF и отсутствия данных**: возвращает `Ok(0)` исключительно при наступлении
///   истинного конца файла (`cursor >= total_length`).
/// - **Независимый курсор**: каждый экземпляр адаптера обладает собственной позицией чтения.
pub struct BlockingSharedStreamAdapter {
    storage: Arc<TrackStorage>,
    cursor: u64,
    cancel_token: CancellationToken,
    wait_step: Duration,
    total_timeout: Option<Duration>,
}

impl BlockingSharedStreamAdapter {
    /// Создаёт новый блокирующий адаптер со стартовой позицией 0.
    pub fn new(storage: Arc<TrackStorage>) -> Self {
        Self {
            storage,
            cursor: 0,
            cancel_token: CancellationToken::new(),
            wait_step: DEFAULT_WAIT_STEP,
            total_timeout: None,
        }
    }

    /// Создаёт новый адаптер со стартовой позицией `start_offset`.
    pub fn new_at(storage: Arc<TrackStorage>, start_offset: u64) -> Self {
        Self {
            storage,
            cursor: start_offset,
            cancel_token: CancellationToken::new(),
            wait_step: DEFAULT_WAIT_STEP,
            total_timeout: None,
        }
    }

    /// Создаёт новый адаптер с указанным токеном отмены.
    pub fn with_cancellation(storage: Arc<TrackStorage>, cancel_token: CancellationToken) -> Self {
        Self {
            storage,
            cursor: 0,
            cancel_token,
            wait_step: DEFAULT_WAIT_STEP,
            total_timeout: None,
        }
    }

    /// Задаёт максимальный общий таймаут непрерывного ожидания данных.
    pub fn with_total_timeout(mut self, timeout: Duration) -> Self {
        self.total_timeout = Some(timeout);
        self
    }

    /// Текущее смещение курсора чтения в байтах.
    #[inline]
    pub fn cursor(&self) -> u64 {
        self.cursor
    }

    /// Ссылка на лежащее в основе общее хранилище `TrackStorage`.
    #[inline]
    pub fn storage(&self) -> &Arc<TrackStorage> {
        &self.storage
    }

    /// Ссылка на токен отмены адаптера.
    #[inline]
    pub fn cancel_token(&self) -> &CancellationToken {
        &self.cancel_token
    }

    /// Проверяет, загружен ли уже байт под текущей позицией курсора.
    pub fn is_current_position_loaded(&self) -> bool {
        self.storage.ranges().contains_offset(self.cursor)
    }

    /// Возвращает количество непрерывных байт, доступных для мгновенного чтения
    /// начиная с текущего курсора без ожидания сети.
    pub fn contiguous_bytes_available(&self) -> usize {
        let ranges = self.storage.ranges();
        for &(start, end) in ranges.ranges() {
            if start <= self.cursor && self.cursor < end {
                let max_avail = end - self.cursor;
                if let Some(total) = self.storage.total_length() {
                    return (total.saturating_sub(self.cursor).min(max_avail)) as usize;
                }
                return max_avail as usize;
            }
        }
        0
    }

    /// Проверяет, достигнут ли настоящий конец файла (EOF).
    pub fn is_eof(&self) -> bool {
        match self.storage.total_length() {
            Some(total) => self.cursor >= total,
            None => false,
        }
    }
}

impl Read for BlockingSharedStreamAdapter {
    /// Синхронное чтение байтов в буфер с блокирующим ожиданием данных.
    ///
    /// # Гарантии:
    /// - Если данные уже в памяти — возвращает `Ok(n)` немедленно.
    /// - Если данных временно нет — блокирует вызывающий поток до появления новых байтов
    ///   в `TrackStorage` (или до отмены через `cancel_token`).
    /// - Никогда не возвращает `ErrorKind::WouldBlock`!
    /// - Возвращает `Ok(0)` строго при истинном конце файла (EOF).
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }

        let start_time = self.total_timeout.map(|_| std::time::Instant::now());

        loop {
            // 1. Проверка отмены операции
            if self.cancel_token.is_cancelled() {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "чтение аудиопотока отменено",
                ));
            }

            // 2. Проверка общего таймаута (если задан)
            if let (Some(start), Some(timeout)) = (start_time, self.total_timeout) {
                if start.elapsed() >= timeout {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "превышено время ожидания загрузки аудиоданных",
                    ));
                }
            }

            // 3. Проверка истинного EOF по известной длине файла
            if let Some(total) = self.storage.total_length() {
                if self.cursor >= total {
                    return Ok(0);
                }
            }

            // 4. Фиксация версии уведомлений ДО проверки хранилища (защита от lost wakeup)
            let version_before_check = self.storage.notification_version();

            // 5. Попытка прочитать данные из хранилища
            match self.storage.read(self.cursor, buf) {
                Ok(0) => {
                    // Хранилище подтвердило EOF
                    return Ok(0);
                }
                Ok(bytes_read) => {
                    self.cursor += bytes_read as u64;
                    return Ok(bytes_read);
                }
                Err(StorageError::MissingData { .. }) => {
                    // Данных на позиции курсора пока нет — ждём уведомления о записи!
                    // Ожидание безопасно: lock хранилища НЕ удерживается.
                    let _ = self
                        .storage
                        .wait_for_data(version_before_check, self.wait_step);
                    // После пробуждения цикл повторяется с проверкой отмены и новых данных
                }
                Err(StorageError::OutOfBounds {
                    offset,
                    total_length,
                }) => {
                    if offset >= total_length {
                        return Ok(0);
                    } else {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            format!("выход за границы хранилища: {offset} >= {total_length}"),
                        ));
                    }
                }
                Err(err) => return Err(io::Error::other(err)),
            }
        }
    }
}

impl Seek for BlockingSharedStreamAdapter {
    /// Перемещает курсор чтения.
    ///
    /// # Правила:
    /// - Позиционирование локально и мгновенно, не выполняет сетевых запросов.
    /// - Поддерживает перемещение в ещё не загруженные области файла.
    /// - Защищено от отрицательных смещений и переполнений.
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let new_cursor = match pos {
            SeekFrom::Start(offset) => offset,
            SeekFrom::Current(offset) => {
                if offset >= 0 {
                    self.cursor.checked_add(offset as u64).ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidInput, "переполнение смещения")
                    })?
                } else {
                    let abs_offset = offset
                        .checked_neg()
                        .and_then(|neg| u64::try_from(neg).ok())
                        .ok_or_else(|| {
                            io::Error::new(
                                io::ErrorKind::InvalidInput,
                                "недопустимое отрицательное смещение",
                            )
                        })?;

                    if abs_offset > self.cursor {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "попытка переместить курсор левее начала файла",
                        ));
                    }
                    self.cursor - abs_offset
                }
            }
            SeekFrom::End(offset) => {
                let total = self.storage.total_length().ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::Unsupported,
                        "длина аудиофайла неизвестна, SeekFrom::End не поддерживается",
                    )
                })?;

                if offset >= 0 {
                    total.checked_add(offset as u64).ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidInput, "переполнение смещения")
                    })?
                } else {
                    let abs_offset = offset
                        .checked_neg()
                        .and_then(|neg| u64::try_from(neg).ok())
                        .ok_or_else(|| {
                            io::Error::new(
                                io::ErrorKind::InvalidInput,
                                "недопустимое отрицательное смещение",
                            )
                        })?;

                    if abs_offset > total {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "попытка переместить курсор левее начала файла",
                        ));
                    }
                    total - abs_offset
                }
            }
        };

        self.cursor = new_cursor;
        Ok(self.cursor)
    }
}

impl MediaSource for BlockingSharedStreamAdapter {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        self.storage.total_length()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    fn generate_test_data(size: usize) -> Vec<u8> {
        (0..size).map(|i| (i % 251) as u8).collect()
    }

    // 1. Немедленное чтение уже загруженных данных
    #[test]
    fn test_scenario_01_blocking_read_immediate_when_data_available() {
        let storage = Arc::new(TrackStorage::new());
        let data = generate_test_data(1024);
        storage.write(0, &data).unwrap();

        let mut adapter = BlockingSharedStreamAdapter::new(storage);
        let mut buf = vec![0u8; 1024];

        let read_bytes = adapter.read(&mut buf).unwrap();
        assert_eq!(read_bytes, 1024);
        assert_eq!(buf, data);
        assert_eq!(adapter.cursor(), 1024);
    }

    // 2. Ожидание данных, которых пока нет
    #[test]
    fn test_scenario_02_blocking_read_waits_for_missing_data() {
        let storage = Arc::new(TrackStorage::new());
        let mut adapter = BlockingSharedStreamAdapter::new(storage.clone());

        let data = vec![77u8; 512];
        let st_writer = storage.clone();

        let handle = thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            st_writer.write(0, &data).unwrap();
        });

        let mut buf = vec![0u8; 512];
        let n = adapter.read(&mut buf).unwrap();
        assert_eq!(n, 512);
        assert_eq!(buf, vec![77u8; 512]);

        handle.join().unwrap();
    }

    // 3. Возобновление чтения после успешной записи
    #[test]
    fn test_scenario_03_blocking_read_resumes_after_write() {
        let storage = Arc::new(TrackStorage::new());
        storage.write(0, &[1, 2, 3, 4]).unwrap();

        let mut adapter = BlockingSharedStreamAdapter::new(storage.clone());
        let mut buf = vec![0u8; 4];
        assert_eq!(adapter.read(&mut buf).unwrap(), 4);
        assert_eq!(buf, vec![1, 2, 3, 4]);

        // Следующих байтов [4..8) пока нет
        let st_writer = storage.clone();
        let handle = thread::spawn(move || {
            thread::sleep(Duration::from_millis(40));
            st_writer.write(4, &[5, 6, 7, 8]).unwrap();
        });

        let mut next_buf = vec![0u8; 4];
        let n2 = adapter.read(&mut next_buf).unwrap();
        assert_eq!(n2, 4);
        assert_eq!(next_buf, vec![5, 6, 7, 8]);
        assert_eq!(adapter.cursor(), 8);

        handle.join().unwrap();
    }

    // 4. Сценарий, когда данные записаны до начала ожидания (защита от lost wakeup)
    #[test]
    fn test_scenario_04_data_written_before_wait_no_lost_wakeup() {
        let storage = Arc::new(TrackStorage::new());
        let mut adapter = BlockingSharedStreamAdapter::new(storage.clone());

        // Запись происходит ПЕРЕД вызовом read
        storage.write(0, &[9, 9, 9, 9]).unwrap();

        let mut buf = vec![0u8; 4];
        let n = adapter.read(&mut buf).unwrap();
        assert_eq!(n, 4);
        assert_eq!(buf, vec![9, 9, 9, 9]);
    }

    // 5. Сценарий одновременного чтения и записи
    #[test]
    fn test_scenario_05_concurrent_reading_and_writing() {
        let storage = Arc::new(TrackStorage::new());
        let total_size = 64 * 1024;
        let test_data = generate_test_data(total_size);

        let st_writer = storage.clone();
        let writer_data = test_data.clone();

        let writer_handle = thread::spawn(move || {
            let chunk_size = 4096;
            for i in 0..(total_size / chunk_size) {
                let offset = (i * chunk_size) as u64;
                st_writer
                    .write(
                        offset,
                        &writer_data[offset as usize..(offset as usize + chunk_size)],
                    )
                    .unwrap();
                thread::sleep(Duration::from_millis(2));
            }
            st_writer.set_total_length(total_size as u64);
        });

        let mut adapter = BlockingSharedStreamAdapter::new(storage);
        let mut result = Vec::with_capacity(total_size);
        let mut buf = vec![0u8; 2048];

        while result.len() < total_size {
            let n = adapter.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            result.extend_from_slice(&buf[..n]);
        }

        assert_eq!(result.len(), total_size);
        assert_eq!(result, test_data);

        writer_handle.join().unwrap();
    }

    // 6. Чтение через границы блоков (STORAGE_BLOCK_SIZE = 256 KiB)
    #[test]
    fn test_scenario_06_read_across_block_boundaries() {
        let storage = Arc::new(TrackStorage::new());
        let block_size = crate::audio::storage::STORAGE_BLOCK_SIZE;
        let total_size = block_size + 4096;
        let data = generate_test_data(total_size);

        storage.write(0, &data).unwrap();

        let mut adapter = BlockingSharedStreamAdapter::new(storage);
        // Смещаемся на 10 байт до границы блока
        adapter
            .seek(SeekFrom::Start((block_size - 10) as u64))
            .unwrap();

        // Читаем 20 байт: 10 из блока 0 и 10 из блока 1
        let mut buf = vec![0u8; 20];
        let n = adapter.read(&mut buf).unwrap();
        assert_eq!(n, 20);
        assert_eq!(buf, &data[block_size - 10..block_size + 10]);
    }

    // 7. Правильный EOF при известной длине
    #[test]
    fn test_scenario_07_correct_eof_when_total_length_known() {
        let storage = Arc::new(TrackStorage::with_total_length(100));
        storage.write(0, &[42u8; 100]).unwrap();

        let mut adapter = BlockingSharedStreamAdapter::new(storage);
        let mut buf = vec![0u8; 150];

        let n = adapter.read(&mut buf).unwrap();
        assert_eq!(n, 100);

        // Следующее чтение должно вернуть строго Ok(0) (EOF)
        let n_eof = adapter.read(&mut buf).unwrap();
        assert_eq!(n_eof, 0);
        assert!(adapter.is_eof());
    }

    // 8. Неизвестная длина и последующее обнаружение EOF
    #[test]
    fn test_scenario_08_unknown_length_and_subsequent_eof() {
        let storage = Arc::new(TrackStorage::new());
        storage.write(0, &[1, 2, 3, 4, 5]).unwrap();

        let mut adapter = BlockingSharedStreamAdapter::new(storage.clone());
        let mut buf = vec![0u8; 5];
        assert_eq!(adapter.read(&mut buf).unwrap(), 5);

        // Устанавливаем total_length = 5 (конец потока)
        let st_writer = storage.clone();
        let handle = thread::spawn(move || {
            thread::sleep(Duration::from_millis(30));
            st_writer.set_total_length(5);
        });

        let mut eof_buf = vec![0u8; 10];
        let n = adapter.read(&mut eof_buf).unwrap();
        assert_eq!(n, 0, "должен быть возвращен EOF Ok(0)");

        handle.join().unwrap();
    }

    // 9. Seek в незагруженную область с последующим ожиданием
    #[test]
    fn test_scenario_09_seek_to_unloaded_range_and_wait() {
        let storage = Arc::new(TrackStorage::new());
        let mut adapter = BlockingSharedStreamAdapter::new(storage.clone());

        // Seek на смещение 5000 (данных там нет)
        adapter.seek(SeekFrom::Start(5000)).unwrap();
        assert_eq!(adapter.cursor(), 5000);

        let st_writer = storage.clone();
        let handle = thread::spawn(move || {
            thread::sleep(Duration::from_millis(40));
            st_writer.write(5000, &[99, 88, 77]).unwrap();
        });

        let mut buf = vec![0u8; 3];
        let n = adapter.read(&mut buf).unwrap();
        assert_eq!(n, 3);
        assert_eq!(buf, vec![99, 88, 77]);
        assert_eq!(adapter.cursor(), 5003);

        handle.join().unwrap();
    }

    // 10. Независимые курсоры двух адаптеров
    #[test]
    fn test_scenario_10_multiple_adapters_independent_cursors() {
        let storage = Arc::new(TrackStorage::new());
        let data = generate_test_data(1024);
        storage.write(0, &data).unwrap();

        let mut ad1 = BlockingSharedStreamAdapter::new(storage.clone());
        let mut ad2 = BlockingSharedStreamAdapter::new(storage);

        ad1.seek(SeekFrom::Start(100)).unwrap();
        ad2.seek(SeekFrom::Start(500)).unwrap();

        assert_eq!(ad1.cursor(), 100);
        assert_eq!(ad2.cursor(), 500);

        let mut b1 = vec![0u8; 50];
        let mut b2 = vec![0u8; 50];

        ad1.read(&mut b1).unwrap();
        ad2.read(&mut b2).unwrap();

        assert_eq!(b1, &data[100..150]);
        assert_eq!(b2, &data[500..550]);
        assert_eq!(ad1.cursor(), 150);
        assert_eq!(ad2.cursor(), 550);
    }

    // 11. Отмена во время ожидания
    #[test]
    fn test_scenario_11_cancellation_during_wait() {
        let storage = Arc::new(TrackStorage::new());
        let cancel = CancellationToken::new();
        let mut adapter =
            BlockingSharedStreamAdapter::with_cancellation(storage.clone(), cancel.clone());

        let cancel_trigger = cancel.clone();
        let handle = thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            cancel_trigger.cancel();
            // Будим поток после отмены
            storage.notify_all();
        });

        let mut buf = vec![0u8; 100];
        let res = adapter.read(&mut buf);
        assert!(res.is_err());
        assert_eq!(res.unwrap_err().kind(), io::ErrorKind::Interrupted);

        handle.join().unwrap();
    }

    // 12. Shutdown во время ожидания
    #[test]
    fn test_scenario_12_shutdown_during_wait() {
        let storage = Arc::new(TrackStorage::new());
        let cancel = CancellationToken::new();
        let mut adapter =
            BlockingSharedStreamAdapter::with_cancellation(storage.clone(), cancel.clone());

        let st_clone = storage.clone();
        let cancel_clone = cancel.clone();
        let handle = thread::spawn(move || {
            thread::sleep(Duration::from_millis(40));
            // Симулируем shutdown загрузчика: отмена + notify_all
            cancel_clone.cancel();
            st_clone.notify_all();
        });

        let mut buf = vec![0u8; 50];
        let res = adapter.read(&mut buf);
        assert!(res.is_err());
        assert_eq!(res.unwrap_err().kind(), io::ErrorKind::Interrupted);

        handle.join().unwrap();
    }

    // 13. Отсутствие ложного EOF при временном отсутствии данных
    #[test]
    fn test_scenario_13_no_fake_eof_on_temporary_missing_data() {
        let storage = Arc::new(TrackStorage::new());
        let mut adapter = BlockingSharedStreamAdapter::new(storage.clone());

        // Хранилище пустое, но total_length НЕ установлен (файл ещё загружается)
        assert_eq!(storage.total_length(), None);

        let st_writer = storage.clone();
        let handle = thread::spawn(move || {
            thread::sleep(Duration::from_millis(40));
            st_writer.write(0, &[123]).unwrap();
        });

        let mut buf = vec![0u8; 10];
        let n = adapter.read(&mut buf).unwrap();
        // Должно вернуть 1 байт, а НЕ Ok(0) (fake EOF)
        assert_eq!(n, 1);
        assert_eq!(buf[0], 123);

        handle.join().unwrap();
    }

    // 14. Отсутствие зависания при многократных уведомлениях
    #[test]
    fn test_scenario_14_no_hang_on_multiple_notifications() {
        let storage = Arc::new(TrackStorage::new());
        let mut adapter = BlockingSharedStreamAdapter::new(storage.clone());

        let st_writer = storage.clone();
        let handle = thread::spawn(move || {
            for i in 0..10 {
                st_writer.write(i as u64, &[i as u8]).unwrap();
                st_writer.notify_all();
                thread::sleep(Duration::from_millis(5));
            }
            st_writer.set_total_length(10);
        });

        let mut result = Vec::new();
        let mut buf = vec![0u8; 4];
        loop {
            let n = adapter.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            result.extend_from_slice(&buf[..n]);
        }

        assert_eq!(result, (0..10).map(|i| i as u8).collect::<Vec<_>>());
        handle.join().unwrap();
    }
}
