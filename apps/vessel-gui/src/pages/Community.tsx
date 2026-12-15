import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { listen } from "@tauri-apps/api/event";
import { useApp } from "../store";
import { resolveArtworkUrl, safeCssUrl } from "../lib/utils";
import { ThemeSlot } from "../themes/ThemeSlot";
import * as api from "../api/commands";
import type {
  CommunityOverviewResponse,
  CommunityUser,
  ListenerEntry,
  RoomDetail,
  RoomSummary,
} from "../api/types";
import anim from "./RoomTransitions.module.css";

let cachedCommunityOverview: {
  userId: string | null;
  data: CommunityOverviewResponse;
} | null = null;

function CommunityRoomsSkeleton() {
  return (
    <div className={anim.commRoomSkelStrip} aria-busy="true">
      {[0, 1].map((i) => (
        <div key={i} className={anim.commRoomSkelCard}>
          <div className={anim.commRoomSkelAvatars}>
            <div className={`${anim.skel} ${anim.skelCircle}`} style={{ width: 28, height: 28 }} />
            <div className={`${anim.skel} ${anim.skelCircle}`} style={{ width: 28, height: 28 }} />
          </div>
          <div className={anim.skel} style={{ width: `${68 - i * 14}%`, height: 16 }} />
          <div className={anim.skel} style={{ width: "52%", height: 12 }} />
        </div>
      ))}
    </div>
  );
}

function CommunityListenersSkeleton() {
  return (
    <div className={anim.commListenerSkelList} aria-busy="true">
      {[0, 1, 2, 3, 4, 5].map((i) => (
        <div key={i} className={anim.commListenerSkelRow}>
          <div className={anim.skel} style={{ width: 16, height: 14, flexShrink: 0 }} />
          <div className={`${anim.skel} ${anim.skelCircle}`} style={{ width: 34, height: 34 }} />
          <div className={anim.roomSkelRowMeta}>
            <div className={anim.skel} style={{ width: `${54 - i * 4}%`, height: 14 }} />
            <div className={anim.skel} style={{ width: `${36 - i * 2}%`, height: 11 }} />
          </div>
          <div className={`${anim.skel} ${anim.skelPill}`} style={{ width: 42, height: 22, flexShrink: 0 }} />
        </div>
      ))}
    </div>
  );
}

function pluralRu(n: number, one: string, few: string, many: string): string {
  const mod10 = n % 10;
  const mod100 = n % 100;
  if (mod10 === 1 && mod100 !== 11) return one;
  if (mod10 >= 2 && mod10 <= 4 && (mod100 < 12 || mod100 > 14)) return few;
  return many;
}

export function formatDurationBadge(totalMs: number, lang: "ru" | "en"): string {
  const safeMs = Math.max(0, totalMs);
  if (safeMs > 0 && safeMs < 60_000) {
    const secs = Math.max(1, Math.round(safeMs / 1000));
    return lang === "ru" ? `${secs} с` : `${secs}s`;
  }
  const mins = Math.round(safeMs / 60_000);
  if (mins < 60) {
    return lang === "ru" ? `${mins} м` : `${mins} m`;
  }
  const hours = Math.floor(mins / 60);
  const formatted = hours.toLocaleString(lang === "ru" ? "ru-RU" : "en-US");
  return lang === "ru" ? `${formatted} ч` : `${formatted} h`;
}

export function formatPlays(plays: number, lang: "ru" | "en"): string {
  const num = plays.toLocaleString(lang === "ru" ? "ru-RU" : "en-US");
  if (lang === "ru") {
    return `${num} ${pluralRu(plays, "прослушивание", "прослушивания", "прослушиваний")}`;
  }
  return `${num} ${plays === 1 ? "play" : "plays"}`;
}

function formatMembersCount(count: number, max: number, lang: "ru" | "en"): string {
  if (lang === "ru") {
    return `${count} ${pluralRu(count, "участник", "участника", "участников")} из ${max}`;
  }
  return `${count} of ${max}`;
}

function userDisplayName(u: CommunityUser): string {
  return (u.display_name || u.username || "User").trim();
}

export function resolveRoomMemberAvatar(
  user: CommunityUser | null | undefined,
  members?: Array<{ user: CommunityUser }> | null,
): string | null | undefined {
  if (user?.avatar_url && user.avatar_url.trim().length > 0) {
    return user.avatar_url;
  }
  if (!user?.id || !members?.length) {
    return user?.avatar_url;
  }
  const member = members.find((m) => m.user.id === user.id);
  return member?.user.avatar_url ?? user.avatar_url;
}

