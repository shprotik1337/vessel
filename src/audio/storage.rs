use std::{
    collections::BTreeMap,
    error::Error,
    fmt,
    sync::{Condvar, Mutex, RwLock},
    time::Duration,
};

/// Размер одного блока данных в байтах (256 КБ).
pub const STORAGE_BLOCK_SIZE: usize = 256 * 1024;

/// Ошибки при работе с хранилищем `TrackStorage`.
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum StorageError {
    MissingData {
        offset: u64,
    },
    PartialData {
        offset: u64,
        requested: usize,
        available: usize,
    },
    DataConflict {
        offset: u64,
    },
    OutOfBounds {
        offset: u64,
        total_length: u64,
    },
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingData { offset } => {
                write!(f, "данные отсутствуют на смещении {offset}")
            }
            Self::PartialData {
                offset,
                requested,
                available,
            } => {
                write!(
                    f,
                    "диапазон частично отсутствует: запрошено {requested} байт со смещения {offset}, доступно {available}"
                )
            }
            Self::DataConflict { offset } => {
                write!(
                    f,
                    "конфликт данных на смещении {offset}: существующие байты не совпадают с новыми"
                )
            }
            Self::OutOfBounds {
                offset,
                total_length,
            } => {
                write!(
                    f,
                    "смещение {offset} выходит за границы общей длины файла {total_length}"
                )
            }
        }
    }
}

impl Error for StorageError {}

/// Набор непересекающихся упорядоченных полуинтервалов `[start, end)`.
///
/// Автоматически объединяет смежные (`[0, 100)` и `[100, 200)` -> `[0, 200)`)
/// и пересекающиеся (`[0, 150)` и `[100, 250)` -> `[0, 250)`) диапазоны.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct RangeSet {
    ranges: Vec<(u64, u64)>,
}

impl RangeSet {
    /// Создаёт пустой набор диапазонов.
    pub fn new() -> Self {
        Self { ranges: Vec::new() }
    }

    /// Добавляет полуинтервал `[start, end)`.
    ///
    /// Если `start >= end`, диапазон считается пустым и операция игнорируется.
    /// Пересекающиеся и смежные диапазоны автоматически объединяются.
    pub fn add(&mut self, mut start: u64, mut end: u64) {
        if start >= end {
            return;
        }

        let mut i = 0;
        while i < self.ranges.len() {
            let (s, e) = self.ranges[i];

            // Диапазоны пересекаются или соприкасаются, если s <= end && e >= start.
            // Например: [0, 100) и [100, 200) соприкасаются (100 <= 200 && 100 >= 100).
            if s <= end && e >= start {
                start = start.min(s);
                end = end.max(e);
                self.ranges.remove(i);
                // После remove следующий элемент смещается на позицию i,
                // поэтому i НЕ инкрементируем.
            } else if s > end {
                // Поскольку диапазоны отсортированы по s, дальше пересечений быть не может.
                break;
            } else {
                // e < start: текущий диапазон строго слева от нового.
                i += 1;
            }
        }

        // Вставляем объединённый диапазон на его законное место
        self.ranges.insert(i, (start, end));
    }

    /// Проверяет, входит ли точка `offset` хотя бы в один диапазон.
    pub fn contains_offset(&self, offset: u64) -> bool {
        match self.ranges.binary_search_by(|&(s, e)| {
            if offset < s {
                std::cmp::Ordering::Greater
            } else if offset >= e {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        }) {
            Ok(_) => true,
            Err(_) => false,
        }
    }

    /// Проверяет, полностью ли полуинтервал `[start, end)` покрыт загруженными диапазонами.
    ///
    /// Пустой диапазон (`start >= end`) считается тривиально покрытым.
    pub fn contains_range(&self, start: u64, end: u64) -> bool {
        if start >= end {
            return true;
        }

        // Поскольку смежные диапазоны объединяются, непрерывный отрезок
        // [start, end) может быть покрыт только одним монолитным диапазоном (s, e),
        // для которого s <= start и e >= end.
        self.ranges.iter().any(|&(s, e)| s <= start && e >= end)
    }

    /// Находит все отсутствующие (незагруженные) полуинтервалы внутри `[start, end)`.
    pub fn missing_in_range(&self, start: u64, end: u64) -> Vec<(u64, u64)> {
        if start >= end {
            return Vec::new();
        }

        let mut missing = Vec::new();
        let mut cursor = start;

        for &(s, e) in &self.ranges {
            if e <= cursor {
                continue;
            }
            if s >= end {
                break;
            }

            if s > cursor {
                // Обнаружена «дыра» между текущим курсором и началом диапазона
                missing.push((cursor, s.min(end)));
            }

            cursor = e.max(cursor);
            if cursor >= end {
                break;
            }
        }

        if cursor < end {
            missing.push((cursor, end));
        }

        missing
    }

    /// Возвращает первый отсутствующий байт.
    ///
    /// Если передан `total_len`, и все байты `[0, total_len)` загружены, возвращает `None`.
    /// Если `total_len == None`, возвращает следующий байт после первого непрерывного отрезка.
    pub fn first_unloaded_byte(&self, total_len: Option<u64>) -> Option<u64> {
        if let Some(0) = total_len {
            return None;
        }

        if self.ranges.is_empty() {
            return Some(0);
        }

        let (first_s, first_e) = self.ranges[0];
        if first_s > 0 {
            return Some(0);
        }

        // Если файл имеет известную длину и первый непрерывный отрезок
        // уже покрывает его до конца — незагруженных байт нет.
        if let Some(total) = total_len {
            if first_e >= total {
                return None;
            }
        }

        Some(first_e)
    }

    /// Возвращает следующий отсутствующий диапазон `(offset, len)` начиная с первого незагруженного байта.
    ///
    /// # Гарантии:
    /// - `offset == first_unloaded_byte()`
    /// - `len <= max_chunk_size`
    /// - Если известен `total_len`, `offset + len <= total_len`
    /// - Запрос НИКОГДА не заходит на территорию следующего уже существующего диапазона
    ///   (предотвращает повторную загрузку ранее скачанных байтов).
    pub fn next_missing_chunk(
        &self,
        max_chunk_size: usize,
        total_len: Option<u64>,
    ) -> Option<(u64, usize)> {
        let first_missing = self.first_unloaded_byte(total_len)?;

        let mut available_len = max_chunk_size as u64;

        if let Some(total) = total_len {
            if first_missing >= total {
                return None;
            }
            available_len = available_len.min(total - first_missing);
        }

        // Ищем первый существующий диапазон, который начинается строго после first_missing
        for &(s, _) in &self.ranges {
            if s > first_missing {
                available_len = available_len.min(s - first_missing);
                break;
            }
        }

        let len = available_len as usize;
        if len == 0 {
            None
        } else {
            Some((first_missing, len))
        }
    }

    /// Проверяет, полностью ли покрыт файл известной длины `total_length`.
    pub fn is_fully_covered(&self, total_length: u64) -> bool {
        self.contains_range(0, total_length)
    }

    /// Общее количество уникальных байтов во всех диапазонах.
    pub fn total_covered_bytes(&self) -> u64 {
        self.ranges.iter().map(|&(s, e)| e.saturating_sub(s)).sum()
    }

    /// Список отсортированных непересекающихся диапазонов.
    pub fn ranges(&self) -> &[(u64, u64)] {
        &self.ranges
    }

    /// Проверяет, пуст ли набор диапазонов.
    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    /// Количество непересекающихся интервалов.
    pub fn len(&self) -> usize {
        self.ranges.len()
    }

    /// Очищает все диапазоны.
    pub fn clear(&mut self) {
        self.ranges.clear();
    }
}

impl fmt::Debug for RangeSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RangeSet{:?}", self.ranges)
    }
}

