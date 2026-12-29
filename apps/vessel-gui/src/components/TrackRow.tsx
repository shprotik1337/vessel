import { memo } from "react";

import { useFavoriteKeys, usePlayingTrackKey, useSession, useToastActions } from "../store";
import {
  formatDuration,
  formatPlayCount,
  artistLabel,
  filterValidArtistsWithIds,
  trackKey,
  canPlay,
} from "../lib/utils";
import { t } from "../i18n";
import type { TrackRef } from "../api/types";
import { Artwork } from "./Artwork";
import { openTrackContextMenu, openTrackPlaylistPicker } from "./TrackContextMenuHost";
import * as api from "../api/commands";

interface TrackRowProps {
  track: TrackRef;
  index: number;
  nowKey?: string | null;
  onPlay: (track: TrackRef) => void;
  onArtistClick?: (name: string, provider: string, artistId?: string | null) => void;
  onRemove?: (track: TrackRef) => void;
  removeLabel?: string;
  showAlbum?: boolean;
  showAdded?: boolean;
  addedLabel?: string;
  showPlayCount?: boolean;
  primaryArtistName?: string | null;
}

function TrackRowComponent({
  track,
  index,
  nowKey,
  onPlay,
  onArtistClick,
  onRemove,
  removeLabel,
  showAlbum,
  showAdded,
  addedLabel,
  showPlayCount,
  primaryArtistName,
}: TrackRowProps) {
  const playingTrackKey = usePlayingTrackKey();
  const favoriteKeysSet = useFavoriteKeys();
  const { lang } = useSession();
  const { showToast } = useToastActions();
  const key = trackKey(track);
  const isCurrent = nowKey != null && nowKey === key;
  const playing = playingTrackKey !== null && playingTrackKey === key;
  const fav = favoriteKeysSet.has(key);
  const playable = canPlay(track.capability);

  const handleFav = async () => {
    try {
      await api.toggleFavorite(track);
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const openMenu = (e: React.MouseEvent) => {
    e.stopPropagation();
    e.preventDefault();
    const rect = e.currentTarget.getBoundingClientRect();
    const x = Math.max(10, Math.min(rect.right + 4, window.innerWidth - 220));
    const y = Math.max(10, Math.min(rect.top, window.innerHeight - 260));
    openTrackContextMenu({ track, index, x, y, onRemove, removeLabel });
  };

  const handleContextMenu = (e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    const x = Math.max(10, Math.min(e.clientX, window.innerWidth - 220));
    const y = Math.max(10, Math.min(e.clientY, window.innerHeight - 260));
    openTrackContextMenu({ track, index, x, y, onRemove, removeLabel });
  };

  return (
    <div
      className={`trow ${playing ? "now" : ""} ${!playable ? "dim" : ""}`}
      onClick={() => {
        if (!playable) return;
        if (isCurrent) {
          void api.togglePlayback();
        } else {
          onPlay(track);
        }
      }}
      onContextMenu={handleContextMenu}
      style={playable ? { cursor: "pointer" } : undefined}
    >
      <span className="c-idx">
        <span className="t-num">{index + 1}</span>
      </span>
      <div className="t-art-wrap">
        <Artwork
          url={track.artwork_url}
          alt={track.title}
          size={48}
          seed={track.id.length}
          className="t-art"
          onPlayClick={async () => {
            if (isCurrent) {
              try {
                await api.togglePlayback();
              } catch {}
            } else {
              onPlay(track);
            }
          }}
          isPlaying={playing}
        />
      </div>
      <div className="c-title">
        <span className="ttl">{track.title}</span>
        <span
          className="sub"
          style={{ display: "flex", alignItems: "center" }}
          onClick={(e) => e.stopPropagation()}
        >
          {(() => {
            const playLabel = showPlayCount ? formatPlayCount(track.play_count, lang) : null;
            const validArtists = filterValidArtistsWithIds(track);
            const normPrimary = primaryArtistName?.trim().toLowerCase() ?? "";
            let displayArtists = validArtists;
            let hadPrimaryStripped = false;
            if (playLabel && normPrimary && validArtists.length > 0) {
              const others = validArtists.filter(
                (entry) => entry.name.trim().toLowerCase() !== normPrimary,
              );
              if (others.length < validArtists.length) {
                displayArtists = others;
                hadPrimaryStripped = true;
              }
            }
            const hasArtists = displayArtists.length > 0;
            return (
              <>
                {track.explicit && showPlayCount && (
                  <span className="t-explicit-badge" title="Explicit">E</span>
                )}
                {hasArtists && (
                  <span className="t-sub-artists">
                    {hadPrimaryStripped && (
                      <span>{lang === "ru" ? "с\u00a0" : "feat.\u00a0"}</span>
                    )}
                    {displayArtists.map((entry, i) => (
                      <span key={`${entry.name}-${i}`}>
                        <span
                          style={{
                            cursor: onArtistClick && track.provider !== "local" ? "pointer" : undefined,
                          }}
                          onClick={(e) => {
                            e.stopPropagation();
                            if (onArtistClick && track.provider !== "local") {
                              onArtistClick(entry.name, track.provider, entry.id);
                            }
                          }}
                        >
                          {entry.name}
                        </span>
                        {/* nbsp: во flex-подписи обычный хвостовой пробел схлопывается («Кино,Перемотка») */}
                        {i < displayArtists.length - 1 ? ",\u00a0" : ""}
                      </span>
                    ))}
                  </span>
                )}
                {!hasArtists && !playLabel && artistLabel([])}
                {playLabel && (
                  <span className="t-play-count">
                    {hasArtists ? ",\u00a0" : ""}
                    {playLabel}
                  </span>
                )}
              </>
            );
          })()}
        </span>
      </div>
      {showAlbum && <span className="c-album">—</span>}
      <span className="c-src">
        <span className="row-actions">
          <button
            type="button"
            className={`row-act-btn heart ${fav ? "active" : ""}`}
            onClick={(e) => {
              e.stopPropagation();
              void handleFav();
            }}
            title={t(lang, "trackrow.favorite")}
            aria-label="Like"
          >
            <svg width="15" height="15" viewBox="0 0 24 24" fill={fav ? "#ff4060" : "none"} stroke={fav ? "#ff4060" : "currentColor"} strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"><path d="M20.8 4.6a5.5 5.5 0 0 0-7.8 0L12 5.6l-1-1a5.5 5.5 0 0 0-7.8 7.8l1 1L12 21l7.8-7.6 1-1a5.5 5.5 0 0 0 0-7.8z"/></svg>
          </button>
          <button
            type="button"
            className="row-act-btn plus-btn"
            onClick={(e) => {
              e.stopPropagation();
              openTrackPlaylistPicker({ track });
            }}
            title={t(lang, "trackrow.addToPlaylist")}
            aria-label="Add to playlist"
          >
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round"><circle cx="12" cy="12" r="10"/><line x1="12" y1="8" x2="12" y2="16"/><line x1="8" y1="12" x2="16" y2="12"/></svg>
          </button>
          <button
            type="button"
            className="row-act-btn more-btn"
            onClick={openMenu}
            title={t(lang, "trackrow.more")}
            aria-label="More options"
          >
            <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor">
              <circle cx="5" cy="12" r="2" />
              <circle cx="12" cy="12" r="2" />
              <circle cx="19" cy="12" r="2" />
            </svg>
          </button>
        </span>
      </span>
      {showAdded && <span className="c-added">{addedLabel ?? ""}</span>}
      <span className="c-time">{formatDuration(track.duration_ms)}</span>
    </div>
  );
}

export const TrackRow = memo(TrackRowComponent);
