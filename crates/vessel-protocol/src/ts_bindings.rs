//! Детерминированный генератор TypeScript-контрактов (`apps/vessel-gui/src/api/generated/contracts.ts`)
//! из канонических Rust-моделей и DTO `vessel-protocol` с помощью `ts-rs` (Спринт A3).

use ts_rs::TS;

use crate::{ipc, model, protocol};

fn export_decl<T: TS>() -> String {
    let decl = T::decl();
    let trimmed = decl.trim();
    if trimmed.starts_with("export ") {
        trimmed.to_string()
    } else {
        format!("export {trimmed}")
    }
}

/// Собирает полный детерминированный файл `apps/vessel-gui/src/api/generated/contracts.ts`.
pub fn render_contracts_ts() -> String {
    let provider_decl = model::ProviderKind::decl();
    let canonical_provider = provider_decl
        .trim()
        .replacen("type ProviderKind =", "export type CanonicalProviderKind =", 1);

    let sections: Vec<String> = vec![
        "// AUTO-GENERATED from `crates/vessel-protocol` via `ts-rs` — DO NOT EDIT MANUALLY.".to_string(),
        "// Regenerate with:".to_string(),
        "//   $env:VESSEL_UPDATE_TS='1'; cargo test --locked -p vessel-protocol --features ts-bindings generated_ts_contracts_are_up_to_date".to_string(),
        String::new(),
        canonical_provider,
        r#"export type ProviderKind = CanonicalProviderKind | "you_tube_music";"#.to_string(),
        export_decl::<ipc::PlaybackStatus>(),
        export_decl::<model::PlaybackCapability>(),
        export_decl::<model::RepeatMode>(),
        export_decl::<model::TrackOrigin>(),
        export_decl::<model::TrackRef>(),
        export_decl::<model::FollowedArtist>(),
        export_decl::<model::Playlist>(),
        export_decl::<ipc::PlayerState>(),
        export_decl::<ipc::HistoryEntry>(),
        export_decl::<ipc::AccountState>(),
        export_decl::<ipc::UserProfile>(),
        export_decl::<ipc::DiscordStatusFormat>(),
        export_decl::<ipc::DiscordRpcSettings>(),
        export_decl::<ipc::ImageProxyConfig>(),
        export_decl::<ipc::ProviderStatus>(),
        export_decl::<ipc::FullState>(),
        export_decl::<ipc::StatePlaybackSlice>(),
        export_decl::<ipc::StateQueueSlice>(),
        export_decl::<ipc::StateLibrarySlice>(),
        export_decl::<ipc::StateHistorySlice>(),
        export_decl::<ipc::StatePlaylistsSlice>(),
        export_decl::<ipc::StateSessionSlice>(),
        export_decl::<ipc::SearchOutcome>(),
        export_decl::<ipc::ProgressPayload>(),
        export_decl::<ipc::AuthResult>(),
        export_decl::<ipc::CloudSyncResult>(),
        export_decl::<ipc::StorageStats>(),
        export_decl::<ipc::TrackTime>(),
        export_decl::<ipc::LikesImportProgressPayload>(),
        export_decl::<ipc::CacheProgressPayload>(),
        export_decl::<ipc::DownloadBatchResult>(),
        export_decl::<ipc::RoomCurrentState>(),
        export_decl::<ipc::SavedCustomFileInfo>(),
        export_decl::<ipc::UpdateProgressPayload>(),
        export_decl::<ipc::VerifiedUpdateInfo>(),
        export_decl::<ipc::EqualizerBandDto>(),
        export_decl::<ipc::GlobalHotkey>(),
        export_decl::<ipc::ResolvedArtistTarget>(),
        export_decl::<ipc::ResolvedArtistProfile>(),
        export_decl::<ipc::MixItem>(),
        export_decl::<ipc::ExploreContent>(),
        export_decl::<ipc::QueueContext>(),
        export_decl::<ipc::SmartShuffleResult>(),
        export_decl::<protocol::UserRole>(),
        export_decl::<protocol::SubscriptionStatus>(),
        export_decl::<protocol::CosmeticEntitlements>(),
        export_decl::<protocol::PlanFeatures>(),
        export_decl::<protocol::PlanInfo>(),
        export_decl::<protocol::PlansListResponse>(),
        export_decl::<protocol::AccountEntitlements>(),
        export_decl::<protocol::BillingStatusResponse>(),
        export_decl::<protocol::BillingCheckoutRequest>(),
        export_decl::<protocol::BillingCheckoutResponse>(),
        export_decl::<protocol::BillingOrderStatusResponse>(),
        export_decl::<protocol::CollectionKind>(),
        export_decl::<protocol::CollectionItem>(),
        export_decl::<protocol::ExternalLink>(),
        export_decl::<protocol::ArtistProfile>(),
        export_decl::<protocol::ServerCapabilities>(),
        export_decl::<protocol::ServerInfo>(),
        export_decl::<protocol::ServerCompatibility>(),
        export_decl::<protocol::CaptchaItem>(),
        export_decl::<protocol::CaptchaChallenge>(),
        export_decl::<protocol::RegisterRequest>(),
        export_decl::<protocol::LoginRequest>(),
        export_decl::<protocol::GeniusSocialLink>(),
        export_decl::<protocol::GeniusArtistResponse>(),
        export_decl::<protocol::ProfileStyle>(),
        export_decl::<protocol::ProfileLink>(),
        export_decl::<protocol::ProfileShowcaseItem>(),
        export_decl::<protocol::ProfileMediaUploadResponse>(),
        export_decl::<protocol::ProfilePrivacySettings>(),
        export_decl::<protocol::UserInfo>(),
        export_decl::<protocol::UpdateProfileRequest>(),
        export_decl::<protocol::ActiveSessionInfo>(),
        export_decl::<protocol::SyncedUserSettings>(),
        export_decl::<protocol::UserSettingsResponse>(),
        export_decl::<protocol::SaveUserSettingsRequest>(),
        export_decl::<protocol::SaveUserSettingsResponse>(),
        export_decl::<protocol::PlaybackCollectionContext>(),
        export_decl::<protocol::ServerWaveChunkResponse>(),
        export_decl::<protocol::TastePreference>(),
        export_decl::<protocol::TasteArtistSummary>(),
        export_decl::<protocol::TasteClusterInfo>(),
        export_decl::<protocol::TasteSubgenreInfo>(),
        export_decl::<protocol::TasteMacroGenreGroup>(),
        export_decl::<protocol::WaveStyleOption>(),
        export_decl::<protocol::UserTasteResponse>(),
        export_decl::<protocol::ExcludeTrackResponse>(),
        export_decl::<protocol::ExcludeArtistResponse>(),
        export_decl::<protocol::StatTrackItem>(),
        export_decl::<protocol::StatArtistItem>(),
        export_decl::<protocol::StatRecentItem>(),
        export_decl::<protocol::UserStatsResponse>(),
        export_decl::<protocol::PlatformChartTrack>(),
        export_decl::<protocol::PlatformChartArtist>(),
        export_decl::<protocol::PlatformChartAlbum>(),
        export_decl::<protocol::PlatformChartPlaylist>(),
        export_decl::<protocol::PlatformChartsResponse>(),
        export_decl::<protocol::PublicPlaylistResponse>(),
        export_decl::<protocol::CommunityUser>(),
        export_decl::<protocol::FriendItem>(),
        export_decl::<protocol::FriendRequestItem>(),
        export_decl::<protocol::ListenerEntry>(),
        export_decl::<protocol::ListenersLeaderboard>(),
        export_decl::<protocol::CommunityUserProfileResponse>(),
        export_decl::<protocol::RoomMemberInfo>(),
        export_decl::<protocol::RoomPlaybackState>(),
        export_decl::<protocol::RoomTrackSuggestion>(),
        export_decl::<protocol::RoomChatMessage>(),
        export_decl::<protocol::RoomSummary>(),
        export_decl::<protocol::RoomDetail>(),
        export_decl::<protocol::CommunityOverviewResponse>(),
        export_decl::<protocol::CommunityUsersSearchResponse>(),
        export_decl::<protocol::RoomResponse>(),
        export_decl::<protocol::RoomWsServerMsg>(),
        export_decl::<protocol::CommunityWsServerMsg>(),
        export_decl::<protocol::WorkshopKind>(),
        export_decl::<protocol::WorkshopSort>(),
        export_decl::<protocol::WorkshopItem>(),
        export_decl::<protocol::WorkshopListResponse>(),
        export_decl::<protocol::WorkshopPublishRequest>(),
        export_decl::<protocol::WorkshopInstallResponse>(),
        export_decl::<protocol::WrappedGenreItem>(),
        export_decl::<protocol::WrappedTrackItem>(),
        export_decl::<protocol::WrappedAlbumItem>(),
        export_decl::<protocol::WrappedArtistItem>(),
        export_decl::<protocol::WrappedResponse>(),
        export_decl::<protocol::ResolveTrackUrlRequest>(),
        export_decl::<protocol::ResolveTrackResponse>(),
        export_decl::<protocol::PublicShareTrackResponse>(),
        export_decl::<protocol::PublicShareArtistResponse>(),
        export_decl::<protocol::BugReportRequest>(),
        export_decl::<protocol::BugReportResponse>(),
    ];

    let mut out = String::new();
    for (idx, item) in sections.iter().enumerate() {
        out.push_str(item);
        out.push('\n');
        if idx >= 3 && !item.is_empty() && idx + 1 < sections.len() {
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::render_contracts_ts;

    #[test]
    fn generated_ts_contracts_are_up_to_date() {
        let generated = render_contracts_ts();
        assert!(
            !generated.contains("bigint"),
            "Сгенерированные TS-контракты не должны содержать bigint (используйте #[ts(type = \"number\")])"
        );

        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let target_path = manifest_dir
            .join("..")
            .join("..")
            .join("apps")
            .join("vessel-gui")
            .join("src")
            .join("api")
            .join("generated")
            .join("contracts.ts");

        if std::env::var("VESSEL_UPDATE_TS").as_deref() == Ok("1") {
            if let Some(parent) = target_path.parent() {
                std::fs::create_dir_all(parent).expect("create generated dir");
            }
            std::fs::write(&target_path, &generated).expect("write generated contracts.ts");
        }

        let on_disk = std::fs::read_to_string(&target_path)
            .unwrap_or_else(|e| panic!("не удалось прочитать {}: {e}", target_path.display()))
            .replace("\r\n", "\n");

        assert_eq!(
            on_disk,
            generated,
            "Дрифт Rust ↔ TypeScript контрактов в {}! Запустите `$env:VESSEL_UPDATE_TS='1'; cargo test --locked -p vessel-protocol --features ts-bindings generated_ts_contracts_are_up_to_date`",
            target_path.display()
        );
    }
}
