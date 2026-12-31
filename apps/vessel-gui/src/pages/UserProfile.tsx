import { useCallback, useEffect, useMemo, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import { subscribeTauriEvent } from "../api/events";
import {
  useLibrary,
  useNavigation,
  usePlaybackState,
  useRoom,
  useSession,
  useToastActions,
} from "../store";
import { useRoomSwitchConfirm } from "../components/useRoomSwitchConfirm";
import { ConfirmModal } from "../components/Modal";
import { Artwork } from "../components/Artwork";
import { UserAvatar, formatDurationBadge, formatPlays } from "../components/UserAvatar";
import { TierBadge } from "../components/AccountPlanBadge";
import { ProfileLinkIcon } from "./settings/sections/profile/ProfileLinkIcon";
import {
  ProfileStudioDrawer,
  type ProfileStudioDraft,
  type ProfileStudioTab,
} from "./settings/sections/profile/ProfileStudioDrawer";
import { usePaywall } from "../lib/usePaywall";
import { artistLabel, resolveArtworkUrl, safeCssUrl, trackKey } from "../lib/utils";
import {
  areProfileStatesEqual,
  DEFAULT_PROFILE_STYLE,
  isValidHexColor,
  normalizeLinkUrlInput,
  normalizeProfileStyle,
  profileBackgroundImgStyle,
  profileBannerImgStyle,
  profileNameClassNames,
  profileStyleCssVars,
  type ProfileLinkKind,
} from "../lib/profileStyle";
import * as api from "../api/commands";
import type {
  CommunityUserProfileResponse,
  ProfileLink,
  ProfileShowcaseItem,
  ProfileStyle,
  ProviderKind,
} from "../api/types";

function pluralRu(n: number, one: string, few: string, many: string): string {
  const mod10 = n % 10;
  const mod100 = n % 100;
  if (mod10 === 1 && mod100 !== 11) return one;
  if (mod10 >= 2 && mod10 <= 4 && (mod100 < 12 || mod100 > 14)) return few;
  return many;
}

function formatRegistrationInfo(createdAtMs: number, lang: "ru" | "en"): {
  dateStr: string;
  tenureStr: string;
} {
  if (!createdAtMs || createdAtMs <= 0) {
    return {
      dateStr: "—",
      tenureStr: lang === "ru" ? "Недавно в Vessel" : "Recently joined",
    };
  }
  const d = new Date(createdAtMs);
  const dateStr = d.toLocaleDateString(lang === "ru" ? "ru-RU" : "en-US", {
    day: "numeric",
    month: "long",
    year: "numeric",
  });
  const diffDays = Math.max(0, Math.floor((Date.now() - createdAtMs) / (24 * 60 * 60 * 1000)));
  let tenureStr: string;
  if (diffDays < 1) {
    tenureStr = lang === "ru" ? "С сегодняшнего дня" : "Joined today";
  } else if (diffDays < 30) {
    tenureStr =
      lang === "ru"
        ? `${diffDays} ${pluralRu(diffDays, "день", "дня", "дней")} на платформе`
        : `${diffDays} ${diffDays === 1 ? "day" : "days"} on Vessel`;
  } else if (diffDays < 365) {
    const months = Math.floor(diffDays / 30);
    tenureStr =
      lang === "ru"
        ? `${months} ${pluralRu(months, "месяц", "месяца", "месяцев")} на платформе`
        : `${months} ${months === 1 ? "month" : "months"} on Vessel`;
  } else {
    const years = Math.floor(diffDays / 365);
    const remMonths = Math.floor((diffDays % 365) / 30);
    if (lang === "ru") {
      const yTxt = `${years} ${pluralRu(years, "год", "года", "лет")}`;
      tenureStr =
        remMonths > 0
          ? `${yTxt} ${remMonths} ${pluralRu(remMonths, "мес.", "мес.", "мес.")} на платформе`
          : `${yTxt} на платформе`;
    } else {
      tenureStr = `${years}y ${remMonths}m on Vessel`;
    }
  }
  return { dateStr, tenureStr };
}

function formatRelativeListenTime(tsMs: number, lang: "ru" | "en"): string {
  const diffSec = Math.max(0, Math.floor((Date.now() - tsMs) / 1000));
  if (diffSec < 60) return lang === "ru" ? "только что" : "just now";
  const mins = Math.floor(diffSec / 60);
  if (mins < 60) return lang === "ru" ? `${mins} мин. назад` : `${mins}m ago`;
  const hours = Math.floor(mins / 60);
  if (hours < 24) return lang === "ru" ? `${hours} ч. назад` : `${hours}h ago`;
  return new Date(tsMs).toLocaleDateString(lang === "ru" ? "ru-RU" : "en-US", {
    day: "numeric",
    month: "short",
  });
}

export function UserProfile({ userId }: { userId: string }) {
  const { accountState, lang, openAuthModal } = useSession();
  const { navigateTo, goBack } = useNavigation();
  const { showToast } = useToastActions();
  const { playTracks } = usePlaybackState();
  const { playlists, setExternalPlaylist } = useLibrary();
  const { setActiveRoom } = useRoom();
  const roomSwitch = useRoomSwitchConfirm();
  const paywall = usePaywall();

  const isAuth = accountState?.kind === "authenticated";
  const isOwnProfile = isAuth && accountState.user_id === userId;
  const [period, setPeriod] = useState<"week" | "month" | "all">("all");
  const [profile, setProfile] = useState<CommunityUserProfileResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const [busyFriend, setBusyFriend] = useState(false);

  // Живой редактор профиля (Profile Studio Drawer)
  const [studioOpen, setStudioOpen] = useState(false);
  const [studioTab, setStudioTab] = useState<ProfileStudioTab>("style");
  const [studioCollapsed, setStudioCollapsed] = useState(false);
  const [studioSaving, setStudioSaving] = useState(false);
  const [croppingBanner, setCroppingBanner] = useState(false);
  const [confirmDiscardOpen, setConfirmDiscardOpen] = useState(false);
  const [savedSnap, setSavedSnap] = useState<ProfileStudioDraft | null>(null);
  const [draft, setDraft] = useState<ProfileStudioDraft | null>(null);
  const bannerDragRef = useRef<{
    startX: number;
    startY: number;
    originPosX: number;
    originPosY: number;
  } | null>(null);

  const openStudioFromProfile = useCallback((p: CommunityUserProfileResponse) => {
    const snap: ProfileStudioDraft = {
      displayName: p.user.display_name || p.user.username || "",
      avatarUrl: p.user.avatar_url || "",
      bannerUrl: p.banner_url || "",
      status: p.user.status || "",
      bio: p.bio || "",
      style: normalizeProfileStyle(p.profile_style),
      links: p.profile_links ?? [],
      showcase: p.profile_showcase ?? [],
      favoriteArtists: p.favorite_artists ?? [],
    };
    setSavedSnap(snap);
    setDraft(snap);
    setStudioCollapsed(false);
    setCroppingBanner(false);
    setStudioOpen(true);
  }, []);

  // Если перешли с чужого/на чужой профиль — закрываем редактор
  useEffect(() => {
    setStudioOpen(false);
    setCroppingBanner(false);
    setConfirmDiscardOpen(false);
    setDraft(null);
    setSavedSnap(null);
  }, [userId]);

  // Автооткрытие живого редактора при переходе по кнопке из Настроек
  useEffect(() => {
    if (!isOwnProfile || !profile || studioOpen) return;
    try {
      if (sessionStorage.getItem("vessel:open_profile_studio") === "1") {
        sessionStorage.removeItem("vessel:open_profile_studio");
        openStudioFromProfile(profile);
      }
    } catch {
      // ignore storage errors
    }
  }, [isOwnProfile, profile, studioOpen, openStudioFromProfile]);

  const isStudioDirty = useMemo(
    () => Boolean(studioOpen && draft && savedSnap && !areProfileStatesEqual(draft, savedSnap)),
    [studioOpen, draft, savedSnap],
  );

  const handleChangeDraft = useCallback((patch: Partial<ProfileStudioDraft>) => {
    setDraft((prev) => (prev ? { ...prev, ...patch } : prev));
  }, []);

  const handleChangeDraftStyle = useCallback((patch: Partial<ProfileStyle>) => {
    setDraft((prev) => (prev ? { ...prev, style: { ...prev.style, ...patch } } : prev));
  }, []);

  const handleSaveStudio = useCallback(async () => {
    if (!draft || studioSaving) return;
    setStudioSaving(true);
    try {
      const cleanedLinks: ProfileLink[] = draft.links
        .map((lnk) => ({
          kind: lnk.kind,
          label: lnk.label.trim(),
          url: normalizeLinkUrlInput(lnk.kind as ProfileLinkKind, lnk.url),
        }))
        .filter((lnk) => lnk.url.length > 0 && lnk.url !== "https://");

      const updated = await api.authUpdateProfile({
        display_name: draft.displayName.trim() || null,
        avatar_url: draft.avatarUrl.trim() || null,
        banner_url: draft.bannerUrl.trim() || null,
        status: draft.status.trim() || null,
        bio: draft.bio.trim() || null,
        profile_style: normalizeProfileStyle(draft.style),
        profile_links: cleanedLinks,
        profile_showcase: draft.showcase,
        favorite_artists: draft.favoriteArtists,
      });

      const nextSnap: ProfileStudioDraft = {
        displayName: updated.display_name || updated.username || "",
        avatarUrl: updated.avatar_url || "",
        bannerUrl: updated.banner_url || "",
        status: updated.status || "",
        bio: updated.bio || "",
        style: normalizeProfileStyle(updated.profile_style),
        links: updated.profile_links ?? [],
        showcase: updated.profile_showcase ?? [],
        favoriteArtists: updated.favorite_artists ?? [],
      };
      setSavedSnap(nextSnap);
      setDraft(nextSnap);
      setCroppingBanner(false);
      window.dispatchEvent(new CustomEvent("vessel:profile-updated"));
      showToast(lang === "ru" ? "Профиль сохранён" : "Profile saved");
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setStudioSaving(false);
    }
  }, [draft, studioSaving, lang, showToast]);

  const handleDiscardStudio = useCallback(() => {
    if (savedSnap) {
      setDraft(savedSnap);
    }
    setCroppingBanner(false);
  }, [savedSnap]);

  const handleRequestCloseStudio = useCallback(() => {
    if (isStudioDirty) {
      setConfirmDiscardOpen(true);
      return;
    }
    setStudioOpen(false);
    setCroppingBanner(false);
  }, [isStudioDirty]);

  const handleBannerPointerDown = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (!studioOpen || !croppingBanner || !draft) return;
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    bannerDragRef.current = {
      startX: e.clientX,
      startY: e.clientY,
      originPosX: draft.style.banner_pos_x,
      originPosY: draft.style.banner_pos_y,
    };
  };

  const handleBannerPointerMove = (e: ReactPointerEvent<HTMLDivElement>) => {
    const drag = bannerDragRef.current;
    if (!drag) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const dx = ((e.clientX - drag.startX) / Math.max(rect.width, 1)) * 100;
    const dy = ((e.clientY - drag.startY) / Math.max(rect.height, 1)) * 100;
    const nextX = Math.min(100, Math.max(0, drag.originPosX - dx));
    const nextY = Math.min(100, Math.max(0, drag.originPosY - dy));
    handleChangeDraftStyle({
      banner_pos_x: Math.round(nextX * 10) / 10,
      banner_pos_y: Math.round(nextY * 10) / 10,
    });
  };

  const handleBannerPointerUp = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (bannerDragRef.current) {
      bannerDragRef.current = null;
      if (e.currentTarget.hasPointerCapture(e.pointerId)) {
        e.currentTarget.releasePointerCapture(e.pointerId);
      }
    }
  };

  const loadProfile = useCallback(
    async (silent = false) => {
      if (!silent) setLoading(true);
      try {
        const res = await api.communityUserProfile(userId, period);
        setProfile(res);
      } catch (err) {
        if (!silent) showToast(String(err), true);
      } finally {
        if (!silent) setLoading(false);
      }
    },
    [userId, period, showToast],
  );

  useEffect(() => {
    void loadProfile(false);
    let debounceTimer: number | null = null;
    const scheduleRefresh = () => {
      if (debounceTimer !== null) {
        window.clearTimeout(debounceTimer);
      }
      debounceTimer = window.setTimeout(() => {
        debounceTimer = null;
        void loadProfile(true);
      }, 300);
    };
    const unlisten = subscribeTauriEvent("vessel:community-updated", scheduleRefresh);
    const onProfileUpdated = () => void loadProfile(true);
    window.addEventListener("vessel:profile-updated", onProfileUpdated);
    return () => {
      if (debounceTimer !== null) {
        window.clearTimeout(debounceTimer);
      }
      window.removeEventListener("vessel:profile-updated", onProfileUpdated);
      unlisten();
    };
  }, [loadProfile]);

  const handleFriendAction = async () => {
    if (!profile) return;
    if (!isAuth) {
      openAuthModal();
      return;
    }
    setBusyFriend(true);
    try {
      const st = profile.friendship_status;
      if (st === "none") {
        await api.communityFriendsRequest({ userId: profile.user.id });
        showToast(lang === "ru" ? "Заявка в друзья отправлена" : "Friend request sent");
      } else if (st === "incoming") {
        await api.communityFriendsAccept(profile.user.id);
        showToast(lang === "ru" ? "Добавлен в друзья" : "Friend added");
      } else if (st === "friends") {
        await api.communityFriendsRemove(profile.user.id);
        showToast(lang === "ru" ? "Удалён из друзей" : "Removed from friends");
      }
      await loadProfile(true);
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setBusyFriend(false);
    }
  };

  const handleShowcaseClick = async (item: ProfileShowcaseItem) => {
    try {
      if (item.kind === "artist") {
        navigateTo("artist", {
          artist: item.title,
          artistId: item.id,
          provider: (item.provider as ProviderKind | undefined) || undefined,
        });
        return;
      }
      if (item.kind === "playlist") {
        const own = playlists.find((p) => p.id === item.id);
        if (own) {
          navigateTo("playlist", { playlistId: own.id });
          return;
        }
        try {
          const pub = await api.getPublicPlaylist(item.id);
          if (pub?.playlist) {
            setExternalPlaylist({ ...pub.playlist, author_id: pub.author_id ?? null });
            navigateTo("playlist", { playlistId: "external" });
            return;
          }
        } catch {
          // Фоллбэк: если плейлист приватный или внешний
        }
        if (item.web_url && /^https:\/\//i.test(item.web_url)) {
          await api.openUrl(item.web_url);
        } else {
          showToast(lang === "ru" ? "Плейлист недоступен" : "Playlist unavailable", true);
        }
        return;
      }
      if (item.kind === "track") {
        const provider = (item.provider || "deezer") as ProviderKind;
        if (item.provider && item.id) {
          try {
            const resolved = await api.resolveTrackById(item.provider, item.id);
            if (resolved) {
              await playTracks([resolved], 0);
              return;
            }
          } catch {
            // Фоллбэк на прямой TrackRef
          }
        }
        await playTracks(
          [
            {
              provider,
              id: item.id,
              title: item.title,
              artists: item.subtitle ? [item.subtitle] : [],
              duration_ms: null,
              artwork_url: item.artwork_url ?? null,
              web_url: item.web_url || `https://vesselmusic.fun/t/${provider}/${item.id}`,
              capability: { kind: "full" },
              genres: [],
              explicit: false,
              drm: false,
              isrc: null,
              origin: "original",
              album_url: null,
              album_title: null,
              artist_ids: [],
            },
          ],
          0,
        );
      }
    } catch (err) {
      showToast(String(err), true);
    }
  };

  if (loading && !profile) {
    return (
      <div className="view user-prof-page">
        <div className="user-prof-fs-backdrop" aria-hidden="true" />
        <div className="user-prof-topbar">
          <button type="button" className="btn-back-pill" onClick={goBack}>
            {lang === "ru" ? "← Назад" : "← Back"}
          </button>
        </div>
        <div className="user-prof-loading">
          {lang === "ru" ? "Загрузка профиля…" : "Loading profile…"}
        </div>
      </div>
    );
  }

  if (!profile) {
    return (
      <div className="view user-prof-page">
        <div className="user-prof-fs-backdrop" aria-hidden="true" />
        <div className="user-prof-topbar">
          <button type="button" className="btn-back-pill" onClick={goBack}>
            {lang === "ru" ? "← Назад" : "← Back"}
          </button>
        </div>
        <div className="user-prof-loading">
          {lang === "ru" ? "Пользователь не найден" : "User not found"}
        </div>
      </div>
    );
  }

  const activeDraft = studioOpen && isOwnProfile && draft ? draft : null;
  const u = activeDraft
    ? {
        ...profile.user,
        display_name: activeDraft.displayName.trim() || profile.user.username,
        avatar_url: activeDraft.avatarUrl.trim() || null,
        status: activeDraft.status.trim() || null,
      }
    : profile.user;
  const displayName = u.display_name || u.username;
  const pStyle = activeDraft
    ? paywall.canCustomProfile
      ? normalizeProfileStyle(activeDraft.style)
      : {
          ...DEFAULT_PROFILE_STYLE,
          banner_pos_x: activeDraft.style.banner_pos_x,
          banner_pos_y: activeDraft.style.banner_pos_y,
          banner_zoom: activeDraft.style.banner_zoom,
        }
    : normalizeProfileStyle(profile.profile_style);
  const pLinks = activeDraft
    ? activeDraft.links.slice(0, paywall.maxProfileLinks)
    : (profile.profile_links ?? []);
  const pShowcase = activeDraft
    ? activeDraft.showcase.slice(0, paywall.maxShowcaseItems)
    : (profile.profile_showcase ?? []);
  const pFavoriteArtists = activeDraft
    ? activeDraft.favoriteArtists.slice(0, paywall.maxFavoriteArtists)
    : (profile.favorite_artists ?? []);
  const effectiveBio = activeDraft ? activeDraft.bio.trim() || null : profile.bio;
  const hasAccent = isValidHexColor(pStyle.accent_color);
  const styleVars = profileStyleCssVars(pStyle);

  const customBannerImg = resolveArtworkUrl(
    activeDraft ? activeDraft.bannerUrl.trim() : profile.banner_url,
  );
  const ambientFallbackImg = !customBannerImg ? resolveArtworkUrl(u.avatar_url) : undefined;
  const hasRegDate = profile.created_at_ms > 0;
  const reg = formatRegistrationInfo(profile.created_at_ms, lang);
  const friendsCountVisible = profile.friends_count_visible !== false;
  const statsVisible = profile.stats_visible !== false;
  const canSendFriendRequest = profile.can_send_friend_request !== false;

  const pageBgImgUrl =
    pStyle.background_mode === "custom"
      ? resolveArtworkUrl(pStyle.background_url)
      : pStyle.background_mode === "ambient_track"
        ? resolveArtworkUrl(u.current_track?.artwork_url) || customBannerImg || ambientFallbackImg
        : pStyle.background_mode === "banner"
          ? customBannerImg || ambientFallbackImg
          : undefined;

  const nameClasses = [
    "user-prof-name",
    profileNameClassNames(pStyle.name_font, pStyle.name_effect, hasAccent),
  ].join(" ");

  const showcaseKindLabel = (k: string) => {
    if (k === "track") return lang === "ru" ? "Трек" : "Track";
    if (k === "playlist") return lang === "ru" ? "Плейлист" : "Playlist";
    return lang === "ru" ? "Артист" : "Artist";
  };

  const renderActionButtons = () => (
    <>
      {u.current_room_id && (
        <button
          type="button"
          className="user-prof-accent-btn"
          onClick={() => {
            if (!isAuth) {
              openAuthModal();
              return;
            }
            const roomId = u.current_room_id!;
            roomSwitch.guard(
              () =>
                api
                  .communityRoomJoin({ roomId })
                  .then((r) => {
                    setActiveRoom(r.room);
                    navigateTo("room");
                  })
                  .catch((e) => showToast(String(e), true)),
              roomId,
            );
          }}
        >
          {lang === "ru" ? "В комнату" : "Join room"}
        </button>
      )}

      {profile.friendship_status !== "self" &&
        (profile.friendship_status === "outgoing" ? (
          <span className="user-prof-friend-badge">
            {lang === "ru" ? "Заявка отправлена" : "Request sent"}
          </span>
        ) : profile.friendship_status === "none" && !canSendFriendRequest ? null : (
          <button
            type="button"
            className={
              profile.friendship_status === "friends" ? "comm-ghost-btn" : "user-prof-accent-btn"
            }
            disabled={busyFriend}
            onClick={() => void handleFriendAction()}
          >
            {profile.friendship_status === "friends"
              ? lang === "ru"
                ? "Удалить из друзей"
                : "Remove friend"
              : profile.friendship_status === "incoming"
                ? lang === "ru"
                  ? "Принять в друзья"
                  : "Accept request"
                : lang === "ru"
                  ? "Добавить в друзья"
                  : "Add friend"}
          </button>
        ))}
    </>
  );

  const renderStatsSection = () =>
    statsVisible ? (
      <section className="user-prof-summary-grid user-prof-anim user-prof-anim-d1">
        <div className="user-prof-stat-tile">
          <div className="user-prof-stat-label">
            {lang === "ru" ? "За всё время" : "All time"}
          </div>
          <div className="user-prof-stat-val">
            {formatDurationBadge(profile.all_time_played_ms, lang)}
          </div>
          <div className="user-prof-stat-sub">
            {formatPlays(profile.all_time_plays, lang)}
            {profile.all_time_rank ? ` · #${profile.all_time_rank}` : ""}
          </div>
        </div>

        <div className="user-prof-stat-tile">
          <div className="user-prof-stat-label">
            {lang === "ru" ? "За месяц" : "Last 30 days"}
          </div>
          <div className="user-prof-stat-val">
            {formatDurationBadge(profile.monthly_played_ms, lang)}
          </div>
          <div className="user-prof-stat-sub">
            {formatPlays(profile.monthly_plays, lang)}
            {profile.monthly_rank ? ` · #${profile.monthly_rank}` : ""}
          </div>
        </div>

        <div className="user-prof-stat-tile">
          <div className="user-prof-stat-label">
            {lang === "ru" ? "За выбранный период" : "Selected period"}
          </div>
          <div className="user-prof-stat-val">
            {formatDurationBadge(profile.stats.total_listened_ms, lang)}
          </div>
          <div className="user-prof-stat-sub">
            {profile.stats.top_tracks.length}{" "}
            {lang === "ru" ? "топ-треков" : "top tracks"}
          </div>
        </div>
      </section>
    ) : null;

  const renderFavoriteArtistsSection = (bentoOverride?: boolean) => {
    if (pFavoriteArtists.length === 0) return null;
    const isBento = bentoOverride ?? pStyle.layout === "sidebar";
    const count = pFavoriteArtists.length;
    const grid = (
      <div
        className={`user-prof-fav-artists-row${isBento ? " is-bento" : ""}`}
        data-count={count}
      >
        {pFavoriteArtists.map((item, idx) => {
          const art = resolveArtworkUrl(item.artwork_url);
          const isLead = isBento && count >= 3 && idx === 0;
          return (
            <button
              key={`fav-art-${item.provider || ""}-${item.id}-${idx}`}
              type="button"
              className={`user-prof-fav-artist-card${isLead ? " is-lead" : ""}`}
              onClick={() => void handleShowcaseClick(item)}
            >
              {art ? (
                <img src={art} alt="" className="user-prof-fav-artist-img" />
              ) : (
                <div className="user-prof-fav-artist-fallback" aria-hidden="true">
                  <svg viewBox="0 0 24 24" fill="currentColor" width="44%" height="44%">
                    <circle cx="12" cy="8.2" r="4.2" />
                    <path d="M4.5 20.5c0-4.1 3.4-6.8 7.5-6.8s7.5 2.7 7.5 6.8" />
                  </svg>
                </div>
              )}
              <div className="user-prof-fav-artist-scrim" aria-hidden="true" />
              <span className="user-prof-fav-artist-name">{item.title}</span>
            </button>
          );
        })}
      </div>
    );

    return (
      <section className="user-prof-section user-prof-anim user-prof-anim-d2">
        <h2 className="user-prof-sec-title">
          {lang === "ru" ? "Любимые артисты" : "Favorite artists"}
        </h2>
        <div
          className={`user-prof-fav-artists-shell${isBento ? " is-bento" : ""}`}
          data-count={count}
        >
          {grid}
        </div>
      </section>
    );
  };

  const renderShowcaseSection = (bentoMode = false) =>
    pShowcase.length > 0 ? (
      <section className="user-prof-section user-prof-anim user-prof-anim-d2">
        <h2 className="user-prof-sec-title">
          {lang === "ru" ? "Витрина" : "Showcase"}
        </h2>
        {bentoMode ? (
          <div className="user-prof-showcase-bento-shell" data-count={pShowcase.length}>
            <div
              className={`user-prof-showcase-bento-grid${pShowcase.length <= 5 ? " is-bento" : ""}`}
              data-count={pShowcase.length}
            >
              {pShowcase.map((item, idx) => {
                const art = resolveArtworkUrl(item.artwork_url);
                const isLead = pShowcase.length >= 3 && pShowcase.length <= 5 && idx === 0;
                return (
                  <button
                    key={`${item.kind}-${item.id}-${idx}`}
                    type="button"
                    className={`user-prof-showcase-bento-card${isLead ? " is-lead" : ""}`}
                    onClick={() => void handleShowcaseClick(item)}
                  >
                    {art ? (
                      <img src={art} alt="" className="user-prof-showcase-art" />
                    ) : (
                      <div className="user-prof-fav-artist-fallback" aria-hidden="true">
                        <span>{(item.title[0] || "♪").toUpperCase()}</span>
                      </div>
                    )}
                    <div className="user-prof-fav-artist-scrim" aria-hidden="true" />
                    {item.kind === "playlist" && (
                      <span className="user-prof-showcase-kind">
                        {showcaseKindLabel(item.kind)}
                      </span>
                    )}
                    <div className="user-prof-showcase-bento-meta">
                      <div className="user-prof-showcase-bento-title">{item.title}</div>
                      {item.subtitle && (
                        <div className="user-prof-showcase-bento-sub">{item.subtitle}</div>
                      )}
                    </div>
                  </button>
                );
              })}
            </div>
          </div>
        ) : (
          <div className="user-prof-showcase-grid">
            {pShowcase.map((item, idx) => {
              const art = resolveArtworkUrl(item.artwork_url);
              return (
                <button
                  key={`${item.kind}-${item.id}-${idx}`}
                  type="button"
                  className="user-prof-showcase-card"
                  onClick={() => void handleShowcaseClick(item)}
                >
                  {art && <img src={art} alt="" className="user-prof-showcase-art" />}
                  <div className="user-prof-showcase-scrim" />
                  <span className="user-prof-showcase-kind">
                    {showcaseKindLabel(item.kind)}
                  </span>
                  <div className="user-prof-showcase-meta">
                    <div className="user-prof-showcase-title">{item.title}</div>
                    {item.subtitle && (
                      <div className="user-prof-showcase-sub">{item.subtitle}</div>
                    )}
                  </div>
                </button>
              );
            })}
          </div>
        )}
      </section>
    ) : null;

  const renderTopsAndRecent = (withPanels = false) =>
    statsVisible ? (
      <>
      <div className="user-prof-period-row user-prof-anim user-prof-anim-d2">
        <button
          type="button"
          className={`user-prof-period-btn${period === "week" ? " active" : ""}`}
          onClick={() => setPeriod("week")}
        >
          {lang === "ru" ? "За неделю" : "Week"}
        </button>
        <button
          type="button"
          className={`user-prof-period-btn${period === "month" ? " active" : ""}`}
          onClick={() => setPeriod("month")}
        >
          {lang === "ru" ? "За месяц" : "Month"}
        </button>
        <button
          type="button"
          className={`user-prof-period-btn${period === "all" ? " active" : ""}`}
          onClick={() => setPeriod("all")}
        >
          {lang === "ru" ? "За всё время" : "All time"}
        </button>
      </div>

      <div className="user-prof-cols user-prof-anim user-prof-anim-d3">
        <section className={`user-prof-section${withPanels ? " user-prof-panel" : ""}`}>
          <h2 className="user-prof-sec-title">
            {lang === "ru" ? "Топ треков" : "Top tracks"}
          </h2>
          {profile.stats.top_tracks.length === 0 ? (
            <div className="user-prof-empty">
              {lang === "ru" ? "Пока нет прослушиваний за период" : "No tracks for this period"}
            </div>
          ) : (
            <div className="user-prof-list">
              {profile.stats.top_tracks.slice(0, 10).map((item, idx) => (
                <button
                  key={trackKey(item.track)}
                  type="button"
                  className="user-prof-track-row"
                  onClick={() =>
                    void playTracks(
                      profile.stats.top_tracks.map((t) => t.track),
                      idx,
                    )
                  }
                >
                  <span className="comm-listener-rank">{idx + 1}</span>
                  <Artwork
                    url={item.track.artwork_url}
                    alt={item.track.title}
                    size={40}
                    className="room-sugg-art"
                  />
                  <div className="comm-listener-info">
                    <div className="comm-listener-name">{item.track.title}</div>
                    <div className="comm-listener-sub">
                      {artistLabel(item.track.artists)} · {formatPlays(item.play_count, lang)}
                    </div>
                  </div>
                  <span className="comm-listener-hours">
                    {formatDurationBadge(item.total_played_ms, lang)}
                  </span>
                </button>
              ))}
            </div>
          )}
        </section>

        <section className={`user-prof-section${withPanels ? " user-prof-panel" : ""}`}>
          <h2 className="user-prof-sec-title">
            {lang === "ru" ? "Топ исполнителей" : "Top artists"}
          </h2>
          {profile.stats.top_artists.length === 0 ? (
            <div className="user-prof-empty">
              {lang === "ru" ? "Пока нет данных об исполнителях" : "No artists for this period"}
            </div>
          ) : (
            <div className="user-prof-list">
              {profile.stats.top_artists.slice(0, 10).map((art, idx) => {
                const artImg = resolveArtworkUrl(art.artwork_url);
                return (
                  <button
                    key={art.artist_norm}
                    type="button"
                    className="user-prof-track-row"
                    onClick={() => navigateTo("artist", { artist: art.display_name })}
                  >
                    <span className="comm-listener-rank">{idx + 1}</span>
                    <div className="comm-avatar-wrap" style={{ width: 40, height: 40 }}>
                      {artImg ? (
                        <img src={artImg} alt={art.display_name} className="comm-avatar-img" />
                      ) : (
                        <span className="comm-avatar-fallback" style={{ fontSize: 15 }}>
                          {art.display_name.slice(0, 1).toUpperCase() || "?"}
                        </span>
                      )}
                    </div>
                    <div className="comm-listener-info">
                      <div className="comm-listener-name">{art.display_name}</div>
                      <div className="comm-listener-sub">
                        {formatPlays(art.play_count, lang)}
                      </div>
                    </div>
                    <span className="comm-listener-hours">
                      {formatDurationBadge(art.total_played_ms, lang)}
                    </span>
                  </button>
                );
              })}
            </div>
          )}
        </section>
      </div>

      {profile.stats.recent_tracks.length > 0 && (
        <section
          className={`user-prof-section user-prof-anim user-prof-anim-d3${
            withPanels ? " user-prof-panel" : ""
          }`}
        >
          <h2 className="user-prof-sec-title">
            {lang === "ru" ? "Недавно слушал" : "Recently played"}
          </h2>
          <div className="user-prof-recent-grid">
            {profile.stats.recent_tracks.slice(0, 12).map((item, idx) => (
              <button
                key={`${trackKey(item.track)}-${item.played_at_ms}-${idx}`}
                type="button"
                className="user-prof-track-row"
                onClick={() => void playTracks([item.track], 0)}
              >
                <Artwork
                  url={item.track.artwork_url}
                  alt={item.track.title}
                  size={40}
                  className="room-sugg-art"
                />
                <div className="comm-listener-info">
                  <div className="comm-listener-name">{item.track.title}</div>
                  <div className="comm-listener-sub">{artistLabel(item.track.artists)}</div>
                </div>
                <span className="user-prof-recent-time">
                  {formatRelativeListenTime(item.played_at_ms, lang)}
                </span>
              </button>
            ))}
          </div>
        </section>
      )}
    </>
    ) : null;

  const heroClasses = [
    "user-prof-hero",
    "user-prof-anim",
    customBannerImg ? "has-banner" : "",
    pStyle.layout !== "classic" ? `layout-${pStyle.layout}` : "",
  ]
    .filter(Boolean)
    .join(" ");

  return (
    <div
      className={`view user-prof-page${studioOpen && !studioCollapsed ? " is-studio-open" : ""}`}
      style={styleVars}
    >
      {/* Бесшовный полнооконный фон профиля (полностью изолирован от обоев и прозрачности клиента зрителя) */}
      <div className="user-prof-fs-backdrop" aria-hidden="true">
        {pStyle.background_mode === "color" && <div className="user-prof-fs-color" />}
        {pStyle.background_mode !== "none" && pStyle.background_mode !== "color" && pageBgImgUrl && (
          <>
            <div
              className="user-prof-fs-img"
              style={{
                backgroundImage: safeCssUrl(pageBgImgUrl),
                ...profileBackgroundImgStyle(pStyle),
              }}
            />
            <div className="user-prof-fs-dim" />
            <div className="user-prof-fs-bottom-fade" />
          </>
        )}
        {hasAccent && pStyle.background_mode !== "color" && (
          <div className="user-prof-fs-accent-glow" />
        )}
      </div>

      <div className="user-prof-topbar">
        <button type="button" className="btn-back-pill" onClick={goBack}>
          {lang === "ru" ? "← Назад" : "← Back"}
        </button>

        {isOwnProfile && (
          <button
            type="button"
            className={`user-prof-edit-btn${studioOpen ? " active" : ""}`}
            onClick={() => {
              if (studioOpen) {
                handleRequestCloseStudio();
              } else {
                openStudioFromProfile(profile);
              }
            }}
          >
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <path d="M12 20h9" />
              <path d="M16.5 3.5a2.121 2.121 0 1 1 3 3L7 19l-4 1 1-4L16.5 3.5z" />
            </svg>
            <span>
              {studioOpen
                ? lang === "ru"
                  ? "Закрыть редактор"
                  : "Close editor"
                : lang === "ru"
                  ? "Оформить профиль"
                  : "Customize profile"}
            </span>
          </button>
        )}
      </div>

      {/* 1) Раскладка «Боковая панель» — полноценный 2-колоночный профиль */}
      {pStyle.layout === "sidebar" ? (
        <div className="user-prof-sidebar-grid">
          <aside className="user-prof-sidebar-rail user-prof-anim">
            <div className="user-prof-sidebar-card">
              <div
                className={`user-prof-sidebar-banner${studioOpen && croppingBanner && customBannerImg ? " user-prof-banner-cropping" : ""}`}
                onPointerDown={handleBannerPointerDown}
                onPointerMove={handleBannerPointerMove}
                onPointerUp={handleBannerPointerUp}
                onPointerCancel={handleBannerPointerUp}
              >
                {customBannerImg && (
                  <img
                    key={customBannerImg}
                    src={customBannerImg}
                    alt=""
                    draggable={false}
                    style={profileBannerImgStyle(pStyle)}
                  />
                )}
                <div className="user-prof-banner-dim" />
                <div className="user-prof-banner-fade" />
                {studioOpen && croppingBanner && customBannerImg && (
                  <span className="user-prof-crop-badge">
                    {lang === "ru" ? "Тяните кадр мышкой" : "Drag to adjust"}
                  </span>
                )}
              </div>

              <div className="user-prof-sidebar-body">
                <div className="user-prof-sidebar-avatar">
                  <UserAvatar user={u} size={86} showOnline />
                </div>

                <div className="user-prof-sidebar-name-row">
                  <h1 className={nameClasses} style={{ fontSize: 23 }}>
                    {displayName}
                  </h1>
                  <TierBadge badge={u.plan_badge} compact />
                </div>

                <div className="user-prof-handle">@{u.username}</div>

                {u.status && <span className="user-prof-status-pill">{u.status}</span>}

                <div className="user-prof-sidebar-actions">{renderActionButtons()}</div>

                {effectiveBio && (
                  <p className="user-prof-bio" style={{ textAlign: "center" }}>
                    {effectiveBio}
                  </p>
                )}

                {u.current_track && (
                  <button
                    type="button"
                    className="user-prof-now-listening"
                    style={{ alignSelf: "center", maxWidth: "100%" }}
                    onClick={() => void playTracks([u.current_track!], 0)}
                  >
                    <span
                      style={{
                        overflow: "hidden",
                        textOverflow: "ellipsis",
                        whiteSpace: "nowrap",
                      }}
                    >
                      {u.current_track.title}
                      {u.current_track.artists?.length ? ` — ${u.current_track.artists[0]}` : ""}
                    </span>
                  </button>
                )}
              </div>
            </div>

            {(hasRegDate || friendsCountVisible) && (
              <div className="user-prof-sidebar-meta-card">
                {hasRegDate && (
                  <>
                    <div>{reg.tenureStr}</div>
                    <div>
                      {lang === "ru" ? "Регистрация:" : "Joined:"} {reg.dateStr}
                    </div>
                  </>
                )}
                {friendsCountVisible && (
                  <div>
                    {profile.friends_count}{" "}
                    {lang === "ru"
                      ? pluralRu(profile.friends_count, "друг", "друга", "друзей")
                      : profile.friends_count === 1
                        ? "friend"
                        : "friends"}
                  </div>
                )}
              </div>
            )}

            {pLinks.length > 0 && (
              <div className="user-prof-sidebar-links">
                <div className="user-prof-sidebar-links-title">
                  {lang === "ru" ? "Ссылки" : "Links"}
                </div>
                {pLinks.map((lnk, idx) => (
                  <button
                    key={`${lnk.kind}-${idx}`}
                    type="button"
                    className="user-prof-sidebar-link-row"
                    onClick={() => {
                      if (/^https:\/\//i.test(lnk.url)) {
                        void api.openUrl(lnk.url);
                      }
                    }}
                    title={lnk.url}
                  >
                    <ProfileLinkIcon kind={lnk.kind} size={14} />
                    <span
                      style={{
                        overflow: "hidden",
                        textOverflow: "ellipsis",
                        whiteSpace: "nowrap",
                      }}
                    >
                      {lnk.label || lnk.kind}
                    </span>
                  </button>
                ))}
              </div>
            )}
          </aside>

          <div className="user-prof-sidebar-main">
            {renderStatsSection()}
            {pFavoriteArtists.length > 0 && pShowcase.length > 0 ? (
              <div
                className="user-prof-sidebar-media-row"
                data-artist-count={pFavoriteArtists.length}
                data-showcase-many={pShowcase.length > 5 ? "1" : "0"}
              >
                {renderShowcaseSection(true)}
                {renderFavoriteArtistsSection(true)}
              </div>
            ) : (
              <>
                {renderFavoriteArtistsSection(false)}
                {renderShowcaseSection(false)}
              </>
            )}
            {renderTopsAndRecent(true)}
          </div>
        </div>
      ) : (
        /* 2) Раскладки «Классический», «По центру» и «Погружение» */
        <>
          <section className={heroClasses}>
            {customBannerImg ? (
              <div
                className={`user-prof-banner-media${studioOpen && croppingBanner ? " user-prof-banner-cropping" : ""}`}
                onPointerDown={handleBannerPointerDown}
                onPointerMove={handleBannerPointerMove}
                onPointerUp={handleBannerPointerUp}
                onPointerCancel={handleBannerPointerUp}
              >
                <img
                  key={customBannerImg}
                  src={customBannerImg}
                  alt=""
                  draggable={false}
                  style={profileBannerImgStyle(pStyle)}
                />
                <div className="user-prof-banner-dim" />
                <div className="user-prof-banner-fade" />
                {studioOpen && croppingBanner && (
                  <span className="user-prof-crop-badge">
                    {lang === "ru" ? "Тяните, чтобы выровнять кадр" : "Drag to adjust framing"}
                  </span>
                )}
              </div>
            ) : (
              <>
                {ambientFallbackImg && (
                  <div
                    className="user-prof-banner-bg"
                    style={{ backgroundImage: safeCssUrl(ambientFallbackImg) }}
                  />
                )}
                <div className="user-prof-hero-scrim" />
              </>
            )}

            <div className="user-prof-hero-content">
              <div className="user-prof-avatar-wrap">
                <UserAvatar
                  user={u}
                  size={pStyle.layout === "immersive" ? 78 : 92}
                  showOnline
                />
              </div>

              <div className="user-prof-identity">
                <div className="user-prof-name-row">
                  <h1 className={nameClasses}>{displayName}</h1>
                  <span className="user-prof-handle">@{u.username}</span>
                  <TierBadge badge={u.plan_badge} />
                  {u.status && <span className="user-prof-status-pill">{u.status}</span>}
                </div>

                {effectiveBio && <p className="user-prof-bio">{effectiveBio}</p>}

                {pLinks.length > 0 && (
                  <div className="user-prof-links-row">
                    {pLinks.map((lnk, idx) => (
                      <button
                        key={`${lnk.kind}-${idx}`}
                        type="button"
                        className="user-prof-link-pill"
                        onClick={() => {
                          if (/^https:\/\//i.test(lnk.url)) {
                            void api.openUrl(lnk.url);
                          }
                        }}
                        title={lnk.url}
                      >
                        <ProfileLinkIcon kind={lnk.kind} size={13} />
                        <span>{lnk.label || lnk.kind}</span>
                      </button>
                    ))}
                  </div>
                )}

                {(hasRegDate || friendsCountVisible) && (
                  <div className="user-prof-meta-line">
                    {hasRegDate && (
                      <>
                        <span>{reg.tenureStr}</span>
                        <span>·</span>
                        <span>
                          {lang === "ru" ? "Регистрация:" : "Joined:"} {reg.dateStr}
                        </span>
                      </>
                    )}
                    {hasRegDate && friendsCountVisible && <span>·</span>}
                    {friendsCountVisible && (
                      <span>
                        {profile.friends_count}{" "}
                        {lang === "ru"
                          ? pluralRu(profile.friends_count, "друг", "друга", "друзей")
                          : profile.friends_count === 1
                            ? "friend"
                            : "friends"}
                      </span>
                    )}
                  </div>
                )}

                {u.current_track && (
                  <button
                    type="button"
                    className="user-prof-now-listening"
                    onClick={() => void playTracks([u.current_track!], 0)}
                  >
                    <span>
                      {lang === "ru" ? "Сейчас слушает:" : "Listening to:"} {u.current_track.title}
                      {u.current_track.artists?.length ? ` — ${u.current_track.artists[0]}` : ""}
                    </span>
                  </button>
                )}
              </div>

              <div className="user-prof-actions">{renderActionButtons()}</div>
            </div>
          </section>

          {/* В раскладке «По центру» Витрина идёт сразу под шапкой для максимального акцента */}
          {pStyle.layout === "centered" ? (
            <>
              {renderFavoriteArtistsSection()}
              {renderShowcaseSection()}
              {renderStatsSection()}
              {renderTopsAndRecent(false)}
            </>
          ) : (
            <>
              {renderStatsSection()}
              {renderFavoriteArtistsSection()}
              {renderShowcaseSection()}
              {renderTopsAndRecent(pStyle.layout === "immersive")}
            </>
          )}
        </>
      )}

      {roomSwitch.modal}

      {studioOpen && isOwnProfile && draft && (
        <ProfileStudioDrawer
          lang={lang}
          username={profile.user.username}
          draft={draft}
          isDirty={isStudioDirty}
          saving={studioSaving}
          activeTab={studioTab}
          collapsed={studioCollapsed}
          croppingBanner={croppingBanner}
          canCustomProfile={paywall.canCustomProfile}
          canAnimatedAvatar={paywall.canAnimatedAvatar}
          canAnimatedBanner={paywall.canAnimatedBanner}
          maxProfileLinks={paywall.maxProfileLinks}
          maxShowcaseItems={paywall.maxShowcaseItems}
          maxFavoriteArtists={paywall.maxFavoriteArtists}
          onLockedClick={paywall.openPaywall}
          onChangeTab={setStudioTab}
          onToggleCollapsed={() => setStudioCollapsed((c) => !c)}
          onToggleCropBanner={(active) => {
            setCroppingBanner(active);
            if (active) {
              setStudioTab("media");
              document.querySelector<HTMLElement>(".content")?.scrollTo({
                top: 0,
                behavior: "smooth",
              });
            }
          }}
          onChangeDraft={handleChangeDraft}
          onChangeStyle={handleChangeDraftStyle}
          onSave={() => void handleSaveStudio()}
          onDiscard={handleDiscardStudio}
          onRequestClose={handleRequestCloseStudio}
          showToast={showToast}
        />
      )}

      {confirmDiscardOpen && (
        <ConfirmModal
          lang={lang}
          title={lang === "ru" ? "Закрыть без сохранения?" : "Discard unsaved changes?"}
          text={
            lang === "ru"
              ? "У вас есть несохранённые изменения профиля. Если закрыть редактор, они будут сброшены."
              : "You have unsaved profile changes. Closing the editor will discard them."
          }
          confirmText={lang === "ru" ? "Закрыть" : "Discard"}
          onConfirm={() => {
            setConfirmDiscardOpen(false);
            setStudioOpen(false);
            setCroppingBanner(false);
          }}
          onClose={() => setConfirmDiscardOpen(false)}
        />
      )}
    </div>
  );
}
