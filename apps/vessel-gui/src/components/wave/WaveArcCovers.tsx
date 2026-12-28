import type { MutableRefObject, PointerEvent, RefObject } from "react";
import { artistLabel } from "../../lib/utils";
import type { TrackRef } from "../../api/types";
import type { MiniContextMenuState } from "../MiniContextMenu";
import { Artwork } from "../Artwork";

export interface WaveCoverItem {
  track: TrackRef;
  index: number;
  offset: number;
  key: string;
}

interface WaveArcCoversProps {
  arcStageRef: RefObject<HTMLDivElement>;
  isDraggingArc: boolean;
  visibleCovers: WaveCoverItem[];
  stepX: number;
  compactArc: boolean;
  isLightTheme: boolean;
  isActiveBuffering: boolean;
  waveLoading: boolean;
  suppressClickRef: MutableRefObject<boolean>;
  onPointerDown: (e: PointerEvent<HTMLDivElement>) => void;
  onPointerMove: (e: PointerEvent<HTMLDivElement>) => void;
  onPointerUp: (e: PointerEvent<HTMLDivElement>) => void;
  onSelectTrack: (index: number) => void;
  onOpenCoverMenu: (menu: MiniContextMenuState) => void;
}

export function WaveArcCovers({
  arcStageRef,
  isDraggingArc,
  visibleCovers,
  stepX,
  compactArc,
  isLightTheme,
  isActiveBuffering,
  waveLoading,
  suppressClickRef,
  onPointerDown,
  onPointerMove,
  onPointerUp,
  onSelectTrack,
  onOpenCoverMenu,
}: WaveArcCoversProps) {
  return (
    <div
      className={`wave-arc-stage${isDraggingArc ? " dragging" : ""}`}
      ref={arcStageRef}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={onPointerUp}
    >
      {visibleCovers.length > 0
        ? visibleCovers.map(({ track, index, offset, key }) => {
            const abs = Math.abs(offset);
            const isCenter = offset === 0;
            const x = offset * stepX;
            const y = abs === 0 ? 22 : abs === 1 ? -18 : abs === 2 ? -64 : -108;
            const scale =
              abs === 0
                ? compactArc
                  ? 1.0
                  : 1.05
                : abs === 1
                  ? 0.78
                  : abs === 2
                    ? 0.6
                    : 0.46;
            const opacity = abs === 0 ? 1 : abs === 1 ? 0.88 : abs === 2 ? 0.64 : 0.38;
            const zIndex = 20 - abs * 3;
            const filter = isCenter
              ? "brightness(1.04)"
              : isLightTheme
                ? "brightness(0.97)"
                : "brightness(0.88)";
            const coverUrl = track.artwork_url;
            const itemLoading = isCenter && isActiveBuffering;

            return (
              <div
                key={key}
                className={`wave-cover-item${isCenter ? " active" : ""}${itemLoading ? " loading" : ""}`}
                style={{
                  transform: `translate3d(${x}px, ${y}px, 0) scale(${scale})`,
                  zIndex,
                  opacity,
                  filter,
                }}
                onClick={() => {
                  if (suppressClickRef.current) {
                    suppressClickRef.current = false;
                    return;
                  }
                  onSelectTrack(index);
                }}
                onContextMenu={(e) => {
                  e.preventDefault();
                  e.stopPropagation();
                  onOpenCoverMenu({ track, index, x: e.clientX, y: e.clientY });
                }}
                title={`${artistLabel(track.artists)} — ${track.title}`}
              >
                {coverUrl ? (
                  <Artwork
                    url={coverUrl}
                    alt={track.title}
                    square={false}
                    seed={index}
                    style={{ width: "100%", height: "100%" }}
                  />
                ) : (
                  <div className="wave-cover-fallback">
                    {track.title.charAt(0).toUpperCase()}
                  </div>
                )}
                <div className="wave-cover-loader">
                  <div className="wave-cover-spinner" />
                </div>
              </div>
            );
          })
        : [-3, -2, -1, 0, 1, 2, 3].map((offset) => {
            const abs = Math.abs(offset);
            const isCenter = offset === 0;
            const x = offset * stepX;
            const y = abs === 0 ? 22 : abs === 1 ? -18 : abs === 2 ? -64 : -108;
            const scale =
              abs === 0
                ? compactArc
                  ? 1.0
                  : 1.05
                : abs === 1
                  ? 0.78
                  : abs === 2
                    ? 0.6
                    : 0.46;
            const opacity = Math.max(0.14, 0.55 - abs * 0.13);
            const zIndex = 20 - abs * 3;
            return (
              <div
                key={offset}
                className={`wave-cover-item wave-cover-placeholder${isCenter ? " active" : ""}${isCenter && waveLoading ? " loading" : ""}`}
                style={{
                  transform: `translate3d(${x}px, ${y}px, 0) scale(${scale})`,
                  zIndex,
                  opacity,
                  pointerEvents: "none",
                }}
              >
                <div className="wave-cover-loader">
                  <div className="wave-cover-spinner" />
                </div>
              </div>
            );
          })}
    </div>
  );
}
