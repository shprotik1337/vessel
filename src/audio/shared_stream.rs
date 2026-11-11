use std::{
    io::{self, Read, Seek, SeekFrom},
    sync::Arc,
};

use symphonia::core::io::MediaSource;

use super::storage::{StorageError, TrackStorage};

/// Статус попытки чтения из `SharedStreamAdapter`.
///
/// Чётко разделяет три принципиально разных состояния аудиопотока:
/// 1. Данные успешно прочитаны (`Data(usize)`).
/// 2. Данные пока отсутствуют в кэше, но загрузка продолжается (`Pending { offset }`).
/// 3. Достигнут настоящий конец файла (`Eof`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadStatus {
    /// Данные успешно прочитаны, возвращено количество байтов.
    Data(usize),
    /// Данные на указанном смещении пока отсутствуют (ещё не скачаны).
    /// Вызывающий код (или фоновый загрузчик) должен запросить этот диапазон.
    Pending { offset: u64 },
    /// Достигнут конец файла (EOF).
    Eof,
}

/// Адаптер потокового чтения аудиоданных поверх общего хранилища `TrackStorage`.
///
/// Реализует `Read`, `Seek` и `MediaSource` для интеграции с декодером Symphonia.
/// Каждый экземпляр адаптера обладает собственной независимой позицией чтения (`cursor`).
/// Несколько адаптеров могут одновременно и независимо читать из одного `TrackStorage`.
pub struct SharedStreamAdapter {
    storage: Arc<TrackStorage>,
    cursor: u64,
}

impl SharedStreamAdapter {
    /// Создаёт новый адаптер для указанного хранилища со стартовой позицией 0.
    pub fn new(storage: Arc<TrackStorage>) -> Self {
        Self { storage, cursor: 0 }
    }

    /// Создаёт новый адаптер со стартовой позицией `start_offset`.
    pub fn new_at(storage: Arc<TrackStorage>, start_offset: u64) -> Self {
        Self {
            storage,
            cursor: start_offset,
        }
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

    /// Количество оставшихся байтов в файле (если общая длина известна).
    pub fn remaining_bytes_in_file(&self) -> Option<u64> {
        self.storage
            .total_length()
            .map(|tot| tot.saturating_sub(self.cursor))
    }

    /// Читает данные с возвратом структурированного статуса `ReadStatus`.
    ///
    /// В отличие от трейтового `Read::read`, этот метод не аллоцирует `io::Error`
    /// при ожидании данных, позволяя будущему координатору/загрузчику мгновенно
    /// определить недостающий `offset`.
    pub fn read_status(&mut self, buf: &mut [u8]) -> io::Result<ReadStatus> {
        if buf.is_empty() {
            return Ok(ReadStatus::Data(0));
        }

        // 1. Проверка настоящего EOF по известной длине файла
        if let Some(total) = self.storage.total_length() {
            if self.cursor >= total {
                return Ok(ReadStatus::Eof);
            }
        }

        // 2. Чтение из хранилища TrackStorage
        match self.storage.read(self.cursor, buf) {
            Ok(0) => {
                // Если хранилище вернуло 0 при непустом буфере, это EOF
                Ok(ReadStatus::Eof)
            }
            Ok(bytes_read) => {
                self.cursor += bytes_read as u64;
                Ok(ReadStatus::Data(bytes_read))
            }
            Err(StorageError::MissingData { offset }) => {
                // Данные на текущей позиции пока не загружены!
                // Позицию курсора НЕ меняем.
                Ok(ReadStatus::Pending { offset })
            }
            Err(StorageError::OutOfBounds {
                offset,
                total_length,
            }) => {
                if offset >= total_length {
                    Ok(ReadStatus::Eof)
                } else {
                    Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("выход за границы хранилища: {offset} >= {total_length}"),
                    ))
                }
            }
            Err(err) => Err(io::Error::other(err)),
        }
    }
}

