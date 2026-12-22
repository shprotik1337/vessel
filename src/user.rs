use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use chrono::Utc;

use crate::storage::Storage;

// ---------------------------------------------------------------------------
// Profile
// ---------------------------------------------------------------------------

pub const FORMAT_VERSION: u32 = vessel_protocol::ipc::USER_PROFILE_FORMAT_VERSION;
pub use vessel_protocol::ipc::{AccountState, UserProfile};

// ---------------------------------------------------------------------------
// User — a single user directory with profile + storage
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct User {
    pub dir: PathBuf,
    pub profile: UserProfile,
    pub storage: Storage,
}

impl User {
    pub fn open(dir: PathBuf, profile: UserProfile, history_limit: usize) -> Result<Self> {
        let db_path = dir.join("library.sqlite3");
        let mut storage = Storage::new(db_path);
        storage.initialize()?;
        storage.set_history_limit(history_limit);
        Ok(Self {
            dir,
            profile,
            storage,
        })
    }

    pub fn save_profile(&self) -> Result<()> {
        use std::io::Write;

        let json = serde_json::to_string_pretty(&self.profile)
            .context("Не удалось сериализовать профиль")?;
        let path = self.profile_path();
        ensure_not_symlink(&path)?;
        let tmp_path = self
            .dir
            .join(format!("profile.json.tmp-{}", uuid::Uuid::new_v4().simple()));
        let mut tmp_file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)
            .with_context(|| format!("Не удалось создать временный {}", tmp_path.display()))?;
        if let Err(err) = tmp_file
            .write_all(json.as_bytes())
            .and_then(|_| tmp_file.sync_all())
        {
            let _ = fs::remove_file(&tmp_path);
            return Err(err).with_context(|| format!("Не удалось записать {}", tmp_path.display()));
        }
        drop(tmp_file);
        if let Err(err) = crate::fs_util::replace_file_atomic(&tmp_path, &path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(err).with_context(|| format!("Не удалось сохранить {}", path.display()));
        }
        Ok(())
    }

    pub fn backup(&self) -> Result<PathBuf> {
        let backups_dir = self.dir.join("backups");
        fs::create_dir_all(&backups_dir)
            .with_context(|| format!("Не удалось создать {}", backups_dir.display()))?;
        let timestamp = Utc::now().format("%Y%m%d_%H%M%S");
        let unique = &uuid::Uuid::new_v4().simple().to_string()[..8];
        let backup_path = backups_dir.join(format!("library_{timestamp}_{unique}.sqlite3"));
        self.storage
            .vacuum_into(&backup_path)
            .with_context(|| format!("Не удалось создать backup {}", backup_path.display()))?;
        Ok(backup_path)
    }

    pub fn profile_path(&self) -> PathBuf {
        self.dir.join("profile.json")
    }

    pub fn data_dir(&self) -> PathBuf {
        self.dir.join("data")
    }
}

// ---------------------------------------------------------------------------
// UserManager — discovers, creates and manages users
// ---------------------------------------------------------------------------

pub struct UserManager {
    users_dir: PathBuf,
    active_user: User,
    history_limit: usize,
}