export function UserAvatar({
  user,
  size = 36,
  showOnline = false,
  members,
}: {
  user: CommunityUser;
  size?: number;
  showOnline?: boolean;
  members?: Array<{ user: CommunityUser }> | null;
}) {
  const { activeRoom } = useApp();
  const [imgErr, setImgErr] = useState(false);
  const rawAvatarUrl = resolveRoomMemberAvatar(user, members ?? activeRoom?.members);
  const url = resolveArtworkUrl(rawAvatarUrl);
  const letter = userDisplayName(user).slice(0, 1).toUpperCase() || "?";

  useEffect(() => {
    setImgErr(false);
  }, [url]);

  return (
    <div
      className="comm-avatar-wrap"
      style={{ width: size, height: size }}
    >
      {url && !imgErr ? (
        <img
          src={url}
          alt={userDisplayName(user)}
          className="comm-avatar-img"
          onError={() => setImgErr(true)}
        />
      ) : (
        <span
          className="comm-avatar-fallback"
          style={{ fontSize: Math.max(11, Math.round(size * 0.42)) }}
        >
          {letter}
        </span>
      )}
      {showOnline && user.online && <span className="comm-online-dot" />}
    </div>
  );
}

export function Community() {
  const {
    state,
    lang,
    navigateTo,
    showToast,
    openAuthModal,
    activeRoom,
    setActiveRoom,
  } = useApp();

  const isAuth = state?.account_state.kind === "authenticated";
  const isOffline = Boolean(state?.server_offline);
  const myUserId =
    state?.account_state.kind === "authenticated" ? state.account_state.user_id : null;

  const initialOverview =
    cachedCommunityOverview && cachedCommunityOverview.userId === myUserId
      ? cachedCommunityOverview.data
      : null;
  const [overview, setOverview] = useState<CommunityOverviewResponse | null>(initialOverview);
  const [loading, setLoading] = useState(!initialOverview);
  const [joiningRoomId, setJoiningRoomId] = useState<string | null>(null);

  // Join by code inline input
  const [codeOpen, setCodeOpen] = useState(false);
  const [joinCode, setJoinCode] = useState("");
  const [joining, setJoining] = useState(false);

  // Create room popover
  const [createOpen, setCreateOpen] = useState(false);
  const [roomTitle, setRoomTitle] = useState("");
  const [maxMembers, setMaxMembers] = useState(2);
  const [isPrivate, setIsPrivate] = useState(false);
  const [creating, setCreating] = useState(false);

  // Anchored friends search / requests popover next to "+ Добавить друга"
  const [friendsPopoverOpen, setFriendsPopoverOpen] = useState(false);
  const [friendSearchQuery, setFriendSearchQuery] = useState("");
  const [friendSearchResults, setFriendSearchResults] = useState<CommunityUser[]>([]);
  const [searchingUsers, setSearchingUsers] = useState(false);

  const createPopoverRef = useRef<HTMLDivElement | null>(null);
  const friendsHeadRef = useRef<HTMLDivElement | null>(null);
  const friendsBtnRef = useRef<HTMLButtonElement | null>(null);
  const friendsPopoverElRef = useRef<HTMLDivElement | null>(null);
  const [friendsPopoverPos, setFriendsPopoverPos] = useState<{
    left: number;
    top?: number;
    bottom?: number;
    maxHeight: number;
  } | null>(null);
  const codeInputRef = useRef<HTMLInputElement | null>(null);

  const loadOverview = useCallback(
    async (silent = false) => {
      if (isOffline) {
        if (!silent) setLoading(false);
        return;
      }
      if (!silent) setLoading(true);
      try {
        const data = await api.communityOverview();
        cachedCommunityOverview = { userId: myUserId, data };
        setOverview(data);
        if (data.my_room !== undefined) {
          setActiveRoom(data.my_room ?? null);
        }
      } catch (err) {
        if (!silent) {
          showToast(String(err), true);
        }
      } finally {
        if (!silent) setLoading(false);
      }
    },
    [setActiveRoom, showToast, isOffline, myUserId],
  );

  useEffect(() => {
    const onReconnected = () => {
      void loadOverview(Boolean(overview));
    };
    window.addEventListener("vessel:server-reconnected", onReconnected);

    if (isOffline) {
      setLoading(false);
      return () => {
        window.removeEventListener("vessel:server-reconnected", onReconnected);
      };
    }

    if (cachedCommunityOverview && cachedCommunityOverview.userId !== myUserId) {
      cachedCommunityOverview = null;
      setOverview(null);
    }
    const hasFreshCache =
      cachedCommunityOverview !== null && cachedCommunityOverview.userId === myUserId;
    void loadOverview(hasFreshCache);
    const timer = window.setInterval(() => {
      void loadOverview(true);
    }, 5000);
    let debounceTimer: number | null = null;
    const unlisten = listen<string>("vessel:community-updated", () => {
      if (debounceTimer !== null) {
        window.clearTimeout(debounceTimer);
      }
      debounceTimer = window.setTimeout(() => {
        debounceTimer = null;
        void loadOverview(true);
      }, 220);
    });
    return () => {
      window.removeEventListener("vessel:server-reconnected", onReconnected);
      window.clearInterval(timer);
      if (debounceTimer !== null) {
        window.clearTimeout(debounceTimer);
      }
      void unlisten.then((fn) => fn());
    };
  }, [loadOverview, isAuth, isOffline]);

  useEffect(() => {
    if (codeOpen) {
      window.setTimeout(() => codeInputRef.current?.focus(), 40);
    }
  }, [codeOpen]);

  useEffect(() => {
    if (!createOpen) return;
    const onMouseDown = (e: MouseEvent) => {
      if (createPopoverRef.current && !createPopoverRef.current.contains(e.target as Node)) {
        setCreateOpen(false);
      }
    };
    window.addEventListener("mousedown", onMouseDown);
    return () => window.removeEventListener("mousedown", onMouseDown);
  }, [createOpen]);

  useEffect(() => {
    if (!friendsPopoverOpen) return;
    const onMouseDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (
        friendsHeadRef.current?.contains(target) ||
        friendsPopoverElRef.current?.contains(target)
      ) {
        return;
      }
      setFriendsPopoverOpen(false);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setFriendsPopoverOpen(false);
      }
    };
    window.addEventListener("mousedown", onMouseDown);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("mousedown", onMouseDown);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [friendsPopoverOpen]);

  useLayoutEffect(() => {
    if (!friendsPopoverOpen) {
      setFriendsPopoverPos(null);
      return;
    }
    const updatePosition = () => {
      const anchor = friendsBtnRef.current ?? friendsHeadRef.current;
      if (!anchor) return;
      const rect = anchor.getBoundingClientRect();
      const vw = window.innerWidth;
      const vh = window.innerHeight;
      const margin = 12;
      const bottomSafe = 96; // Оставляем зазор над плавающим BottomPlayer
      const width = Math.min(370, Math.round(vw * 0.88));
      const left = Math.max(margin, Math.min(rect.right - width, vw - width - margin));
      const spaceBelow = vh - bottomSafe - (rect.bottom + 10);
      const spaceAbove = rect.top - 10 - margin;
      const desiredHeight = 360;

      if (spaceBelow < desiredHeight && spaceAbove > spaceBelow) {
        setFriendsPopoverPos({
          left,
          bottom: Math.max(margin, vh - rect.top + 10),
          maxHeight: Math.min(440, Math.max(200, Math.floor(spaceAbove))),
        });
      } else {
        setFriendsPopoverPos({
          left,
          top: Math.max(margin, rect.bottom + 10),
          maxHeight: Math.min(440, Math.max(200, Math.floor(spaceBelow))),
        });
      }
    };

    updatePosition();
    const scrollEl = friendsHeadRef.current?.closest(".content");
    window.addEventListener("resize", updatePosition);
    scrollEl?.addEventListener("scroll", updatePosition, { passive: true });
    return () => {
      window.removeEventListener("resize", updatePosition);
      scrollEl?.removeEventListener("scroll", updatePosition);
    };
  }, [friendsPopoverOpen]);

  useEffect(() => {
    if (!friendsPopoverOpen || !isAuth) return;
    const t = window.setTimeout(() => {
      setSearchingUsers(true);
      void api
        .communityFriendsSearch(friendSearchQuery)
        .then((res) => setFriendSearchResults(res.users || []))
        .catch(() => {})
        .finally(() => setSearchingUsers(false));
    }, 200);
    return () => window.clearTimeout(t);
  }, [friendsPopoverOpen, friendSearchQuery, isAuth]);

  const currentRoom: RoomDetail | null = activeRoom ?? overview?.my_room ?? null;

  // Не скрываем созданную пользователем публичную комнату из общего списка,
  // чтобы она всегда была видна и в публичных комнатах.
  const publicRooms = useMemo(() => overview?.public_rooms || [], [overview?.public_rooms]);

  const handleCreateRoom = async () => {
    if (!isAuth) {
      openAuthModal();
      return;
    }
    const clean = roomTitle.trim();
    if (!clean) {
      showToast(lang === "ru" ? "Введите название комнаты" : "Enter room title", true);
      return;
    }
    setCreating(true);
    try {
      const resp = await api.communityRoomCreate({
        title: clean,
        maxMembers,
        isPrivate,
      });
      setActiveRoom(resp.room);
      setCreateOpen(false);
      setRoomTitle("");
      setIsPrivate(false);
      setMaxMembers(2);
      showToast(
        lang === "ru"
          ? `Комната «${resp.room.summary.title}» создана`
          : `Room "${resp.room.summary.title}" created`,
      );
      void loadOverview(true);
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setCreating(false);
    }
  };

  const handleJoinByCode = async () => {
    if (!isAuth) {
      openAuthModal();
      return;
    }
    const code = joinCode.trim().toUpperCase();
    if (!code) return;
    setJoining(true);
    try {
      const resp = await api.communityRoomJoin({ code });
      setActiveRoom(resp.room);
      setJoinCode("");
      setCodeOpen(false);
      navigateTo("room");
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setJoining(false);
    }
  };

  const handleJoinPublicRoom = async (room: RoomSummary) => {
    if (joiningRoomId) return;
    if (currentRoom && currentRoom.summary.id === room.id) {
      navigateTo("room");
      return;
    }
    if (!isAuth) {
      openAuthModal();
      return;
    }
    setJoiningRoomId(room.id);
    try {
      const resp = await api.communityRoomJoin({ roomId: room.id });
      setActiveRoom(resp.room);
      navigateTo("room");
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setJoiningRoomId(null);
    }
  };

  const handleLeaveOrCloseMyRoom = async (e: React.MouseEvent) => {
    e.stopPropagation();
    if (!currentRoom) return;
    const isOwner = myUserId === currentRoom.summary.owner.id;
    try {
      if (isOwner) {
        await api.communityRoomClose(currentRoom.summary.id);
        showToast(lang === "ru" ? "Комната закрыта" : "Room closed");
      } else {
        await api.communityRoomLeave(currentRoom.summary.id);
        showToast(lang === "ru" ? "Вы вышли из комнаты" : "Left room");
      }
      setActiveRoom(null);
      void loadOverview(true);
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleCopyCode = async (e: React.MouseEvent, code: string) => {
    e.stopPropagation();
    try {
      await navigator.clipboard.writeText(code);
      showToast(lang === "ru" ? `Код скопирован: ${code}` : `Code copied: ${code}`);
    } catch {
      showToast(code);
    }
  };

  const handleSendFriendRequest = async (userId: string) => {
    if (!isAuth) {
      openAuthModal();
      return;
    }
    try {
      const res = await api.communityFriendsRequest({ userId });
      if (res === "accepted") {
        showToast(lang === "ru" ? "Заявка принята, теперь вы друзья" : "Friend request accepted");
      } else if (res === "already_friends") {
        showToast(lang === "ru" ? "Вы уже друзья" : "Already friends");
      } else if (res === "already_sent") {
        showToast(lang === "ru" ? "Заявка уже отправлена" : "Request already sent");
      } else {
        showToast(lang === "ru" ? "Заявка в друзья отправлена" : "Friend request sent");
      }
      void loadOverview(true);
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleAcceptFriend = async (userId: string) => {
    try {
      await api.communityFriendsAccept(userId);
      showToast(lang === "ru" ? "Добавлен в друзья" : "Friend added");
      void loadOverview(true);
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleRemoveFriend = async (userId: string) => {
    try {
      await api.communityFriendsRemove(userId);
      void loadOverview(true);
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const openUserProfile = (userId: string) => {
    navigateTo("user-profile", { userId });
  };

  const friendIds = useMemo(() => {
    const s = new Set<string>();
    for (const f of overview?.friends || []) s.add(f.user.id);
    return s;
  }, [overview?.friends]);

  const outgoingIds = useMemo(() => {
    const s = new Set<string>();
    for (const r of overview?.outgoing_requests || []) s.add(r.user.id);
    return s;
  }, [overview?.outgoing_requests]);

  const incomingIds = useMemo(() => {
    const s = new Set<string>();
    for (const r of overview?.incoming_requests || []) s.add(r.user.id);
    return s;
  }, [overview?.incoming_requests]);

  const renderLeaderboardRow = (entry: ListenerEntry, isPinnedSelf = false) => (
    <button
      key={`${entry.user.id}${isPinnedSelf ? "-self" : ""}`}
      type="button"
      className={`comm-listener-row${isPinnedSelf ? " pinned-self" : ""}`}
      onClick={() => openUserProfile(entry.user.id)}
    >
      <span className="comm-listener-rank">{entry.rank}</span>
      <UserAvatar user={entry.user} size={38} showOnline />
      <div className="comm-listener-info">
        <div className="comm-listener-name">
          <span>{userDisplayName(entry.user)}</span>
          {entry.user.id === myUserId && (
            <span className="comm-you-badge">{lang === "ru" ? "Вы" : "You"}</span>
          )}
        </div>
        <div className="comm-listener-sub">
          {isPinnedSelf
            ? lang === "ru"
              ? `Вы на ${entry.rank} месте, ${formatPlays(entry.play_count, lang)}`
              : `Ranked #${entry.rank}, ${formatPlays(entry.play_count, lang)}`
            : formatPlays(entry.play_count, lang)}
        </div>
      </div>
      <span className="comm-listener-hours">
        {formatDurationBadge(entry.total_played_ms, lang)}
      </span>
    </button>
  );

  const friends = overview?.friends || [];
  const incoming = overview?.incoming_requests || [];
  const allTime = overview?.listeners.all_time || [];
  const monthly = overview?.listeners.monthly || [];
  const myAllTime = overview?.listeners.my_all_time ?? null;
  const myMonthly = overview?.listeners.my_monthly ?? null;
  const showMyAllTimePinned = Boolean(
    myAllTime && !allTime.some((e) => e.user.id === myAllTime.user.id),
  );
  const showMyMonthlyPinned = Boolean(
    myMonthly && !monthly.some((e) => e.user.id === myMonthly.user.id),
  );

  const renderRoomCard = (
    room: RoomSummary,
    options?: {
      isCurrent?: boolean;
      isPrivate?: boolean;
    },
  ) => {
    const cover = resolveArtworkUrl(room.current_track?.artwork_url);
    const isFull = room.member_count >= room.max_members;
    const isCurrent = Boolean(options?.isCurrent);
    const isJoiningThis = joiningRoomId === room.id;
    return (
      <div
        key={isCurrent ? `my-${room.id}` : room.id}
        role="button"
        tabIndex={0}
        className={`comm-room-card${isFull ? " full" : ""}${isCurrent ? " current" : ""}${isJoiningThis ? ` ${anim.commRoomJoining}` : ""}`}
        onClick={() => void (isCurrent ? navigateTo("room") : handleJoinPublicRoom(room))}
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            void (isCurrent ? navigateTo("room") : handleJoinPublicRoom(room));
          }
        }}
      >
        {cover && (
          <div
            className="comm-room-card-glow"
            style={{ backgroundImage: safeCssUrl(cover) }}
          />
        )}
        <ThemeSlot name="room.ticket" room={room} />
        <div className="comm-room-card-inner">
          <div className="comm-room-card-top">
            <div className="comm-room-avatars">
              {room.members_preview.slice(0, 3).map((m) => (
                <UserAvatar key={m.id} user={m} size={30} />
              ))}
            </div>
            {isCurrent && (
              <div className="comm-room-card-actions">
                <button
                  type="button"
                  className="comm-card-mini-act"
                  onClick={(e) => void handleCopyCode(e, room.code)}
                  title={lang === "ru" ? `Код: ${room.code}` : `Code: ${room.code}`}
                >
                  {room.code}
                </button>
                <button
                  type="button"
                  className="comm-card-mini-act danger"
                  onClick={(e) => void handleLeaveOrCloseMyRoom(e)}
                  title={
                    myUserId === room.owner.id
                      ? lang === "ru"
                        ? "Закрыть комнату"
                        : "Close room"
                      : lang === "ru"
                        ? "Выйти из комнаты"
                        : "Leave room"
                  }
                >
                  ✕
                </button>
              </div>
            )}
          </div>

          <div className="comm-room-card-title" title={room.title}>
            {room.title}
          </div>

          <div className="comm-room-card-footer">
            <span className="comm-room-owner">
              {userDisplayName(room.owner)}
            </span>
            <span className="comm-room-cap">
              {formatMembersCount(room.member_count, room.max_members, lang)}
            </span>
          </div>
        </div>
      </div>
    );
  };

  return (
    <div className={`view comm-page ${anim.commPageIn}`}>
      {isOffline && (
        <div className="vessel-offline-banner">
          <div className="vessel-offline-banner-text">
            <div className="vessel-offline-banner-title">
              {lang === "ru"
                ? "Сообщество недоступно в офлайн-режиме"
                : "Community is unavailable offline"}
            </div>
            <div className="vessel-offline-banner-sub">
              {lang === "ru"
                ? "Нет подключения к серверу Vessel. Комнаты, рейтинг слушателей и друзья обновятся автоматически при подключении."
                : "No connection to Vessel Server. Rooms, leaderboard and friends will reload automatically once reconnected."}
            </div>
          </div>
        </div>
      )}

      {!isAuth && !isOffline && (
        <div className="comm-auth-banner">
          <div>
            <div className="comm-auth-banner-title">
              {lang === "ru"
                ? "Войдите в аккаунт Vessel для доступа ко всем функциям сообщества"
                : "Sign in to Vessel to use friends and listening rooms"}
            </div>
            <div className="comm-auth-banner-sub">
              {lang === "ru"
                ? "Добавляйте друзей, создавайте комнаты и слушайте музыку синхронно вместе"
                : "Add friends, create private or public rooms and listen in sync together"}
            </div>
          </div>
          <button type="button" className="comm-primary-btn" onClick={openAuthModal}>
            {lang === "ru" ? "Войти" : "Sign in"}
          </button>
        </div>
      )}

      {/* 1. Комнаты */}
      <section className="comm-section">
        <div className="comm-section-head">
          <div className="comm-rooms-title-row">
            <h2 className="comm-section-title">
              {lang === "ru" ? "Комнаты" : "Rooms"}
            </h2>

            {/* Вход по коду */}
            <div className={`comm-code-join-wrap${codeOpen ? " open" : ""}`}>
              <button
                type="button"
                className="comm-icon-action"
                onClick={() => {
                  if (!isAuth) {
                    openAuthModal();
                    return;
                  }
                  setCodeOpen((v) => !v);
                  setCreateOpen(false);
                }}
                title={lang === "ru" ? "Войти по коду" : "Join by code"}
              >
                <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.1" strokeLinecap="round" strokeLinejoin="round">
                  <path d="M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4" />
                  <polyline points="10 17 15 12 10 7" />
                  <line x1="15" y1="12" x2="3" y2="12" />
                </svg>
              </button>
              {codeOpen && (
                <form
                  className="comm-code-form"
                  onSubmit={(e) => {
                    e.preventDefault();
                    void handleJoinByCode();
                  }}
                >
                  <input
                    ref={codeInputRef}
                    type="text"
                    className="comm-code-input"
                    value={joinCode}
                    onChange={(e) => setJoinCode(e.target.value.toUpperCase())}
                    placeholder={lang === "ru" ? "Код" : "Code"}
                    maxLength={12}
                    disabled={joining}
                  />
                </form>
              )}
            </div>

            {/* Создание комнаты (+) */}
            <div className="comm-create-wrap" ref={createPopoverRef}>
              <button
                type="button"
                className={`comm-icon-action${createOpen ? " active" : ""}`}
                onClick={() => {
                  if (!isAuth) {
                    openAuthModal();
                    return;
                  }
                  setCreateOpen((v) => !v);
                  setCodeOpen(false);
                }}
                title={lang === "ru" ? "Создать комнату" : "Create room"}
              >
                <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
                  <line x1="12" y1="5" x2="12" y2="19" />
                  <line x1="5" y1="12" x2="19" y2="12" />
                </svg>
              </button>

              {createOpen && (
                <div className="comm-create-popover">
                  <form
                    className="comm-create-title-row"
                    onSubmit={(e) => {
                      e.preventDefault();
                      void handleCreateRoom();
                    }}
                  >
                    <input
                      type="text"
                      className="comm-create-input"
                      placeholder={lang === "ru" ? "Название комнаты" : "Room title"}
                      value={roomTitle}
                      onChange={(e) => setRoomTitle(e.target.value)}
                      maxLength={48}
                      autoFocus
                    />
                    <button
                      type="submit"
                      className="comm-create-confirm-btn"
                      disabled={creating || !roomTitle.trim()}
                      title={lang === "ru" ? "Создать" : "Create"}
                    >
                      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round">
                        <polyline points="20 6 9 17 4 12" />
                      </svg>
                    </button>
                  </form>

                  <div className="comm-create-row">
                    <span className="comm-create-label">
                      {lang === "ru" ? "Мест в комнате" : "Room seats"}
                    </span>
                    <div className="comm-stepper">
                      <button
                        type="button"
                        className="comm-stepper-btn"
                        disabled={maxMembers <= 2}
                        onClick={() => setMaxMembers((m) => Math.max(2, m - 1))}
                      >
                        −
                      </button>
                      <span className="comm-stepper-val">{maxMembers}</span>
                      <button
                        type="button"
                        className="comm-stepper-btn"
                        disabled={maxMembers >= 5}
                        onClick={() => setMaxMembers((m) => Math.min(5, m + 1))}
                      >
                        +
                      </button>
                    </div>
                  </div>

                  <div className="comm-create-row">
                    <span className="comm-create-label">
                      {lang === "ru" ? "Закрытая" : "Private"}
                    </span>
                    <button
                      type="button"
                      role="switch"
                      aria-checked={isPrivate}
                      className={`comm-switch${isPrivate ? " on" : ""}`}
                      onClick={() => setIsPrivate((v) => !v)}
                    >
                      <span className="comm-switch-thumb" />
                    </button>
                  </div>
                </div>
              )}
            </div>
          </div>
        </div>

        {/* Ваша текущая комната — такая же компактная карточка чуть выше публичных */}
        {currentRoom && (
          <div className="comm-my-room-block">
            <div className="comm-my-room-caption">
              {lang === "ru" ? "Сейчас ваша комната" : "Your current room"}
            </div>
            <div className="comm-rooms-strip">
              {renderRoomCard(currentRoom.summary, {
                isCurrent: true,
                isPrivate: currentRoom.summary.is_private,
              })}
            </div>
          </div>
        )}

        {/* Публичные комнаты */}
        <div className="comm-my-room-block">
          {loading && !overview ? (
            <CommunityRoomsSkeleton />
          ) : publicRooms.length === 0 ? (
            currentRoom ? (
              <div className="comm-rooms-empty-plain">
                {lang === "ru"
                  ? "Публичных комнат сейчас нет"
                  : "No public rooms right now"}
              </div>
            ) : (
              <div className="comm-empty-state comm-empty-state-rooms">
                <div className="comm-empty-title">
                  {isOffline && !overview
                    ? (lang === "ru" ? "Нет подключения к серверу" : "Server offline")
                    : (lang === "ru" ? "Нет активных комнат" : "No active rooms")}
                </div>
                <div className="comm-empty-sub">
                  {isOffline && !overview
                    ? (lang === "ru"
                        ? "Список комнат загрузится автоматически после восстановления связи"
                        : "Rooms will load automatically once reconnected")
                    : (lang === "ru"
                        ? "Создайте новую комнату и слушайте музыку вместе с друзьями"
                        : "Create a new room and listen to music together with friends")}
                </div>
              </div>
            )
          ) : (
            <>
              <div className="comm-my-room-caption">
                {lang === "ru" ? "Публичные комнаты" : "Public rooms"}
              </div>
              <div className="comm-rooms-strip">
                {publicRooms.map((room) => renderRoomCard(room))}
              </div>
            </>
          )}
        </div>
      </section>

      {/* 2. Слушатели */}
      <section className="comm-section">
        <div className="comm-section-head">
          <h2 className="comm-section-title">
            {lang === "ru" ? "Слушатели" : "Listeners"}
          </h2>
        </div>

        <div className="comm-listeners-card">
          <div className="comm-listeners-col">
            <div className="comm-listeners-col-title">
              {lang === "ru" ? "За всё время" : "All time"}
            </div>
            {loading && !overview ? (
              <CommunityListenersSkeleton />
            ) : allTime.length === 0 ? (
              <div className="comm-listeners-empty">
                {lang === "ru" ? "Пока нет данных" : "No stats yet"}
              </div>
            ) : (
              <div className={anim.commSectionIn}>
                {allTime.map((entry) => renderLeaderboardRow(entry, false))}
                {showMyAllTimePinned && myAllTime && renderLeaderboardRow(myAllTime, true)}
              </div>
            )}
          </div>

          <div className="comm-listeners-col">
            <div className="comm-listeners-col-title">
              {lang === "ru" ? "Месячные слушатели" : "Monthly listeners"}
            </div>
            {loading && !overview ? (
              <CommunityListenersSkeleton />
            ) : monthly.length === 0 ? (
              <div className="comm-listeners-empty">
                {lang === "ru" ? "Пока нет данных" : "No stats yet"}
              </div>
            ) : (
              <div className={anim.commSectionIn}>
                {monthly.map((entry) => renderLeaderboardRow(entry, false))}
                {showMyMonthlyPinned && myMonthly && renderLeaderboardRow(myMonthly, true)}
              </div>
            )}
          </div>
        </div>
      </section>

      {/* 3. Друзья (в самом низу вкладки «Общество») */}
      <section className="comm-section">
        <div className="comm-section-head" ref={friendsHeadRef}>
          <button
            type="button"
            className="comm-section-title-btn"
            onClick={() => {
              if (!isAuth) {
                openAuthModal();
                return;
              }
              setFriendsPopoverOpen((v) => !v);
              setCreateOpen(false);
              setCodeOpen(false);
            }}
          >
            <span>{lang === "ru" ? "Друзья" : "Friends"}</span>
            <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round">
              <polyline points="9 18 15 12 9 6" />
            </svg>
            {incoming.length > 0 && (
              <span className="comm-req-badge">+{incoming.length}</span>
            )}
          </button>

          {isAuth && (
            <div className="comm-friends-add-wrap">
              <button
                ref={friendsBtnRef}
                type="button"
                className={`comm-icon-action${friendsPopoverOpen ? " active" : ""}`}
                onClick={() => {
                  setFriendsPopoverOpen((v) => !v);
                  setCreateOpen(false);
                  setCodeOpen(false);
                }}
                title={lang === "ru" ? "Найти и добавить друзей" : "Find & add friends"}
              >
                <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.1" strokeLinecap="round" strokeLinejoin="round">
                  <path d="M16 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2" />
                  <circle cx="8.5" cy="7" r="4" />
                  <line x1="20" y1="8" x2="20" y2="14" />
                  <line x1="23" y1="11" x2="17" y2="11" />
                </svg>
              </button>
            </div>
          )}
        </div>

        {incoming.length > 0 && (
          <div className="comm-incoming-strip">
            {incoming.map((req) => (
              <div key={req.user.id} className="comm-incoming-pill">
                <button
                  type="button"
                  className="comm-user-hit"
                  onClick={() => openUserProfile(req.user.id)}
                >
                  <UserAvatar user={req.user} size={28} showOnline />
                  <div className="comm-incoming-meta">
                    <span className="comm-incoming-name">{userDisplayName(req.user)}</span>
                    <span className="comm-incoming-hint">
                      {lang === "ru" ? "хочет добавить вас в друзья" : "sent a friend request"}
                    </span>
                  </div>
                </button>
                <div className="comm-incoming-actions">
                  <button
                    type="button"
                    className="comm-mini-btn accept"
                    onClick={() => void handleAcceptFriend(req.user.id)}
                  >
                    {lang === "ru" ? "Принять" : "Accept"}
                  </button>
                  <button
                    type="button"
                    className="comm-mini-btn"
                    onClick={() => void handleRemoveFriend(req.user.id)}
                  >
                    {lang === "ru" ? "Скрыть" : "Decline"}
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}

        {friends.length === 0 ? (
          <div className="comm-empty-state comm-empty-state-friends">
            <div className="comm-empty-title">
              {isOffline && !overview
                ? (lang === "ru" ? "Друзья недоступны в офлайн-режиме" : "Friends unavailable offline")
                : (lang === "ru" ? "Пока нет друзей" : "No friends yet")}
            </div>
          </div>
        ) : (
          <div className="comm-friends-row">
            {friends.map((f) => (
              <div
                key={f.user.id}
                className="comm-friend-card"
                role="button"
                tabIndex={0}
                onClick={() => openUserProfile(f.user.id)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    openUserProfile(f.user.id);
                  }
                }}
              >
                <UserAvatar user={f.user} size={42} showOnline />
                <div className="comm-friend-meta">
                  <div className="comm-friend-name">{userDisplayName(f.user)}</div>
                  <div className="comm-friend-track">
                    {f.user.current_track
                      ? `${f.user.current_track.title}${
                          f.user.current_track.artists?.length
                            ? ` — ${f.user.current_track.artists[0]}`
                            : ""
                        }`
                      : f.user.online
                        ? lang === "ru"
                          ? "В сети"
                          : "Online"
                        : lang === "ru"
                          ? "Не в сети"
                          : "Offline"}
                  </div>
                </div>
                {f.user.current_room_id && (
                  <button
                    type="button"
                    className="comm-mini-btn accept"
                    onClick={(e) => {
                      e.stopPropagation();
                      void api
                        .communityRoomJoin({ roomId: f.user.current_room_id! })
                        .then((r) => {
                          setActiveRoom(r.room);
                          navigateTo("room");
                        })
                        .catch((err) => showToast(String(err), true));
                    }}
                  >
                    {lang === "ru" ? "В комнату" : "Join"}
                  </button>
                )}
              </div>
            ))}
          </div>
        )}
      </section>

      {friendsPopoverOpen &&
        isAuth &&
        friendsPopoverPos &&
        createPortal(
          <div
            ref={friendsPopoverElRef}
            className="comm-friends-popover"
            style={{
              left: friendsPopoverPos.left,
              top: friendsPopoverPos.top,
              bottom: friendsPopoverPos.bottom,
              maxHeight: friendsPopoverPos.maxHeight,
            }}
          >
            <div className="comm-popover-head">
              <span>{lang === "ru" ? "Друзья и поиск" : "Friends & search"}</span>
              <button
                type="button"
                className="comm-icon-action"
                onClick={() => setFriendsPopoverOpen(false)}
              >
                ✕
              </button>
            </div>

            <input
              type="text"
              className="comm-modal-search"
              placeholder={
                lang === "ru" ? "Поиск по нику или имени..." : "Search by username..."
              }
              value={friendSearchQuery}
              onChange={(e) => setFriendSearchQuery(e.target.value)}
              autoFocus
            />

            <div className="comm-popover-list">
              {searchingUsers ? (
                <div className="comm-modal-empty">
                  {lang === "ru" ? "Поиск..." : "Searching..."}
                </div>
              ) : friendSearchResults.length === 0 ? (
                <div className="comm-modal-empty">
                  {lang === "ru" ? "Пользователи не найдены" : "No users found"}
                </div>
              ) : (
                friendSearchResults.map((u) => {
                  const isFriend = friendIds.has(u.id);
                  const isOut = outgoingIds.has(u.id);
                  const isIn = incomingIds.has(u.id);
                  return (
                    <div key={u.id} className="comm-modal-user-row">
                      <button
                        type="button"
                        className="comm-user-hit"
                        onClick={() => {
                          setFriendsPopoverOpen(false);
                          openUserProfile(u.id);
                        }}
                      >
                        <UserAvatar user={u} size={34} showOnline />
                        <div className="comm-modal-user-meta">
                          <div className="comm-modal-user-name">{userDisplayName(u)}</div>
                          <div className="comm-modal-user-sub">@{u.username}</div>
                        </div>
                      </button>
                      {isFriend ? (
                        <button
                          type="button"
                          className="comm-ghost-btn"
                          onClick={() => void handleRemoveFriend(u.id)}
                        >
                          {lang === "ru" ? "Удалить" : "Remove"}
                        </button>
                      ) : isIn ? (
                        <button
                          type="button"
                          className="comm-mini-btn accept"
                          onClick={() => void handleAcceptFriend(u.id)}
                        >
                          {lang === "ru" ? "Принять" : "Accept"}
                        </button>
                      ) : isOut ? (
                        <span className="comm-sent-label">
                          {lang === "ru" ? "Отправлено" : "Sent"}
                        </span>
                      ) : (
                        <button
                          type="button"
                          className="comm-primary-btn"
                          onClick={() => void handleSendFriendRequest(u.id)}
                        >
                          {lang === "ru" ? "Добавить" : "Add"}
                        </button>
                      )}
                    </div>
                  );
                })
              )}
            </div>
          </div>,
          document.body,
        )}
    </div>
  );
}
