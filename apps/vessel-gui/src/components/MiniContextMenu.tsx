import { useRef, useEffect, useLayoutEffect, useState } from "react";
import { createPortal } from "react-dom";
import type { TrackRef } from "../api/types";
import { t, type Lang } from "../i18n";
import { useLibrary, useNavigation, useRoom, useSession, useToastActions, useWave } from "../store";
import { filterValidArtists, filterValidArtistsWithIds, resolveArtworkUrl, trackKey } from "../lib/utils";
import { CoverImage } from "./CoverImage";
import { onAppEvent } from "../lib/appEvents";
import { isRoomGuestLocked } from "../lib/roomPermissions";
import * as api from "../api/commands";

export interface MiniContextMenuState {
  track: TrackRef;
  x: number;
  y: number;
  index?: number;
  placement?: "down" | "up";
}

interface MiniContextMenuProps {
  menu: MiniContextMenuState | null;
  onClose: () => void;
  onPlayNext?: (track: TrackRef) => void;
  onAddToPlaylist?: (track: TrackRef) => void;
  onRemoveTrack?: (index: number) => void;
  removeLabel?: string;
  onStation?: (track: TrackRef) => void;
  lang: Lang;
}

const activeDownloadingKeys = new Set<string>();
const downloadListeners = new Set<() => void>();

function notifyDownloadKeysChanged(): void {
  for (const listener of downloadListeners) {
    listener();
  }
}

