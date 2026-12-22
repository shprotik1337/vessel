import { useRef } from "react";
import { rememberVolumeBeforeMute, volumeAfterUnmute } from "../../hotkeys/volume";
import * as api from "../../api/commands";

const VOLUME_LOW_SVG = (
  <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
    <polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5" />
    <path d="M15.5 8.5a5 5 0 0 1 0 7" />
  </svg>
);

const VOLUME_HIGH_SVG = (
  <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
    <polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5" />
    <path d="M15.54 8.46a5 5 0 0 1 0 7.07" />
    <path d="M19.07 4.93a10 10 0 0 1 0 14.14" />
  </svg>
);

const MUTE_SVG = (
  <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
    <polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5" />
    <line x1="23" y1="9" x2="17" y2="15" />
    <line x1="17" y1="9" x2="23" y2="15" />
  </svg>
);

interface BottomPlayerVolumeProps {
  volumePercent: number;
  lang: string;
  showToast: (msg: string, err?: boolean) => void;
}

export function BottomPlayerVolume({
  volumePercent,
  lang,
  showToast,
}: BottomPlayerVolumeProps) {
  const volBarRef = useRef<HTMLDivElement>(null);
  const lastVolSendRef = useRef<{ at: number; val: number }>({ at: 0, val: -1 });
  const muted = volumePercent === 0;

  const volFromEvent = (clientX: number, force = false) => {
    if (!volBarRef.current) return;
    const rect = volBarRef.current.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    const nextVol = Math.round(ratio * 100);
    const now = performance.now();
    if (!force && (nextVol === lastVolSendRef.current.val || now - lastVolSendRef.current.at < 65)) {
      return;
    }
    lastVolSendRef.current = { at: now, val: nextVol };
    void api.setVolume(nextVol).catch((error) => showToast(String(error), true));
  };

  const handleMute = async () => {
    try {
      if (!muted) {
        rememberVolumeBeforeMute(volumePercent);
        await api.setVolume(0);
      } else {
        await api.setVolume(volumeAfterUnmute());
      }
    } catch (error) {
      showToast(String(error), true);
    }
  };

  return (
    <div
      className="vol"
      onWheel={(e) => {
        e.preventDefault();
        e.stopPropagation();
        const delta = e.deltaY < 0 ? 4 : -4;
        const next = Math.min(100, Math.max(0, volumePercent + delta));
        void api.setVolume(next).catch(() => {});
      }}
      onKeyDown={(e) => {
        let delta = 0;
        if (e.key === "ArrowUp" || e.key === "ArrowRight") delta = 5;
        else if (e.key === "ArrowDown" || e.key === "ArrowLeft") delta = -5;
        if (delta !== 0) {
          e.preventDefault();
          const next = Math.min(100, Math.max(0, volumePercent + delta));
          void api.setVolume(next).catch(() => {});
        }
      }}
      tabIndex={0}
    >
      <button
        className="vol-btn"
        onClick={() => void handleMute()}
        title={muted ? (lang === "ru" ? "Включить звук" : "Unmute") : (lang === "ru" ? "Выключить звук" : "Mute")}
        aria-label={muted ? "Unmute" : "Mute"}
      >
        {muted ? MUTE_SVG : volumePercent < 50 ? VOLUME_LOW_SVG : VOLUME_HIGH_SVG}
      </button>
      <div
        ref={volBarRef}
        className="vol-bar"
        onPointerDown={(e) => {
          e.preventDefault();
          e.currentTarget.setPointerCapture(e.pointerId);
          volFromEvent(e.clientX, true);
        }}
        onPointerMove={(e) => {
          if (e.currentTarget.hasPointerCapture(e.pointerId)) {
            volFromEvent(e.clientX, false);
          }
        }}
        onPointerUp={(e) => {
          if (e.currentTarget.hasPointerCapture(e.pointerId)) {
            volFromEvent(e.clientX, true);
            e.currentTarget.releasePointerCapture(e.pointerId);
          }
        }}
      >
        <div
          className="fill"
          style={{
            width: "100%",
            transform: `scaleX(${Math.min(1, Math.max(0, volumePercent / 100))})`,
            transformOrigin: "left center",
          }}
        />
        <div className="knob" style={{ left: `${volumePercent}%` }} />
      </div>
    </div>
  );
}
