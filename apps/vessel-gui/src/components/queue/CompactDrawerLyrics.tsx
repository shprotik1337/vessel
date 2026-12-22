import type { TrackRef } from "../../api/types";
import { usePlaybackProgress } from "../../store";
import * as api from "../../api/commands";
import type { Lang } from "../../i18n";
import { usePlaybackRate } from "../player/usePlaybackRate";
import { ActiveWordLine } from "../lyrics/ActiveWordLine";
import { useSyncedLyrics } from "../lyrics/useSyncedLyrics";

interface CompactLyricsProps {
  track: TrackRef | null;
  isPlaying: boolean;
  lang: Lang;
  guestLocked?: boolean;
}

/**
 * Компактный блок текста для боковой панели `QueueDrawer`.
 * Использует общий `useSyncedLyrics` и DOM-ref `ActiveWordLine` — 0 `setState` в rAF.
 */
export function CompactDrawerLyrics({ track, isPlaying, lang, guestLocked }: CompactLyricsProps) {
  const progress = usePlaybackProgress();
  const playbackRate = usePlaybackRate();

  const synced = useSyncedLyrics({
    track,
    playerStatus: isPlaying ? "playing" : "paused",
    progressPositionMs: progress.position_ms,
    playerPositionMs: progress.position_ms,
    durationMs: progress.duration_ms || track?.duration_ms || 0,
    playbackRate,
    followTrack: true,
    scrollTimeoutMs: 4000,
    preferMetaCandidate: true,
  });

  const seekToLine = async (timeSecs: number) => {
    if (guestLocked) return;
    try {
      const ms = Math.round(Math.max(0, timeSecs - synced.trackOffsetMs / 1000) * 1000);
      await api.seek(ms);
      synced.markSeeked(ms);
    } catch {}
  };

  if (!track) {
    return (
      <div className="queue-drawer-lyrics-empty">
        <div className="queue-empty-icon">♫</div>
        <div>{lang === "ru" ? "Сейчас ничего не играет" : "Nothing playing"}</div>
      </div>
    );
  }

  if (synced.loadingLyrics) {
    return (
      <div className="queue-drawer-lyrics-loading">
        <div className="queue-lyrics-spinner" />
        <div>{lang === "ru" ? "Загрузка текста…" : "Loading lyrics…"}</div>
      </div>
    );
  }

  if (synced.lyricsData?.instrumental) {
    return (
      <div className="queue-drawer-lyrics-empty">
        <div className="queue-empty-icon">♪</div>
        <div style={{ fontWeight: 600 }}>
          {lang === "ru" ? "Инструментальный трек" : "Instrumental Track"}
        </div>
        <div style={{ fontSize: 13, color: "var(--text3)" }}>
          {lang === "ru" ? "Текст отсутствует" : "No lyrics for this track"}
        </div>
      </div>
    );
  }

  if (!synced.lyricsData || (!synced.lyricsData.lines.length && !synced.lyricsData.plain)) {
    return (
      <div className="queue-drawer-lyrics-empty">
        <div className="queue-empty-icon">♪</div>
        <div>{lang === "ru" ? "Текст песни пока не найден" : "Lyrics not found"}</div>
      </div>
    );
  }

  const lyrics = synced.lyricsData;

  return (
    <div
      ref={synced.lyricsContainerRef}
      className="queue-drawer-lyrics-container"
      onWheel={synced.handleUserScrollInteraction}
      onTouchMove={synced.handleUserScrollInteraction}
    >
      {synced.userScrolled && lyrics.synced && (
        <button
          type="button"
          className="queue-lyrics-resume-pill"
          onClick={() => synced.setUserScrolled(false)}
        >
          {lang === "ru" ? "К текущей строке" : "To current line"}
        </button>
      )}
      <div className="queue-drawer-lyrics-list">
        {lyrics.lines.map((line, idx) => {
          const isActive = lyrics.synced && idx === synced.activeIndex;
          const isPast = lyrics.synced && synced.activeIndex >= 0 && idx < synced.activeIndex;
          return (
            <div
              key={`${line.time}-${idx}`}
              ref={isActive ? synced.activeLineRef : null}
              className={`queue-drawer-lyric-line ${isActive ? "active" : isPast ? "past" : ""}`}
              onClick={() => lyrics.synced && void seekToLine(line.time)}
            >
              {isActive && line.words && line.words.length > 0 ? (
                <ActiveWordLine
                  words={line.words}
                  syncRef={synced.syncRef}
                  offsetMs={synced.trackOffsetMs}
                  isPlaying={isPlaying}
                  wrapClassName="queue-lyric-words-wrap"
                />
              ) : (
                <span className="queue-lyric-text">{line.text}</span>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}