impl UserManager {
    /// Инициализирует Users/ и создаёт/открывает пользователя.
    /// Если `migrate_from` передан и старой БД не было — копирует её в нового пользователя.
    pub fn open(
        users_dir: PathBuf,
        history_limit: usize,
        migrate_from: Option<PathBuf>,
    ) -> Result<Self> {
        fs::create_dir_all(&users_dir)
            .with_context(|| format!("Не удалось создать {}", users_dir.display()))?;

        let known = Self::discover(&users_dir)?;
        if let Some(user_dir) = known.first() {
            let profile = Self::load_profile(user_dir)?;
            let user = User::open(user_dir.clone(), profile, history_limit)?;
            return Ok(Self {
                users_dir,
                active_user: user,
                history_limit,
            });
        }

        let dir = users_dir.join("default");
        fs::create_dir_all(&dir)?;
        let profile = UserProfile::new("Default");
        // Если есть старая БД на миграцию — создаём консистентный снимок через VACUUM INTO
        // (включает нечекпоинченные данные из -wal/-shm), с фолбэком на копирование всех WAL-файлов.
        if let Some(old_db) = migrate_from {
            if fs::symlink_metadata(&old_db)
                .is_ok_and(|meta| !meta.file_type().is_symlink() && meta.is_file())
            {
                let target_db = dir.join("library.sqlite3");
                let vacuum_ok = rusqlite::Connection::open_with_flags(
                    &old_db,
                    rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
                )
                .or_else(|_| {
                    rusqlite::Connection::open_with_flags(
                        &old_db,
                        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
                    )
                })
                .and_then(|conn| {
                    conn.execute("VACUUM INTO ?1", rusqlite::params![target_db.to_string_lossy().as_ref()])
                })
                .is_ok();
                if !vacuum_ok {
                    let _ = fs::remove_file(&target_db);
                    fs::copy(&old_db, &target_db)
                        .context("Не удалось скопировать существующую БД")?;
                    for suffix in ["-wal", "-shm"] {
                        let mut src_extra = old_db.as_os_str().to_os_string();
                        src_extra.push(suffix);
                        let src_extra = PathBuf::from(src_extra);
                        if fs::symlink_metadata(&src_extra)
                            .is_ok_and(|m| !m.file_type().is_symlink() && m.is_file())
                        {
                            let mut dst_extra = target_db.as_os_str().to_os_string();
                            dst_extra.push(suffix);
                            fs::copy(&src_extra, PathBuf::from(dst_extra))
                                .with_context(|| format!("Не удалось скопировать {suffix} БД"))?;
                        }
                    }
                }
            }
        }
        let user = User::open(dir.clone(), profile, history_limit)?;
        user.save_profile()?;
        Ok(Self {
            users_dir,
            active_user: user,
            history_limit,
        })
    }