export function MiniContextMenu({
  menu,
  onClose,
  onPlayNext,
  onAddToPlaylist,
  onRemoveTrack,
  removeLabel,
  onStation,
  lang,
}: MiniContextMenuProps) {
  const { favoriteKeysSet, playlists, setExternalPlaylist } = useLibrary();
  const { accountState } = useSession();
  const { activeRoom } = useRoom();
  const { navigateTo } = useNavigation();
  const { startTrackStation, excludeTrackFromTaste } = useWave();
  const { showToast } = useToastActions();
  const menuRef = useRef<HTMLDivElement>(null);
  const pickerRef = useRef<HTMLDivElement>(null);
  const [pickerTrack, setPickerTrack] = useState<TrackRef | null>(null);
  const [downloadingKeys, setDownloadingKeys] = useState<Set<string>>(
    () => new Set(activeDownloadingKeys),
  );
  const [clampedPos, setClampedPos] = useState<{
    left: number;
    top?: number;
    bottom?: number;
  } | null>(null);
  const menuSessionRef = useRef(0);
  const accountGenRef = useRef(0);
  const mountedRef = useRef(true);

  const track = menu?.track;
  const isLocal = track?.provider === "local" || (track?.web_url?.startsWith("file://") ?? false);
  const myUserId =
    accountState?.kind === "authenticated" ? accountState.user_id : null;
  const canSuggestToRoom = Boolean(
    activeRoom && myUserId && isRoomGuestLocked(activeRoom, myUserId) && !isLocal,
  );
  const key = track ? trackKey(track) : "";
  const isDownloading = Boolean(key && downloadingKeys.has(key));
  const isFav = favoriteKeysSet && key ? favoriteKeysSet.has(key) : false;
  const userPlaylists = playlists.filter((pl) => !pl.is_album);
  const primaryArtist = track && !isLocal ? filterValidArtists(track.artists)[0] ?? "" : "";
  const albumUrl = track && !isLocal ? track.album_url?.trim() || "" : "";

  useEffect(() => {
    mountedRef.current = true;
    const syncDownloading = () => {
      if (mountedRef.current) {
        setDownloadingKeys(new Set(activeDownloadingKeys));
      }
    };
    downloadListeners.add(syncDownloading);
    syncDownloading();
    const offAccount = onAppEvent("vessel:account-changed", () => {
      accountGenRef.current += 1;
    });
    return () => {
      mountedRef.current = false;
      downloadListeners.delete(syncDownloading);
      offAccount();
    };
  }, []);

  useLayoutEffect(() => {
    menuSessionRef.current += 1;
  }, [menu]);

  useEffect(() => {
    if (!menu) return;
    const handleMouseDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        onClose();
      }
    };
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onClose();
      }
    };
    // SKILL §2.1: контекстное меню закрывается при resize / blur / scroll.
    const handleViewportChange = () => onClose();
    const handleScroll = (e: Event) => {
      // Прокрутка самого (переполненного) меню не должна его закрывать.
      if (e.target instanceof Node && menuRef.current?.contains(e.target)) return;
      onClose();
    };
    window.addEventListener("mousedown", handleMouseDown, true);
    window.addEventListener("keydown", handleKeyDown, true);
    window.addEventListener("resize", handleViewportChange);
    window.addEventListener("blur", handleViewportChange);
    window.addEventListener("scroll", handleScroll, true);
    return () => {
      window.removeEventListener("mousedown", handleMouseDown, true);
      window.removeEventListener("keydown", handleKeyDown, true);
      window.removeEventListener("resize", handleViewportChange);
      window.removeEventListener("blur", handleViewportChange);
      window.removeEventListener("scroll", handleScroll, true);
    };
  }, [menu, onClose]);

  useEffect(() => {
    if (!pickerTrack) return;
    const handleMouseDown = (e: MouseEvent) => {
      if (pickerRef.current && !pickerRef.current.contains(e.target as Node)) {
        setPickerTrack(null);
      }
    };
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setPickerTrack(null);
      }
    };
    window.addEventListener("mousedown", handleMouseDown, true);
    window.addEventListener("keydown", handleKeyDown, true);
    return () => {
      window.removeEventListener("mousedown", handleMouseDown, true);
      window.removeEventListener("keydown", handleKeyDown, true);
    };
  }, [pickerTrack]);

  useLayoutEffect(() => {
    if (!menu || !menuRef.current) {
      setClampedPos(null);
      return;
    }
    const el = menuRef.current;
    const width = el.offsetWidth;
    const height = el.offsetHeight;
    const margin = 12;
    const maxLeft = Math.max(margin, window.innerWidth - margin - width);
    const nextLeft = Math.max(margin, Math.min(menu.x, maxLeft));
    if (menu.placement === "up") {
      if (height > window.innerHeight - margin * 2 || el.scrollHeight > window.innerHeight - margin * 2) {
        setClampedPos((prev) =>
          prev && prev.left === nextLeft && prev.top === margin && prev.bottom === undefined
            ? prev
            : { left: nextLeft, top: margin },
        );
      } else {
        const rawBottom = Math.max(margin, window.innerHeight - menu.y);
        const maxBottom = Math.max(margin, window.innerHeight - margin - height);
        const nextBottom = Math.min(rawBottom, maxBottom);
        setClampedPos((prev) =>
          prev && prev.left === nextLeft && prev.bottom === nextBottom && prev.top === undefined
            ? prev
            : { left: nextLeft, bottom: nextBottom },
        );
      }
    } else {
      const maxTop = Math.max(margin, window.innerHeight - margin - height);
      const nextTop = Math.max(margin, Math.min(menu.y, maxTop));
      setClampedPos((prev) =>
        prev && prev.left === nextLeft && prev.top === nextTop && prev.bottom === undefined
          ? prev
          : { left: nextLeft, top: nextTop },
      );
    }
  }, [menu, isDownloading, canSuggestToRoom, isLocal, onRemoveTrack, primaryArtist, albumUrl]);

  const handleSuggestToRoom = async () => {
    if (!track || !activeRoom) return;
    const roomId = activeRoom.summary.id;
    const roomTitle = activeRoom.summary.title;
    onClose();
    try {
      await api.communityRoomSuggest(roomId, track);
      showToast(
        lang === "ru"
          ? `Трек «${track.title}» предложен в комнату «${roomTitle}»`
          : `Suggested "${track.title}" to room "${roomTitle}"`,
      );
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const handleToggleFav = async () => {
    if (!track) return;
    onClose();
    try {
      await api.toggleFavorite(track);
      showToast(isFav ? t(lang, "trackrow.unlike") : t(lang, "trackrow.like"));
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const handleDownload = async () => {
    if (!track) return;
    const targetTrack = track;
    const initiatedKey = key;
    const initiatedSession = menuSessionRef.current;
    const startAccountGen = accountGenRef.current;
    if (!initiatedKey || activeDownloadingKeys.has(initiatedKey)) return;
    activeDownloadingKeys.add(initiatedKey);
    notifyDownloadKeysChanged();
    showToast(lang === "ru" ? `Скачивание: ${targetTrack.title}…` : `Downloading: ${targetTrack.title}…`);
    try {
      await api.downloadTrackToCache(targetTrack);
      if (accountGenRef.current === startAccountGen) {
        showToast(lang === "ru" ? `Скачано в память: ${targetTrack.title}` : `Downloaded: ${targetTrack.title}`);
      }
    } catch {
      if (accountGenRef.current !== startAccountGen) return;
      try {
        await api.downloadTrack(targetTrack);
        if (accountGenRef.current === startAccountGen) {
          showToast(lang === "ru" ? `Сохранено на диск: ${targetTrack.title}` : `Saved to disk: ${targetTrack.title}`);
        }
      } catch (err2) {
        if (accountGenRef.current === startAccountGen) {
          showToast(String(err2), true);
        }
      }
    } finally {
      activeDownloadingKeys.delete(initiatedKey);
      notifyDownloadKeysChanged();
      if (
        mountedRef.current &&
        menuSessionRef.current === initiatedSession &&
        accountGenRef.current === startAccountGen
      ) {
        onClose();
      }
    }
  };

  const handleShare = async () => {
    if (!track) return;
    const prov = String(track.provider || "").trim();
    const normalizedProv = prov === "you_tube_music" ? "youtube_music" : prov;
    const isShareableOnline =
      normalizedProv !== "local" &&
      Boolean(track.id) &&
      /^[a-zA-Z0-9_:-]{1,128}$/.test(track.id);
    const shareText = isShareableOnline
      ? `https://vesselmusic.fun/t/${normalizedProv}/${track.id}`
      : `${track.title} — ${track.artists.join(", ")}`;
    try {
      await navigator.clipboard.writeText(shareText);
      showToast(
        isShareableOnline
          ? lang === "ru"
            ? "Ссылка на трек скопирована"
            : "Track link copied"
          : lang === "ru"
            ? "Скопировано в буфер обмена"
            : "Copied to clipboard",
      );
    } catch {
      showToast(shareText);
    }
    onClose();
  };

  const handleStartStation = async () => {
    if (!track) return;
    onClose();
    if (onStation) {
      onStation(track);
      return;
    }
    await startTrackStation(track);
  };

  const handleGoToArtist = () => {
    if (!track || !primaryArtist) return;
    onClose();
    const firstEntry = filterValidArtistsWithIds(track)[0];
    navigateTo("artist", {
      artist: firstEntry?.name ?? primaryArtist,
      provider: track.provider,
      artistId: firstEntry?.id ?? undefined,
    });
  };

  const handleGoToAlbum = async () => {
    if (!track || !albumUrl) return;
    onClose();
    try {
      const pl = await api.previewPlaylistUrl(albumUrl);
      if (pl && pl.tracks && pl.tracks.length > 0) {
        setExternalPlaylist(pl);
        navigateTo("playlist", { playlistId: "external" });
        return;
      }
      showToast(lang === "ru" ? "Не удалось открыть альбом" : "Couldn't open the album", true);
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const handleExcludeFromTaste = async () => {
    if (!track) return;
    onClose();
    await excludeTrackFromTaste(track);
  };

  const handlePlayNextInternal = async () => {
    if (!track) return;
    onClose();
    if (onPlayNext) {
      onPlayNext(track);
      return;
    }
    try {
      await api.playNext(track);
      showToast(`${t(lang, "trackrow.playNextToast")} ${track.title}`);
    } catch (e) {
      showToast(String(e), true);
    }
  };

  const handleAddQueue = async () => {
    if (!track) return;
    onClose();
    try {
      await api.addToQueue(track);
      showToast(`${t(lang, "trackrow.addedToQueue")} ${track.title}`);
    } catch (e) {
      showToast(String(e), true);
    }
  };

  const handleAddToPlaylist = async (playlistId: string) => {
    if (!pickerTrack) return;
    const target = pickerTrack;
    setPickerTrack(null);
    try {
      await api.addToPlaylist(playlistId, target);
      showToast(t(lang, "trackrow.addedToPlaylist"));
    } catch (e) {
      showToast(String(e), true);
    }
  };

  if (!menu && !pickerTrack) return null;

  return (
    <>
      {menu && track &&
        createPortal(
          <div
            ref={menuRef}
            className="mini-ctx-menu show"
            style={
              clampedPos
                ? {
                    position: "fixed",
                    left: clampedPos.left,
                    ...(clampedPos.bottom !== undefined
                      ? { bottom: clampedPos.bottom }
                      : { top: clampedPos.top }),
                    zIndex: "var(--z-ctx-menu)",
                  }
                : menu.placement === "up"
                  ? {
                      position: "fixed",
                      left: menu.x,
                      bottom: Math.max(12, window.innerHeight - menu.y),
                      zIndex: "var(--z-ctx-menu)",
                    }
                  : {
                      position: "fixed",
                      left: menu.x,
                      top: menu.y,
                      zIndex: "var(--z-ctx-menu)",
                    }
            }
            onPointerDown={(e) => e.stopPropagation()}
            onClick={(e) => e.stopPropagation()}
          >
            {/* 0. Предложить в комнату (если пользователь — гость активной комнаты) */}
            {canSuggestToRoom && (
              <>
                <div className="mini-ctx-item" onClick={() => void handleSuggestToRoom()}>
                  <span className="mini-ctx-item-icon">
                    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                      <path d="M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2" />
                      <circle cx="9" cy="7" r="4" />
                      <line x1="19" y1="8" x2="19" y2="14" />
                      <line x1="16" y1="11" x2="22" y2="11" />
                    </svg>
                  </span>
                  <span>{lang === "ru" ? "Предложить в комнату" : "Suggest to room"}</span>
                </div>
                <div className="mini-ctx-sep" />
              </>
            )}

            {/* 1. Начать станцию */}
            {!isLocal && (
              <div className="mini-ctx-item" onClick={handleStartStation}>
                <span className="mini-ctx-item-icon">
                  <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                    <circle cx="12" cy="12" r="2" fill="currentColor" />
                    <path d="M16.24 7.76a6 6 0 0 1 0 8.49m-8.48-.01a6 6 0 0 1 0-8.49m11.31-2.82a10 10 0 0 1 0 14.14m-14.14 0a10 10 0 0 1 0-14.14" />
                  </svg>
                </span>
                <span>{lang === "ru" ? "Начать станцию" : "Start station"}</span>
              </div>
            )}

            {/* 2. Играть следующим */}
            <div className="mini-ctx-item" onClick={handlePlayNextInternal}>
              <span className="mini-ctx-item-icon">
                <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                  <line x1="5" y1="4" x2="5" y2="20" strokeWidth="2.4" />
                  <polygon points="9 5 19 12 9 19" fill="none" strokeWidth="2" strokeLinejoin="round" />
                </svg>
              </span>
              <span>{t(lang, "trackrow.playNext")}</span>
            </div>

            {/* 3. Добавить в очередь */}
            <div className="mini-ctx-item" onClick={handleAddQueue}>
              <span className="mini-ctx-item-icon">
                <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                  <line x1="3.5" y1="6" x2="15.5" y2="6" strokeWidth="2.2" />
                  <line x1="3.5" y1="12" x2="15.5" y2="12" strokeWidth="2.2" />
                  <line x1="3.5" y1="18" x2="9.5" y2="18" strokeWidth="2.2" />
                  <line x1="15" y1="18" x2="21" y2="18" strokeWidth="2.2" />
                  <line x1="18" y1="15" x2="18" y2="21" strokeWidth="2.2" />
                </svg>
              </span>
              <span>{t(lang, "trackrow.addToQueue")}</span>
            </div>

            {/* 4. Нравится */}
            <div className="mini-ctx-item" onClick={handleToggleFav}>
              <span className="mini-ctx-item-icon" style={isFav ? { color: "#ff4060" } : undefined}>
                <svg width="15" height="15" viewBox="0 0 24 24" fill={isFav ? "#ff4060" : "none"} stroke={isFav ? "#ff4060" : "currentColor"} strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                  <path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78l1.06 1.06L12 21.23l7.78-7.78 1.06-1.06a5.5 5.5 0 0 0 0-7.78z" />
                </svg>
              </span>
              <span>{isFav ? (lang === "ru" ? "В любимых" : "Favorited") : (lang === "ru" ? "Нравится" : "Like")}</span>
            </div>

            {/* 5. Добавить в плейлист */}
            <div
              className="mini-ctx-item"
              onClick={() => {
                const target = track;
                if (onAddToPlaylist) {
                  onAddToPlaylist(target);
                } else {
                  onClose();
                  setPickerTrack(target);
                }
              }}
            >
              <span className="mini-ctx-item-icon">
                <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
                  <line x1="12" y1="5" x2="12" y2="19" />
                  <line x1="5" y1="12" x2="19" y2="12" />
                </svg>
              </span>
              <span>{t(lang, "trackrow.addToPlaylistCtx")}</span>
            </div>

            {/* 5a. Перейти к исполнителю / альбому */}
            {(primaryArtist || albumUrl) && <div className="mini-ctx-sep" />}
            {primaryArtist && (
              <div className="mini-ctx-item" onClick={handleGoToArtist}>
                <span className="mini-ctx-item-icon">
                  <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                    <circle cx="12" cy="8" r="4" />
                    <path d="M4 21v-1a6 6 0 0 1 6-6h4a6 6 0 0 1 6 6v1" />
                  </svg>
                </span>
                <span>{lang === "ru" ? "Перейти к исполнителю" : "Go to artist"}</span>
              </div>
            )}
            {albumUrl && (
              <div className="mini-ctx-item" onClick={() => void handleGoToAlbum()}>
                <span className="mini-ctx-item-icon">
                  <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                    <circle cx="12" cy="12" r="9" />
                    <circle cx="12" cy="12" r="2.5" />
                  </svg>
                </span>
                <span>{lang === "ru" ? "Перейти к альбому" : "Go to album"}</span>
              </div>
            )}
            {(primaryArtist || albumUrl) && <div className="mini-ctx-sep" />}

            {/* 6. Скачать */}
            {!isLocal && (
              <div
                className="mini-ctx-item"
                aria-disabled={isDownloading ? "true" : undefined}
                onClick={isDownloading ? undefined : handleDownload}
              >
                <span className="mini-ctx-item-icon">
                  {isDownloading ? (
                    <span className="mini-ctx-spinner" aria-hidden="true" />
                  ) : (
                    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                      <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
                      <polyline points="7 10 12 15 17 10" />
                      <line x1="12" y1="15" x2="12" y2="3" />
                    </svg>
                  )}
                </span>
                <span>
                  {isDownloading
                    ? lang === "ru"
                      ? "Скачивание…"
                      : "Downloading…"
                    : lang === "ru"
                      ? "Скачать"
                      : "Download"}
                </span>
              </div>
            )}

            {/* 7. Поделиться */}
            {!isLocal && (
              <div className="mini-ctx-item" onClick={handleShare}>
                <span className="mini-ctx-item-icon">
                  <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                    <path d="M4 12v8a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-8" />
                    <polyline points="16 6 12 2 8 6" />
                    <line x1="12" y1="2" x2="12" y2="15" />
                  </svg>
                </span>
                <span>{lang === "ru" ? "Поделиться" : "Share"}</span>
              </div>
            )}

            {/* 8. Исключить из вкуса */}
            {!isLocal && (
              <div className="mini-ctx-item" onClick={() => void handleExcludeFromTaste()}>
                <span className="mini-ctx-item-icon">
                  <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                    <circle cx="12" cy="12" r="9" />
                    <line x1="5.6" y1="5.6" x2="18.4" y2="18.4" />
                  </svg>
                </span>
                <span>{lang === "ru" ? "Исключить из вкуса" : "Exclude from taste"}</span>
              </div>
            )}

            {onRemoveTrack && menu.index !== undefined && menu.index >= 0 && (
              <>
                <div className="mini-ctx-sep" />
                <div
                  className="mini-ctx-item danger"
                  onClick={() => {
                    onClose();
                    onRemoveTrack(menu.index!);
                  }}
                >
                  <span className="mini-ctx-item-icon">
                    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                      <polyline points="3 6 5 6 21 6" />
                      <path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" />
                    </svg>
                  </span>
                  <span>{removeLabel || (lang === "ru" ? "Удалить из очереди" : "Remove from queue")}</span>
                </div>
              </>
            )}
          </div>,
          document.body
        )}

      {pickerTrack &&
        createPortal(
          <div
            className="ov vessel-dialog-ov show"
            onPointerDown={(e) => e.stopPropagation()}
            onClick={() => setPickerTrack(null)}
          >
            <div
              ref={pickerRef}
              className="playlist-picker-card"
              onClick={(e) => e.stopPropagation()}
            >
              <div className="playlist-picker-head">
                <span className="ov-title">{lang === "ru" ? "Выбрать плейлист" : "Select playlist"}</span>
                <button
                  type="button"
                  className="ov-close"
                  onClick={() => setPickerTrack(null)}
                >
                  ✕
                </button>
              </div>
              <div className="playlist-picker-list">
                {userPlaylists.length > 0 ? (
                  userPlaylists.map((pl) => {
                    const thumbUrl = pl.cover_url ?? pl.tracks[0]?.artwork_url;
                    return (
                      <div
                        key={pl.id}
                        className="playlist-picker-item"
                        onClick={() => void handleAddToPlaylist(pl.id)}
                      >
                        {thumbUrl && resolveArtworkUrl(thumbUrl) ? (
                          <div className="pl-mark" style={{ background: "var(--track)", overflow: "hidden", width: 22, height: 22, borderRadius: 3, flexShrink: 0 }}>
                            <CoverImage
                              url={thumbUrl}
                              alt=""
                              loading="lazy"
                              decoding="async"
                              style={{ width: "100%", height: "100%", objectFit: "cover", display: "block" }}
                            />
                          </div>
                        ) : (
                          <div className="pl-mark" style={{ background: "var(--elev)", display: "flex", alignItems: "center", justifyContent: "center", fontSize: 11, borderRadius: 3, width: 22, height: 22, flexShrink: 0 }}>
                            ♫
                          </div>
                        )}
                        <span>{pl.title}</span>
                      </div>
                    );
                  })
                ) : (
                  <div style={{ padding: "16px", color: "var(--text3)", textAlign: "center", fontSize: 13 }}>
                    {lang === "ru" ? "Нет созданных плейлистов" : "No playlists found"}
                  </div>
                )}
              </div>
            </div>
          </div>,
          document.body
        )}
    </>
  );
}
