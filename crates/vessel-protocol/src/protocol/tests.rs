    use super::*;
    use crate::model::{ProviderKind, TrackRef};

    #[test]
    fn credentials_roundtrip() {
        let creds = UserCredentials {
            deezer_arl: Some("arl=abc-123".to_string()),
            spotify_sp_dc: Some("sp-dc-secret".to_string()),
            youtube_cookie: Some("SID=xxx; LOGIN_INFO=yyy".to_string()),
            ..UserCredentials::default()
        };
        let encoded = creds.encode().unwrap();
        let decoded = UserCredentials::decode(&encoded).unwrap();
        assert_eq!(decoded, creds);
        // пустые credentials — тоже валидны и не требуют заголовка
        assert!(UserCredentials::default().is_empty());
        assert!(!creds.is_empty());
        // мусор — понятная ошибка
        assert!(UserCredentials::decode("@@not-base64@@").is_err());
    }

    #[test]
    fn credentials_decode_enforces_size_limit_and_rejects_crlf_injection() {
        let oversized = "A".repeat(MAX_CREDENTIALS_HEADER_LEN + 1);
        assert!(UserCredentials::decode(&oversized).is_err());

        let injected = UserCredentials {
            spotify_sp_dc: Some("abc\r\nX-Injected: 1".to_string()),
            ..UserCredentials::default()
        };
        let encoded = injected.encode().unwrap();
        assert!(UserCredentials::decode(&encoded).is_err());

        let nul_injected = UserCredentials {
            deezer_arl: Some("arl\0evil".to_string()),
            ..UserCredentials::default()
        };
        assert!(UserCredentials::decode(&nul_injected.encode().unwrap()).is_err());
    }

    #[test]
    fn collection_from_segment_plural() {
        assert_eq!(
            collection_from_segment("playlist"),
            Some(CollectionKind::Playlist)
        );
        assert_eq!(
            collection_from_segment("playlists"),
            Some(CollectionKind::Playlist)
        );
        assert_eq!(
            collection_from_segment("album"),
            Some(CollectionKind::Album)
        );
        assert_eq!(
            collection_from_segment("albums"),
            Some(CollectionKind::Album)
        );
        assert_eq!(
            collection_from_segment("artist"),
            Some(CollectionKind::Artist)
        );
        assert_eq!(
            collection_from_segment("artists"),
            Some(CollectionKind::Artist)
        );
        assert_eq!(collection_from_segment("other"), None);
    }

    #[test]
    fn kind_segments_roundtrip() {
        for kind in [
            ProviderKind::SoundCloud,
            ProviderKind::YandexMusic,
            ProviderKind::Deezer,
            ProviderKind::Spotify,
            ProviderKind::YouTubeMusic,
        ] {
            let segment = kind_segment(kind);
            assert_eq!(kind_from_segment(segment), Some(kind));
        }
        assert_eq!(kind_from_segment("nope"), None);
    }

    #[test]
    fn server_info_json_contract() {
        let raw = r#"{
            "name": "My Vessel Server",
            "version": "0.2.0",
            "api_version": "v1",
            "capabilities": {"processing": true, "user_storage": false, "playback_relay": true},
            "providers": ["youtube_music", "spotify"]
        }"#;
        let info: ServerInfo = serde_json::from_str(raw).unwrap();
        assert_eq!(info.name, "My Vessel Server");
        assert!(info.capabilities.playback_relay);
        assert_eq!(info.providers.len(), 2);
        // минимальный ответ (без capabilities/providers) валиден
        let min: ServerInfo =
            serde_json::from_str(r#"{"name":"x","version":"1","api_version":"v1"}"#).unwrap();
        assert!(!min.capabilities.processing);
        assert!(min.providers.is_empty());
    }

    #[test]
    fn related_request_target_provider_roundtrip() {
        let req = RelatedRequest {
            track: TrackRef {
                provider: ProviderKind::SoundCloud,
                id: "123".to_string(),
                title: "Test".to_string(),
                artists: vec!["Artist".to_string()],
                duration_ms: None,
                artwork_url: None,
                web_url: url::Url::parse("https://example.com/track").unwrap(),
                capability: crate::model::PlaybackCapability::Full,
                genres: Vec::new(),
                explicit: false,
                drm: false,
                isrc: None,
                origin: crate::model::TrackOrigin::Original,
                album_url: None,
                album_title: None,
                artist_ids: Vec::new(),
                play_count: None,
            },
            limit: 20,
            target_provider: Some(ProviderKind::Spotify),
        };
        let json = serde_json::to_string(&req).unwrap();
        assert!(json.contains("\"target_provider\":\"spotify\""));
        let parsed: RelatedRequest = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.target_provider, Some(ProviderKind::Spotify));
    }

    #[test]
    fn subscription_dtos_defaults_and_roundtrip() {
        assert_eq!(UserRole::from_str("ADMIN"), Some(UserRole::Admin));
        assert_eq!(UserRole::from_str("unknown"), None);
        assert!(UserRole::Admin.is_admin());
        assert!(!UserRole::User.is_admin());

        assert!(SubscriptionStatus::Active.grants_access());
        assert!(SubscriptionStatus::Trialing.grants_access());
        assert!(!SubscriptionStatus::Expired.grants_access());
        assert!(!SubscriptionStatus::Revoked.grants_access());

        let features: PlanFeatures = serde_json::from_str("{}").unwrap();
        assert_eq!(features.max_room_members, 5);
        assert!(!features.cosmetics.animated_avatar);

        let mut extra = std::collections::BTreeMap::new();
        extra.insert("neon_ring".to_string(), serde_json::json!(true));
        let ent = AccountEntitlements {
            user_id: "u1".to_string(),
            role: UserRole::Moderator,
            plan_code: "pro".to_string(),
            plan_name: "Vessel Pro".to_string(),
            status: SubscriptionStatus::Active,
            is_paid: true,
            provider: Some("admin".to_string()),
            current_period_end_ms: Some(2_000_000_000_000),
            features: PlanFeatures {
                max_room_members: 15,
                cosmetics: CosmeticEntitlements {
                    badge: Some("pro".to_string()),
                    custom_profile_theme: true,
                    animated_avatar: true,
                    animated_banner: false,
                    custom_status_emoji: true,
                    extra,
                    ..CosmeticEntitlements::default()
                },
                ..PlanFeatures::default()
            },
        };
        let encoded = serde_json::to_string(&ent).unwrap();
        let decoded: AccountEntitlements = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, ent);
        assert_eq!(decoded.max_room_members(), 15);
        assert!(decoded.has_cosmetic_flag("custom_profile_theme"));
        assert!(decoded.has_cosmetic_flag("badge"));
        assert!(!decoded.has_cosmetic_flag("animated_banner"));
        assert!(decoded.has_cosmetic_flag("neon_ring"));
        assert!(!decoded.has_cosmetic_flag("missing_flag"));
    }

    #[test]
    fn open_enums_and_ws_messages_deserialize_unknown_variants_safely() {
        let role: UserRole = serde_json::from_str(r#""super_admin_v2""#).unwrap();
        assert_eq!(role, UserRole::Unknown);
        assert!(!role.is_admin());

        let status: SubscriptionStatus = serde_json::from_str(r#""paused_by_user""#).unwrap();
        assert_eq!(status, SubscriptionStatus::Unknown);
        assert!(!status.grants_access());

        let kind: WorkshopKind = serde_json::from_str(r#""shader_pack""#).unwrap();
        assert_eq!(kind, WorkshopKind::Unknown);

        let room_msg: RoomWsServerMsg =
            serde_json::from_str(r#"{"type":"voice_channel_opened","bitrate":128}"#).unwrap();
        assert_eq!(room_msg, RoomWsServerMsg::Unknown);

        let comm_msg: CommunityWsServerMsg =
            serde_json::from_str(r#"{"type":"community_updated","kind":"friends"}"#).unwrap();
        assert_eq!(
            comm_msg,
            CommunityWsServerMsg::CommunityUpdated {
                kind: "friends".to_string()
            }
        );
        let comm_unknown: CommunityWsServerMsg =
            serde_json::from_str(r#"{"type":"badge_unlocked","badge":"vip"}"#).unwrap();
        assert_eq!(comm_unknown, CommunityWsServerMsg::Unknown);
    }

    #[test]
    fn server_compatibility_checks_api_and_min_client_version() {
        let info = ServerInfo {
            name: "Official".into(),
            version: "1.9.3".into(),
            api_version: "v1".into(),
            min_client_version: Some("1.9.0".into()),
            ..ServerInfo::default()
        };
        assert_eq!(
            check_server_compatibility(&info, "1.9.3"),
            ServerCompatibility::Compatible
        );
        assert_eq!(
            check_server_compatibility(&info, "1.9.0"),
            ServerCompatibility::Compatible
        );
        assert_eq!(
            check_server_compatibility(&info, "1.8.9"),
            ServerCompatibility::ClientUpdateRequired {
                min_client_version: "1.9.0".into(),
                current_version: "1.8.9".into(),
            }
        );

        let future_api = ServerInfo {
            api_version: "v2".into(),
            ..info
        };
        assert_eq!(
            check_server_compatibility(&future_api, "1.9.3"),
            ServerCompatibility::UnsupportedApiVersion {
                server_api_version: "v2".into(),
                expected_api_version: "v1".into(),
            }
        );
    }