/// Внутреннее состояние хранилища `TrackStorage`.
struct StorageInner {
    /// Блоки данных по 256 КБ, индексированные по номеру блока: block_idx -> Vec<u8>.
    blocks: BTreeMap<u64, Vec<u8>>,
    /// Карта фактически загруженных и подтверждённых диапазонов.
    ranges: RangeSet,
    /// Общая известная длина аудиофайла в байтах.
    total_length: Option<u64>,
}

/// Потокобезопасное хранилище загруженных частей аудиофайла.
///
/// Поддерживает запись и чтение произвольных диапазонов в произвольном порядке,
/// потокобезопасно через внутреннюю синхронизацию `RwLock`.
pub struct TrackStorage {
    inner: RwLock<StorageInner>,
    notify_mutex: Mutex<u64>,
    notify_condvar: Condvar,
}

impl Default for TrackStorage {
    fn default() -> Self {
        Self::new()
    }
}

impl TrackStorage {
    /// Создаёт новое пустое хранилище.
    pub fn new() -> Self {
        Self {
            inner: RwLock::new(StorageInner {
                blocks: BTreeMap::new(),
                ranges: RangeSet::new(),
                total_length: None,
            }),
            notify_mutex: Mutex::new(0),
            notify_condvar: Condvar::new(),
        }
    }

    /// Создаёт новое хранилище с заранее известной длиной файла.
    pub fn with_total_length(total_length: u64) -> Self {
        Self {
            inner: RwLock::new(StorageInner {
                blocks: BTreeMap::new(),
                ranges: RangeSet::new(),
                total_length: Some(total_length),
            }),
            notify_mutex: Mutex::new(0),
            notify_condvar: Condvar::new(),
        }
    }

    /// Задаёт или обновляет общую известную длину файла в байтах.
    ///
    /// Если длина задана меньше текущих загруженных данных, данные за пределами
    /// обрезаются для сохранения консистентности.
    pub fn set_total_length(&self, total_length: u64) {
        let mut inner = self.inner.write().unwrap();
        inner.total_length = Some(total_length);

        // Обрезаем диапазоны, если они выходят за новую длину
        let mut truncated_ranges = RangeSet::new();
        for &(s, e) in inner.ranges.ranges() {
            if s < total_length {
                truncated_ranges.add(s, e.min(total_length));
            }
        }
        inner.ranges = truncated_ranges;

        // Удаляем блоки, которые целиком лежат за пределами новой длины (исправление AUDIT-03)
        if total_length == 0 {
            inner.blocks.clear();
        } else {
            let max_block_idx = (total_length - 1) / STORAGE_BLOCK_SIZE as u64;
            inner.blocks.retain(|&idx, _| idx <= max_block_idx);
            let remainder = (total_length % STORAGE_BLOCK_SIZE as u64) as usize;
            if remainder > 0 {
                if let Some(last_block) = inner.blocks.get_mut(&max_block_idx) {
                    last_block[remainder..].fill(0);
                }
            }
        }

        drop(inner);
        self.notify_data_changed();
    }

    /// Возвращает общую известную длину файла (если уже установлена).
    pub fn total_length(&self) -> Option<u64> {
        self.inner.read().unwrap().total_length
    }

