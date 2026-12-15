import { useEffect, useLayoutEffect, useRef } from "react";
import { createPortal } from "react-dom";
import type { Lang } from "../i18n";
import type { Playlist } from "../api/types";
import { useApp } from "../store";
import * as api from "../api/commands";

export type CollectionMenuTarget =
  | {
      kind: "collection";
      playlist: Playlist;
      x: number;
      y: number;
    }
  | {
      kind: "system";
      id: "favorites" | "downloads" | "local";
      title: string;
      hasTracks: boolean;
      x: number;
      y: number;
    };

interface CollectionContextMenuProps {
  menu: CollectionMenuTarget | null;
  lang: Lang;
  isExcludedFromTaste?: boolean;
  isCaching?: boolean;
  onClose: () => void;
  onOpenSystem?: (id: "favorites" | "downloads" | "local") => void;
  onPlaySystem?: (id: "favorites" | "downloads" | "local", shuffle: boolean) => void;
  onPlay: (pl: Playlist) => void;
  onShufflePlay: (pl: Playlist) => void;
  onAddToQueue: (pl: Playlist) => void;
  onOpenArtist: (pl: Playlist) => void;
  onRename: (pl: Playlist) => void;
  onEditDescription: (pl: Playlist) => void;
  onChangeCover: (pl: Playlist) => void;
  onCacheAll: (pl: Playlist) => void;
  onToggleTasteExclusion: (pl: Playlist) => void;
  onCopyLink: (pl: Playlist) => void;
  onDelete: (pl: Playlist) => void;
}