    pub fn discover(users_dir: &Path) -> Result<Vec<PathBuf>> {
        ensure_not_symlink(users_dir)?;
        let mut dirs = Vec::new();
        let entries = fs::read_dir(users_dir)
            .with_context(|| format!("Не удалось прочитать {}", users_dir.display()))?;
        for entry in entries {
            let entry = entry?;
            let ft = entry.file_type()?;
            if ft.is_symlink() || !ft.is_dir() {
                continue;
            }
            let Some(folder_name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            if !is_single_normal_segment(&folder_name) {
                continue;
            }
            let path = entry.path();
            let profile_path = path.join("profile.json");
            if fs::symlink_metadata(&profile_path)
                .is_ok_and(|meta| !meta.file_type().is_symlink() && meta.is_file())
            {
                dirs.push(path);
            }
        }
        dirs.sort_by_key(|p| {
            std::cmp::Reverse(
                fs::metadata(p.join("profile.json"))
                    .and_then(|m| m.modified())
                    .ok(),
            )
        });
        Ok(dirs)
    }

    pub fn load_profile(user_dir: &Path) -> Result<UserProfile> {
        const MAX_PROFILE_BYTES: u64 = 256 * 1024;
        let path = user_dir.join("profile.json");
        let meta = fs::symlink_metadata(&path)
            .with_context(|| format!("Не удалось проверить {}", path.display()))?;
        if meta.file_type().is_symlink() || !meta.is_file() {
            anyhow::bail!("profile.json должен быть обычным файлом");
        }
        if meta.len() > MAX_PROFILE_BYTES {
            anyhow::bail!("profile.json превышает допустимый размер (256 КиБ)");
        }
        let source = fs::read_to_string(&path)
            .with_context(|| format!("Не удалось прочитать {}", path.display()))?;
        let profile: UserProfile =
            serde_json::from_str(&source).context("Не удалось разобрать profile.json")?;
        Ok(profile)
    }

    pub fn create_user(&mut self, name: &str) -> Result<&User> {
        ensure_not_symlink(&self.users_dir)?;
        let name = name.trim();
        if name.is_empty() {
            anyhow::bail!("Имя пользователя не может быть пустым");
        }
        let dir = self.users_dir.join(safe_folder_name(name));
        ensure_not_symlink(&dir)?;
        if dir.exists() {
            anyhow::bail!("Пользователь «{name}» уже существует");
        }
        fs::create_dir_all(&dir)?;
        let profile = UserProfile::new(name);
        let user = User::open(dir, profile, self.history_limit)?;
        user.save_profile()?;
        self.active_user = user;
        Ok(&self.active_user)
    }

    pub fn switch_user(&mut self, name: &str) -> Result<&User> {
        let name = name.trim();
        let dir = self.resolve_user_dir(name)?;
        let profile = Self::load_profile(&dir)?;
        self.active_user = User::open(dir, profile, self.history_limit)?;
        Ok(&self.active_user)
    }

    /// Есть ли пользователь с таким именем (по display_name или имени папки).
    pub fn user_exists(&self, name: &str) -> bool {
        self.resolve_user_dir(name.trim()).is_ok()
    }

    /// Количество локальных пользователей.
    pub fn count(&self) -> usize {
        self.known_users().map(|users| users.len()).unwrap_or(0)
    }

    /// Удаляет пользователя по имени (display_name или имени папки).
    /// Нельзя удалить активного пользователя.
    pub fn delete_user(&mut self, name: &str) -> Result<()> {
        ensure_not_symlink(&self.users_dir)?;
        let name = name.trim();
        let dir = self.resolve_user_dir(name)?;
        ensure_not_symlink(&dir)?;
        let canonical_users_dir = fs::canonicalize(&self.users_dir)
            .context("не удалось канонизировать каталог пользователей")?;
        let canonical_active = fs::canonicalize(&self.active_user.dir)
            .context("не удалось канонизировать каталог активного пользователя")?;
        let canonical_dir = fs::canonicalize(&dir)
            .with_context(|| format!("не удалось канонизировать {}", dir.display()))?;
        if canonical_dir.parent() != Some(canonical_users_dir.as_path()) {
            anyhow::bail!("каталог пользователя выходит за пределы каталога пользователей");
        }
        if self
            .active_user
            .profile
            .display_name
            .eq_ignore_ascii_case(name)
            || self.active_user.dir == dir
            || canonical_dir == canonical_active
        {
            anyhow::bail!("Нельзя удалить активного пользователя");
        }
        let profile_path = canonical_dir.join("profile.json");
        if fs::symlink_metadata(&profile_path)
            .is_ok_and(|m| !m.file_type().is_symlink() && m.is_file())
        {
            fs::remove_dir_all(&canonical_dir)
                .with_context(|| format!("Не удалось удалить {}", canonical_dir.display()))?;
        }
        Ok(())
    }

    /// Находит папку пользователя по имени (display_name) или по имени папки.
    fn resolve_user_dir(&self, name: &str) -> Result<PathBuf> {
        ensure_not_symlink(&self.users_dir)?;
        // 1. папка по имени пользователя напрямую (например "default") — строго один Normal-сегмент внутри users_dir
        if is_single_normal_segment(name) {
            let direct = self.users_dir.join(name);
            if is_safe_existing_user_dir(&direct)? {
                return Ok(direct);
            }
        }
        // 2. папка по safe-имени (например display_name "Default User" > "Default_User")
        let safe_name = safe_folder_name(name);
        if is_single_normal_segment(&safe_name) {
            let safe = self.users_dir.join(&safe_name);
            if is_safe_existing_user_dir(&safe)? {
                return Ok(safe);
            }
        }
        // 3. папка, чей profile.display_name совпадает с именем
        for dir in Self::discover(&self.users_dir)? {
            ensure_not_symlink(&dir)?;
            if let Ok(profile) = Self::load_profile(&dir) {
                if profile.display_name.eq_ignore_ascii_case(name) {
                    return Ok(dir);
                }
            }
        }
        anyhow::bail!("Пользователь «{name}» не найден")
    }

    pub fn active_user(&self) -> &User {
        &self.active_user
    }

    pub fn active_user_mut(&mut self) -> &mut User {
        &mut self.active_user
    }

    pub fn users_dir(&self) -> &Path {
        &self.users_dir
    }

    pub fn known_users(&self) -> Result<Vec<UserProfile>> {
        let dirs = Self::discover(&self.users_dir)?;
        let mut profiles = Vec::new();
        for dir in dirs {
            match Self::load_profile(&dir) {
                Ok(p) => profiles.push(p),
                Err(e) => crate::dlog!("[vessel] повреждённый профиль в {:?}: {e}", dir),
            }
        }
        Ok(profiles)
    }

    pub fn storage(&self) -> &Storage {
        &self.active_user.storage
    }

    pub fn storage_mut(&mut self) -> &mut Storage {
        &mut self.active_user.storage
    }

    pub fn prune_history(&self, limit: usize) -> Result<usize> {
        self.active_user.storage.prune_history(limit)
    }

    /// Экспорт пользователя: копирует папку в destination (запрещены UNC, симлинки и рекурсия в самого себя).
    pub fn export_user(&self, destination: &Path) -> Result<PathBuf> {
        ensure_safe_local_dir(destination)?;
        let canonical_active = fs::canonicalize(&self.active_user.dir)
            .context("не удалось канонизировать каталог активного пользователя")?;
        let canonical_dest_root = fs::canonicalize(destination)
            .context("не удалось канонизировать целевую директорию экспорта")?;
        if canonical_dest_root.starts_with(&canonical_active) {
            anyhow::bail!("нельзя экспортировать профиль внутрь папки самого пользователя");
        }
        let dest = destination.join(safe_folder_name(&self.active_user.profile.display_name));
        ensure_not_symlink(&dest)?;
        match fs::create_dir(&dest) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                anyhow::bail!("{} уже существует, экспорт отменён", dest.display());
            }
            Err(err) => {
                return Err(err).with_context(|| {
                    format!("не удалось создать каталог экспорта {}", dest.display())
                });
            }
        }
        let mut copied_bytes = 0u64;
        let mut copied_files = 0usize;
        if let Err(err) = copy_dir_bounded(
            &self.active_user.dir,
            &dest,
            0,
            &mut copied_bytes,
            &mut copied_files,
            true,
        )
            .and_then(|_| {
                self.active_user
                    .storage
                    .vacuum_into(&dest.join("library.sqlite3"))
                    .with_context(|| {
                        format!(
                            "не удалось создать консистентный снимок БД {}",
                            dest.join("library.sqlite3").display()
                        )
                    })
            })
        {
            let _ = fs::remove_dir_all(&dest);
            return Err(err);
        }
        Ok(dest)
    }

    /// Импорт пользователя: копирует папку из source в users_dir (запрещены UNC и симлинки).
    pub fn import_user(&mut self, source: &Path) -> Result<&User> {
        ensure_not_symlink(&self.users_dir)?;
        ensure_safe_local_dir(source)?;
        let source_profile = source.join("profile.json");
        let profile_meta = fs::symlink_metadata(&source_profile)
            .map_err(|_| anyhow::anyhow!("Нет profile.json — не пользовательская папка"))?;
        if profile_meta.file_type().is_symlink() || !profile_meta.is_file() {
            anyhow::bail!("profile.json должен быть обычным файлом (символические ссылки запрещены)");
        }
        let profile = Self::load_profile(source)?;
        let canonical_source = fs::canonicalize(source)
            .context("не удалось канонизировать исходный каталог импорта")?;
        let canonical_users_dir = fs::canonicalize(&self.users_dir)
            .context("не удалось канонизировать каталог профилей")?;
        if canonical_users_dir.starts_with(&canonical_source) {
            anyhow::bail!("нельзя импортировать каталог, содержащий папку профилей Vessel");
        }
        let dest = self.users_dir.join(safe_folder_name(&profile.display_name));
        ensure_not_symlink(&dest)?;
        match fs::create_dir(&dest) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                anyhow::bail!(
                    "Пользователь «{}» уже существует, импорт отменён",
                    profile.display_name
                );
            }
            Err(err) => {
                return Err(err).with_context(|| {
                    format!("Не удалось создать папку профиля {}", dest.display())
                });
            }
        }
        if let Err(err) = copy_dir(source, &dest) {
            let _ = fs::remove_dir_all(&dest);
            return Err(err);
        }
        let opened = Self::load_profile(&dest)
            .and_then(|profile| User::open(dest.clone(), profile, self.history_limit));
        match opened {
            Ok(user) => {
                self.active_user = user;
                Ok(&self.active_user)
            }
            Err(err) => {
                let _ = fs::remove_dir_all(&dest);
                Err(err)
            }
        }
    }
}

