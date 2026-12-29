use std::{collections::HashMap, sync::Arc};

use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use futures_util::{StreamExt, stream::FuturesUnordered};
use serde::{Deserialize, Serialize};
use url::Url;
use vessel_protocol::model::{PlaybackSource, Playlist, ProviderKind, SearchProvider, TrackRef};

pub use vessel_protocol::protocol::{
    ArtistProfile, CollectionItem, CollectionKind, ExternalLink, ImportedPlaylist, LikedTracksPage,
    SearchPage,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Attribution {
    pub label: String,
    pub url: Url,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaybackResolveOptions {
    pub allow_cache: bool,
}

impl Default for PlaybackResolveOptions {
    fn default() -> Self {
        Self { allow_cache: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchMode {
    Default,
    SongsOnly,
    General,
}

#[async_trait]
pub trait MusicProvider: Send + Sync {
    fn kind(&self) -> ProviderKind;

    fn attribution(&self) -> Attribution;

    async fn search(&self, query: &str, cursor: Option<&str>) -> Result<SearchPage>;

    /// Поиск с явным режимом (например, `SongsOnly` или `General` для YouTube Music в PlaybackResolver).
    async fn search_with_mode(&self, query: &str, mode: SearchMode) -> Result<SearchPage> {
        let _ = mode;
        self.search(query, None).await
    }

    /// Прямой поиск оригинальной записи по международному коду ISRC (поддерживается, например, Deezer).
    async fn track_by_isrc(&self, _isrc: &str) -> Result<Option<TrackRef>> {
        Ok(None)
    }

    /// Прямое получение метаданных одного трека по провайдерскому ID.
    async fn resolve_track_by_id(&self, _track_id: &str) -> Result<Option<TrackRef>> {
        Ok(None)
    }

    /// Прямое получение метаданных одного трека по его публичной ссылке на платформе.
    async fn resolve_track_url(&self, _url: &Url) -> Result<Option<TrackRef>> {
        Ok(None)
    }

    async fn search_collections(
        &self,
        _query: &str,
        _kind: CollectionKind,
    ) -> Result<Vec<CollectionItem>> {
        Ok(Vec::new())
    }

    async fn artist_profile(&self, _artist_id: &str) -> Result<ArtistProfile> {
        bail!("страница артиста не поддерживается этим провайдером")
    }

    async fn artist_all_tracks(&self, _artist_id: &str) -> Result<Vec<TrackRef>> {
        bail!("все треки артиста не поддерживаются этим провайдером")
    }

    async fn import_playlist(&self, url: &Url) -> Result<ImportedPlaylist>;

    async fn related(&self, track: &TrackRef, limit: usize) -> Result<Vec<TrackRef>>;

    async fn personal_wave(&self, _limit: usize) -> Result<Vec<TrackRef>> {
        Ok(Vec::new())
    }

    async fn playback_source(&self, track: &TrackRef) -> Result<PlaybackSource>;

    /// Запрос аудиопотока с опциями (например, `allow_cache: false` для обхода локального кэша).
    async fn playback_source_with_options(
        &self,
        track: &TrackRef,
        options: PlaybackResolveOptions,
    ) -> Result<PlaybackSource> {
        let _ = options;
        self.playback_source(track).await
    }

    /// Источник для скачивания: по умолчанию тот же, что для воспроизведения.
    async fn download_source(&self, track: &TrackRef) -> Result<PlaybackSource> {
        self.playback_source(track).await
    }

    /// `true` у `ServerProvider`: провайдер исполняется на Vessel Server.
    fn is_remote(&self) -> bool {
        false
    }

    /// Импорт лайков (избранных треков) пользователя с этой платформы.
    async fn liked_tracks(&self, profile_url: Option<&str>) -> Result<Vec<TrackRef>> {
        let _ = profile_url;
        Ok(Vec::new())
    }

    /// Постраничный импорт лайков пользователя с поддержкой курсора.
    /// По умолчанию делегирует в `liked_tracks` одним куском.
    async fn liked_tracks_page(
        &self,
        profile_url: Option<&str>,
        cursor: Option<&str>,
    ) -> Result<LikedTracksPage> {
        if cursor.is_some() {
            return Ok(LikedTracksPage::default());
        }
        let tracks = self.liked_tracks(profile_url).await?;
        Ok(LikedTracksPage {
            tracks,
            next_cursor: None,
        })
    }
}

#[derive(Default)]
pub struct ProviderRegistry {
    providers: HashMap<ProviderKind, Arc<dyn MusicProvider>>,
}

impl ProviderRegistry {
    pub fn register<P>(&mut self, provider: P)
    where
        P: MusicProvider + 'static,
    {
        self.providers.insert(provider.kind(), Arc::new(provider));
    }

    pub fn register_arc(&mut self, provider: Arc<dyn MusicProvider>) {
        self.providers.insert(provider.kind(), provider);
    }

    pub fn get(&self, kind: ProviderKind) -> Option<Arc<dyn MusicProvider>> {
        self.providers.get(&kind).cloned()
    }

    pub fn remove(&mut self, kind: ProviderKind) -> Option<Arc<dyn MusicProvider>> {
        self.providers.remove(&kind)
    }

    pub fn kinds(&self) -> impl Iterator<Item = ProviderKind> + '_ {
        self.providers.keys().copied()
    }

    pub fn is_empty(&self) -> bool {
        self.providers.is_empty()
    }

    pub async fn search_all(&self, query: &str) -> Vec<(ProviderKind, Result<SearchPage>)> {
        self.search(query, SearchProvider::All).await
    }

    pub async fn search(
        &self,
        query: &str,
        selection: SearchProvider,
    ) -> Vec<(ProviderKind, Result<SearchPage>)> {
        let mut pending = FuturesUnordered::new();
        for provider in self.providers.values().filter(|provider| {
            if !provider.kind().descriptor().supports_catalog_search {
                return false;
            }
            selection
                .provider()
                .is_none_or(|kind| kind == provider.kind())
        }) {
            let query = query.to_string();
            pending.push(async move {
                let kind = provider.kind();
                (kind, provider.search(&query, None).await)
            });
        }
        let mut pages = Vec::with_capacity(self.providers.len());
        while let Some(page) = pending.next().await {
            pages.push(page);
        }
        pages.sort_by_key(|(kind, _)| kind.descriptor().sort_order);
        pages
    }

    pub async fn import_url(&self, url: &Url, now_ms: i64) -> Result<Playlist> {
        let kind = ProviderKind::from_url(url.as_str())
            .context("ссылка не относится к поддерживаемым музыкальным платформам")?;
        let provider = self
            .get(kind)
            .with_context(|| format!("провайдер {} не настроен", kind.label()))?;
        let imported = provider.import_playlist(url).await?;
        let mut playlist = Playlist::new(imported.title, now_ms);
        playlist.description = imported.description;
        playlist.source_url = Some(imported.source_url);
        playlist.cover_url = imported.cover_url;
        playlist.artist_name = imported
            .author
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        playlist.author_url = imported.author_url;
        playlist.is_album = imported.is_album
            || (!vessel_protocol::model::is_private_external_playlist_url(url)
                && url
                    .path_segments()
                    .is_some_and(|mut segs| segs.any(|s| s.eq_ignore_ascii_case("album"))));
        playlist.is_public = !playlist.is_album
            && vessel_protocol::model::is_shareable_external_playlist_url(url);

        for track in imported.tracks {
            playlist.push_unique(track);
        }
        if playlist.tracks.is_empty() {
            bail!("в плейлисте не найдено доступных треков");
        }
        Ok(playlist)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vessel_protocol::model::{PlaybackCapability, TrackOrigin};

    struct FakeProvider {
        kind: ProviderKind,
        tracks: Vec<TrackRef>,
    }

    #[async_trait]
    impl MusicProvider for FakeProvider {
        fn kind(&self) -> ProviderKind {
            self.kind
        }

        fn attribution(&self) -> Attribution {
            Attribution {
                label: self.kind.label().to_string(),
                url: Url::parse("https://example.com").unwrap(),
            }
        }

        async fn search(&self, _query: &str, _cursor: Option<&str>) -> Result<SearchPage> {
            Ok(SearchPage {
                tracks: self.tracks.clone(),
                next_cursor: None,
            })
        }

        async fn import_playlist(&self, url: &Url) -> Result<ImportedPlaylist> {
            Ok(ImportedPlaylist {
                title: "Импорт".to_string(),
                description: String::new(),
                source_url: url.clone(),
                cover_url: None,
                tracks: self.tracks.clone(),
                author: None,
                author_url: None,
                is_album: false,
            })
        }

        async fn related(&self, _track: &TrackRef, _limit: usize) -> Result<Vec<TrackRef>> {
            Ok(self.tracks.clone())
        }

        async fn playback_source(&self, _track: &TrackRef) -> Result<PlaybackSource> {
            bail!("не нужен в этом тесте")
        }
    }

    fn track(provider: ProviderKind, id: &str) -> TrackRef {
        TrackRef {
            provider,
            id: id.to_string(),
            title: "Один трек".to_string(),
            artists: vec!["Артист".to_string()],
            duration_ms: Some(1_000),
            artwork_url: None,
            web_url: Url::parse("https://example.com/track").unwrap(),
            capability: PlaybackCapability::Full,
            genres: Vec::new(),
            explicit: false,
            drm: false,
            isrc: None,
            origin: TrackOrigin::Original,
            album_url: None,
            album_title: None,
            artist_ids: Vec::new(),
            play_count: None,
        }
    }

    #[tokio::test]
    async fn import_removes_cross_provider_duplicates() {
        let mut registry = ProviderRegistry::default();
        registry.register(FakeProvider {
            kind: ProviderKind::Deezer,
            tracks: vec![
                track(ProviderKind::Deezer, "1"),
                track(ProviderKind::SoundCloud, "2"),
            ],
        });
        let playlist = registry
            .import_url(&Url::parse("https://deezer.com/playlist/1").unwrap(), 42)
            .await
            .unwrap();
        assert_eq!(playlist.tracks.len(), 1);
        assert_eq!(playlist.created_at_ms, 42);
    }

    #[tokio::test]
    async fn search_results_have_stable_provider_order() {
        let mut registry = ProviderRegistry::default();
        registry.register(FakeProvider {
            kind: ProviderKind::Deezer,
            tracks: vec![track(ProviderKind::Deezer, "1")],
        });
        registry.register(FakeProvider {
            kind: ProviderKind::SoundCloud,
            tracks: vec![track(ProviderKind::SoundCloud, "2")],
        });
        let results = registry.search_all("трек").await;
        assert_eq!(results[0].0, ProviderKind::SoundCloud);
        assert_eq!(results[1].0, ProviderKind::Deezer);
    }

    #[tokio::test]
    async fn provider_without_personal_radio_returns_empty_batch() {
        let provider = FakeProvider {
            kind: ProviderKind::SoundCloud,
            tracks: Vec::new(),
        };
        assert!(provider.personal_wave(40).await.unwrap().is_empty());
    }
}
