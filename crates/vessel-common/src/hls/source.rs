use std::{
    collections::BTreeMap,
    hash::{Hash, Hasher},
    io::{self, Read, Seek, SeekFrom},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use url::Url;

use super::{
    client::HlsClient,
    manifest::{HlsAsset, HlsMediaPlaylist, HlsPlaylist, parse_playlist},
    sniff::sniff_extension,
};

const MAX_PLAYLIST_DEPTH: usize = 3;
const PLAYLIST_CACHE_CAP: usize = 8;
const PLAYLIST_CACHE_TTL: Duration = Duration::from_secs(120);

fn playlist_cache_key(
    url: &Url,
    headers: &BTreeMap<String, String>,
    proxy_url: Option<&str>,
) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for (k, v) in headers {
        k.to_ascii_lowercase().hash(&mut hasher);
        v.hash(&mut hasher);
    }
    proxy_url.unwrap_or("").trim().hash(&mut hasher);
    format!("{}|{:016x}", url.as_str(), hasher.finish())
}

fn playlist_cache() -> &'static Mutex<Vec<(String, Instant, HlsMediaPlaylist)>> {
    static CACHE: OnceLock<Mutex<Vec<(String, Instant, HlsMediaPlaylist)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(Vec::new()))
}

fn cache_get_playlist(key: &str) -> Option<HlsMediaPlaylist> {
    let now = Instant::now();
    let mut cache = playlist_cache().lock().unwrap_or_else(|p| p.into_inner());
    cache.retain(|(_, ts, _)| now.duration_since(*ts) < PLAYLIST_CACHE_TTL);
    let idx = cache.iter().position(|(k, _, _)| k == key)?;
    let entry = cache.remove(idx);
    let playlist = entry.2.clone();
    cache.push(entry);
    Some(playlist)
}

fn cache_put_playlist(key: String, playlist: HlsMediaPlaylist) {
    let now = Instant::now();
    let mut cache = playlist_cache().lock().unwrap_or_else(|p| p.into_inner());
    cache.retain(|(k, ts, _)| k != &key && now.duration_since(*ts) < PLAYLIST_CACHE_TTL);
    if cache.len() >= PLAYLIST_CACHE_CAP {
        cache.remove(0);
    }
    cache.push((key, now, playlist));
}

fn cache_evict_playlist(key: &str) {
    let mut cache = playlist_cache().lock().unwrap_or_else(|p| p.into_inner());
    cache.retain(|(k, _, _)| k != key);
}

struct PrefetchWorker {
    req_tx: Mutex<Option<mpsc::SyncSender<(usize, HlsAsset)>>>,
    res_rx: Mutex<mpsc::Receiver<(usize, Result<Vec<u8>>)>>,
    in_flight_idx: Option<usize>,
    _handle: Option<JoinHandle<()>>,
}