    /// Записывает произвольный срез байтов `data`, начиная со смещения `offset`.
    ///
    /// Семантика безопасности при конфликтах:
    /// - Если диапазон новый: записывается в блоки и регистрируется в `RangeSet`.
    /// - Если диапазон частично/полностью перекрывается с уже существующими байтами:
    ///   перекрывающиеся байты сверяются. Если они идентичны — запись принимается.
    ///   Если обнаружено несовпадение данных — операция отклоняется с `StorageError::DataConflict`,
    ///   а уже существующие данные в хранилище остаются неизменными.
    pub fn write(&self, offset: u64, data: &[u8]) -> Result<usize, StorageError> {
        if data.is_empty() {
            return Ok(0);
        }

        let write_len = data.len();
        let end = match offset.checked_add(write_len as u64) {
            Some(e) => e,
            None => {
                return Err(StorageError::OutOfBounds {
                    offset,
                    total_length: u64::MAX,
                });
            }
        };

        let mut inner = self.inner.write().unwrap();

        // 1. Проверка на выход за пределы известной длины файла
        if let Some(total) = inner.total_length {
            if offset >= total {
                return Err(StorageError::OutOfBounds {
                    offset,
                    total_length: total,
                });
            }
            if end > total {
                return Err(StorageError::OutOfBounds {
                    offset: end,
                    total_length: total,
                });
            }
        }

        // 2. Валидация конфликтов: сверка перекрывающихся областей с уже загруженными данными
        for &(range_s, range_e) in inner.ranges.ranges() {
            let overlap_s = range_s.max(offset);
            let overlap_e = range_e.min(end);

            if overlap_s < overlap_e {
                let overlap_len = (overlap_e - overlap_s) as usize;
                let data_start = (overlap_s - offset) as usize;
                let data_slice = &data[data_start..data_start + overlap_len];

                // Сравниваем байты с блоками хранилища
                let mut checked = 0;
                while checked < overlap_len {
                    let cur_pos = overlap_s + checked as u64;
                    let block_idx = cur_pos / STORAGE_BLOCK_SIZE as u64;
                    let block_offset = (cur_pos % STORAGE_BLOCK_SIZE as u64) as usize;
                    let block_remaining = STORAGE_BLOCK_SIZE - block_offset;
                    let chunk_to_check = (overlap_len - checked).min(block_remaining);

                    if let Some(block_data) = inner.blocks.get(&block_idx) {
                        let existing_slice =
                            &block_data[block_offset..block_offset + chunk_to_check];
                        let incoming_slice = &data_slice[checked..checked + chunk_to_check];

                        if existing_slice != incoming_slice {
                            // Находим точное смещение первого несовпадающего байта
                            for (byte_idx, (&exist_b, &in_b)) in
                                existing_slice.iter().zip(incoming_slice.iter()).enumerate()
                            {
                                if exist_b != in_b {
                                    return Err(StorageError::DataConflict {
                                        offset: cur_pos + byte_idx as u64,
                                    });
                                }
                            }
                        }
                    } else {
                        // Если диапазон числился в RangeSet, блок обязан существовать
                        return Err(StorageError::MissingData { offset: cur_pos });
                    }

                    checked += chunk_to_check;
                }
            }
        }

        // Проверяем, добавляет ли эта запись новые байты (которых ещё не было в ranges)
        let added_new_data = !inner.ranges.contains_range(offset, end);

        // 3. Запись данных в блоки (перекрытия валидированы и совпадают, либо данные новые)
        let mut written = 0;
        while written < write_len {
            let cur_pos = offset + written as u64;
            let block_idx = cur_pos / STORAGE_BLOCK_SIZE as u64;
            let block_offset = (cur_pos % STORAGE_BLOCK_SIZE as u64) as usize;
            let block_remaining = STORAGE_BLOCK_SIZE - block_offset;
            let to_write = (write_len - written).min(block_remaining);

            let block = inner
                .blocks
                .entry(block_idx)
                .or_insert_with(|| vec![0u8; STORAGE_BLOCK_SIZE]);

            block[block_offset..block_offset + to_write]
                .copy_from_slice(&data[written..written + to_write]);

            written += to_write;
        }

        // 4. Регистрация нового диапазона в RangeSet
        inner.ranges.add(offset, end);

        // Освобождаем блокировку rwlock ДО отправки уведомления condvar (гарантия отсутствия deadlock)
        drop(inner);

        if added_new_data {
            self.notify_data_changed();
        }

        Ok(write_len)
    }

