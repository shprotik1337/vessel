import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";

import type { TrackRef } from "../api/types";
import * as api from "../api/commands";
import { t } from "../i18n";
import { resolveArtworkUrl } from "../lib/utils";
import { useLibrary, useSession, useToastActions } from "../store";
import { MiniContextMenu } from "./MiniContextMenu";

export interface TrackContextMenuRequest {
  track: TrackRef;
  index: number;
  x: number;
  y: number;
  onRemove?: (track: TrackRef) => void;
  removeLabel?: string;
}

export interface TrackPlaylistPickerRequest {
  track: TrackRef;
}

type HostListeners = {
  onMenu: (req: TrackContextMenuRequest | null) => void;
  onPicker: (req: TrackPlaylistPickerRequest | null) => void;
};

let activeHost: HostListeners | null = null;

export function openTrackContextMenu(req: TrackContextMenuRequest): void {
  activeHost?.onPicker(null);
  activeHost?.onMenu(req);
}

export function openTrackPlaylistPicker(req: TrackPlaylistPickerRequest): void {
  activeHost?.onMenu(null);
  activeHost?.onPicker(req);
}

export function closeTrackContextMenuHost(): void {
  activeHost?.onMenu(null);
  activeHost?.onPicker(null);
}

/**
 * Единый портальный хост контекстного меню и выбора плейлиста для всех `TrackRow`
 * (вместо монтирования отдельного `<MiniContextMenu>` с 4 контекстами внутри каждой строки трека).
 */
export function TrackContextMenuHost() {
  const [menuReq, setMenuReq] = useState<TrackContextMenuRequest | null>(null);
  const [pickerReq, setPickerReq] = useState<TrackPlaylistPickerRequest | null>(null);

  useEffect(() => {
    const listeners: HostListeners = {
      onMenu: setMenuReq,
      onPicker: setPickerReq,
    };
    activeHost = listeners;
    return () => {
      if (activeHost === listeners) {
        activeHost = null;
      }
    };
  }, []);

  const onCloseMenu = useCallback(() => setMenuReq(null), []);
  const onClosePicker = useCallback(() => setPickerReq(null), []);
  const onOpenPicker = useCallback((track: TrackRef) => setPickerReq({ track }), []);

  if (!menuReq && !pickerReq) return null;

  return (
    <TrackContextMenuHostInner
      menuReq={menuReq}
      pickerReq={pickerReq}
      onCloseMenu={onCloseMenu}
      onClosePicker={onClosePicker}
      onOpenPicker={onOpenPicker}
    />
  );
}

function TrackContextMenuHostInner({
  menuReq,
  pickerReq,
  onCloseMenu,
  onClosePicker,
  onOpenPicker,
}: {
  menuReq: TrackContextMenuRequest | null;
  pickerReq: TrackPlaylistPickerRequest | null;
  onCloseMenu: () => void;
  onClosePicker: () => void;
  onOpenPicker: (track: TrackRef) => void;
}) {
  const { playlists } = useLibrary();
  const { lang } = useSession();
  const { showToast } = useToastActions();
  const pickerRef = useRef<HTMLDivElement>(null);
  // Стабильная ссылка: иначе каждый ререндер хоста сбрасывает menuSessionRef в MiniContextMenu.
  const menu = useMemo(
    () =>
      menuReq
        ? { track: menuReq.track, x: menuReq.x, y: menuReq.y, index: menuReq.index }
        : null,
    [menuReq],
  );

  useEffect(() => {
    if (!pickerReq) return;
    const close = (e: MouseEvent) => {
      if (pickerRef.current && !pickerRef.current.contains(e.target as Node)) {
        onClosePicker();
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onClosePicker();
      }
    };
    window.addEventListener("mousedown", close);
    window.addEventListener("keydown", onKey, true);
    return () => {
      window.removeEventListener("mousedown", close);
      window.removeEventListener("keydown", onKey, true);
    };
  }, [pickerReq, onClosePicker]);

  const handlePlayNext = async (track: TrackRef) => {
    onCloseMenu();
    try {
      await api.playNext(track);
      showToast(`${t(lang, "trackrow.playNextToast")} ${track.title}`);
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const handleAddToPlaylist = async (playlistId: string, track: TrackRef) => {
    onClosePicker();
    try {
      await api.addToPlaylist(playlistId, track);
      showToast(t(lang, "trackrow.addedToPlaylist"));
    } catch (error) {
      showToast(String(error), true);
    }
  };

  return (
    <>
      <MiniContextMenu
        menu={menu}
        onClose={onCloseMenu}
        onPlayNext={(track) => void handlePlayNext(track)}
        onAddToPlaylist={(track) => {
          onCloseMenu();
          onOpenPicker(track);
        }}
        onRemoveTrack={
          menuReq?.onRemove
            ? () => {
                const target = menuReq.track;
                const fn = menuReq.onRemove;
                onCloseMenu();
                fn?.(target);
              }
            : undefined
        }
        removeLabel={menuReq?.removeLabel}
        lang={lang}
      />

      {pickerReq &&
        createPortal(
          <div
            className="ov vessel-dialog-ov show"
            onMouseDown={(e) => {
              e.stopPropagation();
              if (e.target === e.currentTarget) onClosePicker();
            }}
            onPointerDown={(e) => e.stopPropagation()}
          >
            <div
              ref={pickerRef}
              className="playlist-picker-card"
              onMouseDown={(e) => e.stopPropagation()}
              onClick={(e) => e.stopPropagation()}
            >
              <div className="playlist-picker-head">
                <span className="ov-title">{t(lang, "trackrow.addToPlaylistCtx")}</span>
                <button className="ov-close" onClick={onClosePicker}>
                  ✕
                </button>
              </div>
              <div className="playlist-picker-list">
                {(() => {
                  const userPlaylists = playlists.filter((p) => !p.is_album);
                  if (userPlaylists.length === 0) {
                    return (
                      <div className="set-desc playlist-picker-empty">
                        {t(lang, "trackrow.noPlaylists")}
                      </div>
                    );
                  }
                  return userPlaylists.map((p) => (
                    <div
                      key={p.id}
                      className="playlist-picker-item"
                      onClick={() => void handleAddToPlaylist(p.id, pickerReq.track)}
                    >
                      {p.cover_url || p.tracks[0]?.artwork_url ? (
                        <div className="pl-mark playlist-picker-art">
                          <img
                            src={resolveArtworkUrl(p.cover_url ?? p.tracks[0]?.artwork_url) ?? ""}
                            alt=""
                            loading="lazy"
                            decoding="async"
                          />
                        </div>
                      ) : (
                        <div
                          className="pl-mark"
                          style={{ background: `var(--track${(p.tracks.length % 4) + 1})` }}
                        />
                      )}
                      {p.title}
                    </div>
                  ));
                })()}
              </div>
            </div>
          </div>,
          document.body,
        )}
    </>
  );
}