export function CollectionContextMenu({
  menu,
  lang,
  isExcludedFromTaste = false,
  isCaching = false,
  onClose,
  onOpenSystem,
  onPlaySystem,
  onPlay,
  onShufflePlay,
  onAddToQueue,
  onOpenArtist,
  onRename,
  onEditDescription,
  onChangeCover,
  onCacheAll,
  onToggleTasteExclusion,
  onCopyLink,
  onDelete,
}: CollectionContextMenuProps) {
  const { state, activeRoom, showToast } = useApp();
  const menuRef = useRef<HTMLDivElement>(null);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  const myUserId =
    state?.account_state.kind === "authenticated" ? state.account_state.user_id : null;
  const isRoomController = Boolean(
    activeRoom &&
      myUserId &&
      (activeRoom.summary.owner.id === myUserId ||
        activeRoom.members.some(
          (m) => m.user.id === myUserId && (m.role === "host" || m.role === "co_host"),
        )),
  );
  const isRoomGuest = Boolean(activeRoom && myUserId && !isRoomController);

  useEffect(() => {
    if (!menu) return;
    const handleMouseDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        onCloseRef.current();
      }
    };
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onCloseRef.current();
      }
    };
    const handleDismiss = () => onCloseRef.current();

    window.addEventListener("mousedown", handleMouseDown, true);
    window.addEventListener("keydown", handleKeyDown, true);
    window.addEventListener("blur", handleDismiss);
    window.addEventListener("resize", handleDismiss);
    window.addEventListener("scroll", handleDismiss, true);
    return () => {
      window.removeEventListener("mousedown", handleMouseDown, true);
      window.removeEventListener("keydown", handleKeyDown, true);
      window.removeEventListener("blur", handleDismiss);
      window.removeEventListener("resize", handleDismiss);
      window.removeEventListener("scroll", handleDismiss, true);
    };
  }, [menu]);

  useLayoutEffect(() => {
    if (!menu || !menuRef.current) return;
    const el = menuRef.current;
    const rect = el.getBoundingClientRect();
    let left = menu.x;
    let top = menu.y;
    if (left + rect.width > window.innerWidth - 12) {
      left = Math.max(12, window.innerWidth - rect.width - 12);
    } else if (left < 12) {
      left = 12;
    }
    if (top + rect.height > window.innerHeight - 12) {
      top = Math.max(12, menu.y - rect.height);
      if (top + rect.height > window.innerHeight - 12) {
        top = Math.max(12, window.innerHeight - rect.height - 12);
      }
    } else if (top < 12) {
      top = 12;
    }
    el.style.left = `${left}px`;
    el.style.top = `${top}px`;
  }, [menu]);

  if (!menu) return null;

  const run = (fn: () => void) => {
    onClose();
    fn();
  };

  if (menu.kind === "system") {
    return createPortal(
      <div
        ref={menuRef}
        className="mini-ctx-menu show collection-ctx-menu"
        style={{ position: "fixed", left: menu.x, top: menu.y, zIndex: 99999 }}
        onPointerDown={(e) => e.stopPropagation()}
        onMouseDown={(e) => e.stopPropagation()}
        onClick={(e) => e.stopPropagation()}
        onContextMenu={(e) => e.preventDefault()}
      >
        <div
          className="mini-ctx-item"
          onClick={() => run(() => onOpenSystem?.(menu.id))}
        >
          <span className="mini-ctx-item-icon">
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <path d="M5 12h14" />
              <polyline points="12 5 19 12 12 19" />
            </svg>
          </span>
          <span>{lang === "ru" ? "Открыть" : "Open"}</span>
        </div>
        {menu.hasTracks && (
          <>
            <div
              className="mini-ctx-item"
              onClick={() => run(() => onPlaySystem?.(menu.id, false))}
            >
              <span className="mini-ctx-item-icon">
                <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor">
                  <polygon points="5 3 19 12 5 21 5 3" />
                </svg>
              </span>
              <span>{lang === "ru" ? "Воспроизвести" : "Play"}</span>
            </div>
            <div
              className="mini-ctx-item"
              onClick={() => run(() => onPlaySystem?.(menu.id, true))}
            >
              <span className="mini-ctx-item-icon">
                <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                  <polyline points="16 3 21 3 21 8" />
                  <line x1="4" y1="20" x2="21" y2="3" />
                  <polyline points="21 16 21 21 16 21" />
                  <line x1="15" y1="15" x2="21" y2="21" />
                  <line x1="4" y1="4" x2="9" y2="9" />
                </svg>
              </span>
              <span>{lang === "ru" ? "Перемешать" : "Shuffle"}</span>
            </div>
          </>
        )}
      </div>,
      document.body,
    );
  }

  const pl = menu.playlist;
  const isAlbum = Boolean(pl.is_album);
  const hasTracks = pl.tracks.length > 0;
  const suggestableTracks = pl.tracks
    .filter((tr) => tr.provider !== "local" && !(tr.web_url?.startsWith("file://") ?? false))
    .slice(0, 50);
  const canSuggestCollection = isRoomGuest && suggestableTracks.length > 0;
  const hasArtist = Boolean(pl.artist_name?.trim() || pl.tracks[0]?.artists?.[0]?.trim());
  const hasLink = Boolean(pl.source_url?.trim());

  const handleSuggestCollection = async () => {
    if (!activeRoom || suggestableTracks.length === 0) return;
    const roomId = activeRoom.summary.id;
    const roomTitle = activeRoom.summary.title;
    onClose();
    try {
      await api.communityRoomSuggest(roomId, suggestableTracks[0], {
        tracks: suggestableTracks,
        collectionTitle: pl.title,
      });
      showToast(
        lang === "ru"
          ? `«${pl.title}» (${suggestableTracks.length} треков) предложен в комнату «${roomTitle}»`
          : `Suggested "${pl.title}" (${suggestableTracks.length} tracks) to "${roomTitle}"`,
      );
    } catch (err) {
      showToast(String(err), true);
    }
  };

  return createPortal(
    <div
      ref={menuRef}
      className="mini-ctx-menu show collection-ctx-menu"
      style={{ position: "fixed", left: menu.x, top: menu.y, zIndex: 99999 }}
      onPointerDown={(e) => e.stopPropagation()}
      onMouseDown={(e) => e.stopPropagation()}
      onClick={(e) => e.stopPropagation()}
      onContextMenu={(e) => e.preventDefault()}
    >
      {canSuggestCollection && (
        <>
          <div className="mini-ctx-item" onClick={() => void handleSuggestCollection()}>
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

      {hasTracks && (
        <>
          <div className="mini-ctx-item" onClick={() => run(() => onPlay(pl))}>
            <span className="mini-ctx-item-icon">
              <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor">
                <polygon points="5 3 19 12 5 21 5 3" />
              </svg>
            </span>
            <span>{lang === "ru" ? "Воспроизвести" : "Play"}</span>
          </div>

          {!isAlbum && (
            <div className="mini-ctx-item" onClick={() => run(() => onShufflePlay(pl))}>
              <span className="mini-ctx-item-icon">
                <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                  <polyline points="16 3 21 3 21 8" />
                  <line x1="4" y1="20" x2="21" y2="3" />
                  <polyline points="21 16 21 21 16 21" />
                  <line x1="15" y1="15" x2="21" y2="21" />
                  <line x1="4" y1="4" x2="9" y2="9" />
                </svg>
              </span>
              <span>{lang === "ru" ? "Перемешать" : "Shuffle"}</span>
            </div>
          )}

          <div className="mini-ctx-item" onClick={() => run(() => onAddToQueue(pl))}>
            <span className="mini-ctx-item-icon">
              <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <line x1="8" y1="6" x2="21" y2="6" />
                <line x1="8" y1="12" x2="21" y2="12" />
                <line x1="8" y1="18" x2="15" y2="18" />
                <line x1="3" y1="6" x2="3.01" y2="6" />
                <line x1="3" y1="12" x2="3.01" y2="12" />
                <line x1="19" y1="15" x2="19" y2="21" />
                <line x1="16" y1="18" x2="22" y2="18" />
              </svg>
            </span>
            <span>{lang === "ru" ? "Добавить в очередь" : "Add to queue"}</span>
          </div>
        </>
      )}

      {isAlbum && hasArtist && (
        <div className="mini-ctx-item" onClick={() => run(() => onOpenArtist(pl))}>
          <span className="mini-ctx-item-icon">
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <path d="M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2" />
              <circle cx="12" cy="7" r="4" />
            </svg>
          </span>
          <span>{lang === "ru" ? "Перейти к исполнителю" : "Go to artist"}</span>
        </div>
      )}

      {!isAlbum && (
        <>
          {hasTracks && <div className="mini-ctx-sep" />}
          <div className="mini-ctx-item" onClick={() => run(() => onRename(pl))}>
            <span className="mini-ctx-item-icon">
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <path d="M12 20h9" />
                <path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z" />
              </svg>
            </span>
            <span>{lang === "ru" ? "Переименовать" : "Rename"}</span>
          </div>
          <div className="mini-ctx-item" onClick={() => run(() => onEditDescription(pl))}>
            <span className="mini-ctx-item-icon">
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <line x1="17" y1="10" x2="3" y2="10" />
                <line x1="21" y1="6" x2="3" y2="6" />
                <line x1="21" y1="14" x2="3" y2="14" />
                <line x1="13" y1="18" x2="3" y2="18" />
              </svg>
            </span>
            <span>{lang === "ru" ? "Изменить описание" : "Edit description"}</span>
          </div>
          <div className="mini-ctx-item" onClick={() => run(() => onChangeCover(pl))}>
            <span className="mini-ctx-item-icon">
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <rect x="3" y="3" width="18" height="18" rx="2" ry="2" />
                <circle cx="8.5" cy="8.5" r="1.5" />
                <polyline points="21 15 16 10 5 21" />
              </svg>
            </span>
            <span>{lang === "ru" ? "Сменить обложку" : "Change cover"}</span>
          </div>
        </>
      )}

      <div className="mini-ctx-sep" />

      {canSuggestCollection && (
        <>
          <div className="mini-ctx-item" onClick={() => void handleSuggestCollection()}>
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

      {hasTracks && (
        <div
          className={`mini-ctx-item ${isCaching ? "disabled" : ""}`}
          style={isCaching ? { opacity: 0.5, pointerEvents: "none" } : undefined}
          onClick={() => run(() => onCacheAll(pl))}
        >
          <span className="mini-ctx-item-icon">
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
              <polyline points="7 10 12 15 17 10" />
              <line x1="12" y1="15" x2="12" y2="3" />
            </svg>
          </span>
          <span>
            {isCaching
              ? lang === "ru"
                ? "Идёт кэширование…"
                : "Caching…"
              : lang === "ru"
                ? "Скачать в кэш"
                : "Download to cache"}
          </span>
        </div>
      )}

      <div className="mini-ctx-item" onClick={() => run(() => onToggleTasteExclusion(pl))}>
        <span className="mini-ctx-item-icon">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
            <circle cx="12" cy="12" r="10" />
            {isExcludedFromTaste ? (
              <polyline points="9 12 11 14 15 10" />
            ) : (
              <line x1="4.93" y1="4.93" x2="19.07" y2="19.07" />
            )}
          </svg>
        </span>
        <span>
          {isExcludedFromTaste
            ? lang === "ru"
              ? "Учитывать во вкусе"
              : "Include in taste"
            : lang === "ru"
              ? "Исключить из вкуса"
              : "Exclude from taste"}
        </span>
      </div>

      {hasLink && (
        <div className="mini-ctx-item" onClick={() => run(() => onCopyLink(pl))}>
          <span className="mini-ctx-item-icon">
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" />
              <path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" />
            </svg>
          </span>
          <span>{lang === "ru" ? "Скопировать ссылку" : "Copy link"}</span>
        </div>
      )}

      <div className="mini-ctx-sep" />

      <div
        className="mini-ctx-item danger"
        style={{ color: "var(--red)" }}
        onClick={() => run(() => onDelete(pl))}
      >
        <span className="mini-ctx-item-icon">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
            <polyline points="3 6 5 6 21 6" />
            <path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" />
          </svg>
        </span>
        <span>
          {isAlbum
            ? lang === "ru"
              ? "Удалить из библиотеки"
              : "Remove from library"
            : lang === "ru"
              ? "Удалить плейлист"
              : "Delete playlist"}
        </span>
      </div>
    </div>,
    document.body,
  );
}
