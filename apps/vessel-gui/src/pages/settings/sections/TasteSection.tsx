import { useCallback, useEffect, useState } from "react";
import { useSession, useToastActions } from "../../../store";
import * as api from "../../../api/commands";
import type {
  TasteArtistSummary,
  TasteClusterInfo,
  TastePreference,
  UserTasteResponse,
} from "../../../api/types";
import { resolveArtworkUrl } from "../../../lib/utils";
import { STORAGE_KEYS } from "../../../lib/storageKeys";

const PREF_OPTIONS: Array<{
  id: TastePreference;
  ru: string;
  en: string;
}> = [
  { id: "more", ru: "Чаще", en: "More" },
  { id: "medium", ru: "Средне", en: "Medium" },
  { id: "less", ru: "Реже", en: "Less" },
  { id: "none", ru: "Нет", en: "None" },
];

function formatArtistNames(
  artists: TasteArtistSummary[],
  lang: "ru" | "en",
  maxVisible = 3,
  fallback?: string,
): string {
  const names = artists.map((a) => a.display_name).filter(Boolean);
  if (names.length === 0) return fallback ?? (lang === "ru" ? "Оттенок" : "Shade");
  if (names.length <= maxVisible) return names.join(", ");
  const shown = names.slice(0, maxVisible).join(", ");
  const rest = names.length - maxVisible;
  return lang === "ru" ? `${shown} и ещё ${rest}` : `${shown} +${rest} more`;
}

function ArtistsCollage({
  artists,
  preference,
  fallbackText,
}: {
  artists: TasteArtistSummary[];
  preference?: TastePreference;
  fallbackText?: string;
}) {
  const arts = artists
    .map((a) => ({
      name: a.display_name,
      url: resolveArtworkUrl(a.artwork_url) ?? null,
    }))
    .slice(0, 4);

  const slots = arts.filter((a) => Boolean(a.url));
  const mode =
    slots.length >= 4
      ? "grid-4"
      : slots.length >= 2
        ? "grid-2"
        : "grid-1";

  return (
    <div
      className={`taste-shade-collage ${mode}${
        preference === "more" ? " pref-more" : ""
      }${preference === "none" ? " pref-none" : ""}`}
    >
      {slots.length === 0 ? (
        <div className="taste-collage-fallback">
          {(fallbackText || arts[0]?.name || "?").slice(0, 2).toUpperCase()}
        </div>
      ) : (
        slots.slice(0, mode === "grid-4" ? 4 : mode === "grid-2" ? 2 : 1).map((item, i) => (
          <img
            key={`${item.name}-${i}`}
            src={item.url!}
            alt={item.name}
            loading="lazy"
          />
        ))
      )}
    </div>
  );
}

function invalidateRecommendationCaches() {
  try {
    localStorage.removeItem(STORAGE_KEYS.WAVE_CACHE);
    localStorage.removeItem(STORAGE_KEYS.HOME_RECS);
    localStorage.removeItem(STORAGE_KEYS.HOME_EXPLORE);
  } catch {}
  window.dispatchEvent(new CustomEvent("vessel:taste-changed"));
}

