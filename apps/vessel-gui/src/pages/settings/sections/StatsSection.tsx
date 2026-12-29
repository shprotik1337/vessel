import { useCallback, useEffect, useRef, useState } from "react";
import { CoverImage } from "../../../components/CoverImage";
import { useNavigation, usePlaybackState, useSession, useToastActions } from "../../../store";
import * as api from "../../../api/commands";
import type { UserStatsResponse } from "../../../api/types";
import { artistLabel, resolveArtworkUrl } from "../../../lib/utils";

type StatsPeriod = "week" | "month" | "all";

const PERIOD_OPTIONS: Array<{ id: StatsPeriod; ru: string; en: string }> = [
  { id: "week", ru: "Неделя", en: "Week" },
  { id: "month", ru: "Месяц", en: "Month" },
  { id: "all", ru: "Всё время", en: "All time" },
];

function formatDurationBadge(totalMs: number, lang: "ru" | "en"): string {
  const totalMin = Math.max(0, Math.round(totalMs / 60_000));
  if (totalMin < 60) {
    return lang === "ru" ? `${totalMin} мин` : `${totalMin} min`;
  }
  const hours = Math.floor(totalMin / 60);
  const mins = totalMin % 60;
  if (lang === "ru") {
    return mins > 0 ? `${hours} ч ${mins} мин` : `${hours} ч`;
  }
  return mins > 0 ? `${hours}h ${mins}m` : `${hours}h`;
}

function formatRelativeTime(tsMs: number, lang: "ru" | "en"): string {
  const diffSec = Math.max(0, Math.floor((Date.now() - tsMs) / 1000));
  if (diffSec < 60) return lang === "ru" ? "только что" : "just now";
  const diffMin = Math.floor(diffSec / 60);
  if (diffMin < 60) return lang === "ru" ? `${diffMin} мин` : `${diffMin}m`;
  const diffHours = Math.floor(diffMin / 60);
  if (diffHours < 24) return lang === "ru" ? `${diffHours} ч` : `${diffHours}h`;
  const diffDays = Math.floor(diffHours / 24);
  if (lang === "ru") {
    const mod10 = diffDays % 10;
    const mod100 = diffDays % 100;
    if (mod10 === 1 && mod100 !== 11) return `${diffDays} день`;
    if (mod10 >= 2 && mod10 <= 4 && (mod100 < 12 || mod100 > 14)) return `${diffDays} дня`;
    return `${diffDays} дней`;
  }
  return `${diffDays}d`;
}