fn is_single_normal_segment(name: &str) -> bool {
    if name.is_empty()
        || name != name.trim()
        || name.ends_with('.')
        || name.contains(['/', '\\', '\0', ':'])
        || name.chars().any(|c| c.is_control())
        || crate::fs_util::is_windows_reserved_device_name(name)
    {
        return false;
    }
    let mut components = Path::new(name).components();
    matches!(
        (components.next(), components.next()),
        (Some(std::path::Component::Normal(_)), None)
    )
}

fn ensure_not_symlink(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                anyhow::bail!("символические ссылки в каталоге пользователей запрещены");
            }
            Ok(())
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err.into()),
    }
}

fn is_safe_existing_user_dir(dir: &Path) -> Result<bool> {
    let meta = match fs::symlink_metadata(dir) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(err) => return Err(err.into()),
    };
    if meta.file_type().is_symlink() {
        anyhow::bail!("символические ссылки в каталоге пользователей запрещены");
    }
    if !meta.is_dir() {
        return Ok(false);
    }
    let profile_path = dir.join("profile.json");
    Ok(fs::symlink_metadata(&profile_path)
        .is_ok_and(|m| !m.file_type().is_symlink() && m.is_file()))
}

fn ensure_safe_local_dir(path: &Path) -> Result<()> {
    let raw = path.to_string_lossy();
    if raw.starts_with(r"\\")
        || raw.starts_with("//")
        || raw.starts_with(r"\/")
        || raw.starts_with(r"/\")
    {
        anyhow::bail!("UNC и сетевые пути запрещены");
    }
    for component in path.components() {
        if let std::path::Component::Prefix(prefix) = component {
            if matches!(
                prefix.kind(),
                std::path::Prefix::UNC(..)
                    | std::path::Prefix::VerbatimUNC(..)
                    | std::path::Prefix::DeviceNS(..)
            ) {
                anyhow::bail!("UNC и сетевые пути запрещены");
            }
        }
    }
    let meta = fs::symlink_metadata(path)
        .map_err(|_| anyhow::anyhow!("указанная директория не существует"))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        anyhow::bail!("символические ссылки и файлы не допускаются");
    }
    Ok(())
}

