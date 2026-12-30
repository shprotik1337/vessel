import { useEffect, useState } from "react";
import type { TrackRef } from "../../api/types";
import { t, type Lang } from "../../i18n";
import { type useFullscreenLyrics } from "./useFullscreenLyrics";
import { ThemeSlot } from "../../themes/ThemeSlot";
import { BraccatoLyricsView } from "./BraccatoLyricsView";
import { ActiveLineFill, ActiveWordLine } from "../lyrics/ActiveWordLine";
import {
  LYRICS_SETTINGS_EVENT,
  applyLyricsTypography,
  loadLyricsTypography,
  type LyricsTypography,
} from "./lyricsTypography";

export interface FullscreenLyricsProps {
  track: TrackRef | null | undefined;
  playerStatus: string | undefined;
  lang: Lang;
  lyrics: ReturnType<typeof useFullscreenLyrics>;
}

export function FullscreenLyrics({
  track,
  playerStatus,
  lang,
  lyrics,
}: FullscreenLyricsProps) {
  const {
    lyricsData,
    loadingLyrics,
    scrolledTop,
    activeIndex,
    activeLineRef,
    lyricsContainerRef,
    handleUserScrollInteraction,
    handleContainerScroll,
    handleSeekToLyric,
    syncRef,
    curSeconds,
    playbackRate,
    trackOffsetMs,
    activeProvider,
  } = lyrics;

  const [typoSettings, setTypoSettings] = useState<LyricsTypography>(() => loadLyricsTypography());
  const effectiveSyncMode = lyricsData?.hasWordSync ? typoSettings.syncMode : "line";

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

  const lyricsStateKind = loadingLyrics
    ? "loading"
    : lyricsData?.instrumental
      ? "instrumental"
      : lyricsData?.plain && (!lyricsData.lines || lyricsData.lines.length === 0)
        ? "plain"
        : lyricsData && lyricsData.braccatoLyrics && lyricsData.braccatoLyrics.length > 0
          ? "braccato"
          : lyricsData && lyricsData.lines && lyricsData.lines.length > 0
            ? "synced"
            : "empty";
  const lyricsContentKey = `${track?.provider ?? ""}:${track?.id ?? ""}:${activeProvider}:${lyricsStateKind}`;

  return (
    <div className="fs-right no-lyrics-blur">
      <ThemeSlot
        name="lyrics.head"
        line={activeIndex + 1}
        total={lyricsData?.synced ? lyricsData.lines?.length ?? 0 : 0}
      />
      <div key={lyricsContentKey} className="fs-lyrics-wrap fs-lyrics-swap-in">
        {loadingLyrics ? (
        <div className="fs-lyrics-container">
          <div className="fs-lyrics-status">
            <div className="fs-lyrics-spinner" />
            <p className="fs-status-main">{lang === "ru" ? "Загрузка текста…" : "Loading lyrics…"}</p>
          </div>
        </div>
      ) : lyricsData?.instrumental ? (
        <div className="fs-lyrics-container">
          <div className="fs-lyrics-status">
            <div className="fs-lyrics-icon">♪</div>
            <p className="fs-status-main">{t(lang, "fullscreen.instrumental")}</p>
            <p className="fs-status-sub">
              {lang === "ru" ? "Слова для этого трека не предусмотрены" : "No words for this track"}
            </p>
          </div>
        </div>
      ) : lyricsData?.plain && (!lyricsData.lines || lyricsData.lines.length === 0) ? (
        <div className="fs-lyrics-container">
          <div className="fs-plain-lyrics">
            <pre className="fs-plain-text">{lyricsData.plain}</pre>
          </div>
        </div>
      ) : lyricsData && lyricsData.braccatoLyrics && lyricsData.braccatoLyrics.length > 0 ? (
        <BraccatoLyricsView
          lyrics={lyricsData.braccatoLyrics}
          curSeconds={curSeconds}
          isPlaying={playerStatus === "playing"}
          playbackRate={playbackRate}
          syncMode={effectiveSyncMode}
          textStyle={typoSettings.textStyle}
          animation={typoSettings.animation}
          onSeek={(timeS) => void handleSeekToLyric(timeS)}
          onUserScrollInteraction={handleUserScrollInteraction}
          onContainerScroll={handleContainerScroll}
          scrolledTop={scrolledTop}
        />
      ) : lyricsData && lyricsData.lines && lyricsData.lines.length > 0 ? (
        <div
          ref={lyricsContainerRef}
          data-lyrics-sync={effectiveSyncMode}
          data-lyrics-style={typoSettings.textStyle}
          data-lyrics-anim={typoSettings.animation}
          className={`fs-lyrics-container ${scrolledTop ? "scrolled-top" : ""}`}
          onWheel={handleUserScrollInteraction}
          onTouchMove={handleUserScrollInteraction}
          onScroll={handleContainerScroll}
        >
          <div className="fs-lyrics-list">
            {lyricsData.lines.map((line, idx) => {
              const isActive = lyricsData.synced && idx === activeIndex;
              const isPast = lyricsData.synced && activeIndex >= 0 && idx < activeIndex;
              const dist = activeIndex >= 0 ? Math.min(4, Math.abs(idx - activeIndex)) : 1;

              return (
                <div
                  key={`${line.time}-${idx}`}
                  ref={isActive ? activeLineRef : null}
                  data-dist={dist}
                  className={`fs-lyric-line ${isActive ? "active" : ""} ${isPast ? "past" : ""}`}
                  onClick={() => lyricsData.synced && void handleSeekToLyric(line.time)}
                >
                  {effectiveSyncMode === "word" && isActive && line.words && line.words.length > 0 ? (
                    <ActiveWordLine
                      words={line.words}
                      syncRef={syncRef}
                      offsetMs={trackOffsetMs}
                      isPlaying={playerStatus === "playing"}
                    />
                  ) : isActive ? (
                    <ActiveLineFill
                      text={line.text}
                      startTime={line.time}
                      endTime={lyricsData.lines[idx + 1]?.time ?? line.time + 3.8}
                      syncRef={syncRef}
                      offsetMs={trackOffsetMs}
                      isPlaying={playerStatus === "playing"}
                    />
                  ) : (
                    line.text
                  )}
                </div>
              );
            })}
          </div>
        </div>
      ) : (
        <div className="fs-lyrics-container">
          <div className="fs-lyrics-status">
            <div className="fs-lyrics-icon">♪</div>
            <p className="fs-status-main">{t(lang, "fullscreen.noLyrics")}</p>
            <p className="fs-status-sub">
              {lang === "ru"
                ? `Для трека «${track?.title}» текст пока не найден${
                    activeProvider ? ` (${activeProvider})` : ""
                  }`
                : `No lyrics found for "${track?.title}"${
                    activeProvider ? ` (${activeProvider})` : ""
                  }`}
            </p>
          </div>
        </div>
      )}
      </div>
    </div>
  );
}
