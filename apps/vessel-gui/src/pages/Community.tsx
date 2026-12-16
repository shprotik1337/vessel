import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { useApp } from "../store";
import * as api from "../api/commands";
import { onAppEvent } from "../lib/appEvents";
import type {
  CommunityOverviewResponse,
  CommunityUser,
  RoomDetail,
  RoomSummary,
} from "../api/types";
import anim from "./RoomTransitions.module.css";
import { CommunityRoomsSection } from "./community/CommunityRoomsSection";
import { CommunityListenersSection } from "./community/CommunityListenersSection";
import { CommunityFriendsSection } from "./community/CommunityFriendsSection";

let cachedCommunityOverview: {
  userId: string | null;
  data: CommunityOverviewResponse;
} | null = null;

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
  const hasOverviewRef = useRef(Boolean(initialOverview));
  hasOverviewRef.current = Boolean(overview);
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
    const offReconnected = onAppEvent("vessel:server-reconnected", () => {
      void loadOverview(hasOverviewRef.current);
    });

    if (isOffline) {
      setLoading(false);
      return () => {
        offReconnected();
      };
    }

    if (cachedCommunityOverview && cachedCommunityOverview.userId !== myUserId) {
      cachedCommunityOverview = null;
      setOverview(null);
    }
    const hasFreshCache =
      cachedCommunityOverview !== null && cachedCommunityOverview.userId === myUserId;
    void loadOverview(hasFreshCache);

    // Обновляем по push-событию от сервера (`vessel:community-updated`),
    // при возврате окна в фокус и редким 60s safety-fallback только пока окно видимо
    const onVisibilityChange = () => {
      if (document.visibilityState === "visible") {
        void loadOverview(true);
      }
    };
    document.addEventListener("visibilitychange", onVisibilityChange);
    const safetyTimer = window.setInterval(() => {
      if (document.visibilityState === "visible") {
        void loadOverview(true);
      }
    }, 60_000);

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
      offReconnected();
      document.removeEventListener("visibilitychange", onVisibilityChange);
      window.clearInterval(safetyTimer);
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

  const friends = overview?.friends || [];
  const incoming = overview?.incoming_requests || [];
  const allTime = overview?.listeners.all_time || [];
  const monthly = overview?.listeners.monthly || [];
  const myAllTime = overview?.listeners.my_all_time ?? null;
  const myMonthly = overview?.listeners.my_monthly ?? null;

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
      <CommunityRoomsSection
        isAuth={isAuth}
        isOffline={isOffline}
        loading={loading}
        hasOverview={Boolean(overview)}
        lang={lang}
        myUserId={myUserId}
        currentRoom={currentRoom}
        publicRooms={publicRooms}
        joiningRoomId={joiningRoomId}
        codeOpen={codeOpen}
        joinCode={joinCode}
        joining={joining}
        codeInputRef={codeInputRef}
        createOpen={createOpen}
        createPopoverRef={createPopoverRef}
        roomTitle={roomTitle}
        maxMembers={maxMembers}
        isPrivate={isPrivate}
        creating={creating}
        onOpenAuth={openAuthModal}
        onToggleCodeOpen={() => {
          setCodeOpen((v) => !v);
          setCreateOpen(false);
        }}
        onJoinCodeChange={setJoinCode}
        onJoinByCode={() => void handleJoinByCode()}
        onToggleCreateOpen={() => {
          setCreateOpen((v) => !v);
          setCodeOpen(false);
        }}
        onRoomTitleChange={setRoomTitle}
        onMaxMembersChange={setMaxMembers}
        onTogglePrivate={() => setIsPrivate((v) => !v)}
        onCreateRoom={() => void handleCreateRoom()}
        onOpenCurrentRoom={() => navigateTo("room")}
        onJoinPublicRoom={handleJoinPublicRoom}
        onCopyCode={handleCopyCode}
        onLeaveOrCloseMyRoom={handleLeaveOrCloseMyRoom}
      />

      {/* 2. Слушатели */}
      <CommunityListenersSection
        loading={loading}
        hasOverview={Boolean(overview)}
        allTime={allTime}
        monthly={monthly}
        myAllTime={myAllTime}
        myMonthly={myMonthly}
        myUserId={myUserId}
        lang={lang}
        onOpenUserProfile={openUserProfile}
      />

      {/* 3. Друзья (в самом низу вкладки «Общество») */}
      <CommunityFriendsSection
        isAuth={isAuth}
        isOffline={isOffline}
        hasOverview={Boolean(overview)}
        lang={lang}
        friends={friends}
        incoming={incoming}
        friendsPopoverOpen={friendsPopoverOpen}
        friendsPopoverPos={friendsPopoverPos}
        friendsHeadRef={friendsHeadRef}
        friendsBtnRef={friendsBtnRef}
        friendsPopoverElRef={friendsPopoverElRef}
        friendSearchQuery={friendSearchQuery}
        friendSearchResults={friendSearchResults}
        searchingUsers={searchingUsers}
        friendIds={friendIds}
        outgoingIds={outgoingIds}
        incomingIds={incomingIds}
        onOpenAuth={openAuthModal}
        onToggleFriendsPopover={() => {
          setFriendsPopoverOpen((v) => !v);
          setCreateOpen(false);
          setCodeOpen(false);
        }}
        onCloseFriendsPopover={() => setFriendsPopoverOpen(false)}
        onFriendSearchChange={setFriendSearchQuery}
        onOpenUserProfile={openUserProfile}
        onAcceptFriend={handleAcceptFriend}
        onRemoveFriend={handleRemoveFriend}
        onSendFriendRequest={handleSendFriendRequest}
        onJoinFriendRoom={(joinedRoom) => {
          setActiveRoom(joinedRoom);
          navigateTo("room");
        }}
        showToast={showToast}
      />
    </div>
  );
}