impl PrefetchWorker {
    fn spawn(client: HlsClient) -> Option<Self> {
        let (req_tx, req_rx) = mpsc::sync_channel::<(usize, HlsAsset)>(1);
        let (res_tx, res_rx) = mpsc::sync_channel::<(usize, Result<Vec<u8>>)>(1);
        let handle = thread::Builder::new()
            .name("vessel-hls-prefetch".into())
            .spawn(move || {
                while let Ok((idx, asset)) = req_rx.recv() {
                    if client.is_cancelled() {
                        break;
                    }
                    let res = client.fetch_asset(&asset);
                    if res_tx.send((idx, res)).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            req_tx: Mutex::new(Some(req_tx)),
            res_rx: Mutex::new(res_rx),
            in_flight_idx: None,
            _handle: Some(handle),
        })
    }

    fn request(&mut self, idx: usize, asset: HlsAsset) {
        if self.in_flight_idx.is_some() {
            return;
        }
        let guard = self.req_tx.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(ref tx) = *guard {
            if tx.try_send((idx, asset)).is_ok() {
                self.in_flight_idx = Some(idx);
            }
        }
    }

    fn take_if_matching(&mut self, expected_idx: usize) -> Option<Result<Vec<u8>>> {
        let in_flight = self.in_flight_idx?;
        if in_flight != expected_idx {
            return None;
        }
        self.in_flight_idx = None;
        let rx = self.res_rx.lock().unwrap_or_else(|p| p.into_inner());
        match rx.recv() {
            Ok((got_idx, res)) if got_idx == expected_idx => Some(res),
            _ => None,
        }
    }
}

pub struct HlsSource {
    client: HlsClient,
    local_cancel: Arc<AtomicBool>,
    manifest_key: String,
    playlist: HlsMediaPlaylist,
    next_segment: usize,
    waiting_segment: Option<usize>,
    loaded_init: Option<HlsAsset>,
    prefetch: Option<PrefetchWorker>,
    current: Vec<u8>,
    current_offset: usize,
    position: u64,
    extension: &'static str,
    start_ms: u64,
}

impl Drop for HlsSource {
    fn drop(&mut self) {
        // Сигнализируем отмену префетчеру и закрываем канал задач — воркер завершается чисто,
        // без спавна и утечки detached OS-потоков на каждый сегмент.
        self.local_cancel.store(true, Ordering::Release);
        if let Some(ref mut w) = self.prefetch {
            w.req_tx.lock().unwrap_or_else(|p| p.into_inner()).take();
        }
    }
}

impl HlsSource {
    /// Единственный конструктор `HlsSource`: требует явный `cancel: Arc<AtomicBool>`,
    /// чтобы отмена на уровне компилятора никогда не терялась (Спринт D2).
    pub fn open_with_options(
        url: &Url,
        headers: &BTreeMap<String, String>,
        position_ms: u64,
        proxy_url: Option<&str>,
        cancel: Arc<AtomicBool>,
    ) -> Result<Self> {
        let trusted_host = url.host_str().map(str::to_string);
        let client =
            HlsClient::with_proxy_and_cancel(headers, proxy_url, Arc::clone(&cancel), trusted_host)?;
        let manifest_key = playlist_cache_key(url, headers, proxy_url);
        let (playlist, from_cache) = if let Some(cached) = cache_get_playlist(&manifest_key) {
            (cached, true)
        } else {
            let loaded = load_media_playlist(&client, url)?;
            cache_put_playlist(manifest_key.clone(), loaded.clone());
            (loaded, false)
        };
        let (next_segment, start_ms) = segment_for_position(&playlist, position_ms);
        let mut source = Self {
            client,
            local_cancel: cancel,
            manifest_key: manifest_key.clone(),
            playlist,
            next_segment,
            waiting_segment: None,
            loaded_init: None,
            prefetch: None,
            current: Vec::new(),
            current_offset: 0,
            position: 0,
            extension: "",
            start_ms,
        };
        if let Err(err) = source.load_next() {
            if from_cache {
                cache_evict_playlist(&manifest_key);
                let fresh = load_media_playlist(&source.client, url)?;
                cache_put_playlist(manifest_key.clone(), fresh.clone());
                let (next_seg, start) = segment_for_position(&fresh, position_ms);
                source.playlist = fresh;
                source.next_segment = next_seg;
                source.waiting_segment = None;
                source.loaded_init = None;
                source.current.clear();
                source.current_offset = 0;
                source.start_ms = start;
                ensure!(source.load_next()?, "в HLS-потоке нет данных");
            } else {
                return Err(err);
            }
        } else {
            ensure!(!source.current.is_empty(), "в HLS-потоке нет данных");
        }
        let asset = source
            .current_asset()
            .context("у HLS пропал первый ресурс")?;
        source.extension = sniff_extension(&source.current, asset)?;
        Ok(source)
    }

    pub const fn extension(&self) -> &'static str {
        self.extension
    }

    pub const fn start_ms(&self) -> u64 {
        self.start_ms
    }

    fn load_next(&mut self) -> Result<bool> {
        if self.client.is_cancelled() {
            return Err(anyhow::Error::new(io::Error::new(
                io::ErrorKind::Interrupted,
                "загрузка HLS отменена",
            )));
        }
        if let Some(index) = self.waiting_segment.take() {
            self.load_segment(index)?;
            return Ok(true);
        }
        let Some(segment) = self.playlist.segments.get(self.next_segment).cloned() else {
            return Ok(false);
        };
        if segment.init != self.loaded_init {
            self.loaded_init = segment.init.clone();
            if let Some(init) = segment.init {
                self.current = self.client.fetch_asset(&init)?;
                self.current_offset = 0;
                self.waiting_segment = Some(self.next_segment);
                return Ok(true);
            }
        }
        self.load_segment(self.next_segment)?;
        Ok(true)
    }

    fn spawn_prefetch_next(&mut self, next_idx: usize) {
        if self.client.is_cancelled() {
            return;
        }
        let Some(seg) = self.playlist.segments.get(next_idx) else {
            return;
        };
        if seg.init != self.loaded_init {
            return;
        }
        if self.prefetch.is_none() {
            self.prefetch = PrefetchWorker::spawn(self.client.clone());
        }
        if let Some(ref mut worker) = self.prefetch {
            worker.request(next_idx, seg.asset.clone());
        }
    }

