use anyhow::Result;
use async_trait::async_trait;
use url::Url;

use super::ServerClient;
use crate::{
    model::{PlaybackSource, ProviderKind, TrackRef},
    provider::{ArtistProfile, CollectionItem, CollectionKind, ImportedPlaylist, MusicProvider, SearchPage},
};

fn provider_site(kind: ProviderKind) -> Url {
    let raw = match kind {
        ProviderKind::SoundCloud => "https://soundcloud.com",
        ProviderKind::YandexMusic => "https://music.yandex.ru",
        ProviderKind::Deezer => "https://www.deezer.com",
        ProviderKind::Spotify => "https://open.spotify.com",
        ProviderKind::YouTubeMusic => "https://music.youtube.com",
        ProviderKind::VkMusic => "https://vk.com/audio",
        ProviderKind::Local => "file:///",
    };
    Url::parse(raw).expect("статический URL правильный")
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

    fn as_any(&self) -> &dyn std::any::Any {
        self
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

    async fn playback_source(&self, track: &TrackRef) -> Result<PlaybackSource> {
        // Офлайн и повторные прослушивания: локальный кэш важнее сервера
        if let Some(cached) = crate::provider::cache::cached_source(track) {
            return Ok(cached);
        }
        self.client
            .playback_source_with_preferred(track, true, self.preferred_source.clone())
            .await
    }
}