    /// Считывает непрерывные доступные байты, начиная с `offset`, в буфер `buf`.
    ///
    /// Возвращает количество фактически прочитанных байтов (от 1 до `buf.len()`).
    /// Если на позиции `offset` данных нет, возвращает `Err(StorageError::MissingData)`.
    /// Если `offset` равен или превышает `total_length`, возвращает `Ok(0)` (EOF).
    pub fn read(&self, offset: u64, buf: &mut [u8]) -> Result<usize, StorageError> {
        if buf.is_empty() {
            return Ok(0);
        }

        let inner = self.inner.read().unwrap();

        // Проверка EOF по известной длине файла
        if let Some(total) = inner.total_length {
            if offset >= total {
                return Ok(0);
            }
        }

        // Проверяем наличие данных на начальном смещении
        if !inner.ranges.contains_offset(offset) {
            return Err(StorageError::MissingData { offset });
        }

        // Вычисляем, сколько непрерывных байт доступно, начиная с offset
        let contiguous_available = inner
            .ranges
            .ranges()
            .iter()
            .find(|&&(s, e)| s <= offset && offset < e)
            .map(|&(_, e)| e - offset)
            .unwrap_or(0);

        let max_possible = match inner.total_length {
            Some(total) => (total.saturating_sub(offset)).min(contiguous_available),
            None => contiguous_available,
        };

        let to_read = (buf.len() as u64).min(max_possible) as usize;
        if to_read == 0 {
            return Ok(0);
        }

        // Считываем байты из блоков
        let mut bytes_read = 0;
        while bytes_read < to_read {
            let cur_pos = offset + bytes_read as u64;
            let block_idx = cur_pos / STORAGE_BLOCK_SIZE as u64;
            let block_offset = (cur_pos % STORAGE_BLOCK_SIZE as u64) as usize;
            let block_remaining = STORAGE_BLOCK_SIZE - block_offset;
            let chunk = (to_read - bytes_read).min(block_remaining);

            let block = inner
                .blocks
                .get(&block_idx)
                .ok_or(StorageError::MissingData { offset: cur_pos })?;

            buf[bytes_read..bytes_read + chunk]
                .copy_from_slice(&block[block_offset..block_offset + chunk]);
            bytes_read += chunk;
        }

        Ok(to_read)
    }

    /// Считывает точно `buf.len()` байт со смещения `offset`.
    ///
    /// Если хотя бы один байт из запрошенного диапазона `[offset, offset + buf.len())` отсутствует,
    /// возвращает ошибку `StorageError::PartialData` или `StorageError::MissingData`, не изменяя `buf`.
    pub fn read_exact(&self, offset: u64, buf: &mut [u8]) -> Result<(), StorageError> {
        let requested = buf.len();
        if requested == 0 {
            return Ok(());
        }

        let end = match offset.checked_add(requested as u64) {
            Some(e) => e,
            None => {
                return Err(StorageError::OutOfBounds {
                    offset,
                    total_length: u64::MAX,
                });
            }
        };

        let inner = self.inner.read().unwrap();

        if !inner.ranges.contains_range(offset, end) {
            if !inner.ranges.contains_offset(offset) {
                return Err(StorageError::MissingData { offset });
            }

            let available = inner
                .ranges
                .ranges()
                .iter()
                .find(|&&(s, e)| s <= offset && offset < e)
                .map(|&(_, e)| (e - offset) as usize)
                .unwrap_or(0);

            return Err(StorageError::PartialData {
                offset,
                requested,
                available,
            });
        }

        // Все байты гарантированно есть — читаем в буфер
        let mut bytes_read = 0;
        while bytes_read < requested {
            let cur_pos = offset + bytes_read as u64;
            let block_idx = cur_pos / STORAGE_BLOCK_SIZE as u64;
            let block_offset = (cur_pos % STORAGE_BLOCK_SIZE as u64) as usize;
            let block_remaining = STORAGE_BLOCK_SIZE - block_offset;
            let chunk = (requested - bytes_read).min(block_remaining);

            let block = inner
                .blocks
                .get(&block_idx)
                .ok_or(StorageError::MissingData { offset: cur_pos })?;

            buf[bytes_read..bytes_read + chunk]
                .copy_from_slice(&block[block_offset..block_offset + chunk]);
            bytes_read += chunk;
        }

        Ok(())
    }

    /// Проверяет, полностью ли загружен файл.
    ///
    /// Условия завершённости:
    /// 1. Общая длина файла известна (`total_length.is_some()`).
    /// 2. Диапазон `[0, total_length)` непрерывно покрыт загруженными данными.
    pub fn is_complete(&self) -> bool {
        let inner = self.inner.read().unwrap();
        match inner.total_length {
            Some(total) => inner.ranges.is_fully_covered(total),
            None => false,
        }
    }

    /// Количество фактически загруженных уникальных байтов.
    pub fn loaded_bytes(&self) -> u64 {
        self.inner.read().unwrap().ranges.total_covered_bytes()
    }

    /// Возвращает первый отсутствующий байт.
    pub fn first_unloaded_byte(&self) -> Option<u64> {
        let inner = self.inner.read().unwrap();
        inner.ranges.first_unloaded_byte(inner.total_length)
    }

    /// Возвращает следующий диапазон для последовательной загрузки.
    pub fn next_missing_chunk(&self, max_chunk_size: usize) -> Option<(u64, usize)> {
        let inner = self.inner.read().unwrap();
        inner
            .ranges
            .next_missing_chunk(max_chunk_size, inner.total_length)
    }

    /// Возвращает список отсутствующих интервалов внутри `[start, end)`.
    pub fn missing_in_range(&self, start: u64, end: u64) -> Vec<(u64, u64)> {
        self.inner
            .read()
            .unwrap()
            .ranges
            .missing_in_range(start, end)
    }

    /// Возвращает снимок текущих загруженных диапазонов.
    pub fn ranges(&self) -> RangeSet {
        self.inner.read().unwrap().ranges.clone()
    }

    /// Очищает все сохранённые данные и сбрасывает состояние хранилища.
    pub fn clear(&self) {
        let mut inner = self.inner.write().unwrap();
        inner.blocks.clear();
        inner.ranges.clear();
        inner.total_length = None;
        drop(inner);
        self.notify_data_changed();
    }

    /// Внутреннее уведомление об изменении данных или состояния.
    fn notify_data_changed(&self) {
        let mut ver = self.notify_mutex.lock().unwrap();
        *ver = ver.wrapping_add(1);
        drop(ver);
        self.notify_condvar.notify_all();
    }