export function TasteSection() {
  const { lang } = useSession();
  const { showToast } = useToastActions();
  const [data, setData] = useState<UserTasteResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const [savingId, setSavingId] = useState<string | null>(null);

  const loadTaste = useCallback(async () => {
    setLoading(true);
    try {
      const resp = await api.getUserTaste();
      setData(resp);
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setLoading(false);
    }
  }, [showToast]);

  useEffect(() => {
    void loadTaste();
    const onChanged = () => {
      void loadTaste();
    };
    window.addEventListener("vessel:account-changed", onChanged);
    return () => window.removeEventListener("vessel:account-changed", onChanged);
  }, [loadTaste]);

  const handlePreferenceChange = async (
    cluster: TasteClusterInfo,
    preference: TastePreference,
  ) => {
    if (cluster.preference === preference || savingId === cluster.cluster_id) return;
    const prevData = data;
    setSavingId(cluster.cluster_id);
    setData((curr) =>
      curr
        ? {
            ...curr,
            clusters: curr.clusters.map((c) =>
              c.cluster_id === cluster.cluster_id ? { ...c, preference } : c,
            ),
          }
        : curr,
    );

    try {
      const updated = await api.setTastePreference({
        clusterId: cluster.cluster_id,
        preference,
        artistNorms: cluster.artists.map((a) => a.artist_norm),
      });
      setData(updated);
      invalidateRecommendationCaches();
    } catch (err) {
      setData(prevData);
      showToast(String(err), true);
    } finally {
      setSavingId(null);
    }
  };

  const hasAnyProfile = Boolean(
    data && data.taste_profile_ready && data.clusters.length > 0,
  );

  return (
    <div className="taste-section-wrap">
      <div className="taste-page-header">
        <div>
          <div className="sett-section-title" style={{ marginTop: 0, marginBottom: 4 }}>
            {lang === "ru" ? "Вкус" : "Taste"}
          </div>
          {data && data.total_tracks_heard > 0 && (
            <div className="taste-page-subtitle">
              {lang === "ru"
                ? `${data.total_tracks_heard} прослушанных треков · ${data.total_artists} исполнителей`
                : `${data.total_tracks_heard} tracks heard · ${data.total_artists} artists`}
            </div>
          )}
        </div>
        <button
          type="button"
          className="sett-btn-secondary taste-refresh-btn"
          onClick={() => void loadTaste()}
          disabled={loading}
        >
          <svg
            width="14"
            height="14"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            strokeWidth="2.1"
            strokeLinecap="round"
            strokeLinejoin="round"
            className={loading ? "taste-spin" : undefined}
          >
            <polyline points="23 4 23 10 17 10" />
            <polyline points="1 20 1 14 7 14" />
            <path d="M3.51 9a9 9 0 0 1 14.85-3.36L23 10M1 14l4.64 4.36A9 9 0 0 0 20.49 15" />
          </svg>
          <span>
            {loading
              ? lang === "ru"
                ? "Обновление..."
                : "Refreshing..."
              : lang === "ru"
                ? "Обновить"
                : "Refresh"}
          </span>
        </button>
      </div>

      {loading && !data ? (
        <div className="sett-group-card taste-loading-state">
          <div className="taste-loader-spinner" />
          <span className="taste-loading-text">
            {lang === "ru" ? "Анализируем ваш вкус…" : "Analyzing your taste…"}
          </span>
        </div>
      ) : !hasAnyProfile || !data ? (
        <div className="sett-group-card taste-empty-card">
          <div className="taste-empty-title">
            {lang === "ru" ? "Пока недостаточно данных о вкусе" : "Not enough listening history yet"}
          </div>
          <div className="sett-card-desc">
            {lang === "ru"
              ? "Послушайте немного треков или поставьте лайки — оттенки вкуса по исполнителям сформируются автоматически."
              : "Listen to a few more tracks or like songs — your artist taste shades will appear automatically."}
          </div>
        </div>
      ) : (
        <>
          <div className="sett-group-card taste-summary-card">
            {data.clusters.map((cluster) => (
              <div
                key={`sum-${cluster.cluster_id}`}
                className={`taste-summary-row${cluster.preference === "none" ? " muted" : ""}`}
              >
                <div className="taste-summary-left">
                  <div className="taste-summary-mini">
                    {(() => {
                      const miniArt = resolveArtworkUrl(cluster.artists[0]?.artwork_url);
                      return miniArt ? (
                        <img
                          src={miniArt}
                          alt={cluster.artists[0].display_name}
                        />
                      ) : (
                        <span>♪</span>
                      );
                    })()}
                  </div>
                  <span className="taste-summary-names">
                    {formatArtistNames(cluster.artists, lang, 2)}
                  </span>
                </div>
                <span className="taste-summary-pct">{cluster.percentage} %</span>
              </div>
            ))}
          </div>

          <div className="taste-shades-heading">
            {lang === "ru" ? "Оттенки вкуса" : "Taste Shades"}
          </div>

          <div className="taste-shades-list">
            {data.clusters.map((cluster) => (
              <div key={cluster.cluster_id} className="sett-group-card taste-shade-card">
                <div className="taste-shade-top">
                  <ArtistsCollage
                    artists={cluster.artists}
                    preference={cluster.preference}
                  />
                  <div className="taste-shade-info">
                    <div className="taste-shade-pct">{cluster.percentage}%</div>
                    <div className="taste-shade-artists">
                      {formatArtistNames(cluster.artists, lang, 3)}
                    </div>
                    <div className="taste-shade-sub">
                      {lang === "ru"
                        ? `в оттенке ${cluster.percentage} %`
                        : `${cluster.percentage} % in shade`}
                    </div>
                  </div>
                </div>

                <div
                  className="taste-pref-seg"
                  role="group"
                  aria-label={
                    lang === "ru" ? "Частота рекомендаций" : "Recommendation frequency"
                  }
                >
                  {PREF_OPTIONS.map((opt) => {
                    const active = cluster.preference === opt.id;
                    return (
                      <button
                        key={opt.id}
                        type="button"
                        className={`taste-pref-btn${active ? " active" : ""}`}
                        disabled={savingId === cluster.cluster_id}
                        onClick={() => void handlePreferenceChange(cluster, opt.id)}
                      >
                        {lang === "ru" ? opt.ru : opt.en}
                      </button>
                    );
                  })}
                </div>
              </div>
            ))}
          </div>
        </>
      )}
    </div>
  );
}
