use std::time::Duration;

use anyhow::{Context, Result};

use super::ServerClient;
use crate::{model::TrackRef, protocol::GeniusArtistResponse};

impl ServerClient {
    pub async fn genius_artist(&self, name: &str) -> Result<GeniusArtistResponse> {
        let pairs = [("q", name.to_string())];
        self.get_json("/genius/artist", &pairs).await
    }

    pub async fn lyrics(
        &self,
        track_name: Option<&str>,
        artist_name: Option<&str>,
        album_name: Option<&str>,
        duration: Option<f64>,
        q: Option<&str>,
        search: Option<bool>,
    ) -> Result<serde_json::Value> {
        let mut pairs: Vec<(&str, String)> = Vec::new();
        if let Some(t) = track_name {
            pairs.push(("track_name", t.to_string()));
        }
        if let Some(a) = artist_name {
            pairs.push(("artist_name", a.to_string()));
        }
        if let Some(al) = album_name {
            pairs.push(("album_name", al.to_string()));
        }
        if let Some(d) = duration {
            pairs.push(("duration", d.to_string()));
        }
        if let Some(query) = q {
            pairs.push(("q", query.to_string()));
        }
        if let Some(s) = search {
            pairs.push(("search", s.to_string()));
        }
        self.get_json("/lyrics", &pairs).await
    }

    pub async fn report_now_playing(&self, track: &TrackRef) -> Result<()> {
        self.post_user_empty("/platform/now-playing", None, Some(track))
            .await
    }

    pub async fn platform_now_playing(&self) -> Result<Vec<TrackRef>> {
        self.get_json("/platform/now-playing", &[]).await
    }

    pub async fn platform_charts(
        &self,
        limit: usize,
    ) -> Result<crate::protocol::PlatformChartsResponse> {
        let clamped = limit.clamp(1, 50);
        let pairs = [("limit", clamped.to_string())];
        self.get_json("/platform/charts", &pairs).await
    }

    pub async fn public_playlist(
        &self,
        playlist_id: &str,
    ) -> Result<crate::protocol::PublicPlaylistResponse> {
        let parsed = uuid::Uuid::parse_str(playlist_id.trim())
            .context("некорректный идентификатор плейлиста")?;
        let path = format!("/platform/playlists/{parsed}");
        self.get_json(&path, &[]).await
    }

    pub async fn send_telemetry_batch(
        &self,
        req: &crate::protocol::TelemetryBatchRequest,
    ) -> Result<crate::protocol::TelemetryBatchResponse> {
        self.post_user_json("/telemetry/batch", None, req).await
    }

    pub async fn wave_start(
        &self,
        req: &crate::protocol::ServerWaveStartRequest,
    ) -> Result<crate::protocol::ServerWaveChunkResponse> {
        self.post_user_json_with_timeout("/wave/start", None, req, Duration::from_secs(30))
            .await
    }

    pub async fn wave_next(
        &self,
        req: &crate::protocol::ServerWaveNextRequest,
    ) -> Result<crate::protocol::ServerWaveChunkResponse> {
        self.post_user_json_with_timeout("/wave/next", None, req, Duration::from_secs(25))
            .await
    }

    pub async fn home_recommendations(
        &self,
        req: &crate::protocol::ServerHomeRecommendationsRequest,
    ) -> Result<crate::protocol::ServerHomeRecommendationsResponse> {
        self.post_user_json_with_timeout(
            "/recommendations/home",
            None,
            req,
            Duration::from_secs(30),
        )
        .await
    }

    pub async fn explore_recommendations(
        &self,
        req: &crate::protocol::ServerExploreRequest,
    ) -> Result<crate::protocol::ServerExploreResponse> {
        self.post_user_json_with_timeout(
            "/recommendations/explore",
            None,
            req,
            Duration::from_secs(30),
        )
        .await
    }

    pub async fn personal_mixes(
        &self,
        req: &crate::protocol::ServerPersonalMixesRequest,
    ) -> Result<crate::protocol::ServerPersonalMixesResponse> {
        self.post_user_json_with_timeout(
            "/recommendations/mixes",
            None,
            req,
            Duration::from_secs(30),
        )
        .await
    }

    pub async fn user_taste(&self) -> Result<crate::protocol::UserTasteResponse> {
        self.get_user_json("/user/taste", None, &[]).await
    }

    pub async fn set_taste_preference(
        &self,
        req: &crate::protocol::SetTastePreferenceRequest,
    ) -> Result<crate::protocol::UserTasteResponse> {
        self.post_user_json("/user/taste/preferences", None, req)
            .await
    }

    pub async fn set_genre_preference(
        &self,
        req: &crate::protocol::SetGenrePreferenceRequest,
    ) -> Result<crate::protocol::UserTasteResponse> {
        self.post_user_json("/user/taste/genre-preference", None, req)
            .await
    }

    pub async fn user_stats(&self, period: &str) -> Result<crate::protocol::UserStatsResponse> {
        let query = [("period", period.to_string())];
        self.get_user_json("/user/stats", None, &query).await
    }

    pub async fn user_wrapped(
        &self,
        year: Option<i32>,
    ) -> Result<crate::protocol::WrappedResponse> {
        let mut query = Vec::new();
        if let Some(y) = year {
            query.push(("year", y.to_string()));
        }
        self.get_user_json("/user/wrapped", None, &query).await
    }

    pub async fn resolve_track_by_id(
        &self,
        provider_seg: &str,
        track_id: &str,
    ) -> Result<crate::protocol::ResolveTrackResponse> {
        let path = format!("/providers/{provider_seg}/track/{track_id}");
        self.get_user_json(&path, None, &[]).await
    }

    pub async fn resolve_track_url(
        &self,
        url: &str,
    ) -> Result<crate::protocol::ResolveTrackResponse> {
        let req = crate::protocol::ResolveTrackUrlRequest {
            url: url.to_string(),
        };
        self.post_user_json_with_timeout(
            "/providers/resolve-url",
            None,
            &req,
            Duration::from_secs(20),
        )
        .await
    }

    pub async fn submit_bug_report(
        &self,
        req: &crate::protocol::BugReportRequest,
    ) -> Result<crate::protocol::BugReportResponse> {
        self.post_user_json_with_timeout("/bug-report", None, req, Duration::from_secs(20))
            .await
    }

    pub async fn exclude_track(
        &self,
        req: &crate::protocol::ExcludeTrackRequest,
    ) -> Result<crate::protocol::ExcludeTrackResponse> {
        self.post_user_json("/user/taste/exclude", None, req).await
    }

    pub async fn unexclude_track(
        &self,
        req: &crate::protocol::ExcludeTrackRequest,
    ) -> Result<()> {
        self.post_user_empty("/user/taste/unexclude", None, Some(req))
            .await
    }

    pub async fn exclude_artist(
        &self,
        req: &crate::protocol::ExcludeArtistRequest,
    ) -> Result<crate::protocol::ExcludeArtistResponse> {
        self.post_user_json("/user/taste/exclude-artist", None, req)
            .await
    }

    pub async fn track_station(
        &self,
        req: &crate::protocol::ServerTrackStationRequest,
    ) -> Result<crate::protocol::ServerWaveChunkResponse> {
        self.post_user_json_with_timeout("/wave/station", None, req, Duration::from_secs(30))
            .await
    }

    pub async fn wave_autoplay(
        &self,
        req: &crate::protocol::ServerAutoplayRequest,
    ) -> Result<crate::protocol::ServerWaveChunkResponse> {
        self.post_user_json_with_timeout("/wave/autoplay", None, req, Duration::from_secs(25))
            .await
    }
}
