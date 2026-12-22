import { useState } from "react";
import { PageAmbientBackdrop } from "../components/PageAmbientBackdrop";
import { ThemeSlot } from "../themes/ThemeSlot";
import { useLibrary, useNavigation, usePlaybackState, useSession, useToastActions } from "../store";
import { TrackRow } from "../components/TrackRow";
import { PlaylistCover } from "../components/PlaylistCover";
import { trackKey, relativeTime, formatDuration } from "../lib/utils";
import { t } from "../i18n";
import type { TrackRef } from "../api/types";
import * as api from "../api/commands";
import { ConfirmModal } from "../components/Modal";

export function Recent() {
  const { nowPlaying, playTracks } = usePlaybackState();
  const { libraryLoaded, history } = useLibrary();
  const { lang } = useSession();
  const { navigateTo, goBack } = useNavigation();
  const { showToast } = useToastActions();
  const [confirmClearOpen, setConfirmClearOpen] = useState(false);
  if (!libraryLoaded) return null;

  const nowKey = nowPlaying ? trackKey(nowPlaying) : null;

  // unique by track key, keep most recent occurrence, ordered by most recent
  const uniqueHistory = (() => {
    const seen = new Map<string, (typeof history)[number]>();
    for (const entry of history) {
      const key = trackKey(entry.track);
      const existing = seen.get(key);
      if (!existing || entry.played_at_ms > existing.played_at_ms) {
        seen.set(key, entry);
      }
    }
    return Array.from(seen.values()).sort((a, b) => b.played_at_ms - a.played_at_ms);
  })();

  const playOne = (track: TrackRef) => {
    const idx = uniqueHistory.findIndex((h) => trackKey(h.track) === trackKey(track));
    void playTracks(uniqueHistory.map((h) => h.track), idx < 0 ? 0 : idx);
  };

  const playAll = () => {
    if (uniqueHistory.length === 0) return;
    void playTracks(uniqueHistory.map((h) => h.track), 0);
  };

  const clearAll = async () => {
    try {
      await api.clearHistory();
      showToast(t(lang, "recent.cleared"));
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const totalMs = uniqueHistory.reduce((sum, h) => sum + (h.track.duration_ms ?? 0), 0);
  const glowArt = uniqueHistory[0]?.track.artwork_url || nowPlaying?.artwork_url;

  return (
    <div className="view">
      <div style={{ marginBottom: 18 }}>
        <button className="btn-back-pill" onClick={goBack} title={t(lang, "common.back")}>
          {t(lang, "common.back")}
        </button>
      </div>

      <div className="page-panel">
        <PageAmbientBackdrop url={glowArt} />

        <div className="page-panel-header">
          <div className="hero-ref">
            <div className="hero-ref-cover">
              <PlaylistCover
                tracks={uniqueHistory.map((h) => h.track)}
                coverUrl={null}
                size={260}
                borderRadius={20}
              />
            </div>
            <div className="hero-ref-info">
              <ThemeSlot
                name="edition.head"
                kind="recent"
                id="recent"
                title={t(lang, "recent.title")}
                tracks={uniqueHistory.map((h) => h.track)}
              />
              <div className="hero-ref-title" style={{ maxWidth: 650, wordBreak: "break-word" }}>
                {t(lang, "recent.title")}
              </div>
              <div className="hero-ref-subtitle">
                {lang === "ru" ? "История прослушиваний" : "Listening history"}
              </div>
              <div className="hero-ref-meta">
                <span>{uniqueHistory.length} {t(lang, "common.tracks")}</span>
                {totalMs > 0 && (
                  <>
                    <span>·</span>
                    <span>{formatDuration(totalMs)}</span>
                  </>
                )}
              </div>

              {uniqueHistory.length > 0 && (
                <div className="hero-ref-actions">
                  <button className="btn-pill btn-pill-primary" onClick={playAll}>
                    <svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor">
                      <polygon points="5 3 19 12 5 21 5 3" />
                    </svg>
                    <span>{t(lang, "playlist.play")}</span>
                  </button>
                  <button className="btn-pill" onClick={() => setConfirmClearOpen(true)}>
                    <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
                      <polyline points="3 6 5 6 21 6" />
                      <path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" />
                    </svg>
                    <span>{t(lang, "recent.clear")}</span>
                  </button>
                </div>
              )}
            </div>
          </div>
        </div>

        <div className="page-panel-body">
          {uniqueHistory.length === 0 ? (
            <div className="empty">
              <div className="t1">{t(lang, "recent.empty1")}</div>
              <div className="t2">{t(lang, "recent.empty2")}</div>
            </div>
          ) : (
            <div className="tracklist">
              {uniqueHistory.map((entry, i) => (
                <TrackRow
                  key={trackKey(entry.track) + i}
                  track={entry.track}
                  index={i}
                  nowKey={nowKey}
                  onPlay={playOne}
                  onArtistClick={(name, provider) => navigateTo("artist", { artist: name, provider })}
                  showAdded
                  addedLabel={relativeTime(entry.played_at_ms, lang)}
                />
              ))}
            </div>
          )}
        </div>
      </div>

      {confirmClearOpen && (
        <ConfirmModal
          lang={lang}
          title={lang === "ru" ? "Очистить историю прослушиваний?" : "Clear listening history?"}
          text={
            lang === "ru"
              ? "Все записи истории будут удалены, восстановить их не получится."
              : "All history entries will be removed and can't be restored."
          }
          confirmText={lang === "ru" ? "Очистить" : "Clear"}
          onConfirm={async () => {
            await clearAll();
            setConfirmClearOpen(false);
          }}
          onClose={() => setConfirmClearOpen(false)}
        />
      )}
    </div>
  );
}