    fn load_segment(&mut self, index: usize) -> Result<()> {
        let prefetched = self
            .prefetch
            .as_mut()
            .and_then(|w| w.take_if_matching(index));
        let bytes = match prefetched {
            Some(Ok(data)) => data,
            Some(Err(err)) => return Err(err),
            None => {
                let segment = self
                    .playlist
                    .segments
                    .get(index)
                    .context("HLS потерял сегмент во время чтения")?;
                self.client.fetch_asset(&segment.asset)?
            }
        };
        self.current = bytes;
        self.current_offset = 0;
        self.next_segment = index + 1;
        // Префетчим следующий сегмент только после того, как клиент реально начал читать
        // (или если сегментов > 1 и поток не отменён).
        self.spawn_prefetch_next(self.next_segment);
        Ok(())
    }

    fn current_asset(&self) -> Option<&HlsAsset> {
        if self.waiting_segment.is_some() {
            self.loaded_init.as_ref()
        } else {
            self.playlist
                .segments
                .get(self.next_segment.saturating_sub(1))
                .map(|segment| &segment.asset)
        }
    }
}

impl Read for HlsSource {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if self.client.is_cancelled() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "загрузка HLS отменена",
            ));
        }
        if output.is_empty() {
            return Ok(0);
        }
        while self.current_offset >= self.current.len() {
            match self.load_next() {
                Ok(true) => {}
                Ok(false) => return Ok(0),
                Err(err) => {
                    if err
                        .chain()
                        .any(|c| {
                            c.downcast_ref::<crate::audio_error::AudioError>().is_some_and(|e| {
                                e.kind == crate::audio_error::AudioErrorKind::StreamAuthExpired
                            })
                        })
                    {
                        cache_evict_playlist(&self.manifest_key);
                    }
                    return Err(io_error(err));
                }
            }
        }
        let count = output
            .len()
            .min(self.current.len().saturating_sub(self.current_offset));
        output[..count]
            .copy_from_slice(&self.current[self.current_offset..self.current_offset + count]);
        self.current_offset += count;
        self.position += count as u64;
        Ok(count)
    }
}

impl Seek for HlsSource {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let unchanged = matches!(from, SeekFrom::Current(0))
            || matches!(from, SeekFrom::Start(position) if position == self.position);
        if unchanged {
            Ok(self.position)
        } else {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "HLS перематывается по времени, а не байтами",
            ))
        }
    }
}

fn load_media_playlist(client: &HlsClient, initial_url: &Url) -> Result<HlsMediaPlaylist> {
    let mut url = initial_url.clone();
    for _ in 0..MAX_PLAYLIST_DEPTH {
        let body = client.fetch_manifest(&url)?;
        match parse_playlist(&url, &body)? {
            HlsPlaylist::Media(playlist) => return Ok(playlist),
            HlsPlaylist::Master(variants) => {
                // Качество выбираем числом, шаман с ушами за триста баксов сегодня выходной
                url = variants
                    .into_iter()
                    .max_by_key(|variant| variant.bandwidth)
                    .context("в master playlist нет вариантов")?
                    .url;
            }
        }
    }
    anyhow::bail!("слишком глубокая цепочка HLS-плейлистов")
}

fn segment_for_position(playlist: &HlsMediaPlaylist, position_ms: u64) -> (usize, u64) {
    let mut elapsed_ms = 0u64;
    for (index, segment) in playlist.segments.iter().enumerate() {
        let end_ms = elapsed_ms.saturating_add(segment.duration_ms);
        if position_ms < end_ms || index + 1 == playlist.segments.len() {
            return (index, elapsed_ms);
        }
        elapsed_ms = end_ms;
    }
    (0, 0)
}

fn io_error(error: anyhow::Error) -> io::Error {
    for cause in error.chain() {
        if let Some(audio_err) = cause.downcast_ref::<crate::audio_error::AudioError>() {
            let kind = match audio_err.kind {
                crate::audio_error::AudioErrorKind::StreamAuthExpired => io::ErrorKind::PermissionDenied,
                crate::audio_error::AudioErrorKind::StreamRateLimited => io::ErrorKind::WouldBlock,
                crate::audio_error::AudioErrorKind::StreamTimeout => io::ErrorKind::TimedOut,
                crate::audio_error::AudioErrorKind::StreamTruncated => io::ErrorKind::UnexpectedEof,
                crate::audio_error::AudioErrorKind::StreamRangeUnsupported => io::ErrorKind::Unsupported,
                _ => io::ErrorKind::Other,
            };
            return io::Error::new(kind, audio_err.clone());
        }
        if let Some(req_err) = cause.downcast_ref::<reqwest::Error>() {
            if req_err.is_timeout() {
                return io::Error::new(
                    io::ErrorKind::TimedOut,
                    crate::audio_error::AudioError::new(
                        crate::audio_error::AudioErrorKind::StreamTimeout,
                        error.to_string(),
                    ),
                );
            }
        }
        if let Some(inner_io) = cause.downcast_ref::<io::Error>() {
            return io::Error::new(inner_io.kind(), error.to_string());
        }
    }
    io::Error::other(error.to_string())
}
