import React, { memo } from "react";
import type { TrackRef } from "../../api/types";
import { formatTime, filterValidArtists } from "../../lib/utils";
import { Artwork } from "../../components/Artwork";
import { VirtualTrackList } from "../../components/VirtualTrackList";
import { TRASH_SVG } from "../../components/player/playerIcons";

/** Строка 56 px и 8 px до следующей. */
const ROW_HEIGHT = 56;
const ROW_GAP = 8;

interface PlayerQueueCardProps {
  queue: TrackRef[];
  currentIndex: number;
  playing: boolean;
  dragIndex: number | null;
  dropOverIndex: number | null;
  trackRowActiveStyle?: string;
  lang: string;
  readOnly?: boolean;
  onClearQueue: () => void;
  onPlayTrack: (index: number) => void;
  onTogglePlayCurrent: () => void;
  onPointerDownRow: (e: React.PointerEvent, index: number) => void;
  onPointerMoveContainer: (e: React.PointerEvent) => void;
  onPointerUpContainer: () => void;
  onContextMenuRow: (e: React.MouseEvent, track: TrackRef, index: number) => void;
}

export const PlayerQueueCard = memo(function PlayerQueueCard({
  queue,
  currentIndex,
  playing,
  dragIndex,
  dropOverIndex,
  trackRowActiveStyle,
  lang,
  readOnly = false,
  onClearQueue,
  onPlayTrack,
  onTogglePlayCurrent,
  onPointerDownRow,
  onPointerMoveContainer,
  onPointerUpContainer,
  onContextMenuRow,
}: PlayerQueueCardProps) {
  return (
    <div
      className="player-queue-card"
      style={{
        background: "transparent",
        backdropFilter: "none",
        border: "none",
        borderRadius: 0,
        padding: "10px 4px",
        boxShadow: "none",
        position: "relative",
        zIndex: 2,
      }}
    >
      <div className="player-queue-head" style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 16 }}>
        <div>
          <div className="player-queue-title" style={{ fontSize: 16, fontWeight: 700, color: "var(--text, #fff)" }}>
            {lang === "ru" ? "Очередь воспроизведения" : "Playback Queue"}
          </div>
          <div className="player-queue-count" style={{ fontSize: 12.5, color: "var(--text3)", marginTop: 2 }}>
            {queue.length > 0 ? `${currentIndex + 1 > 0 ? currentIndex + 1 : 1} ${lang === "ru" ? "из" : "of"} ${queue.length}` : (lang === "ru" ? "Пусто" : "Empty")}
          </div>
        </div>
        {queue.length > 0 && !readOnly && (
          <button
            className="player-queue-clear"
            onClick={onClearQueue}
            style={{
              background: "none",
              border: "none",
              color: "var(--text3)",
              cursor: "pointer",
              padding: 6,
              borderRadius: 6,
              display: "flex",
              alignItems: "center",
              gap: 6,
              fontSize: 13,
              transition: "color 0.12s ease",
            }}
            onMouseEnter={(e) => (e.currentTarget.style.color = "var(--text)")}
            onMouseLeave={(e) => (e.currentTarget.style.color = "var(--text3)")}
            title={lang === "ru" ? "Очистить очередь" : "Clear queue"}
          >
            {TRASH_SVG}
          </button>
        )}
      </div>

      {/* Queue List */}
      <div
        onPointerMove={readOnly ? undefined : onPointerMoveContainer}
        onPointerUp={readOnly ? undefined : onPointerUpContainer}
      >
        {queue.length === 0 ? (
          <div style={{ textAlign: "center", color: "var(--text3)", padding: "30px 0", fontSize: 14 }}>
            {lang === "ru" ? "Очередь воспроизведения пуста" : "Queue is empty"}
          </div>
        ) : (
          <VirtualTrackList
            items={queue}
            itemHeight={ROW_HEIGHT + ROW_GAP}
            className="player-queue-rows"
            // Под последней строкой 6 px, а не 8: так список был свёрстан с самого начала
            style={{ display: "flex", flexDirection: "column", marginBottom: -2 }}
            renderItem={(qTrack, idx) => {
            const isCur = idx === currentIndex;
            const isDragging = !readOnly && dragIndex === idx;
            const isOver = !readOnly && dropOverIndex === idx && !isDragging;
            const validArtists = filterValidArtists(qTrack.artists);
            return (
              <div
                key={`${qTrack.id}-${idx}`}
                data-player-queue-idx={idx}
                className={`player-qrow ${isCur ? "is-current" : ""}`}
                onPointerDown={readOnly ? undefined : (e) => onPointerDownRow(e, idx)}
                onContextMenu={readOnly ? undefined : (e) => onContextMenuRow(e, qTrack, idx)}
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 14,
                  height: ROW_HEIGHT,
                  flexShrink: 0,
                  padding: "0 12px",
                  borderRadius: 8,
                  cursor: readOnly ? "default" : dragIndex !== null ? "grabbing" : "grab",
                  userSelect: "none",
                  opacity: isDragging ? 0.35 : 1,
                  background: isCur ? "color-mix(in srgb, var(--text) 12%, transparent)" : "transparent",
                  border: "1px solid transparent",
                  boxShadow: isOver ? "inset 0 2px 0 0 var(--accent, #6366f1)" : "none",
                  marginBottom: ROW_GAP,
                  transition: isDragging ? "none" : "background 0.12s ease, opacity 0.12s ease",
                }}
                onMouseEnter={(e) => {
                  if (!isCur && dragIndex === null) {
                    e.currentTarget.style.background = "color-mix(in srgb, var(--text) 6%, transparent)";
                  }
                }}
                onMouseLeave={(e) => {
                  if (!isCur) {
                    e.currentTarget.style.background = "transparent";
                  }
                }}
              >
                <span
                  className="player-qrow-num"
                  style={{
                    width: 24,
                    fontSize: 12.5,
                    color: isCur
                      ? (trackRowActiveStyle === "accent" ? "var(--accent, #6366f1)" : "var(--text)")
                      : "var(--text3)",
                    fontVariantNumeric: "tabular-nums",
                  }}
                >
                  {idx + 1}
                </span>
                <div
                  className="queue-art-container"
                  style={{ width: 48, height: 48, borderRadius: 8, overflow: "hidden", flexShrink: 0, position: "relative" }}
                >
                  <Artwork
                    url={qTrack.artwork_url}
                    alt={qTrack.title}
                    size={48}
                    seed={qTrack.id.length}
                    onPlayClick={readOnly ? undefined : () => {
                      if (isCur) {
                        onTogglePlayCurrent();
                      } else {
                        onPlayTrack(idx);
                      }
                    }}
                    isPlaying={isCur && playing}
                  />
                </div>
                <div style={{ flex: 1, minWidth: 0 }}>
                  <div
                    className="player-qrow-title"
                    style={{
                      fontSize: 15,
                      fontWeight: 600,
                      color: isCur
                        ? (trackRowActiveStyle === "accent" ? "var(--accent, #3b82f6)" : "var(--text)")
                        : "var(--text)",
                      whiteSpace: "nowrap",
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                    }}
                  >
                    {qTrack.title}
                  </div>
                  <div
                    className="player-qrow-sub"
                    style={{
                      fontSize: 13,
                      color: "var(--text2)",
                      whiteSpace: "nowrap",
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                    }}
                  >
                    {validArtists.join(", ")}
                  </div>
                </div>
                <span
                  className="player-qrow-time"
                  style={{
                    fontSize: 12,
                    color: "var(--text3)",
                    fontVariantNumeric: "tabular-nums",
                    width: 42,
                    textAlign: "right",
                  }}
                >
                  {formatTime(qTrack.duration_ms)}
                </span>
              </div>
            );
            }}
          />
        )}
      </div>
    </div>
  );
});
