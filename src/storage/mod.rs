pub mod artist;
pub mod cache;
pub mod codec;
pub mod history;
pub mod library;
pub mod local_tracks;
pub mod playlist;
pub mod queue;
pub mod schema;
pub mod telemetry;
pub mod worker;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const MAX_PLAYLIST_REV_ENTRIES: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlaylistRevStatus {
    Current,
    Superseded,
    Evicted,
}

#[derive(Default)]
struct PlaylistRevState {
    next: u64,
    floor: u64,
    issued: HashMap<Uuid, u64>,
    order_next: u64,
    latest_order: Option<Vec<String>>,
}

impl PlaylistRevState {
    fn next_for(&mut self, id: Uuid) -> u64 {
        self.next = self.next.saturating_add(1);
        let rev = self.next;
        if self.issued.len() >= MAX_PLAYLIST_REV_ENTRIES && !self.issued.contains_key(&id) {
            if let Some((&oldest_id, &oldest_rev)) =
                self.issued.iter().min_by_key(|(_, rev)| **rev)
            {
                self.issued.remove(&oldest_id);
                self.floor = self.floor.max(oldest_rev);
            }
        }
        self.issued.insert(id, rev);
        rev
    }

    fn rev_status(&self, id: Uuid, rev: u64) -> PlaylistRevStatus {
        if rev <= self.floor {
            return PlaylistRevStatus::Evicted;
        }
        if self.issued.get(&id).is_none_or(|&latest| rev >= latest) {
            PlaylistRevStatus::Current
        } else {
            PlaylistRevStatus::Superseded
        }
    }

    fn next_order(&mut self) -> u64 {
        self.order_next = self.order_next.saturating_add(1);
        self.order_next
    }

    fn next_order_with(&mut self, order: &[String]) -> u64 {
        let rev = self.next_order();
        self.latest_order = Some(order.to_vec());
        rev
    }

    fn is_order_current(&self, rev: u64) -> bool {
        rev >= self.order_next
    }
}

static NEXT_HISTORY_VERSION: AtomicU64 = AtomicU64::new(1);
const CLIENT_READ_POOL_SIZE: usize = 4;
const CLIENT_READ_CHECKOUT_TIMEOUT: Duration = Duration::from_secs(5);

use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use uuid::Uuid;

use crate::model::{FollowedArtist, Playlist, TrackRef};

pub use artist::FollowedArtistsRepository;
pub use history::HistoryEntry;
pub use queue::QueueSnapshot;

pub use cache::RecommendationCacheRepository;
pub use history::HistoryRepository;
pub use library::LibraryRepository;
pub use local_tracks::LocalTracksRepository;
pub use playlist::PlaylistRepository;
pub use queue::QueueRepository;
pub use telemetry::TelemetryRepository;
pub use worker::{
    enqueue_account_scoped_persist_job, enqueue_persist_job, flush_persist_worker,
    run_persist_job_async,
};

struct ClientReadPool {
    path: PathBuf,
    idle: Mutex<Vec<Connection>>,
    in_use: Mutex<usize>,
    cvar: Condvar,
    max_conns: usize,
}

impl ClientReadPool {
    fn new(path: PathBuf, max_conns: usize) -> Self {
        Self {
            path,
            idle: Mutex::new(Vec::with_capacity(max_conns)),
            in_use: Mutex::new(0),
            cvar: Condvar::new(),
            max_conns: max_conns.max(1),
        }
    }

    fn open_ro(&self) -> Result<Connection> {
        let conn = Connection::open_with_flags(
            &self.path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .with_context(|| format!("Не удалось открыть RO-соединение БД {}", self.path.display()))?;
        conn.pragma_update(None, "query_only", "ON")?;
        conn.busy_timeout(Duration::from_secs(5))?;
        Ok(conn)
    }

    fn checkout(&self) -> Result<ReadPoolGuard<'_>> {
        let deadline = Instant::now() + CLIENT_READ_CHECKOUT_TIMEOUT;
        let mut active = self.in_use.lock().unwrap_or_else(|p| p.into_inner());
        while *active >= self.max_conns {
            let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
                anyhow::bail!("таймаут ожидания RO-соединения клиентской SQLite");
            };
            let (guard, timeout) = self
                .cvar
                .wait_timeout(active, rem)
                .unwrap_or_else(|p| p.into_inner());
            active = guard;
            if timeout.timed_out() && *active >= self.max_conns {
                anyhow::bail!("таймаут ожидания RO-соединения клиентской SQLite");
            }
        }
        *active += 1;
        drop(active);

        let conn_res = {
            let mut idle = self.idle.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(conn) = idle.pop() {
                Ok(conn)
            } else {
                drop(idle);
                self.open_ro()
            }
        };
        match conn_res {
            Ok(conn) => Ok(ReadPoolGuard {
                pool: self,
                conn: Some(conn),
            }),
            Err(err) => {
                let mut active = self.in_use.lock().unwrap_or_else(|p| p.into_inner());
                *active = active.saturating_sub(1);
                self.cvar.notify_one();
                Err(err)
            }
        }
    }
}

struct ReadPoolGuard<'a> {
    pool: &'a ClientReadPool,
    conn: Option<Connection>,
}

impl<'a> Drop for ReadPoolGuard<'a> {
    fn drop(&mut self) {
        if let Some(conn) = self.conn.take() {
            let mut idle = self.pool.idle.lock().unwrap_or_else(|p| p.into_inner());
            if idle.len() < self.pool.max_conns {
                idle.push(conn);
            }
        }
        let mut active = self.pool.in_use.lock().unwrap_or_else(|p| p.into_inner());
        *active = active.saturating_sub(1);
        self.pool.cvar.notify_one();
    }
}

enum ReadStorageConnectionInner<'a> {
    Pooled(ReadPoolGuard<'a>),
    Writer(StorageConnection<'a>),
}

pub struct ReadStorageConnection<'a>(ReadStorageConnectionInner<'a>);

impl<'a> std::ops::Deref for ReadStorageConnection<'a> {
    type Target = Connection;
    fn deref(&self) -> &Self::Target {
        match &self.0 {
            ReadStorageConnectionInner::Pooled(g) => g.conn.as_ref().expect("RO connection open"),
            ReadStorageConnectionInner::Writer(g) => g,
        }
    }
}

#[derive(Clone)]
pub struct Storage {
    path: PathBuf,
    history_limit: usize,
    conn: Arc<Mutex<Option<Connection>>>,
    read_pool: Arc<ClientReadPool>,
    history_version: Arc<AtomicU64>,
    playlist_revs: Arc<Mutex<PlaylistRevState>>,
}

impl std::fmt::Debug for Storage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Storage")
            .field("path", &self.path)
            .field("history_limit", &self.history_limit)
            .finish()
    }
}

pub struct StorageConnection<'a> {
    guard: MutexGuard<'a, Option<Connection>>,
}

impl<'a> std::ops::Deref for StorageConnection<'a> {
    type Target = Connection;
    fn deref(&self) -> &Self::Target {
        self.guard.as_ref().expect("Connection must be open")
    }
}

impl<'a> std::ops::DerefMut for StorageConnection<'a> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.guard.as_mut().expect("Connection must be open")
    }
}

impl Storage {
    pub fn new(path: PathBuf) -> Self {
        let read_pool = Arc::new(ClientReadPool::new(path.clone(), CLIENT_READ_POOL_SIZE));
        Self {
            path,
            history_limit: 2000,
            conn: Arc::new(Mutex::new(None)),
            read_pool,
            history_version: Arc::new(AtomicU64::new(
                NEXT_HISTORY_VERSION.fetch_add(1, Ordering::Relaxed),
            )),
            playlist_revs: Arc::new(Mutex::new(PlaylistRevState::default())),
        }
    }

    pub fn history_version(&self) -> u64 {
        self.history_version.load(Ordering::Acquire)
    }