impl Read for SharedStreamAdapter {
    /// Стандартное синхронное чтение байтов в буфер.
    ///
    /// # Семантика ошибок и EOF:
    /// - Возвращает `Ok(n)` при успешном чтении `n` байт (курсор сдвигается на `n`).
    /// - Возвращает `Ok(0)` **строго при настоящем EOF** (когда курсор достиг известного конца файла).
    /// - Возвращает `Err(io::ErrorKind::WouldBlock)` **при временном отсутствии данных в кэше**.
    ///   Это защищает Symphonia от ложного завершения трека (fake EOF) и сигнализирует,
    ///   что данные ещё не подоспели из сети. Позиция курсора при этом остаётся неизменной.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.read_status(buf)? {
            ReadStatus::Data(n) => Ok(n),
            ReadStatus::Pending { offset } => Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                format!("данные на смещении {offset} ещё не загружены"),
            )),
            ReadStatus::Eof => Ok(0),
        }
    }
}

impl Seek for SharedStreamAdapter {
    /// Перемещает курсор чтения.
    ///
    /// # Правила:
    /// - `Seek` чисто локален: не делает сетевых запросов и не меняет `TrackStorage`.
    /// - Поддерживает перемещение на ещё не загруженные участки файла.
    /// - Защищён от отрицательных смещений и переполнения `u64`.
    /// - Если общая длина файла неизвестна, `SeekFrom::End` возвращает ошибку `ErrorKind::Unsupported`.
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

impl MediaSource for SharedStreamAdapter {
    /// Адаптер всегда поддерживает произвольную перемотку, так как хранилище
    /// позволяет адресовать любые байтовые смещения без зависимости от потока.
    fn is_seekable(&self) -> bool {
        true
    }

    /// Возвращает общую известную длину файла в байтах (если задана).
    fn byte_len(&self) -> Option<u64> {
        self.storage.total_length()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::thread;

    // ── Тесты Read ────────────────────────────────────────────────────────────

    #[test]
    fn test_adapter_read_loaded_range() {
        let storage = Arc::new(TrackStorage::new());
        let payload = vec![10u8, 20, 30, 40, 50];
        storage.write(0, &payload).unwrap();

        let mut adapter = SharedStreamAdapter::new(storage);
        let mut buf = vec![0u8; 5];

        assert_eq!(adapter.read(&mut buf).unwrap(), 5);
        assert_eq!(buf, payload);
        assert_eq!(adapter.cursor(), 5);
    }

    #[test]
    fn test_adapter_read_across_block_boundaries() {
        let storage = Arc::new(TrackStorage::new());
        // Пишем через стык блока 256 КБ
        let offset = (255 * 1024) as u64; // 255 КБ
        let len = 2048; // 2 КБ (заканчивается на 257 КБ, переходя в блок 1)
        let pattern: Vec<u8> = (0..len).map(|i| (i % 255) as u8).collect();

        storage.write(offset, &pattern).unwrap();

        let mut adapter = SharedStreamAdapter::new_at(storage, offset);
        let mut buf = vec![0u8; len];

        assert_eq!(adapter.read(&mut buf).unwrap(), len);
        assert_eq!(buf, pattern);
        assert_eq!(adapter.cursor(), offset + len as u64);
    }

    #[test]
    fn test_adapter_read_partial() {
        let storage = Arc::new(TrackStorage::new());
        storage.write(0, &[1, 2, 3, 4, 5, 6, 7, 8]).unwrap();

        let mut adapter = SharedStreamAdapter::new(storage);
        let mut buf = vec![0u8; 3];

        // Первое чтение: 3 байта
        assert_eq!(adapter.read(&mut buf).unwrap(), 3);
        assert_eq!(&buf[..], &[1, 2, 3]);
        assert_eq!(adapter.cursor(), 3);

        // Второе чтение: следующие 3 байта
        assert_eq!(adapter.read(&mut buf).unwrap(), 3);
        assert_eq!(&buf[..], &[4, 5, 6]);
        assert_eq!(adapter.cursor(), 6);

        // Третье чтение: остаток 2 байта
        assert_eq!(adapter.read(&mut buf).unwrap(), 2);
        assert_eq!(&buf[..2], &[7, 8]);
        assert_eq!(adapter.cursor(), 8);
    }

    #[test]
    fn test_adapter_read_after_seek() {
        let storage = Arc::new(TrackStorage::new());
        let data = (0..100).map(|i| i as u8).collect::<Vec<_>>();
        storage.write(0, &data).unwrap();

        let mut adapter = SharedStreamAdapter::new(storage);

        // Перемотка на позицию 50
        adapter.seek(SeekFrom::Start(50)).unwrap();
        assert_eq!(adapter.cursor(), 50);

        let mut buf = vec![0u8; 10];
        assert_eq!(adapter.read(&mut buf).unwrap(), 10);
        assert_eq!(buf, (50..60).map(|i| i as u8).collect::<Vec<_>>());
        assert_eq!(adapter.cursor(), 60);
    }

    #[test]
    fn test_adapter_missing_data_returns_would_block() {
        let storage = Arc::new(TrackStorage::new());
        // В хранилище записаны только байты [100, 200)
        storage.write(100, &[42u8; 100]).unwrap();

        let mut adapter = SharedStreamAdapter::new(storage);
        let mut buf = vec![0u8; 32];

        // Читаем со смещения 0 (данных нет)
        let err = adapter.read(&mut buf).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::WouldBlock);
        // Курсор НЕ должен сдвинуться!
        assert_eq!(adapter.cursor(), 0);

        // Метод read_status явно возвращает Pending { offset: 0 }
        assert_eq!(
            adapter.read_status(&mut buf).unwrap(),
            ReadStatus::Pending { offset: 0 }
        );
    }

