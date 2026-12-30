import { useEffect, useState } from "react";
import type { TrackRef } from "../../api/types";
import { usePlaybackProgress } from "../../store";
import * as api from "../../api/commands";
import type { Lang } from "../../i18n";
import { usePlaybackRate } from "../player/usePlaybackRate";
import { ActiveLineFill, ActiveWordLine } from "../lyrics/ActiveWordLine";
import { useSyncedLyrics } from "../lyrics/useSyncedLyrics";
import { BraccatoLyricsView } from "../fullscreen/BraccatoLyricsView";
import {
  LYRICS_SETTINGS_EVENT,
  applyLyricsTypography,
  loadLyricsTypography,
  type LyricsTypography,
} from "../fullscreen/lyricsTypography";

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
  const [typoSettings, setTypoSettings] = useState<LyricsTypography>(() => loadLyricsTypography());

  useEffect(() => {
    const sync = () => {
      const next = loadLyricsTypography();
      setTypoSettings(next);
      applyLyricsTypography(next);
    };
    sync();
    window.addEventListener(LYRICS_SETTINGS_EVENT, sync);
    return () => window.removeEventListener(LYRICS_SETTINGS_EVENT, sync);
  }, []);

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
  const effectiveSyncMode = lyrics.hasWordSync ? typoSettings.syncMode : "line";
  const curSeconds = Math.max(0, ((progress.position_ms || 0) + synced.trackOffsetMs) / 1000);

  if (lyrics.braccatoLyrics && lyrics.braccatoLyrics.length > 0) {
    return (
      <div className="queue-drawer-lyrics-braccato-wrap">
        <BraccatoLyricsView
          key={`${track.provider}:${track.id}:${synced.activeProvider}`}
          lyrics={lyrics.braccatoLyrics}
          curSeconds={curSeconds}
          isPlaying={isPlaying}
          playbackRate={playbackRate}
          syncMode={effectiveSyncMode}
          textStyle={typoSettings.textStyle}
          animation={typoSettings.animation}
          onSeek={(timeS) => void seekToLine(timeS)}
          onUserScrollInteraction={synced.handleUserScrollInteraction}
          onContainerScroll={synced.handleContainerScroll}
          scrolledTop={synced.scrolledTop}
        />
      </div>
    );
  }

  return (
    <div
      ref={synced.lyricsContainerRef}
      data-lyrics-sync={effectiveSyncMode}
      data-lyrics-style={typoSettings.textStyle}
      data-lyrics-anim={typoSettings.animation}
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
      {lyrics.plain && lyrics.lines.length === 0 ? (
        <pre className="queue-drawer-plain-lyrics">{lyrics.plain}</pre>
      ) : (
        <div className="queue-drawer-lyrics-list">
          {lyrics.lines.map((line, idx) => {
            const isActive = lyrics.synced && idx === synced.activeIndex;
            const isPast = lyrics.synced && synced.activeIndex >= 0 && idx < synced.activeIndex;
            const dist = synced.activeIndex >= 0 ? Math.min(4, Math.abs(idx - synced.activeIndex)) : 1;
            return (
              <div
                key={`${line.time}-${idx}`}
                ref={isActive ? synced.activeLineRef : null}
                data-dist={dist}
                className={`queue-drawer-lyric-line ${isActive ? "active" : isPast ? "past" : ""}`}
                onClick={() => lyrics.synced && void seekToLine(line.time)}
              >
                {effectiveSyncMode === "word" && isActive && line.words && line.words.length > 0 ? (
                  <ActiveWordLine
                    words={line.words}
                    syncRef={synced.syncRef}
                    offsetMs={synced.trackOffsetMs}
                    isPlaying={isPlaying}
                    wrapClassName="queue-lyric-words-wrap"
                  />
                ) : isActive ? (
                  <ActiveLineFill
                    text={line.text}
                    startTime={line.time}
                    endTime={lyrics.lines[idx + 1]?.time ?? line.time + 3.8}
                    syncRef={synced.syncRef}
                    offsetMs={synced.trackOffsetMs}
                    isPlaying={isPlaying}
                  />
                ) : (
                  <span className="queue-lyric-text">{line.text}</span>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