    fn bump_history_version(&self) {
        self.history_version.store(
            NEXT_HISTORY_VERSION.fetch_add(1, Ordering::Relaxed),
            Ordering::Release,
        );
    }

    pub fn set_history_limit(&mut self, limit: usize) {
        self.history_limit = limit.clamp(500, 10_000);
    }

    pub fn prune_history(&self, limit: usize) -> Result<usize> {
        let conn = self.connection()?;
        HistoryRepository::prune(&conn, limit)
    }

    pub fn vacuum_into(&self, target: &Path) -> Result<()> {
        let target_str = target
            .to_str()
            .context("путь VACUUM INTO содержит некорректный UTF-8")?;
        if target_str.is_empty() || target_str.chars().any(|c| c.is_control()) {
            anyhow::bail!("недопустимые символы в пути VACUUM INTO");
        }
        self.connection()?
            .execute("VACUUM INTO ?1", rusqlite::params![target_str])?;
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn initialize(&self) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("Не удалось создать каталог БД {}", parent.display()))?;
        }
        let connection = self.connection()?;
        schema::initialize_schema(&connection)
    }

    // --- Playlist Operations ---

    pub fn save_playlist(&self, playlist: &Playlist) -> Result<()> {
        let mut connection = self.connection()?;
        PlaylistRepository::save(&mut connection, playlist)
    }

    pub fn save_playlists_order(&self, order: &[String]) -> Result<()> {
        let mut connection = self.connection()?;
        PlaylistRepository::save_order(&mut connection, order)
    }

    pub fn playlist_track_times(&self, id: Uuid) -> Result<Vec<(TrackRef, i64)>> {
        let conn = self.read_connection()?;
        PlaylistRepository::track_times(&conn, id)
    }

    pub fn delete_playlist(&self, id: Uuid) -> Result<bool> {
        let conn = self.connection()?;
        PlaylistRepository::delete(&conn, id)
    }

    pub fn list_playlists(&self) -> Result<Vec<Playlist>> {
        let conn = self.read_connection()?;
        PlaylistRepository::list(&conn)
    }

    // --- Followed Artists Operations ---

    pub fn follow_artist(&self, artist: &FollowedArtist) -> Result<()> {
        let conn = self.connection()?;
        FollowedArtistsRepository::save(&conn, artist)
    }

    pub fn get_followed_artist(&self, id: &str) -> Result<Option<FollowedArtist>> {
        let conn = self.read_connection()?;
        FollowedArtistsRepository::get(&conn, id)
    }

    pub fn get_followed_artist_by_provider(
        &self,
        provider: crate::model::ProviderKind,
        id: &str,
    ) -> Result<Option<FollowedArtist>> {
        let conn = self.read_connection()?;
        FollowedArtistsRepository::get_by_provider(&conn, provider, id)
    }

    pub fn find_followed_artist(
        &self,
        id: &str,
        name: Option<&str>,
    ) -> Result<Option<FollowedArtist>> {
        let conn = self.read_connection()?;
        FollowedArtistsRepository::find(&conn, id, name)
    }

    pub fn find_followed_artists_by_name(&self, name: &str) -> Result<Vec<FollowedArtist>> {
        let conn = self.read_connection()?;
        FollowedArtistsRepository::find_all_by_name(&conn, name)
    }

    pub fn unfollow_artist(&self, id: &str) -> Result<bool> {
        let conn = self.connection()?;
        FollowedArtistsRepository::delete(&conn, id)
    }

    pub fn unfollow_artist_by_provider(
        &self,
        provider: crate::model::ProviderKind,
        id: &str,
    ) -> Result<bool> {
        let conn = self.connection()?;
        FollowedArtistsRepository::delete_by_provider(&conn, provider, id)
    }

    pub fn is_artist_followed(&self, id: &str) -> Result<bool> {
        let conn = self.read_connection()?;
        FollowedArtistsRepository::is_followed(&conn, id)
    }

    pub fn is_artist_followed_by_provider(
        &self,
        provider: crate::model::ProviderKind,
        id: &str,
    ) -> Result<bool> {
        let conn = self.read_connection()?;
        FollowedArtistsRepository::is_followed_by_provider(&conn, provider, id)
    }

    pub fn list_followed_artists(&self) -> Result<Vec<FollowedArtist>> {
        let conn = self.read_connection()?;
        FollowedArtistsRepository::list(&conn)
    }

    pub fn record_pending_artist_deletion(
        &self,
        user_id: &str,
        provider: &str,
        artist_id: &str,
    ) -> Result<()> {
        let conn = self.connection()?;
        let now = chrono::Utc::now().timestamp_millis();
        FollowedArtistsRepository::record_pending_deletion(&conn, user_id, provider, artist_id, now)
    }

    pub fn remove_pending_artist_deletion(
        &self,
        user_id: &str,
        provider: &str,
        artist_id: &str,
    ) -> Result<bool> {
        let conn = self.connection()?;
        FollowedArtistsRepository::remove_pending_deletion(&conn, user_id, provider, artist_id)
    }

    pub fn list_pending_artist_deletions(&self, user_id: &str) -> Result<Vec<(String, String)>> {
        let conn = self.read_connection()?;
        FollowedArtistsRepository::list_pending_deletions(&conn, user_id)
    }

    pub fn clear_pending_artist_deletions(&self, user_id: &str) -> Result<usize> {
        let conn = self.connection()?;
        FollowedArtistsRepository::clear_pending_deletions(&conn, user_id)
    }

    // --- Library Operations ---

    pub fn like_track(&self, track: &TrackRef, liked_at_ms: i64) -> Result<()> {
        let conn = self.connection()?;
        LibraryRepository::like_track(&conn, track, liked_at_ms)
    }

    pub fn unlike_track(&self, track: &TrackRef) -> Result<bool> {
        let conn = self.connection()?;
        LibraryRepository::unlike_track(&conn, track)
    }

    pub fn reorder_library(&self, order: &[String]) -> Result<()> {
        let mut connection = self.connection()?;
        LibraryRepository::reorder(&mut connection, order)
    }

    pub fn library_tracks(&self) -> Result<Vec<TrackRef>> {
        let conn = self.read_connection()?;
        LibraryRepository::list(&conn)
    }

    pub fn backfill_artist_id(
        &self,
        provider: crate::model::ProviderKind,
        artist_name: &str,
        artist_id: &str,
    ) -> Result<usize> {
        let mut conn = self.connection()?;
        LibraryRepository::backfill_artist_id(&mut conn, provider, artist_name, artist_id)
    }

    pub fn liked_tracks_with_time(&self) -> Result<Vec<(TrackRef, i64)>> {
        let conn = self.read_connection()?;
        LibraryRepository::list_with_time(&conn)
    }

    // --- History Operations ---

    pub fn record_history(&self, entry: &HistoryEntry) -> Result<()> {
        let conn = self.connection()?;
        HistoryRepository::record(&conn, entry, self.history_limit)?;
        self.bump_history_version();
        Ok(())
    }

    pub fn finish_history_entry(
        &self,
        entry: &HistoryEntry,
        started_at_ms: Option<i64>,
    ) -> Result<()> {
        let conn = self.connection()?;
        HistoryRepository::finish_or_record(&conn, entry, started_at_ms, self.history_limit)?;
        self.bump_history_version();
        Ok(())
    }

    pub fn recent_history(&self, limit: usize) -> Result<Vec<HistoryEntry>> {
        let conn = self.read_connection()?;
        HistoryRepository::recent(&conn, limit)
    }

    pub fn history_between(
        &self,
        start_ms: i64,
        end_ms: i64,
        limit: usize,
    ) -> Result<Vec<HistoryEntry>> {
        let conn = self.read_connection()?;
        HistoryRepository::between(&conn, start_ms, end_ms, limit)
    }

    pub fn clear_history(&self) -> Result<()> {
        let conn = self.connection()?;
        HistoryRepository::clear(&conn)?;
        self.bump_history_version();
        Ok(())
    }

    // --- Queue Operations ---

    pub fn save_queue(&self, snapshot: &QueueSnapshot) -> Result<()> {
        let mut connection = self.connection()?;
        QueueRepository::save(&mut connection, snapshot)
    }

    pub fn load_queue(&self) -> Result<QueueSnapshot> {
        let conn = self.read_connection()?;
        QueueRepository::load(&conn)
    }

    // --- Maintenance & Cache ---

    /// Очищает все пользовательские данные аккаунта в локальной БД при выходе или смене аккаунта,
    /// сохраняя локальные файлы устройства и отложенные удаления других аккаунтов.
    pub fn clear_user_session_data(&self) -> Result<()> {
        let mut connection = self.connection()?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(
            "
            DELETE FROM playlist_tracks;
            DELETE FROM playlists;
            DELETE FROM library_tracks;
            DELETE FROM history;
            DELETE FROM queue_tracks;
            DELETE FROM queue_state;
            DELETE FROM followed_artists;
            DELETE FROM recommendation_cache;
            DELETE FROM telemetry_outbox;
            DELETE FROM telemetry_meta WHERE key NOT LIKE 'migrated_%';
            ",
        )?;
        tx.commit()?;
        self.bump_history_version();
        Ok(())
    }

    pub fn clear_all(&self) -> Result<()> {
        let mut connection = self.connection()?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(
            "
            DELETE FROM playlist_tracks;
            DELETE FROM playlists;
            DELETE FROM library_tracks;
            DELETE FROM history;
            DELETE FROM queue_tracks;
            DELETE FROM queue_state;
            DELETE FROM followed_artists;
            DELETE FROM pending_artist_deletions;
            DELETE FROM pending_library_imports;
            DELETE FROM recommendation_cache;
            DELETE FROM local_tracks;
            DELETE FROM telemetry_outbox;
            DELETE FROM telemetry_meta WHERE key NOT LIKE 'migrated_%';
            ",
        )?;
        tx.commit()?;
        self.bump_history_version();
        Ok(())
    }

    // --- Local Device Tracks ---

    pub fn list_local_tracks(&self) -> Result<Vec<TrackRef>> {
        let conn = self.read_connection()?;
        LocalTracksRepository::list(&conn)
    }

    pub fn add_local_track(
        &self,
        file_path: &str,
        track: &TrackRef,
        added_at_ms: i64,
    ) -> Result<bool> {
        let conn = self.connection()?;
        LocalTracksRepository::insert_if_missing(&conn, file_path, track, added_at_ms)
    }

    pub fn remove_local_track(&self, id: &str) -> Result<bool> {
        let conn = self.connection()?;
        LocalTracksRepository::remove_by_id(&conn, id)
    }

    pub fn get_cached_recommendation(
        &self,
        key: &str,
        max_age_secs: i64,
    ) -> Result<Option<String>> {
        let conn = self.read_connection()?;
        RecommendationCacheRepository::get(&conn, key, max_age_secs)
    }

    pub fn set_cached_recommendation(&self, key: &str, payload_json: &str) -> Result<()> {
        let conn = self.connection()?;
        RecommendationCacheRepository::set(&conn, key, payload_json)
    }

    pub fn clear_recommendation_cache(&self) -> Result<()> {
        let conn = self.connection()?;
        RecommendationCacheRepository::clear(&conn)
    }

    // --- Telemetry Outbox Operations ---

    pub fn enqueue_telemetry(
        &self,
        event: &crate::protocol::TelemetryEventPayload,
    ) -> Result<()> {
        let conn = self.connection()?;
        TelemetryRepository::enqueue(&conn, event)
    }

    pub fn peek_telemetry_batch(
        &self,
        limit: usize,
    ) -> Result<Vec<(i64, crate::protocol::TelemetryEventPayload)>> {
        let conn = self.connection()?;
        TelemetryRepository::peek_batch(&conn, limit)
    }

    pub fn ack_telemetry_ids(&self, ids: &[i64]) -> Result<usize> {
        let conn = self.connection()?;
        TelemetryRepository::delete_ids(&conn, ids)
    }

    pub fn fail_telemetry_ids(&self, ids: &[i64], now_ms: i64) -> Result<()> {
        let conn = self.connection()?;
        TelemetryRepository::mark_attempt_failed(&conn, ids, now_ms)
    }

    pub fn pending_telemetry_count(&self) -> Result<usize> {
        let conn = self.read_connection()?;
        TelemetryRepository::pending_count(&conn)
    }

    pub fn get_telemetry_meta(&self, key: &str) -> Result<Option<String>> {
        let conn = self.read_connection()?;
        TelemetryRepository::get_meta(&conn, key)
    }

    pub fn set_telemetry_meta(&self, key: &str, value: &str) -> Result<()> {
        let conn = self.connection()?;
        TelemetryRepository::set_meta(&conn, key, value)
    }

    /// Выполняет операцию записи в SQLite, проверяя `ACCOUNT_GENERATION == expected_gen`
    /// строго ВНУТРИ `self.conn.lock()`. Исключает TOCTOU между фоновым `vessel-persist`
    /// и очисткой БД при `logout` / смене аккаунта.
    pub fn run_write_if_gen<R>(
        &self,
        expected_gen: u64,
        f: impl FnOnce(&mut Connection) -> Result<R>,
    ) -> Result<Option<R>> {
        let mut conn = self.connection()?;
        if crate::session_guard::current_account_generation() != expected_gen {
            return Ok(None);
        }
        f(&mut conn).map(Some)
    }

    pub fn save_queue_if_gen(&self, expected_gen: u64, snapshot: &QueueSnapshot) -> Result<bool> {
        Ok(self
            .run_write_if_gen(expected_gen, |conn| QueueRepository::save(conn, snapshot))?
            .is_some())
    }

    pub fn next_playlist_rev(&self, id: Uuid) -> u64 {
        self.playlist_revs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .next_for(id)
    }

    pub fn next_playlists_order_rev(&self) -> u64 {
        self.playlist_revs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .next_order()
    }

    pub fn next_playlists_order_rev_with(&self, order: &[String]) -> u64 {
        self.playlist_revs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .next_order_with(order)
    }

    fn playlist_rev_status(&self, id: Uuid, rev: u64) -> PlaylistRevStatus {
        self.playlist_revs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .rev_status(id, rev)
    }

    fn check_playlists_order_rev(&self, rev: u64) -> (bool, Option<Vec<String>>) {
        let state = self
            .playlist_revs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let is_current = state.is_order_current(rev);
        let latest = if is_current {
            None
        } else {
            state.latest_order.clone()
        };
        (is_current, latest)
    }

    pub fn save_playlist_if_gen(&self, expected_gen: u64, playlist: &Playlist) -> Result<bool> {
        Ok(self
            .run_write_if_gen(expected_gen, |conn| PlaylistRepository::save(conn, playlist))?
            .is_some())
    }

    pub fn save_playlist_if_gen_rev(
        &self,
        expected_gen: u64,
        playlist: &Playlist,
        rev: u64,
    ) -> Result<bool> {
        Ok(self
            .run_write_if_gen(expected_gen, |conn| {
                match self.playlist_rev_status(playlist.id, rev) {
                    PlaylistRevStatus::Current => {
                        PlaylistRepository::save(conn, playlist)?;
                        Ok(true)
                    }
                    PlaylistRevStatus::Evicted => {
                        crate::dlog!(
                            "[storage] save_playlist_if_gen_rev dropped evicted rev {rev} for playlist {}",
                            playlist.id
                        );
                        Ok(false)
                    }
                    PlaylistRevStatus::Superseded => {
                        crate::dlog!(
                            "[storage] save_playlist_if_gen_rev skipped superseded rev {rev} for playlist {}",
                            playlist.id
                        );
                        Ok(false)
                    }
                }
            })?
            .unwrap_or(false))
    }

    /// Атомарно сохраняет строку плейлиста и порядок плейлистов в рамках одного захвата `conn`
    /// (и одной задачи `vessel-persist`), чтобы параллельный `reorder_playlists` не оставлял
    /// `position = NULL` у только что созданного/импортированного плейлиста.
    pub fn save_playlist_and_order_if_gen_rev(
        &self,
        expected_gen: u64,
        playlist: &Playlist,
        playlist_rev: u64,
        order: &[String],
        order_rev: u64,
    ) -> Result<bool> {
        Ok(self
            .run_write_if_gen(expected_gen, |conn| {
                let pl_status = self.playlist_rev_status(playlist.id, playlist_rev);
                let saved_pl = match pl_status {
                    PlaylistRevStatus::Current => {
                        PlaylistRepository::save(conn, playlist)?;
                        true
                    }
                    PlaylistRevStatus::Evicted => {
                        crate::dlog!(
                            "[storage] save_playlist_and_order_if_gen_rev dropped evicted rev {playlist_rev} for playlist {}",
                            playlist.id
                        );
                        false
                    }
                    PlaylistRevStatus::Superseded => {
                        crate::dlog!(
                            "[storage] save_playlist_and_order_if_gen_rev skipped superseded rev {playlist_rev} for playlist {}",
                            playlist.id
                        );
                        false
                    }
                };
                let (is_order_current, latest_order) = self.check_playlists_order_rev(order_rev);
                if is_order_current {
                    PlaylistRepository::save_order(conn, order)?;
                } else if saved_pl || matches!(pl_status, PlaylistRevStatus::Superseded) {
                    // Если более новый `reorder_playlists` успел выполниться до вставки строки
                    // (или плейлист был параллельно обновлён — Superseded, но не Evicted),
                    // дописываем актуальный порядок, чтобы плейлист не остался с `position = NULL`.
                    // `PlaylistRepository::save_order` делает только UPDATE и не воскрешает удалённые строки.
                    if let Some(ref latest) = latest_order {
                        PlaylistRepository::save_order(conn, latest)?;
                    } else {
                        crate::dlog!(
                            "[storage] save_playlist_and_order_if_gen_rev skipped superseded order rev {order_rev} without latest_order"
                        );
                    }
                } else {
                    crate::dlog!(
                        "[storage] save_playlist_and_order_if_gen_rev skipped superseded order rev {order_rev}"
                    );
                }
                Ok(saved_pl)
            })?
            .unwrap_or(false))
    }

    pub fn save_playlists_order_if_gen(&self, expected_gen: u64, order: &[String]) -> Result<bool> {
        Ok(self
            .run_write_if_gen(expected_gen, |conn| PlaylistRepository::save_order(conn, order))?
            .is_some())
    }

    pub fn save_playlists_order_if_gen_rev(
        &self,
        expected_gen: u64,
        order: &[String],
        rev: u64,
    ) -> Result<bool> {
        Ok(self
            .run_write_if_gen(expected_gen, |conn| {
                let (is_current, _) = self.check_playlists_order_rev(rev);
                if !is_current {
                    crate::dlog!(
                        "[storage] save_playlists_order_if_gen_rev skipped superseded order rev {rev}"
                    );
                    return Ok(false);
                }
                PlaylistRepository::save_order(conn, order)?;
                Ok(true)
            })?
            .unwrap_or(false))
    }

    pub fn reorder_library_if_gen(&self, expected_gen: u64, order: &[String]) -> Result<bool> {
        Ok(self
            .run_write_if_gen(expected_gen, |conn| LibraryRepository::reorder(conn, order))?
            .is_some())
    }

    pub fn delete_playlist_if_gen(&self, expected_gen: u64, id: Uuid) -> Result<bool> {
        Ok(self
            .run_write_if_gen(expected_gen, |conn| PlaylistRepository::delete(conn, id))?
            .unwrap_or(false))
    }

    pub fn delete_playlist_if_gen_rev(
        &self,
        expected_gen: u64,
        id: Uuid,
        rev: u64,
    ) -> Result<bool> {
        Ok(self
            .run_write_if_gen(expected_gen, |conn| {
                match self.playlist_rev_status(id, rev) {
                    PlaylistRevStatus::Current => PlaylistRepository::delete(conn, id),
                    PlaylistRevStatus::Evicted => {
                        crate::dlog!(
                            "[storage] delete_playlist_if_gen_rev dropped evicted rev {rev} for playlist {id}"
                        );
                        Ok(false)
                    }
                    PlaylistRevStatus::Superseded => {
                        crate::dlog!(
                            "[storage] delete_playlist_if_gen_rev skipped superseded rev {rev} for playlist {id}"
                        );
                        Ok(false)
                    }
                }
            })?
            .unwrap_or(false))
    }

    pub fn unfollow_artist_by_provider_if_gen(
        &self,
        expected_gen: u64,
        provider: crate::model::ProviderKind,
        id: &str,
    ) -> Result<bool> {
        Ok(self
            .run_write_if_gen(expected_gen, |conn| {
                FollowedArtistsRepository::delete_by_provider(conn, provider, id)
            })?
            .unwrap_or(false))
    }

    pub fn record_pending_artist_deletion_if_gen(
        &self,
        expected_gen: u64,
        user_id: &str,
        provider: &str,
        artist_id: &str,
    ) -> Result<bool> {
        let now = chrono::Utc::now().timestamp_millis();
        Ok(self
            .run_write_if_gen(expected_gen, |conn| {
                FollowedArtistsRepository::record_pending_deletion(
                    conn, user_id, provider, artist_id, now,
                )
            })?
            .is_some())
    }

    pub fn remove_pending_artist_deletion_if_gen(
        &self,
        expected_gen: u64,
        user_id: &str,
        provider: &str,
        artist_id: &str,
    ) -> Result<bool> {
        Ok(self
            .run_write_if_gen(expected_gen, |conn| {
                FollowedArtistsRepository::remove_pending_deletion(
                    conn, user_id, provider, artist_id,
                )
            })?
            .unwrap_or(false))
    }

    pub fn like_track_if_gen(
        &self,
        expected_gen: u64,
        track: &TrackRef,
        liked_at_ms: i64,
    ) -> Result<bool> {
        Ok(self
            .run_write_if_gen(expected_gen, |conn| {
                LibraryRepository::like_track(conn, track, liked_at_ms)
            })?
            .is_some())
    }

    pub fn like_tracks_batch_if_gen(
        &self,
        expected_gen: u64,
        tracks: &[TrackRef],
        base_liked_at_ms: i64,
        pending_user_id: Option<&str>,
    ) -> Result<Option<usize>> {
        self.run_write_if_gen(expected_gen, |conn| {
            LibraryRepository::like_tracks_batch(conn, tracks, base_liked_at_ms, pending_user_id)
        })
    }

    pub fn list_pending_library_imports(
        &self,
        user_id: &str,
        limit: usize,
    ) -> Result<Vec<(String, TrackRef, i64)>> {
        let conn = self.read_connection()?;
        LibraryRepository::list_pending_imports(&conn, user_id, limit)
    }

    pub fn remove_pending_library_imports_if_gen(
        &self,
        expected_gen: u64,
        user_id: &str,
        provider_keys: &[String],
    ) -> Result<Option<usize>> {
        self.run_write_if_gen(expected_gen, |conn| {
            LibraryRepository::remove_pending_imports(conn, user_id, provider_keys)
        })
    }

    pub fn sync_library_from_cloud_if_gen(
        &self,
        expected_gen: u64,
        cloud_tracks: &[TrackRef],
        base_now_ms: i64,
    ) -> Result<Option<Vec<TrackRef>>> {
        self.run_write_if_gen(expected_gen, |conn| {
            LibraryRepository::sync_from_cloud(conn, cloud_tracks, base_now_ms)
        })
    }

    pub fn unlike_track_if_gen(&self, expected_gen: u64, track: &TrackRef) -> Result<bool> {
        Ok(self
            .run_write_if_gen(expected_gen, |conn| {
                LibraryRepository::unlike_track(conn, track)
            })?
            .is_some())
    }

    pub fn follow_artist_if_gen(
        &self,
        expected_gen: u64,
        artist: &FollowedArtist,
    ) -> Result<bool> {
        Ok(self
            .run_write_if_gen(expected_gen, |conn| {
                FollowedArtistsRepository::save(conn, artist)
            })?
            .is_some())
    }

    /// Атомарно находит цели отписки, удаляет подписки и записывает `pending_artist_deletions`
    /// в одной IMMEDIATE-транзакции под `self.conn.lock()` и проверкой `ACCOUNT_GENERATION`.
    /// Когда `requested_provider` указан, НИКОГДА не делает provider-blind поиск по `id`.
    pub fn unfollow_artist_and_record_pending_if_gen(
        &self,
        expected_gen: u64,
        id: &str,
        requested_provider: Option<crate::model::ProviderKind>,
        name: Option<&str>,
        user_id: Option<&str>,
    ) -> Result<Option<(bool, Vec<(crate::model::ProviderKind, String)>)>> {
        let now = chrono::Utc::now().timestamp_millis();
        self.run_write_if_gen(expected_gen, |conn| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let mut targets: Vec<(crate::model::ProviderKind, String)> = Vec::new();
            let primary = if let Some(prov) = requested_provider {
                FollowedArtistsRepository::get_by_provider(&tx, prov, id)?
            } else {
                FollowedArtistsRepository::find(&tx, id, name)?
            };

            if let Some(ref found) = primary {
                targets.push((found.provider, found.id.clone()));
                for dup in FollowedArtistsRepository::find_all_by_name(&tx, &found.name)? {
                    if requested_provider.is_some_and(|prov| dup.provider != prov) {
                        continue;
                    }
                    let pair = (dup.provider, dup.id);
                    if !targets.contains(&pair) {
                        targets.push(pair);
                    }
                }
            } else {
                if let Some(prov) = requested_provider {
                    targets.push((prov, id.to_string()));
                }
                if let Some(raw_name) = name {
                    for dup in FollowedArtistsRepository::find_all_by_name(&tx, raw_name)? {
                        if requested_provider.is_some_and(|prov| dup.provider != prov) {
                            continue;
                        }
                        let pair = (dup.provider, dup.id);
                        if !targets.contains(&pair) {
                            targets.push(pair);
                        }
                    }
                }
            }

            let mut deleted_any = false;
            for (prov_kind, target_id) in &targets {
                if FollowedArtistsRepository::delete_by_provider(&tx, *prov_kind, target_id)? {
                    deleted_any = true;
                }
            }

            if let Some(uid) = user_id {
                for (prov_kind, target_id) in &targets {
                    FollowedArtistsRepository::record_pending_deletion(
                        &tx,
                        uid,
                        prov_kind.as_str(),
                        target_id,
                        now,
                    )?;
                }
            }

            tx.commit()?;
            Ok((deleted_any, targets))
        })
    }

    /// Атомарно сохраняет подписку на артиста и снимает pending_artist_deletions под одним
    /// `self.conn.lock()` и проверкой `ACCOUNT_GENERATION` (включая legacy-алиасы провайдера).
    pub fn follow_artist_and_clear_pending_if_gen(
        &self,
        expected_gen: u64,
        artist: &FollowedArtist,
        user_id: Option<&str>,
    ) -> Result<bool> {
        Ok(self
            .run_write_if_gen(expected_gen, |conn| {
                FollowedArtistsRepository::save(conn, artist)?;
                if let Some(uid) = user_id {
                    let pending = FollowedArtistsRepository::list_pending_deletions(conn, uid)?;
                    for (prov_raw, artist_id) in pending {
                        let matches_provider = crate::model::ProviderKind::parse(&prov_raw)
                            .map(|parsed| parsed == artist.provider)
                            .unwrap_or_else(|| prov_raw == artist.provider.as_str());
                        if artist_id == artist.id && matches_provider {
                            FollowedArtistsRepository::remove_pending_deletion(
                                conn, uid, &prov_raw, &artist_id,
                            )?;
                        }
                    }
                }
                Ok(())
            })?
            .is_some())
    }

    /// Атомарно применяет синхронизированных артистов, сверяя `pending_artist_deletions`
    /// и читая итоговый список строго под одним `self.conn.lock()` и проверкой `ACCOUNT_GENERATION`.
    pub fn apply_synced_followed_artists_if_gen(
        &self,
        expected_gen: u64,
        user_id: &str,
        artists: &[FollowedArtist],
    ) -> Result<Option<Vec<FollowedArtist>>> {
        self.run_write_if_gen(expected_gen, |conn| {
            let remaining_deletions =
                FollowedArtistsRepository::list_pending_deletions(conn, user_id)?;
            for artist in artists {
                let is_pending_deletion = remaining_deletions.iter().any(|(p, id)| {
                    id == &artist.id
                        && crate::model::ProviderKind::parse(p)
                            .map(|parsed| parsed == artist.provider)
                            .unwrap_or_else(|| p == artist.provider.as_str())
                });
                if !is_pending_deletion {
                    FollowedArtistsRepository::save(conn, artist)?;
                }
            }
            FollowedArtistsRepository::list(conn)
        })
    }

    pub fn record_history_if_gen(&self, expected_gen: u64, entry: &HistoryEntry) -> Result<bool> {
        let limit = self.history_limit;
        let wrote = self
            .run_write_if_gen(expected_gen, |conn| {
                HistoryRepository::record(conn, entry, limit)
            })?
            .is_some();
        if wrote {
            self.bump_history_version();
        }
        Ok(wrote)
    }

    pub fn enqueue_telemetry_if_gen(
        &self,
        expected_gen: u64,
        event: &crate::protocol::TelemetryEventPayload,
    ) -> Result<bool> {
        Ok(self
            .run_write_if_gen(expected_gen, |conn| TelemetryRepository::enqueue(conn, event))?
            .is_some())
    }

    pub fn finish_history_if_gen(
        &self,
        expected_gen: u64,
        entry: &HistoryEntry,
        started_at_ms: Option<i64>,
    ) -> Result<bool> {
        let limit = self.history_limit;
        let wrote = self
            .run_write_if_gen(expected_gen, |conn| {
                HistoryRepository::finish_or_record(conn, entry, started_at_ms, limit)
            })?
            .is_some();
        if wrote {
            self.bump_history_version();
        }
        Ok(wrote)
    }

    /// Возвращает read-only соединение из WAL-пула (`ClientReadPool`), позволяя читать
    /// параллельно с активными записями без ожидания writer-мьютекса.
    pub fn read_connection(&self) -> Result<ReadStorageConnection<'_>> {
        if self.path.as_os_str() != ":memory:" && self.path.exists() {
            if let Ok(guard) = self.read_pool.checkout() {
                return Ok(ReadStorageConnection(ReadStorageConnectionInner::Pooled(
                    guard,
                )));
            }
        }
        Ok(ReadStorageConnection(ReadStorageConnectionInner::Writer(
            self.connection()?,
        )))
    }

    pub fn connection(&self) -> Result<StorageConnection<'_>> {
        let mut guard = self
            .conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.is_none() {
            if let Some(parent) = self.path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let connection = Connection::open(&self.path)
                .with_context(|| format!("Не удалось открыть БД {}", self.path.display()))?;
            connection.pragma_update(None, "journal_mode", "WAL")?;
            connection.pragma_update(None, "synchronous", "NORMAL")?;
            connection.pragma_update(None, "journal_size_limit", 33_554_432i64)?;
            connection.pragma_update(None, "foreign_keys", "ON")?;
            connection.busy_timeout(Duration::from_secs(5))?;
            *guard = Some(connection);
        }
        Ok(StorageConnection { guard })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{PlaybackCapability, ProviderKind, RepeatMode};
    use url::Url;

    fn track(id: &str) -> TrackRef {
        TrackRef {
            provider: ProviderKind::SoundCloud,
            id: id.to_string(),
            title: format!("Трек {id}"),
            artists: vec!["Исполнитель".to_string()],
            duration_ms: Some(100_000),
            artwork_url: None,
            web_url: Url::parse("https://soundcloud.com/a/b").unwrap(),
            capability: PlaybackCapability::Full,
            genres: vec!["test".to_string()],
            explicit: false,
            drm: false,
            isrc: None,
            origin: crate::model::TrackOrigin::Original,
            album_url: None,
            album_title: None,
            artist_ids: Vec::new(),
            play_count: None,
        }
    }

    fn test_storage() -> (tempfile::TempDir, Storage) {
        let temp = tempfile::tempdir().unwrap();
        let storage = Storage::new(temp.path().join("library.sqlite3"));
        storage.initialize().unwrap();
        (temp, storage)
    }

    #[test]
    fn playlist_and_library_roundtrip_work() {
        let (_temp, storage) = test_storage();
        let mut playlist = Playlist::new("Плейлист", 10);
        playlist.push_unique(track("1"));
        storage.save_playlist(&playlist).unwrap();
        storage.like_track(&track("1"), 11).unwrap();
        let playlists = storage.list_playlists().unwrap();
        assert_eq!(playlists.len(), 1);
        assert_eq!(playlists[0].tracks, vec![track("1")]);
        assert_eq!(storage.library_tracks().unwrap(), vec![track("1")]);
    }

    #[test]
    fn history_and_queue_roundtrip_work() {
        let (_temp, storage) = test_storage();
        storage
            .record_history(&HistoryEntry {
                track: track("1"),
                played_at_ms: 20,
                completed: true,
                skipped: false,
            })
            .unwrap();
        let queue = QueueSnapshot {
            tracks: vec![track("1"), track("2")],
            current_index: Some(1),
            shuffle: true,
            repeat: RepeatMode::All,
        };
        storage.save_queue(&queue).unwrap();
        assert_eq!(storage.recent_history(10).unwrap().len(), 1);
        assert_eq!(storage.load_queue().unwrap(), queue);
    }

    #[test]
    fn wave_reads_real_like_timestamps_instead_of_inventing_them() {
        let (_temp, storage) = test_storage();
        let first = track("first");
        let second = track("second");
        storage.like_track(&first, 10).unwrap();
        storage.like_track(&second, 20).unwrap();
        assert_eq!(
            storage.liked_tracks_with_time().unwrap(),
            [(second, 20), (first, 10)]
        );
    }

    #[test]
    fn history_between_filters_both_date_boundaries() {
        let (_temp, storage) = test_storage();
        for played_at_ms in [999, 1_000, 1_999, 2_000] {
            storage
                .record_history(&HistoryEntry {
                    track: track(&played_at_ms.to_string()),
                    played_at_ms,
                    completed: false,
                    skipped: false,
                })
                .unwrap();
        }

        let entries = storage.history_between(1_000, 2_000, 10).unwrap();
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.played_at_ms)
                .collect::<Vec<_>>(),
            vec![1_999, 1_000]
        );
    }

    #[test]
    fn clear_user_session_data_wipes_account_tables_and_keeps_local_tracks() {
        let (_temp, storage) = test_storage();
        storage.like_track(&track("liked_1"), 10).unwrap();
        storage
            .follow_artist(&FollowedArtist {
                id: "carti".to_string(),
                provider: ProviderKind::Spotify,
                name: "Playboi Carti".to_string(),
                avatar_url: None,
                header_image_url: None,
                monthly_listeners: None,
                verified: true,
                added_at_ms: 10,
            })
            .unwrap();
        storage
            .add_local_track("C:/Music/local.mp3", &track("local_1"), 20)
            .unwrap();
        storage
            .record_pending_artist_deletion("usr_a", "spotify", "old_id")
            .unwrap();
        storage
            .enqueue_telemetry(&crate::protocol::TelemetryEventPayload {
                event_id: "evt_1".to_string(),
                track: track("liked_1"),
                outcome: crate::protocol::TelemetryOutcome::Completed,
                context: crate::protocol::TelemetryContext::Other,
                active_played_ms: 50_000,
                duration_ms: Some(100_000),
                occurred_at_ms: 100,
                wave_session_id: None,
                context_playlist_id: None,
                context_playlist_url: None,
                context_playlist_title: None,
                context_playlist_author: None,
                context_playlist_cover: None,
                context_is_album: None,
                impression_id: None,
                local_hour: None,
                day_of_week: None,
                skip_at_ms: None,
            })
            .unwrap();
        storage.set_telemetry_meta("cursor", "user_a_val").unwrap();

        storage.clear_user_session_data().unwrap();

        assert!(storage.library_tracks().unwrap().is_empty());
        assert!(storage.list_playlists().unwrap().is_empty());
        assert!(storage.list_followed_artists().unwrap().is_empty());
        assert_eq!(storage.pending_telemetry_count().unwrap(), 0);
        assert_eq!(storage.get_telemetry_meta("cursor").unwrap(), None);
        assert_eq!(storage.list_local_tracks().unwrap().len(), 1);
        assert_eq!(storage.list_pending_artist_deletions("usr_a").unwrap().len(), 1);
    }

    #[test]
    fn migrated_playlists_public_v3_filters_private_titles_and_urls() {
        let (_temp, storage) = test_storage();
        let conn = storage.connection().unwrap();
        conn.execute(
            "DELETE FROM telemetry_meta WHERE key = 'migrated_playlists_public_v3'",
            [],
        )
        .unwrap();
        let rows = [
            ("c-open", "Любимый плейлист Вани", None::<&str>, 0, 0),
            ("c-likes", "Лайки Spotify", None, 0, 0),
            ("c-fav", "Любимые", None, 0, 0),
            ("c-eng", "Liked Songs", None, 0, 0),
            (
                "c-ext-liked-title",
                "Любимые треки 90х",
                Some("https://open.spotify.com/playlist/123"),
                0,
                0,
            ),
            (
                "c-sc",
                "Private SC",
                Some("https://soundcloud.com/a/sets/b/s-secret"),
                0,
                1,
            ),
            (
                "c-ytm",
                "Liked Music",
                Some("https://music.youtube.com/playlist?list=LM"),
                0,
                1,
            ),
            ("c-album", "Album", Some("https://open.spotify.com/album/1"), 1, 1),
        ];
        for (id, title, source_url, is_album, is_public) in rows {
            conn.execute(
                "INSERT INTO playlists (id, title, description, source_url, cover_url, created_at_ms, updated_at_ms, position, is_album, artist_name, is_public)
                 VALUES (?1, ?2, '', ?3, NULL, 10, 10, 0, ?4, NULL, ?5)",
                rusqlite::params![id, title, source_url, is_album, is_public],
            )
            .unwrap();
        }
        crate::storage::schema::initialize_schema(&conn).unwrap();

        let is_pub = |id: &str| -> i64 {
            conn.query_row(
                "SELECT is_public FROM playlists WHERE id = ?1",
                rusqlite::params![id],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(is_pub("c-open"), 1);
        assert_eq!(is_pub("c-ext-liked-title"), 1);
        assert_eq!(is_pub("c-likes"), 0);
        assert_eq!(is_pub("c-fav"), 0);
        assert_eq!(is_pub("c-eng"), 0);
        assert_eq!(is_pub("c-sc"), 0);
        assert_eq!(is_pub("c-ytm"), 0);
        assert_eq!(is_pub("c-album"), 0);
    }

    #[test]
    fn b5_reorder_library_preserves_real_liked_at_ms_via_sort_position() {
        let (_temp, storage) = test_storage();
        let a = track("a");
        let b = track("b");
        let c = track("c");
        storage.like_track(&a, 100).unwrap();
        storage.like_track(&b, 200).unwrap();
        storage.like_track(&c, 300).unwrap();

        storage
            .reorder_library(&[a.provider_key(), c.provider_key(), b.provider_key()])
            .unwrap();

        let with_time = storage.liked_tracks_with_time().unwrap();
        let ids: Vec<&str> = with_time.iter().map(|(t, _)| t.id.as_str()).collect();
        let times: Vec<i64> = with_time.iter().map(|(_, ts)| *ts).collect();
        assert_eq!(ids, vec!["a", "c", "b"]);
        assert_eq!(
            times,
            vec![100, 300, 200],
            "reorder_library must NOT overwrite real liked_at_ms timestamps"
        );
    }

    #[test]
    fn b5_telemetry_outbox_respects_exponential_backoff() {
        let (_temp, storage) = test_storage();
        let ev = crate::protocol::TelemetryEventPayload {
            event_id: "evt_backoff".to_string(),
            track: track("1"),
            outcome: crate::protocol::TelemetryOutcome::Completed,
            context: crate::protocol::TelemetryContext::Other,
            active_played_ms: 50_000,
            duration_ms: Some(100_000),
            occurred_at_ms: 1_000,
            wave_session_id: None,
            context_playlist_id: None,
            context_playlist_url: None,
            context_playlist_title: None,
            context_playlist_author: None,
            context_playlist_cover: None,
            context_is_album: None,
            impression_id: None,
            local_hour: None,
            day_of_week: None,
            skip_at_ms: None,
        };
        storage.enqueue_telemetry(&ev).unwrap();
        let conn = storage.connection().unwrap();
        let batch1 = TelemetryRepository::peek_batch_at(&conn, 10, 10_000).unwrap();
        assert_eq!(batch1.len(), 1);
        let id = batch1[0].0;

        TelemetryRepository::mark_attempt_failed(&conn, &[id], 10_000).unwrap();
        // Backoff for attempts=1 is 5_000ms: at t=12_000ms must be skipped
        assert!(
            TelemetryRepository::peek_batch_at(&conn, 10, 12_000)
                .unwrap()
                .is_empty()
        );
        // At t=15_500ms must become eligible again
        assert_eq!(
            TelemetryRepository::peek_batch_at(&conn, 10, 15_500)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn b5_persist_worker_survives_panic_and_flushes() {
        let flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag_c = Arc::clone(&flag);
        worker::enqueue_persist_job(|| {
            panic!("simulated persist panic");
        });
        worker::enqueue_persist_job(move || {
            flag_c.store(true, Ordering::Release);
        });
        assert!(worker::flush_persist_worker(Duration::from_secs(5)));
        assert!(flag.load(Ordering::Acquire));
    }

    #[test]
    fn b5_recommendation_cache_prunes_expired_rows() {
        let (_temp, storage) = test_storage();
        {
            let conn = storage.connection().unwrap();
            let very_old = chrono::Utc::now().timestamp() - 48 * 3600;
            conn.execute(
                "INSERT INTO recommendation_cache (key, payload_json, updated_at) VALUES (?1, ?2, ?3)",
                rusqlite::params!["stale_key", "{}", very_old],
            )
            .unwrap();
        }
        storage
            .set_cached_recommendation("fresh_key", r#"{"ok":true}"#)
            .unwrap();
        let conn = storage.read_connection().unwrap();
        let stale_exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM recommendation_cache WHERE key = 'stale_key'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stale_exists, 0);
        assert_eq!(
            storage
                .get_cached_recommendation("fresh_key", 3600)
                .unwrap()
                .as_deref(),
            Some(r#"{"ok":true}"#)
        );
    }

    #[test]
    fn d1_history_finish_updates_single_row_instead_of_duplicating() {
        let (_temp, storage) = test_storage();
        let tr = track("single_play_1");
        let start_ms = 1_700_000_000_000i64;
        storage
            .record_history(&HistoryEntry {
                track: tr.clone(),
                played_at_ms: start_ms,
                completed: false,
                skipped: false,
            })
            .unwrap();
        storage
            .finish_history_entry(
                &HistoryEntry {
                    track: tr.clone(),
                    played_at_ms: start_ms + 180_000,
                    completed: true,
                    skipped: false,
                },
                Some(start_ms),
            )
            .unwrap();

        let recent = storage.recent_history(10).unwrap();
        assert_eq!(recent.len(), 1, "одно прослушивание не должно вставлять 2 строки в history");
        assert!(recent[0].completed);
        assert!(!recent[0].skipped);
    }

    #[test]
    fn d1_yandex_music_canonical_id_provider_scoped_unfollow_and_hydrate() {
        use crate::model::FollowedArtist;

        assert_eq!(ProviderKind::YandexMusic.as_str(), "yandex_music");
        let (_temp, storage) = test_storage();

        // Сохраняем артистов с одинаковым ID "42" на Deezer и YandexMusic
        let ya_artist = FollowedArtist {
            id: "42".to_string(),
            provider: ProviderKind::YandexMusic,
            name: "YA Artist".to_string(),
            avatar_url: None,
            header_image_url: None,
            monthly_listeners: None,
            verified: false,
            added_at_ms: 100,
        };
        let dz_artist = FollowedArtist {
            id: "42".to_string(),
            provider: ProviderKind::Deezer,
            name: "DZ Artist".to_string(),
            avatar_url: None,
            header_image_url: None,
            monthly_listeners: None,
            verified: false,
            added_at_ms: 200,
        };
        storage.follow_artist(&ya_artist).unwrap();
        storage.follow_artist(&dz_artist).unwrap();

        // Провайдер-специфичное удаление Яндекса не должно задеть Deezer с тем же ID "42".
        assert!(
            storage
                .unfollow_artist_by_provider(ProviderKind::YandexMusic, "42")
                .unwrap()
        );
        assert!(
            storage
                .get_followed_artist_by_provider(ProviderKind::YandexMusic, "42")
                .unwrap()
                .is_none()
        );
        assert!(
            storage
                .get_followed_artist_by_provider(ProviderKind::Deezer, "42")
                .unwrap()
                .is_some()
        );

        // Записываем pending_deletion в legacy-формате "yandex" и проверяем, что гидратация
        // не воскрешает отписанного артиста YandexMusic.
        storage
            .record_pending_artist_deletion("u1", "yandex", "42")
            .unwrap();
        crate::session_hydration::hydrate_followed_artists("u1", vec![ya_artist], &storage);
        assert!(
            storage
                .get_followed_artist_by_provider(ProviderKind::YandexMusic, "42")
                .unwrap()
                .is_none(),
            "отписанный артист Яндекс Музыки не должен воскрешаться при гидратации"
        );
    }

    #[test]
    fn d1_run_write_if_gen_blocks_stale_account_write_and_wal_reads_work() {
        let (_temp, storage) = test_storage();
        let active_gen = crate::session_guard::next_account_generation();
        let stale_gen = active_gen.saturating_sub(1);

        let pl = crate::model::Playlist::new("Stale PL", 1_000);
        assert!(!storage.save_playlist_if_gen(stale_gen, &pl).unwrap());
        assert!(storage.list_playlists().unwrap().is_empty());

        assert!(storage.save_playlist_if_gen(active_gen, &pl).unwrap());
        assert_eq!(storage.list_playlists().unwrap().len(), 1);

        let snap = QueueSnapshot {
            tracks: vec![track("q1")],
            current_index: Some(0),
            shuffle: false,
            repeat: RepeatMode::Off,
        };
        assert!(!storage.save_queue_if_gen(stale_gen, &snap).unwrap());
        assert!(storage.save_queue_if_gen(active_gen, &snap).unwrap());
        let loaded = storage.load_queue().unwrap();
        assert_eq!(loaded.tracks.len(), 1);
        assert_eq!(loaded.current_index, Some(0));
    }

    #[test]
    fn save_playlist_and_order_applies_latest_order_when_superseded_but_not_evicted() {
        let (_temp, storage) = test_storage();
        let active_gen = crate::session_guard::current_account_generation();

        let pl1 = Playlist::new("PL 1", 1_000);
        let pl2 = Playlist::new("PL 2", 2_000);
        storage.save_playlist(&pl1).unwrap();
        storage.save_playlist(&pl2).unwrap();

        let rev1 = storage.next_playlist_rev(pl1.id);
        let order_rev1 =
            storage.next_playlists_order_rev_with(&[pl1.id.to_string(), pl2.id.to_string()]);
        // Supersede pl1's rev (e.g. concurrent rename) and supersede order with [pl2, pl1]
        let _rev2 = storage.next_playlist_rev(pl1.id);
        let _order_rev2 =
            storage.next_playlists_order_rev_with(&[pl2.id.to_string(), pl1.id.to_string()]);

        let saved_pl = storage
            .save_playlist_and_order_if_gen_rev(
                active_gen,
                &pl1,
                rev1,
                &[pl1.id.to_string(), pl2.id.to_string()],
                order_rev1,
            )
            .unwrap();
        assert!(!saved_pl);
        let listed: Vec<Uuid> = storage
            .list_playlists()
            .unwrap()
            .into_iter()
            .map(|p| p.id)
            .collect();
        assert_eq!(listed, vec![pl2.id, pl1.id]);

        // Evicted rev must NOT overwrite order with latest_order
        {
            let mut state = storage.playlist_revs.lock().unwrap();
            state.floor = rev1;
            state.latest_order = Some(vec![pl1.id.to_string(), pl2.id.to_string()]);
        }
        let saved_evicted = storage
            .save_playlist_and_order_if_gen_rev(
                active_gen,
                &pl1,
                rev1,
                &[pl1.id.to_string(), pl2.id.to_string()],
                order_rev1,
            )
            .unwrap();
        assert!(!saved_evicted);
        let listed_after: Vec<Uuid> = storage
            .list_playlists()
            .unwrap()
            .into_iter()
            .map(|p| p.id)
            .collect();
        assert_eq!(listed_after, vec![pl2.id, pl1.id]);
    }

    #[test]
    fn unfollow_artist_scopes_by_provider_and_never_fabricates_spotify_pending() {
        let (_temp, storage) = test_storage();
        let active_gen = crate::session_guard::current_account_generation();

        let sp_artist = FollowedArtist {
            id: "sp_1".to_string(),
            provider: ProviderKind::Spotify,
            name: "Same Name".to_string(),
            avatar_url: None,
            header_image_url: None,
            monthly_listeners: None,
            verified: true,
            added_at_ms: 100,
        };
        let dz_artist = FollowedArtist {
            id: "dz_1".to_string(),
            provider: ProviderKind::Deezer,
            name: "Same Name".to_string(),
            avatar_url: None,
            header_image_url: None,
            monthly_listeners: None,
            verified: false,
            added_at_ms: 200,
        };
        storage.follow_artist(&sp_artist).unwrap();
        storage.follow_artist(&dz_artist).unwrap();

        // Scoped unfollow on Deezer must NOT delete Spotify artist with the same name
        let (deleted, targets) = storage
            .unfollow_artist_and_record_pending_if_gen(
                active_gen,
                "dz_1",
                Some(ProviderKind::Deezer),
                Some("Same Name"),
                Some("u1"),
            )
            .unwrap()
            .unwrap();
        assert!(deleted);
        assert_eq!(targets, vec![(ProviderKind::Deezer, "dz_1".to_string())]);
        assert!(
            storage
                .get_followed_artist_by_provider(ProviderKind::Spotify, "sp_1")
                .unwrap()
                .is_some(),
            "Spotify artist with same name must remain followed when unfollowing Deezer"
        );
        assert!(
            storage
                .get_followed_artist_by_provider(ProviderKind::Deezer, "dz_1")
                .unwrap()
                .is_none()
        );

        // Unscoped unfollow of non-existent artist must NOT fabricate a Spotify pending deletion
        let (deleted_missing, targets_missing) = storage
            .unfollow_artist_and_record_pending_if_gen(
                active_gen,
                "missing_id",
                None,
                Some("Nobody"),
                Some("u2"),
            )
            .unwrap()
            .unwrap();
        assert!(!deleted_missing);
        assert!(targets_missing.is_empty());
        assert!(
            storage
                .list_pending_library_imports("u2", 50)
                .unwrap()
                .is_empty()
        );
        assert!(
            storage
                .list_pending_artist_deletions("u2")
                .unwrap()
                .is_empty(),
            "must not fabricate Spotify pending deletion when provider and row are unknown"
        );
    }

    #[test]
    fn library_batch_import_pending_outbox_and_cloud_sync_work() {
        let (_temp, storage) = test_storage();
        let active_gen = crate::session_guard::current_account_generation();

        let mut local_track = track("loc1");
        local_track.provider = ProviderKind::Local;
        local_track.web_url = Url::parse("file:///C:/music/a.mp3").unwrap();

        let t1 = track("t1");
        let t2 = track("t2");
        let t3 = track("t3");

        // Пакетная запись: дедуплицирует t1, ставит не-локальные в pending_library_imports, не ставит Local
        let added = storage
            .like_tracks_batch_if_gen(
                active_gen,
                &[t1.clone(), t2.clone(), t1.clone(), local_track.clone()],
                10_000,
                Some("user-1"),
            )
            .unwrap()
            .unwrap();
        assert_eq!(added, 3);

        let pending = storage.list_pending_library_imports("user-1", 50).unwrap();
        assert_eq!(pending.len(), 2);
        assert_eq!(pending[0].1.id, "t1");
        assert_eq!(pending[1].1.id, "t2");

        // Ручной анлайк t2 удаляет его и из pending_library_imports (нет призрачного возврата)
        storage.unlike_track_if_gen(active_gen, &t2).unwrap();
        let pending_after_unlike = storage.list_pending_library_imports("user-1", 50).unwrap();
        assert_eq!(pending_after_unlike.len(), 1);
        assert_eq!(pending_after_unlike[0].1.id, "t1");

        // Удаление подтверждённого чанка из pending
        let removed = storage
            .remove_pending_library_imports_if_gen(active_gen, "user-1", &[t1.provider_key()])
            .unwrap()
            .unwrap();
        assert_eq!(removed, 1);
        assert!(
            storage
                .list_pending_library_imports("user-1", 50)
                .unwrap()
                .is_empty()
        );

        // Облачная гидратация синхронизирует SQLite (добавляет t3, оставляет t1 и сохраняет Local)
        let synced = storage
            .sync_library_from_cloud_if_gen(active_gen, &[t3.clone(), t1.clone()], 20_000)
            .unwrap()
            .unwrap();
        let synced_ids: Vec<&str> = synced.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(synced_ids, vec!["t3", "t1", "loc1"]);

        // Проверяем, что в SQLite реально сохранились все 3 трека
        let db_ids: Vec<String> = storage
            .library_tracks()
            .unwrap()
            .into_iter()
            .map(|t| t.id)
            .collect();
        assert_eq!(db_ids.len(), 3);
        assert!(db_ids.contains(&"t3".to_string()));
        assert!(db_ids.contains(&"t1".to_string()));
        assert!(db_ids.contains(&"loc1".to_string()));
    }
}