    #[test]
    fn test_adapter_read_succeeds_after_data_arrives() {
        let storage = Arc::new(TrackStorage::new());
        let mut adapter = SharedStreamAdapter::new(Arc::clone(&storage));
        let mut buf = vec![0u8; 4];

        // 1. Сначала данных нет -> WouldBlock
        assert_eq!(
            adapter.read(&mut buf).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        assert_eq!(adapter.cursor(), 0);

        // 2. В фоне сетевой загрузчик записывает данные
        storage.write(0, &[11, 22, 33, 44]).unwrap();

        // 3. Повторная попытка чтения теперь успешна!
        assert_eq!(adapter.read(&mut buf).unwrap(), 4);
        assert_eq!(&buf[..], &[11, 22, 33, 44]);
        assert_eq!(adapter.cursor(), 4);
    }

    #[test]
    fn test_adapter_read_eof_when_total_length_reached() {
        let storage = Arc::new(TrackStorage::with_total_length(10));
        storage.write(0, &[0u8; 10]).unwrap();

        let mut adapter = SharedStreamAdapter::new(storage);
        let mut buf = vec![0u8; 10];

        // Читаем все 10 байт
        assert_eq!(adapter.read(&mut buf).unwrap(), 10);
        assert_eq!(adapter.cursor(), 10);

        // Следующее чтение возвращает честный EOF (Ok(0))
        assert_eq!(adapter.read(&mut buf).unwrap(), 0);
        assert!(adapter.is_eof());
    }

    // ── Тесты Seek ────────────────────────────────────────────────────────────

    #[test]
    fn test_adapter_seek_start() {
        let storage = Arc::new(TrackStorage::new());
        let mut adapter = SharedStreamAdapter::new(storage);

        assert_eq!(adapter.seek(SeekFrom::Start(1337)).unwrap(), 1337);
        assert_eq!(adapter.cursor(), 1337);
    }

    #[test]
    fn test_adapter_seek_current_positive_and_negative() {
        let storage = Arc::new(TrackStorage::new());
        let mut adapter = SharedStreamAdapter::new_at(storage, 100);

        // Вперёд на 50
        assert_eq!(adapter.seek(SeekFrom::Current(50)).unwrap(), 150);
        assert_eq!(adapter.cursor(), 150);

        // Назад на 30
        assert_eq!(adapter.seek(SeekFrom::Current(-30)).unwrap(), 120);
        assert_eq!(adapter.cursor(), 120);
    }

    #[test]
    fn test_adapter_seek_end_with_known_length() {
        let storage = Arc::new(TrackStorage::with_total_length(1000));
        let mut adapter = SharedStreamAdapter::new(storage);

        // Конец файла
        assert_eq!(adapter.seek(SeekFrom::End(0)).unwrap(), 1000);
        assert_eq!(adapter.cursor(), 1000);

        // 100 байт до конца
        assert_eq!(adapter.seek(SeekFrom::End(-100)).unwrap(), 900);
        assert_eq!(adapter.cursor(), 900);
    }

    #[test]
    fn test_adapter_seek_end_unknown_length_fails() {
        let storage = Arc::new(TrackStorage::new()); // total_length == None
        let mut adapter = SharedStreamAdapter::new(storage);

        let err = adapter.seek(SeekFrom::End(0)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Unsupported);
    }

    #[test]
    fn test_adapter_seek_negative_overflow_fails() {
        let storage = Arc::new(TrackStorage::new());
        let mut adapter = SharedStreamAdapter::new_at(storage, 50);

        // Попытка уйти левее 0
        let err = adapter.seek(SeekFrom::Current(-60)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        assert_eq!(adapter.cursor(), 50); // Курсор не изменился
    }

    #[test]
    fn test_adapter_seek_to_unloaded_range_succeeds() {
        let storage = Arc::new(TrackStorage::new());
        storage.write(0, &[1, 2, 3]).unwrap();

        let mut adapter = SharedStreamAdapter::new(storage);

        // Перемотка на ещё не скачанную область 5 МБ должна успешно сдвигать курсор
        assert_eq!(adapter.seek(SeekFrom::Start(5_000_000)).unwrap(), 5_000_000);
        assert_eq!(adapter.cursor(), 5_000_000);
        assert!(!adapter.is_current_position_loaded());
    }

    // ── Тесты MediaSource ─────────────────────────────────────────────────────

    #[test]
    fn test_adapter_media_source_implementation() {
        let storage = Arc::new(TrackStorage::with_total_length(4_829_104));
        let adapter = SharedStreamAdapter::new(storage);

        assert!(adapter.is_seekable());
        assert_eq!(adapter.byte_len(), Some(4_829_104));
    }

    #[test]
    fn test_adapter_media_source_unknown_length() {
        let storage = Arc::new(TrackStorage::new());
        let adapter = SharedStreamAdapter::new(storage);

        assert!(adapter.is_seekable());
        assert_eq!(adapter.byte_len(), None);
    }

    // ── Тесты многопоточности и независимых адаптеров ──────────────────────────

    #[test]
    fn test_adapter_multiple_adapters_independent_cursors() {
        let storage = Arc::new(TrackStorage::new());
        storage
            .write(0, &(0..200).map(|i| i as u8).collect::<Vec<_>>())
            .unwrap();

        let mut adapter1 = SharedStreamAdapter::new(Arc::clone(&storage));
        let mut adapter2 = SharedStreamAdapter::new(Arc::clone(&storage));

        // Сдвигаем первый адаптер
        adapter1.seek(SeekFrom::Start(50)).unwrap();
        assert_eq!(adapter1.cursor(), 50);
        assert_eq!(adapter2.cursor(), 0); // Второй остался на 0

        // Читаем из первого адаптера
        let mut buf1 = vec![0u8; 10];
        adapter1.read_exact(&mut buf1).unwrap();
        assert_eq!(adapter1.cursor(), 60);
        assert_eq!(adapter2.cursor(), 0); // Второй не затронут

        // Читаем из второго адаптера
        let mut buf2 = vec![0u8; 5];
        adapter2.read_exact(&mut buf2).unwrap();
        assert_eq!(adapter2.cursor(), 5);
        assert_eq!(adapter1.cursor(), 60);

        // Проверяем данные
        assert_eq!(buf1, (50..60).map(|i| i as u8).collect::<Vec<_>>());
        assert_eq!(buf2, (0..5).map(|i| i as u8).collect::<Vec<_>>());
    }

    #[test]
    fn test_adapter_concurrent_reads_different_positions() {
        let storage = Arc::new(TrackStorage::new());
        // Заполняем 64 КБ уникальными данными
        let data: Vec<u8> = (0..65536).map(|i| (i % 251) as u8).collect();
        storage.write(0, &data).unwrap();

        let mut handles = Vec::new();

        // 8 потоков создают свои адаптеры и параллельно читают разные диапазоны
        for i in 0..8 {
            let st = Arc::clone(&storage);
            let expected_chunk = data[i * 8192..(i + 1) * 8192].to_vec();
            handles.push(thread::spawn(move || {
                let mut adapter = SharedStreamAdapter::new_at(st, (i * 8192) as u64);
                let mut buf = vec![0u8; 8192];
                adapter.read_exact(&mut buf).unwrap();
                assert_eq!(buf, expected_chunk);
                assert_eq!(adapter.cursor(), ((i + 1) * 8192) as u64);
            }));
        }

        for h in handles {
            h.join().unwrap();
        }
    }
}