export function StatsSection({ onClose }: { onClose?: () => void }) {
  const { lang } = useSession();
  const { playTracks } = usePlaybackState();
  const { navigateTo } = useNavigation();
  const { showToast } = useToastActions();
  const [period, setPeriod] = useState<StatsPeriod>("month");
  const [stats, setStats] = useState<UserStatsResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const reqIdRef = useRef(0);

  const loadStats = useCallback(
    async (targetPeriod: StatsPeriod) => {
      const reqId = ++reqIdRef.current;
      setLoading(true);
      try {
        const resp = await api.getUserStats(targetPeriod);
        if (reqId !== reqIdRef.current) return;
        setStats(resp);
      } catch (err) {
        if (reqId !== reqIdRef.current) return;
        showToast(String(err), true);
      } finally {
        if (reqId === reqIdRef.current) {
          setLoading(false);
        }
      }
    },
    [showToast],
  );

  useEffect(() => {
    void loadStats(period);
  }, [period, loadStats]);

  useEffect(() => {
    const onAccount = () => void loadStats(period);
    window.addEventListener("vessel:account-changed", onAccount);
    return () => window.removeEventListener("vessel:account-changed", onAccount);
  }, [period, loadStats]);

  const activePeriodLabel =
    PERIOD_OPTIONS.find((p) => p.id === period)?.[lang === "ru" ? "ru" : "en"] ?? "";

  return (
    <div className="stats-section-wrap">
      <div className="stats-header-row">
        <h1 className="sett-page-title" style={{ marginBottom: 0 }}>
          {lang === "ru" ? "Статистика" : "Statistics"}
        </h1>
        <div className="stats-period-pills" role="group" aria-label={lang === "ru" ? "Период статистики" : "Statistics period"}>
          {PERIOD_OPTIONS.map((opt) => (
            <button
              key={opt.id}
              type="button"
              className={`stats-period-btn${period === opt.id ? " active" : ""}`}
              onClick={() => setPeriod(opt.id)}
            >
              {lang === "ru" ? opt.ru : opt.en}
            </button>
          ))}
        </div>
      </div>

      {/* Баннер «Vessel Итоги 2026» появляется 30 декабря (или при preview-флаге) */}
      {(() => {
        let previewForced = false;
        try {
          previewForced = localStorage.getItem("vessel:wrapped-preview") === "1";
        } catch {}
        const isWrappedUnlocked =
          previewForced || Date.now() >= new Date(2026, 11, 30, 0, 0, 0).getTime();
        if (!isWrappedUnlocked) return null;
        return (
          <div
            className="sett-group-card"
            style={{
              marginBottom: 14,
              background:
                "linear-gradient(125deg, color-mix(in srgb, var(--accent) 16%, var(--sett-card-bg)), var(--sett-card-bg) 62%)",
            }}
          >
            <div className="sett-row">
              <div className="sett-row-info">
                <div className="sett-row-title">
                  {lang === "ru" ? "Vessel · Итоги 2026" : "Vessel · 2026 Wrapped"}
                </div>
                <div className="sett-row-desc">
                  {lang === "ru"
                    ? "Главные треки, исполнители, жанры и постер года с музыкой"
                    : "Your top tracks, artists, genres, and shareable poster with music"}
                </div>
              </div>
              <div style={{ display: "flex", gap: 8, flexShrink: 0 }}>
                <button
                  type="button"
                  className="sett-btn-primary"
                  onClick={() => {
                    onClose?.();
                    window.dispatchEvent(
                      new CustomEvent("vessel:open-wrapped", { detail: { year: 2026 } }),
                    );
                  }}
                >
                  {lang === "ru" ? "Смотреть итоги" : "Open Wrapped"}
                </button>
              </div>
            </div>
          </div>
        );
      })()}

      {loading && !stats ? (
        <div className="sett-group-card taste-loading-state">
          <div className="taste-loader-spinner" />
          <span className="taste-loading-text">
            {lang === "ru" ? "Загружаем статистику…" : "Loading statistics…"}
          </span>
        </div>
      ) : !stats ||
        (stats.top_tracks.length === 0 &&
          stats.top_artists.length === 0 &&
          stats.recent_tracks.length === 0) ? (
        <div className="sett-group-card taste-empty-card">
          <div className="taste-empty-title">
            {lang === "ru" ? "За выбранный период пока нет данных" : "No listening stats for this period yet"}
          </div>
          <div className="sett-card-desc">
            {lang === "ru"
              ? "Слушайте треки в Vessel — здесь появятся ваши топ треков, любимые исполнители и время прослушивания."
              : "Play tracks in Vessel — your top tracks, top artists and listening time will appear here."}
          </div>
        </div>
      ) : (
        <div className="stats-grid">
          <div className="stats-col">
            {/* Топ треков */}
            <div className="sett-group-card stats-card">
              <div className="stats-card-head">
                <div className="stats-card-title-group">
                  <span className="stats-card-title">
                    {lang === "ru" ? "Топ треков" : "Top Tracks"}
                  </span>
                  <span className="stats-card-sub">{activePeriodLabel}</span>
                </div>
                <span className="stats-duration-badge">
                  {formatDurationBadge(stats.total_listened_ms, lang)}
                </span>
              </div>

              {stats.top_tracks.length === 0 ? (
                <div className="sett-card-desc">
                  {lang === "ru" ? "Нет дослушанных треков" : "No completed tracks"}
                </div>
              ) : (
                <div className="stats-track-list">
                  {stats.top_tracks.map((item, idx) => {
                    const art = resolveArtworkUrl(item.track.artwork_url);
                    return (
                      <button
                        key={`${item.track.provider}:${item.track.id}`}
                        type="button"
                        className="stats-track-row"
                        onClick={() =>
                          void playTracks(
                            stats.top_tracks.map((x) => x.track),
                            idx,
                            true,
                            { context: "other" },
                          )
                        }
                      >
                        <span className="stats-rank">{idx + 1}</span>
                        <div className="stats-cover">
                          {item.track.artwork_url && art ? <CoverImage url={item.track.artwork_url} alt={item.track.title} loading="lazy" /> : <span>♪</span>}
                        </div>
                        <div className="stats-track-meta">
                          <div className="stats-track-title">{item.track.title}</div>
                          <div className="stats-track-artist">
                            {artistLabel(item.track.artists)}
                          </div>
                        </div>
                        <span className="stats-play-count" title={lang === "ru" ? "Прослушиваний" : "Plays"}>
                          {item.play_count}
                        </span>
                      </button>
                    );
                  })}
                </div>
              )}
            </div>

            {/* Недавние */}
            <div className="sett-group-card stats-card">
              <div className="stats-card-head">
                <span className="stats-card-title">
                  {lang === "ru" ? "Недавние" : "Recent"}
                </span>
              </div>

              {stats.recent_tracks.length === 0 ? (
                <div className="sett-card-desc">
                  {lang === "ru" ? "История пока пуста" : "No recent history"}
                </div>
              ) : (
                <div className="stats-track-list">
                  {stats.recent_tracks.slice(0, 10).map((item, idx) => {
                    const art = resolveArtworkUrl(item.track.artwork_url);
                    return (
                      <button
                        key={`rec-${item.track.provider}:${item.track.id}-${idx}`}
                        type="button"
                        className="stats-track-row"
                        onClick={() =>
                          void playTracks(
                            stats.recent_tracks.map((x) => x.track),
                            idx,
                            true,
                            { context: "recent" },
                          )
                        }
                      >
                        <div className="stats-cover">
                          {item.track.artwork_url && art ? <CoverImage url={item.track.artwork_url} alt={item.track.title} loading="lazy" /> : <span>♪</span>}
                        </div>
                        <div className="stats-track-meta">
                          <div className="stats-track-title">{item.track.title}</div>
                          <div className="stats-track-artist">
                            {artistLabel(item.track.artists)}
                          </div>
                        </div>
                        <span className="stats-recent-age">
                          {formatRelativeTime(item.played_at_ms, lang)}
                        </span>
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          </div>

          <div className="stats-col">
            {/* Топ исполнителей */}
            <div className="sett-group-card stats-card">
              <div className="stats-card-head">
                <div className="stats-card-title-group">
                  <span className="stats-card-title">
                    {lang === "ru" ? "Топ исполнителей" : "Top Artists"}
                  </span>
                  <span className="stats-card-sub">{activePeriodLabel}</span>
                </div>
              </div>

              {stats.top_artists.length === 0 ? (
                <div className="sett-card-desc">
                  {lang === "ru" ? "Нет данных по артистам" : "No artist stats yet"}
                </div>
              ) : (
                <div className="stats-artist-pills">
                  {stats.top_artists.map((artist, idx) => {
                    const art = resolveArtworkUrl(artist.artwork_url);
                    return (
                      <button
                        key={artist.artist_norm}
                        type="button"
                        className="stats-artist-pill"
                        onClick={() => {
                          navigateTo("artist", { artist: artist.display_name });
                          onClose?.();
                        }}
                      >
                        <span className="stats-artist-rank">{idx + 1}</span>
                        <div className="stats-artist-avatar">
                          {artist.artwork_url && art ? (
                            <CoverImage url={artist.artwork_url} alt={artist.display_name} loading="lazy" />
                          ) : (
                            <span>{artist.display_name.slice(0, 1).toUpperCase()}</span>
                          )}
                        </div>
                        <span className="stats-artist-name">{artist.display_name}</span>
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
