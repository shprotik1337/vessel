import { useState, type Dispatch, type SetStateAction } from "react";
import * as api from "../../api/commands";
import type { Lang } from "../../i18n";
import type { MiniContextMenuState } from "../../components/MiniContextMenu";
import type { MemberContextMenu } from "./RoomMembersPanel";
import type {
  FullState,
  RoomDetail,
  RoomMemberInfo,
  RoomTrackSuggestion,
  TrackRef,
} from "../../api/types";

export interface UseRoomActionsOptions {
  room: RoomDetail | null;
  state: FullState | null;
  lang: Lang;
  isHost: boolean;
  canControl: boolean;
  myUserId: string | null;
  roomQueueLength: number;
  setActiveRoom: (room: RoomDetail | null) => void;
  navigateTo: (view: string, params?: Record<string, any>) => void;
  showToast: (msg: string, isError?: boolean) => void;
  refresh: () => Promise<void>;
  playTracks: (tracks: TrackRef[], start?: number) => Promise<void>;
  setContextMenu: Dispatch<SetStateAction<MemberContextMenu | null>>;
  setQueueMenu: Dispatch<SetStateAction<MiniContextMenuState | null>>;
}

export function useRoomActions({
  room,
  state,
  lang,
  isHost,
  canControl,
  myUserId,
  roomQueueLength,
  setActiveRoom,
  navigateTo,
  showToast,
  refresh,
  playTracks,
  setContextMenu,
  setQueueMenu,
}: UseRoomActionsOptions) {
  const [busyMemberAction, setBusyMemberAction] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsTitle, setSettingsTitle] = useState("");
  const [settingsMaxMembers, setSettingsMaxMembers] = useState(2);
  const [settingsPrivate, setSettingsPrivate] = useState(false);
  const [savingSettings, setSavingSettings] = useState(false);

  const handleOpenSettings = () => {
    if (!room) return;
    setSettingsTitle(room.summary.title);
    setSettingsMaxMembers(Math.max(2, Math.min(5, room.summary.max_members)));
    setSettingsPrivate(room.summary.is_private);
    setSettingsOpen(true);
  };

  const handleSaveSettings = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!room) return;
    const trimmed = settingsTitle.trim();
    if (!trimmed || savingSettings) return;
    setSavingSettings(true);
    try {
      const resp = await api.communityRoomUpdateSettings({
        roomId: room.summary.id,
        title: trimmed,
        maxMembers: settingsMaxMembers,
        isPrivate: settingsPrivate,
      });
      setActiveRoom(resp.room);
      setSettingsOpen(false);
      showToast(lang === "ru" ? "Настройки комнаты обновлены" : "Room settings updated");
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setSavingSettings(false);
    }
  };

  const handleCopyCode = async () => {
    if (!room) return;
    try {
      await navigator.clipboard.writeText(room.summary.code);
      showToast(
        lang === "ru"
          ? `Код скопирован: ${room.summary.code}`
          : `Code copied: ${room.summary.code}`,
      );
    } catch {
      showToast(room.summary.code);
    }
  };

  const handleLeaveOrClose = async () => {
    if (!room) return;
    try {
      if (isHost) {
        await api.communityRoomClose(room.summary.id);
        showToast(lang === "ru" ? "Комната закрыта" : "Room closed");
      } else {
        await api.communityRoomLeave(room.summary.id);
        showToast(lang === "ru" ? "Вы вышли из комнаты" : "Left room");
      }
      setActiveRoom(null);
      navigateTo("community");
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleSuggestTrack = async (track: TrackRef) => {
    if (!room) return;
    try {
      await api.communityRoomSuggest(room.summary.id, track);
      showToast(
        lang === "ru"
          ? `Трек «${track.title}» предложен создателю`
          : `Suggested "${track.title}" to host`,
      );
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleSuggestCollection = async (tracks: TrackRef[], title: string) => {
    if (!room || tracks.length === 0) return;
    try {
      await api.communityRoomSuggest(room.summary.id, tracks[0], {
        tracks,
        collectionTitle: title,
      });
      showToast(
        lang === "ru"
          ? `Альбом «${title}» (${tracks.length} треков) предложен создателю`
          : `Suggested album "${title}" (${tracks.length} tracks) to host`,
      );
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleControlQueueTrack = async (track: TrackRef) => {
    try {
      if (state?.queue_index != null) {
        await api.playNext(track);
      } else {
        await api.addToQueue(track);
      }
      await refresh();
      showToast(
        lang === "ru"
          ? `«${track.title}» добавлен в очередь комнаты`
          : `Added "${track.title}" to room queue`,
      );
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleControlPlayNowTrack = async (track: TrackRef) => {
    try {
      await playTracks([track], 0);
      await refresh();
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleControlQueueCollection = async (tracks: TrackRef[], title: string) => {
    if (tracks.length === 0) return;
    try {
      if (state?.queue_index != null) {
        for (const tr of [...tracks].reverse()) {
          await api.playNext(tr);
        }
      } else {
        for (const tr of tracks) {
          await api.addToQueue(tr);
        }
      }
      await refresh();
      showToast(
        lang === "ru"
          ? `Альбом «${title}» (${tracks.length} треков) добавлен в очередь`
          : `Added "${title}" (${tracks.length} tracks) to queue`,
      );
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleControlPlayNowCollection = async (tracks: TrackRef[], title: string) => {
    if (tracks.length === 0) return;
    try {
      await playTracks(tracks, 0);
      await refresh();
      showToast(lang === "ru" ? `Включён альбом «${title}»` : `Playing "${title}"`);
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleDecideSuggestion = async (
    suggestion: RoomTrackSuggestion,
    approve: boolean,
    playImmediately = false,
  ) => {
    if (!room) return;
    try {
      await api.communityRoomDecideSuggestion({
        roomId: room.summary.id,
        suggestionId: suggestion.id,
        approve,
        playImmediately,
      });
      await refresh();
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleHostRepeat = async () => {
    if (!canControl || !state?.player) return;
    const next =
      state.player.repeat === "off"
        ? "all"
        : state.player.repeat === "all"
          ? "one"
          : "off";
    try {
      await api.setRepeat(next);
      await refresh();
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleClearQueue = async () => {
    try {
      await api.clearQueue();
      await refresh();
      showToast(lang === "ru" ? "Очередь очищена" : "Queue cleared");
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handlePlayFromQueue = (index: number) => {
    if (!canControl || roomQueueLength === 0) return;
    void api.playQueueIndex(index).then(refresh).catch((e) => showToast(String(e), true));
  };

  const handleToggleHost = () => {
    if (!canControl) return;
    void api.togglePlayback().then(refresh).catch((e) => showToast(String(e), true));
  };

  const handleQueueContextMenu = (e: React.MouseEvent, targetTrack: TrackRef, index: number) => {
    if (!canControl) return;
    e.preventDefault();
    e.stopPropagation();
    const x = Math.min(e.clientX, window.innerWidth - 220);
    const y = Math.min(e.clientY, window.innerHeight - 260);
    setQueueMenu({ track: targetTrack, index, x: Math.max(10, x), y: Math.max(10, y) });
  };

  const handleQueuePlayNext = async (targetTrack: TrackRef) => {
    setQueueMenu(null);
    try {
      await api.playNext(targetTrack);
      await refresh();
      showToast(`${lang === "ru" ? "Будет играть следующим:" : "Play next:"} ${targetTrack.title}`);
    } catch (e) {
      showToast(String(e), true);
    }
  };

  const handleQueueRemoveTrack = async (index: number) => {
    setQueueMenu(null);
    try {
      await api.removeFromQueue(index);
      await refresh();
    } catch (e) {
      showToast(String(e), true);
    }
  };

  const handleKickMember = async (member: RoomMemberInfo) => {
    if (!room || busyMemberAction) return;
    setBusyMemberAction(true);
    try {
      const resp = await api.communityRoomKick(room.summary.id, member.user.id);
      setActiveRoom(resp.room);
      setContextMenu(null);
      showToast(
        lang === "ru"
          ? `${member.user.display_name || member.user.username} исключён из комнаты`
          : `Removed ${member.user.display_name || member.user.username}`,
      );
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setBusyMemberAction(false);
    }
  };

  const handleTransferRoom = async (member: RoomMemberInfo) => {
    if (!room || busyMemberAction) return;
    setBusyMemberAction(true);
    try {
      const resp = await api.communityRoomTransfer(room.summary.id, member.user.id);
      setActiveRoom(resp.room);
      setContextMenu(null);
      showToast(
        lang === "ru"
          ? `Права создателя переданы ${member.user.display_name || member.user.username}`
          : `Transferred host to ${member.user.display_name || member.user.username}`,
      );
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setBusyMemberAction(false);
    }
  };

  const handleSetMemberRole = async (member: RoomMemberInfo, role: "co_host" | "guest") => {
    if (!room || busyMemberAction) return;
    setBusyMemberAction(true);
    try {
      const resp = await api.communityRoomSetRole(room.summary.id, member.user.id, role);
      setActiveRoom(resp.room);
      setContextMenu(null);
      const name = member.user.display_name || member.user.username;
      showToast(
        role === "co_host"
          ? lang === "ru"
            ? `${name} назначен(а) соведущим`
            : `${name} is now a co-host`
          : lang === "ru"
            ? `У ${name} сняты права соведущего`
            : `Removed co-host role from ${name}`,
      );
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setBusyMemberAction(false);
    }
  };

  const openMemberContextMenu = (e: React.MouseEvent, member: RoomMemberInfo) => {
    e.preventDefault();
    e.stopPropagation();
    const menuWidth = 236;
    const menuHeight = isHost && member.user.id !== myUserId ? 196 : 60;
    const x = Math.min(window.innerWidth - menuWidth - 12, Math.max(12, e.clientX));
    const y = Math.min(window.innerHeight - menuHeight - 12, Math.max(12, e.clientY));
    setContextMenu({ member, x, y });
  };

  return {
    busyMemberAction,
    settingsOpen,
    setSettingsOpen,
    settingsTitle,
    setSettingsTitle,
    settingsMaxMembers,
    setSettingsMaxMembers,
    settingsPrivate,
    setSettingsPrivate,
    savingSettings,
    handleOpenSettings,
    handleSaveSettings,
    handleCopyCode,
    handleLeaveOrClose,
    handleSuggestTrack,
    handleSuggestCollection,
    handleControlQueueTrack,
    handleControlPlayNowTrack,
    handleControlQueueCollection,
    handleControlPlayNowCollection,
    handleDecideSuggestion,
    handleHostRepeat,
    handleClearQueue,
    handlePlayFromQueue,
    handleToggleHost,
    handleQueueContextMenu,
    handleQueuePlayNext,
    handleQueueRemoveTrack,
    handleKickMember,
    handleTransferRoom,
    handleSetMemberRole,
    openMemberContextMenu,
  };
}