    /// Текущая версия поколения уведомлений хранилища.
    pub fn notification_version(&self) -> u64 {
        *self.notify_mutex.lock().unwrap()
    }

    /// Ожидает поступления новых данных с защитой от lost wakeup.
    ///
    /// Если `expected_version` не совпадает с текущей версией поколения, метод
    /// немедленно возвращает `true` (данные уже поступили). Иначе ожидает уведомления
    /// в пределах `timeout`. Возвращает `true`, если было пробуждение/изменение версии,
    /// и `false` при истечении таймаута без изменений.
    pub fn wait_for_data(&self, expected_version: u64, timeout: Duration) -> bool {
        let ver = self.notify_mutex.lock().unwrap();
        if *ver != expected_version {
            return true;
        }
        let (new_ver, wait_res) = self.notify_condvar.wait_timeout(ver, timeout).unwrap();
        *new_ver != expected_version || !wait_res.timed_out()
    }

    /// Принудительно будит всех ожидающих читателей (например, при отмене или завершении).
    pub fn notify_all(&self) {
        self.notify_data_changed();
    }

    /// Количество аллоцированных блоков в хранилище (для диагностики и тестов).
    pub fn block_count(&self) -> usize {
        self.inner.read().unwrap().blocks.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::thread;

    // ── RangeSet тесты ────────────────────────────────────────────────────────

    #[test]
    fn test_range_set_single_range() {
        let mut rs = RangeSet::new();
        assert!(rs.is_empty());
        assert_eq!(rs.len(), 0);

        rs.add(0, 100);
        assert!(!rs.is_empty());
        assert_eq!(rs.len(), 1);
        assert_eq!(rs.ranges(), &[(0, 100)]);
        assert!(rs.contains_offset(0));
        assert!(rs.contains_offset(99));
        assert!(!rs.contains_offset(100));
        assert!(rs.contains_range(0, 100));
        assert!(rs.contains_range(10, 50));
        assert_eq!(rs.total_covered_bytes(), 100);
    }

    #[test]
    fn test_range_set_adjacent_ranges_merge() {
        let mut rs = RangeSet::new();
        rs.add(0, 100);
        rs.add(100, 200);

        assert_eq!(rs.len(), 1);
        assert_eq!(rs.ranges(), &[(0, 200)]);
        assert_eq!(rs.total_covered_bytes(), 200);
    }

    #[test]
    fn test_range_set_overlapping_ranges_merge() {
        let mut rs = RangeSet::new();
        rs.add(0, 150);
        rs.add(100, 250);

        assert_eq!(rs.len(), 1);
        assert_eq!(rs.ranges(), &[(0, 250)]);
        assert_eq!(rs.total_covered_bytes(), 250);
    }

    #[test]
    fn test_range_set_arbitrary_order_merging() {
        let mut rs = RangeSet::new();
        // Загрузка в произвольном порядке: середина, начало, перемычка
        rs.add(200, 300);
        assert_eq!(rs.ranges(), &[(200, 300)]);

        rs.add(0, 100);
        assert_eq!(rs.ranges(), &[(0, 100), (200, 300)]);

        rs.add(100, 200);
        assert_eq!(rs.ranges(), &[(0, 300)]);
        assert_eq!(rs.len(), 1);
    }

    #[test]
    fn test_range_set_missing_ranges_detection() {
        let mut rs = RangeSet::new();
        rs.add(0, 100);
        rs.add(200, 300);

        // Внутри [50, 250) не хватает только [100, 200)
        assert_eq!(rs.missing_in_range(50, 250), vec![(100, 200)]);

        // Внутри [0, 400) не хватает [100, 200) и [300, 400)
        assert_eq!(rs.missing_in_range(0, 400), vec![(100, 200), (300, 400)]);

        // Внутри [0, 100) пропусков нет
        assert!(rs.missing_in_range(0, 100).is_empty());

        // Внутри [120, 180) полностью отсутствует
        assert_eq!(rs.missing_in_range(120, 180), vec![(120, 180)]);
    }

    #[test]
    fn test_range_set_first_unloaded_byte() {
        let mut rs = RangeSet::new();
        assert_eq!(rs.first_unloaded_byte(Some(1000)), Some(0));

        rs.add(0, 250);
        assert_eq!(rs.first_unloaded_byte(Some(1000)), Some(250));

        rs.add(500, 750);
        // Первый пробел всё ещё на 250
        assert_eq!(rs.first_unloaded_byte(Some(1000)), Some(250));

        rs.add(250, 500);
        // Теперь непрерывно до 750
        assert_eq!(rs.first_unloaded_byte(Some(1000)), Some(750));

        rs.add(750, 1000);
        // Полностью загружен файл на 1000 байт
        assert_eq!(rs.first_unloaded_byte(Some(1000)), None);
        // Если общая длина неизвестна (None), то следующий байт - 1000
        assert_eq!(rs.first_unloaded_byte(None), Some(1000));
    }

    #[test]
    fn test_range_set_empty_and_inverted_ranges() {
        let mut rs = RangeSet::new();
        rs.add(100, 100); // пустой
        assert!(rs.is_empty());

        rs.add(200, 100); // инвертированный
        assert!(rs.is_empty());

        assert!(rs.missing_in_range(100, 50).is_empty());
        assert!(rs.contains_range(100, 100));
    }

    #[test]
    fn test_range_set_u64_boundary() {
        let mut rs = RangeSet::new();
        let high = u64::MAX - 1000;
        rs.add(high, u64::MAX);

        assert!(rs.contains_offset(high));
        assert!(rs.contains_offset(u64::MAX - 1));
        assert_eq!(rs.total_covered_bytes(), 1000);
    }

    #[test]
    fn test_range_set_multiple_bridges() {
        let mut rs = RangeSet::new();
        rs.add(0, 10);
        rs.add(20, 30);
        rs.add(40, 50);
        rs.add(60, 70);
        assert_eq!(rs.len(), 4);

        // Мост, объединяющий все четыре островка
        rs.add(5, 65);
        assert_eq!(rs.len(), 1);
        assert_eq!(rs.ranges(), &[(0, 70)]);
    }

    #[test]
    fn test_range_set_next_missing_chunk_empty() {
        let rs = RangeSet::new();
        assert_eq!(rs.next_missing_chunk(512, None), Some((0, 512)));
        assert_eq!(rs.next_missing_chunk(512, Some(300)), Some((0, 300)));
        assert_eq!(rs.next_missing_chunk(512, Some(0)), None);
    }

    #[test]
    fn test_range_set_next_missing_chunk_clamped_to_next_island() {
        let mut rs = RangeSet::new();
        // Загружен префикс [0, 4_000_000) и далее островок [4_300_000, 4_800_000)
        rs.add(0, 4_000_000);
        rs.add(4_300_000, 4_800_000);

        // При запросе 512 КБ (524_288 байт) размер должен быть ограничен до 300_000,
        // чтобы в точности состыковаться с началом островка без повторной загрузки
        assert_eq!(
            rs.next_missing_chunk(512 * 1024, Some(10_000_000)),
            Some((4_000_000, 300_000))
        );

        // После закрытия этой дыры следующий чанк должен пойти от конца островка
        rs.add(4_000_000, 4_300_000);
        assert_eq!(
            rs.next_missing_chunk(512 * 1024, Some(10_000_000)),
            Some((4_800_000, 512 * 1024))
        );
    }

    #[test]
    fn test_range_set_next_missing_chunk_hole_at_zero() {
        let mut rs = RangeSet::new();
        rs.add(100, 200);

        // Дыра на [0, 100), чанк должен быть строго [0, 100)
        assert_eq!(rs.next_missing_chunk(500, None), Some((0, 100)));
    }

    // ── TrackStorage тесты ────────────────────────────────────────────────────

    #[test]
    fn test_storage_write_and_read_single_block() {
        let storage = TrackStorage::new();
        let data = vec![42u8; 1024]; // 1 КБ

        assert_eq!(storage.write(0, &data).unwrap(), 1024);
        assert_eq!(storage.loaded_bytes(), 1024);

        let mut read_buf = vec![0u8; 1024];
        assert_eq!(storage.read(0, &mut read_buf).unwrap(), 1024);
        assert_eq!(read_buf, data);
    }

    #[test]
    fn test_storage_read_missing_fails() {
        let storage = TrackStorage::new();
        let mut buf = vec![0u8; 128];

        // Попытка чтения до записи
        let err = storage.read(0, &mut buf).unwrap_err();
        assert_eq!(err, StorageError::MissingData { offset: 0 });

        storage.write(100, &[1, 2, 3]).unwrap();
        // Чтение до смещения 100
        assert_eq!(
            storage.read(50, &mut buf).unwrap_err(),
            StorageError::MissingData { offset: 50 }
        );
    }

    #[test]
    fn test_storage_read_across_block_boundaries() {
        let storage = TrackStorage::new();
        // Создаём данные, которые перешагивают границу блока 256 КБ
        // Смещение 250 КБ, длина 16 КБ (заканчивается на 266 КБ, попадая в блок 1)
        let offset = (250 * 1024) as u64;
        let len = 16 * 1024;
        let pattern: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();

        storage.write(offset, &pattern).unwrap();

        let mut read_buf = vec![0u8; len];
        storage.read_exact(offset, &mut read_buf).unwrap();
        assert_eq!(read_buf, pattern);
    }

    #[test]
    fn test_storage_unaligned_write_and_read() {
        let storage = TrackStorage::new();
        let payload = b"Hello Vessel Intelligent Streaming Architecture!";
        storage.write(1337, payload).unwrap();

        let mut buf = vec![0u8; payload.len()];
        storage.read_exact(1337, &mut buf).unwrap();
        assert_eq!(&buf, payload);
    }

    #[test]
    fn test_storage_duplicate_write_identical_data_succeeds() {
        let storage = TrackStorage::new();
        let payload = vec![7u8; 512];

        assert_eq!(storage.write(1000, &payload).unwrap(), 512);
        // Повторная запись идентичных байт не должна ломать хранилище
        assert_eq!(storage.write(1000, &payload).unwrap(), 512);

        let mut buf = vec![0u8; 512];
        storage.read_exact(1000, &mut buf).unwrap();
        assert_eq!(buf, payload);
    }

    #[test]
    fn test_storage_overlapping_matching_write_succeeds() {
        let storage = TrackStorage::new();
        let part1 = vec![1u8, 2, 3, 4, 5];
        let part2 = vec![4u8, 5, 6, 7, 8]; // [4, 5] перекрываются со смещением 3

        storage.write(0, &part1).unwrap();
        storage.write(3, &part2).unwrap();

        let mut result = vec![0u8; 8];
        storage.read_exact(0, &mut result).unwrap();
        assert_eq!(result, vec![1, 2, 3, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn test_storage_conflicting_write_fails_and_preserves_cache() {
        let storage = TrackStorage::new();
        let original = vec![10u8, 20, 30, 40, 50];
        storage.write(0, &original).unwrap();

        // Попытка записать конфликтующие байты на том же смещении
        let conflicting = vec![10u8, 99, 30]; // 99 != 20
        let err = storage.write(0, &conflicting).unwrap_err();
        assert_eq!(err, StorageError::DataConflict { offset: 1 });

        // Убеждаемся, что существующие данные не пострадали
        let mut buf = vec![0u8; 5];
        storage.read_exact(0, &mut buf).unwrap();
        assert_eq!(buf, original);
    }

    #[test]
    fn test_storage_partial_read() {
        let storage = TrackStorage::new();
        storage.write(0, &[1, 2, 3, 4, 5]).unwrap();

        let mut buf = vec![0u8; 10]; // буфер больше, чем есть в кэше
        let read = storage.read(0, &mut buf).unwrap();
        assert_eq!(read, 5);
        assert_eq!(&buf[..5], &[1, 2, 3, 4, 5]);
    }

    #[test]
    fn test_storage_total_length_and_is_complete() {
        let storage = TrackStorage::new();
        assert!(!storage.is_complete());

        storage.set_total_length(1000);
        assert!(!storage.is_complete());

        storage.write(0, &vec![0u8; 500]).unwrap();
        assert!(!storage.is_complete());

        storage.write(500, &vec![0u8; 500]).unwrap();
        // Теперь покрыто [0, 1000) при длине 1000
        assert!(storage.is_complete());
        assert_eq!(storage.first_unloaded_byte(), None);
    }

    #[test]
    fn test_storage_out_of_order_chunks_simulation() {
        let storage = TrackStorage::with_total_length(STORAGE_BLOCK_SIZE as u64 * 3);

        // Симуляция: пришёл чанк 2 (перемотка), потом чанк 0 (старт), потом чанк 1 (докач)
        let block_size = STORAGE_BLOCK_SIZE;
        let chunk2: Vec<u8> = vec![0xCC; block_size];
        let chunk0: Vec<u8> = vec![0xAA; block_size];
        let chunk1: Vec<u8> = vec![0xBB; block_size];

        storage.write(block_size as u64 * 2, &chunk2).unwrap();
        assert!(!storage.is_complete());

        storage.write(0, &chunk0).unwrap();
        assert!(!storage.is_complete());

        storage.write(block_size as u64, &chunk1).unwrap();
        assert!(storage.is_complete());

        // Читаем непрерывно через все 3 блока
        let mut full = vec![0u8; block_size * 3];
        storage.read_exact(0, &mut full).unwrap();
        assert_eq!(&full[..block_size], &chunk0[..]);
        assert_eq!(&full[block_size..block_size * 2], &chunk1[..]);
        assert_eq!(&full[block_size * 2..], &chunk2[..]);
    }

    // ── Конкурентные тесты ────────────────────────────────────────────────────

    #[test]
    fn test_storage_concurrent_writes_different_ranges() {
        let storage = Arc::new(TrackStorage::new());
        let mut handles = Vec::new();

        // 8 потоков пишут каждый свой диапазон по 4 КБ
        for i in 0..8 {
            let st = Arc::clone(&storage);
            handles.push(thread::spawn(move || {
                let offset = i as u64 * 4096;
                let data = vec![i as u8; 4096];
                st.write(offset, &data).unwrap();
            }));
        }

        for h in handles {
            h.join().unwrap();
        }

        assert_eq!(storage.loaded_bytes(), 8 * 4096);
        assert_eq!(storage.ranges().len(), 1); // Все смежные объединились в один [0, 32768)

        // Проверяем целостность данных каждого потока
        for i in 0..8 {
            let offset = i as u64 * 4096;
            let mut buf = vec![0u8; 4096];
            storage.read_exact(offset, &mut buf).unwrap();
            assert_eq!(buf, vec![i as u8; 4096]);
        }
    }

    #[test]
    fn test_storage_concurrent_readers_and_writers() {
        let storage = Arc::new(TrackStorage::new());

        // Запишем базовый блок для чтения
        let base_data = vec![0xEE; 8192];
        storage.write(0, &base_data).unwrap();

        let mut handles = Vec::new();

        // 4 читателя непрерывно читают базовый блок
        for _ in 0..4 {
            let st = Arc::clone(&storage);
            let expected = base_data.clone();
            handles.push(thread::spawn(move || {
                for _ in 0..50 {
                    let mut buf = vec![0u8; 8192];
                    st.read_exact(0, &mut buf).unwrap();
                    assert_eq!(buf, expected);
                }
            }));
        }

        // 4 писателя параллельно пишут новые независимые блоки
        for i in 1..=4 {
            let st = Arc::clone(&storage);
            handles.push(thread::spawn(move || {
                let offset = (i + 1) as u64 * 8192;
                let data = vec![i as u8; 8192];
                st.write(offset, &data).unwrap();
            }));
        }

        for h in handles {
            h.join().unwrap();
        }

        assert!(storage.loaded_bytes() >= 8192 * 5);
    }

    // ── Тесты уведомлений и исправления границ (Stage PC 1.3.2) ───────────────

    // 15. Уведомление после успешной записи
    #[test]
    fn test_scenario_15_notification_version_increments_on_new_data() {
        let storage = TrackStorage::new();
        let ver0 = storage.notification_version();

        // Запись новых данных увеличивает версию
        storage.write(0, &[1, 2, 3, 4]).unwrap();
        let ver1 = storage.notification_version();
        assert!(ver1 > ver0);

        // Повторная запись тех же данных НЕ должна инкрементировать версию
        storage.write(0, &[1, 2, 3, 4]).unwrap();
        let ver2 = storage.notification_version();
        assert_eq!(ver1, ver2);
    }

    // 16. Отсутствие уведомления после DataConflict
    #[test]
    fn test_scenario_16_no_notification_on_data_conflict() {
        let storage = TrackStorage::new();
        storage.write(0, &[10, 20, 30, 40]).unwrap();
        let ver_after_first = storage.notification_version();

        // Запись конфликтующих данных должна вернуть ошибку и НЕ вызывать уведомление
        let res = storage.write(2, &[99, 99]);
        assert!(matches!(res, Err(StorageError::DataConflict { .. })));
        assert_eq!(storage.notification_version(), ver_after_first);
    }

    // 17. Корректная работа с частичной записью
    #[test]
    fn test_scenario_17_partial_write_notification() {
        let storage = TrackStorage::new();
        storage.write(0, &[1, 2, 3, 4]).unwrap();
        let ver1 = storage.notification_version();

        // Запись, частично перекрывающаяся с существующей, но добавляющая новые байты
        storage.write(2, &[3, 4, 5, 6]).unwrap();
        let ver2 = storage.notification_version();
        assert!(ver2 > ver1);
        assert_eq!(storage.loaded_bytes(), 6);
    }

    // 18. Отсутствие lost wakeup при гонке записи и ожидания
    #[test]
    fn test_scenario_18_no_lost_wakeup_race_condition() {
        let storage = Arc::new(TrackStorage::new());
        let expected_ver = storage.notification_version();

        let st_writer = Arc::clone(&storage);
        let barrier = Arc::new(std::sync::Barrier::new(2));
        let bar_clone = Arc::clone(&barrier);

        let writer_handle = thread::spawn(move || {
            bar_clone.wait();
            st_writer.write(0, &[42; 1024]).unwrap();
        });

        barrier.wait();
        // Ожидаем уведомления
        let awakened = storage.wait_for_data(expected_ver, Duration::from_secs(2));
        assert!(awakened, "читатель должен быть разбужен без lost wakeup");

        writer_handle.join().unwrap();
        assert_eq!(storage.loaded_bytes(), 1024);
    }

    // 19. Корректная очистка при длине, кратной размеру блока (AUDIT-03)
    #[test]
    fn test_scenario_19_boundary_multiple_of_block_size() {
        let storage = TrackStorage::new();
        let block_size = STORAGE_BLOCK_SIZE;

        // Запишем данные в блоки 0, 1, 2
        let chunk = vec![0xAB; block_size];
        storage.write(0, &chunk).unwrap();
        storage.write(block_size as u64, &chunk).unwrap();
        storage.write((2 * block_size) as u64, &chunk).unwrap();

        assert_eq!(storage.block_count(), 3);

        // Устанавливаем total_length ровно в 1 блок (256 KiB)
        storage.set_total_length(block_size as u64);

        // Блок 0 должен остаться, блоки 1 и 2 должны быть строго удалены!
        assert_eq!(storage.block_count(), 1);
        assert_eq!(storage.loaded_bytes(), block_size as u64);

        // Устанавливаем total_length ровно в 2 блока (512 KiB)
        let storage2 = TrackStorage::new();
        storage2.write(0, &chunk).unwrap();
        storage2.write(block_size as u64, &chunk).unwrap();
        storage2.write((2 * block_size) as u64, &chunk).unwrap();
        storage2.set_total_length((2 * block_size) as u64);

        assert_eq!(storage2.block_count(), 2);
    }

    // 20. Корректная очистка при длине, не кратной размеру блока (AUDIT-03)
    #[test]
    fn test_scenario_20_boundary_not_multiple_of_block_size() {
        let storage = TrackStorage::new();
        let block_size = STORAGE_BLOCK_SIZE;

        let chunk = vec![0xCC; block_size];
        storage.write(0, &chunk).unwrap();
        storage.write(block_size as u64, &chunk).unwrap();

        // total_length = block_size + 1 (256 KiB + 1 байт)
        storage.set_total_length(block_size as u64 + 1);

        // Должно остаться 2 блока (блок 0 целиком и блок 1 на 1 байт)
        assert_eq!(storage.block_count(), 2);
        assert_eq!(storage.loaded_bytes(), block_size as u64 + 1);

        // total_length = block_size - 1 (256 KiB - 1 байт)
        let storage2 = TrackStorage::new();
        storage2.write(0, &chunk).unwrap();
        storage2.write(block_size as u64, &chunk).unwrap();
        storage2.set_total_length(block_size as u64 - 1);

        // Должен остаться ровно 1 блок (блок 0)
        assert_eq!(storage2.block_count(), 1);
        assert_eq!(storage2.loaded_bytes(), block_size as u64 - 1);
    }

    // 21. Корректное поведение при total_length = 0 (AUDIT-03)
    #[test]
    fn test_scenario_21_boundary_total_length_zero() {
        let storage = TrackStorage::new();
        let chunk = vec![0xDD; 1024];
        storage.write(0, &chunk).unwrap();
        assert_eq!(storage.block_count(), 1);

        storage.set_total_length(0);
        // Все блоки должны быть полностью очищены
        assert_eq!(storage.block_count(), 0);
        assert_eq!(storage.loaded_bytes(), 0);
        assert!(storage.is_complete());
    }
}
