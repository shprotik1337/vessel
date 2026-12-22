use anyhow::Result;
use async_trait::async_trait;
use url::Url;

use crate::{
    model::{PlaybackSource, ProviderKind, TrackRef},
    provider::{
        ArtistProfile, CollectionItem, CollectionKind, ImportedPlaylist, MusicProvider,
        PlaybackResolveOptions, SearchPage,
    },
    remote::ServerClient,
};

fn provider_site(kind: ProviderKind) -> Url {
    Url::parse(kind.descriptor().site_url).expect("статический URL правильный")
}

/// Провайдер, делегирующий MusicProvider на Vessel Server.
#[derive(Clone, Debug)]
pub struct ServerProvider {
    kind: ProviderKind,
    client: ServerClient,
    preferred_source: Option<String>,
}

impl ServerProvider {
    pub fn new(kind: ProviderKind, client: ServerClient) -> Self {
        Self {
            kind,
            client,
            preferred_source: None,
        }
    }

    pub fn with_preferred_source(
        kind: ProviderKind,
        client: ServerClient,
        preferred_source: Option<String>,
    ) -> Self {
        Self {
            kind,
            client,
            preferred_source,
        }
    }

    pub fn client(&self) -> &ServerClient {
        &self.client
    }

    pub fn set_preferred_source(&mut self, preferred: Option<String>) {
        self.preferred_source = preferred;
    }
}

#[async_trait]
impl MusicProvider for ServerProvider {
    fn kind(&self) -> ProviderKind {
        self.kind
    }

    fn is_remote(&self) -> bool {
        true
    }

    fn attribution(&self) -> crate::provider::Attribution {
        crate::provider::Attribution {
            label: format!("{} · Vessel Server", self.kind.label()),
            url: provider_site(self.kind),
        }
    }

    async fn search(&self, query: &str, cursor: Option<&str>) -> Result<SearchPage> {
        self.client.search(self.kind, query, cursor).await
    }

    async fn search_collections(
        &self,
        query: &str,
        kind: CollectionKind,
    ) -> Result<Vec<CollectionItem>> {
        self.client.search_collections(self.kind, query, kind).await
    }

    async fn artist_profile(&self, artist_id: &str) -> Result<ArtistProfile> {
        self.client.artist_profile(self.kind, artist_id).await
    }

    async fn artist_all_tracks(&self, artist_id: &str) -> Result<Vec<TrackRef>> {
        self.client.artist_all_tracks(self.kind, artist_id).await
    }

    async fn import_playlist(&self, url: &Url) -> Result<ImportedPlaylist> {
        self.client
            .import_playlist(self.kind, &url.to_string())
            .await
    }

    async fn related(&self, track: &TrackRef, limit: usize) -> Result<Vec<TrackRef>> {
        self.client.related(Some(self.kind), track, limit).await
    }

    async fn personal_wave(&self, limit: usize) -> Result<Vec<TrackRef>> {
        self.client.personal_wave(self.kind, limit).await
    }

    async fn liked_tracks(&self, profile_url: Option<&str>) -> Result<Vec<TrackRef>> {
        self.client.liked_tracks(self.kind, profile_url).await
    }

    async fn liked_tracks_page(
        &self,
        profile_url: Option<&str>,
        cursor: Option<&str>,
    ) -> Result<crate::provider::LikedTracksPage> {
        self.client
            .liked_tracks_page(self.kind, profile_url, cursor)
            .await
    }

    async fn playback_source(&self, track: &TrackRef) -> Result<PlaybackSource> {
        self.playback_source_with_options(track, PlaybackResolveOptions::default())
            .await
    }

    async fn playback_source_with_options(
        &self,
        track: &TrackRef,
        options: PlaybackResolveOptions,
    ) -> Result<PlaybackSource> {
        // Офлайн и повторные прослушивания: локальный кэш важнее сервера, если allow_cache = true.
        if options.allow_cache
            && let Some(cached) = crate::media::cache::cached_source_async(track.clone()).await
        {
            return Ok(cached);
        }
        self.playback_source_uncached(track).await
    }
}

impl ServerProvider {
    /// Запрос аудиопотока строго с сервера, в обход локального файлового кэша (для PlayWithoutCache).
    pub async fn playback_source_uncached(&self, track: &TrackRef) -> Result<PlaybackSource> {
        self.client
            .playback_source_with_preferred(track, true, self.preferred_source.clone())
            .await
    }
}