fn safe_folder_name(name: &str) -> String {
    let mut sanitized: String = name
        .chars()
        .filter(|c| !c.is_control())
        .map(|ch| match ch {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            _ => ch,
        })
        .collect();
    loop {
        let trimmed = sanitized.trim().trim_matches('.').to_string();
        if trimmed.len() == sanitized.len() {
            break;
        }
        sanitized = trimmed;
    }
    if !is_single_normal_segment(&sanitized)
        || crate::fs_util::is_windows_reserved_device_name(&sanitized)
    {
        "user".to_string()
    } else {
        sanitized
    }
}

const MAX_COPY_DEPTH: usize = 16;
const MAX_COPY_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
const MAX_COPY_FILES: usize = 512;

fn copy_dir(src: &Path, dst: &Path) -> Result<()> {
    let mut copied_bytes = 0u64;
    let mut copied_files = 0usize;
    copy_dir_bounded(src, dst, 0, &mut copied_bytes, &mut copied_files, false)
}

fn copy_dir_bounded(
    src: &Path,
    dst: &Path,
    depth: usize,
    copied_bytes: &mut u64,
    copied_files: &mut usize,
    skip_root_sqlite: bool,
) -> Result<()> {
    if depth > MAX_COPY_DEPTH {
        anyhow::bail!("превышена максимальная глубина каталогов при копировании профиля");
    }
    let src_meta = fs::symlink_metadata(src)?;
    if src_meta.file_type().is_symlink() {
        anyhow::bail!("символические ссылки запрещены при копировании профиля");
    }
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        if skip_root_sqlite && depth == 0 {
            let name_lower = name.to_string_lossy().to_ascii_lowercase();
            if matches!(
                name_lower.as_str(),
                "library.sqlite3" | "library.sqlite3-wal" | "library.sqlite3-shm"
            ) {
                continue;
            }
        }
        let src_path = entry.path();
        let meta = fs::symlink_metadata(&src_path)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        let dst_path = dst.join(&name);
        if meta.is_dir() {
            copy_dir_bounded(&src_path, &dst_path, depth + 1, copied_bytes, copied_files, false)?;
        } else if meta.is_file() {
            *copied_files = copied_files.saturating_add(1);
            if *copied_files > MAX_COPY_FILES {
                anyhow::bail!("превышено максимальное число файлов в профиле ({MAX_COPY_FILES})");
            }
            *copied_bytes = copied_bytes.saturating_add(meta.len());
            if *copied_bytes > MAX_COPY_TOTAL_BYTES {
                anyhow::bail!("превышен максимальный размер копируемого профиля (512 МиБ)");
            }
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn users_dir(temp: &tempfile::TempDir) -> PathBuf {
        temp.path().join("data").join("Users")
    }

    #[test]
    fn default_user_is_created_automatically() {
        let temp = tempfile::tempdir().unwrap();
        let manager = UserManager::open(users_dir(&temp), 1000, None).unwrap();
        let user = manager.active_user();
        assert!(user.profile_path().exists());
        assert_eq!(user.profile.display_name, "Default");
        assert_eq!(user.profile.format_version, FORMAT_VERSION);
    }

    #[test]
    fn existing_user_is_reopened() {
        let temp = tempfile::tempdir().unwrap();
        let dir = users_dir(&temp);
        let manager = UserManager::open(dir.clone(), 1000, None).unwrap();
        let user_id = manager.active_user().profile.id;
        drop(manager);

        let manager = UserManager::open(dir, 1000, None).unwrap();
        assert_eq!(manager.active_user().profile.id, user_id);
    }

    #[test]
    fn create_and_switch_user() {
        let temp = tempfile::tempdir().unwrap();
        let dir = users_dir(&temp);
        let mut manager = UserManager::open(dir, 1000, None).unwrap();
        let _ = manager.create_user("user_001").unwrap();
        assert_eq!(manager.active_user().profile.display_name, "user_001");
        let _ = manager.switch_user("default").unwrap();
        assert_eq!(manager.active_user().profile.display_name, "Default");
    }

    #[test]
    fn known_users_returns_all() {
        let temp = tempfile::tempdir().unwrap();
        let dir = users_dir(&temp);
        let mut manager = UserManager::open(dir, 1000, None).unwrap();
        let _ = manager.create_user("user_001").unwrap();
        let _ = manager.create_user("user_002").unwrap();
        let profiles = manager.known_users().unwrap();
        let names: Vec<&str> = profiles.iter().map(|p| p.display_name.as_str()).collect();
        assert!(names.contains(&"Default"));
        assert!(names.contains(&"user_001"));
        assert!(names.contains(&"user_002"));
    }

    #[test]
    fn backup_creates_sqlite_file() {
        let temp = tempfile::tempdir().unwrap();
        let dir = users_dir(&temp);
        let manager = UserManager::open(dir, 1000, None).unwrap();
        let backup = manager.active_user().backup().unwrap();
        assert!(backup.exists());
        assert_eq!(backup.extension().unwrap_or_default(), "sqlite3");
        assert!(
            backup
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("library_")
        );
    }

    #[test]
    fn delete_user_removes_other_users_but_not_active() {
        let temp = tempfile::tempdir().unwrap();
        let dir = users_dir(&temp);
        let mut manager = UserManager::open(dir, 1000, None).unwrap();
        let _ = manager.create_user("user_001").unwrap();
        let _ = manager.switch_user("default").unwrap();

        // нельзя удалить активного
        assert!(manager.delete_user("default").is_err());

        // можно удалить другого
        manager.delete_user("user_001").unwrap();
        let names: Vec<String> = manager
            .known_users()
            .unwrap()
            .into_iter()
            .map(|p| p.display_name)
            .collect();
        assert!(!names.contains(&"user_001".to_string()));
        assert!(names.contains(&"Default".to_string()));
    }

    #[test]
    fn export_import_roundtrip() {
        let temp = tempfile::tempdir().unwrap();
        let mut manager = UserManager::open(users_dir(&temp).join("a"), 1000, None).unwrap();
        let _ = manager.create_user("user_001").unwrap();
        let export_dir = temp.path().join("export");
        std::fs::create_dir_all(&export_dir).unwrap();
        let exported = manager.export_user(&export_dir).unwrap();
        assert!(exported.join("profile.json").exists());
        assert!(exported.join("library.sqlite3").exists());

        let mut manager2 = UserManager::open(users_dir(&temp).join("b"), 1000, None).unwrap();
        let _ = manager2.import_user(&exported).unwrap();
        let profiles = manager2.known_users().unwrap();
        let names: Vec<&str> = profiles.iter().map(|p| p.display_name.as_str()).collect();
        assert!(names.contains(&"user_001"));
    }

    #[test]
    fn switch_resolves_default_user_with_lowercase_folder() {
        let temp = tempfile::tempdir().unwrap();
        let mut manager = UserManager::open(users_dir(&temp), 1000, None).unwrap();
        let _ = manager.create_user("Default User").unwrap();
        // папка хранится под safe-именем, а switch ищет и по display_name
        let _ = manager.switch_user("Default").unwrap();
        assert_eq!(manager.active_user().profile.display_name, "Default");
        let _ = manager.switch_user("Default User").unwrap();
        assert_eq!(manager.active_user().profile.display_name, "Default User");
    }

    #[test]
    fn unsafe_names_are_sanitized_into_folder_names() {
        assert_eq!(safe_folder_name("a/b\\c:d"), "a_b_c_d");
        assert_eq!(safe_folder_name("  spaced  "), "spaced");
        assert_eq!(safe_folder_name("..."), "user");
        assert_eq!(safe_folder_name("Default"), "Default");
    }

    #[test]
    fn drive_relative_and_traversal_user_names_are_rejected() {
        assert!(!is_single_normal_segment("C:evil"));
        assert!(!is_single_normal_segment("C:\\evil"));
        assert!(!is_single_normal_segment("..\\evil"));
        assert!(!is_single_normal_segment("../evil"));
        assert!(!is_single_normal_segment("."));
        assert!(!is_single_normal_segment(".."));
        assert!(!is_single_normal_segment(""));
        assert!(!is_single_normal_segment("a/b"));
        assert!(is_single_normal_segment("default"));

        let temp = tempfile::tempdir().unwrap();
        let manager = UserManager::open(users_dir(&temp), 1000, None).unwrap();
        assert!(manager.resolve_user_dir("C:evil").is_err());
        assert!(manager.resolve_user_dir("../default").is_err());
        assert!(manager.resolve_user_dir("..\\default").is_err());
    }

    #[test]
    fn h7_windows_path_traversal_and_active_user_dot_deletion_are_blocked() {
        // Fixed-point dot/whitespace stripping
        assert_ne!(safe_folder_name(". .. ."), "..");
        assert_eq!(safe_folder_name(". .. ."), "user");
        assert_eq!(safe_folder_name("foo. ."), "foo");
        assert_eq!(safe_folder_name("CON"), "user");
        assert_eq!(safe_folder_name("NUL.txt"), "user");
        assert_eq!(safe_folder_name("COM1"), "user");

        // Segment validation rejects trailing dots, spaces, and reserved device names
        assert!(!is_single_normal_segment("default."));
        assert!(!is_single_normal_segment("default "));
        assert!(!is_single_normal_segment(" default"));
        assert!(!is_single_normal_segment("CON"));
        assert!(!is_single_normal_segment("lpt1.json"));

        // Mixed UNC slashes rejected
        assert!(ensure_safe_local_dir(Path::new(r"\/evil/share")).is_err());
        assert!(ensure_safe_local_dir(Path::new(r"/\evil/share")).is_err());

        // Active user cannot be deleted via trailing dot ("default.")
        let temp = tempfile::tempdir().unwrap();
        let mut manager = UserManager::open(users_dir(&temp), 1000, None).unwrap();
        assert!(manager.delete_user("default.").is_err());
        assert!(manager.delete_user("default ").is_err());
        assert!(manager.active_user().profile_path().exists());

        // Export inside active user's own directory is blocked
        let inside = manager.active_user().dir.join("backups");
        fs::create_dir_all(&inside).unwrap();
        assert!(manager.export_user(&inside).is_err());
    }

    #[test]
    fn c1_migrate_preserves_wal_and_discover_picks_newest_profile() {
        let temp = tempfile::tempdir().unwrap();
        let legacy_dir = temp.path().join("legacy");
        fs::create_dir_all(&legacy_dir).unwrap();
        let legacy_db = legacy_dir.join("library.sqlite3");

        // Создаём WAL-базу с незачекпоинченной записью (остаётся в -wal при открытом соединении).
        let conn = rusqlite::Connection::open(&legacy_db).unwrap();
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA wal_autocheckpoint = 0;
             CREATE TABLE kv (k TEXT PRIMARY KEY, v TEXT NOT NULL);
             INSERT INTO kv (k, v) VALUES ('wal_key', 'wal_value');",
        )
        .unwrap();

        let migrated_users_dir = temp.path().join("migrated_users");
        let migrated_mgr =
            UserManager::open(migrated_users_dir.clone(), 1000, Some(legacy_db)).unwrap();
        let migrated_db = migrated_mgr.active_user().dir.join("library.sqlite3");
        drop(migrated_mgr);
        drop(conn);

        let migrated_conn = rusqlite::Connection::open(&migrated_db).unwrap();
        let val: String = migrated_conn
            .query_row("SELECT v FROM kv WHERE k = 'wal_key'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(val, "wal_value");

        // Проверяем, что при открытии без preferred_user выбирается самый свежий профиль (mtime desc).
        let udir = users_dir(&temp);
        let mut manager = UserManager::open(udir.clone(), 1000, None).unwrap();
        let _ = manager.create_user("newer_profile").unwrap();
        let newer_id = manager.active_user().profile.id;
        // Обновляем profile.json у newer_profile позже Default, чтобы гарантировать разный mtime.
        std::thread::sleep(std::time::Duration::from_millis(30));
        let newer_profile_path = manager.active_user().profile_path();
        let raw = fs::read(&newer_profile_path).unwrap();
        fs::write(&newer_profile_path, raw).unwrap();
        drop(manager);

        let reopened = UserManager::open(udir, 1000, None).unwrap();
        assert_eq!(reopened.active_user().profile.id, newer_id);
    }
}
