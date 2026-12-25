import { useCallback, useEffect, useRef, useState } from "react";
import { useSession, useToastActions, useWave } from "../../../store";
import * as api from "../../../api/commands";
import type {
  TasteArtistSummary,
  TasteClusterInfo,
  TasteMacroGenreGroup,
  TastePreference,
  TasteSubgenreInfo,
  UserTasteResponse,
} from "../../../api/types";
import { resolveArtworkUrl } from "../../../lib/utils";
import { STORAGE_KEYS } from "../../../lib/storageKeys";

type TasteTab = "genres" | "artists";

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
  const { waveMood, waveLanguage, waveNovelty, applyWaveTuning } = useWave();
  const [data, setData] = useState<UserTasteResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const [savingId, setSavingId] = useState<string | null>(null);
  const [launchingStyleId, setLaunchingStyleId] = useState<string | null>(null);
  const [activeTab, setActiveTab] = useState<TasteTab>("genres");
  const tabInitializedRef = useRef(false);

  const loadTaste = useCallback(async () => {
    setLoading(true);
    try {
      const resp = await api.getUserTaste();
      setData(resp);
      if (!tabInitializedRef.current) {
        tabInitializedRef.current = true;
        setActiveTab(resp.genres.length > 0 ? "genres" : "artists");
      }
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setLoading(false);
    }
  }, [showToast]);

  useEffect(() => {
    void loadTaste();
    const onChanged = () => {
      tabInitializedRef.current = false;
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

  const handleGenrePreferenceChange = async (
    sub: TasteSubgenreInfo,
    preference: TastePreference,
  ) => {
    const key = `genre:${sub.genre_id}`;
    if (sub.preference === preference || savingId === key) return;
    const prevData = data;
    setSavingId(key);
    setData((curr) =>
      curr
        ? {
            ...curr,
            genres: curr.genres.map((group) => ({
              ...group,
              subgenres: group.subgenres.map((s) =>
                s.genre_id === sub.genre_id ? { ...s, preference } : s,
              ),
            })),
          }
        : curr,
    );

    try {
      const updated = await api.setGenrePreference({
        genreId: sub.genre_id,
        preference,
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

  const handlePlayWaveStyle = async (styleId: string, label: string) => {
    if (launchingStyleId) return;
    setLaunchingStyleId(styleId);
    try {
      const tracks = await applyWaveTuning({
        mood: waveMood || "ordinary",
        styleClusterId: styleId,
        novelty: waveNovelty,
        language: waveLanguage,
        autoplay: true,
      });
      if (tracks.length > 0) {
        showToast(
          lang === "ru"
            ? `Моя волна: ${label}`
            : `My Wave: ${label}`,
        );
      }
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setLaunchingStyleId(null);
    }
  };

  const hasAnyProfile = Boolean(
    data &&
      (data.genres.length > 0 ||
        (data.taste_profile_ready && data.clusters.length > 0)),
  );

  const renderMacroCard = (group: TasteMacroGenreGroup) => {
    const macroTitle = lang === "ru" ? group.title_ru : group.title_en;
    const macroStyleId = `macro:${group.macro_genre}`;
    const isMacroLaunching = launchingStyleId === macroStyleId;
    return (
      <div
        key={group.macro_genre}
        className="sett-group-card taste-shade-card taste-genre-card"
      >
        <div className="taste-shade-top taste-genre-top">
          <ArtistsCollage
            artists={group.artists}
            fallbackText={macroTitle}
          />
          <div className="taste-shade-info">
            <div className="taste-genre-header-line">
              <span className="taste-genre-title">{macroTitle}</span>
              <span className="taste-genre-pct-badge">{group.percentage}%</span>
            </div>
            {group.artists.length > 0 && (
              <div className="taste-shade-artists">
                {formatArtistNames(group.artists, lang, 3, macroTitle)}
              </div>
            )}
            <div className="taste-shade-sub">
              {lang === "ru"
                ? `${group.subgenres.length} ${group.subgenres.length === 1 ? "поджанр" : group.subgenres.length < 5 ? "поджанра" : "поджанров"}`
                : `${group.subgenres.length} ${group.subgenres.length === 1 ? "subgenre" : "subgenres"}`}
            </div>
          </div>
          <button
            type="button"
            className="taste-wave-btn"
            disabled={launchingStyleId !== null}
            onClick={() => void handlePlayWaveStyle(macroStyleId, macroTitle)}
          >
            {isMacroLaunching
              ? lang === "ru"
                ? "Запуск…"
                : "Starting…"
              : lang === "ru"
                ? "▶ В волну"
                : "▶ Play Wave"}
          </button>
        </div>

        {group.subgenres.length > 0 && (
          <div className="taste-subgenres-list">
            {group.subgenres.map((sub) => {
              const subTitle = lang === "ru" ? sub.title_ru : sub.title_en;
              const subStyleId = `genre:${sub.genre_id}`;
              const isSubLaunching = launchingStyleId === subStyleId;
              const isSaving = savingId === subStyleId;
              return (
                <div
                  key={sub.genre_id}
                  className={`taste-subgenre-row${sub.preference === "none" ? " muted" : ""}`}
                >
                  <div className="taste-subgenre-head">
                    <div className="taste-subgenre-meta">
                      <div className="taste-subgenre-name-line">
                        <span className="taste-subgenre-name">{subTitle}</span>
                        <span className="taste-subgenre-pct">{sub.percentage}%</span>
                      </div>
                      {sub.artists.length > 0 && (
                        <div className="taste-subgenre-artists">
                          {formatArtistNames(sub.artists, lang, 3, "")}
                        </div>
                      )}
                    </div>
                    <button
                      type="button"
                      className="taste-subgenre-wave-btn"
                      disabled={launchingStyleId !== null}
                      onClick={() => void handlePlayWaveStyle(subStyleId, subTitle)}
                      title={
                        lang === "ru"
                          ? `Запустить волну: ${subTitle}`
                          : `Play My Wave: ${subTitle}`
                      }
                    >
                      {isSubLaunching
                        ? "…"
                        : lang === "ru"
                          ? "▶ В волну"
                          : "▶ Wave"}
                    </button>
                  </div>

                  <div
                    className="taste-pref-seg taste-pref-seg-compact"
                    role="group"
                    aria-label={
                      lang === "ru"
                        ? `Частота рекомендаций для ${subTitle}`
                        : `Recommendation frequency for ${subTitle}`
                    }
                  >
                    {PREF_OPTIONS.map((opt) => {
                      const active = sub.preference === opt.id;
                      return (
                        <button
                          key={opt.id}
                          type="button"
                          className={`taste-pref-btn${active ? " active" : ""}`}
                          disabled={isSaving}
                          onClick={() => void handleGenrePreferenceChange(sub, opt.id)}
                        >
                          {lang === "ru" ? opt.ru : opt.en}
                        </button>
                      );
                    })}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>
    );
  };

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
              ? "Послушайте немного треков или поставьте лайки — ваши жанры и оттенки вкуса сформируются автоматически."
              : "Listen to a few more tracks or like songs — your genres and taste shades will appear automatically."}
          </div>
        </div>
      ) : (
        <>
          <div className="taste-tabs-row">
            <div className="taste-tabs" role="tablist">
              <button
                type="button"
                role="tab"
                aria-selected={activeTab === "genres"}
                className={`taste-tab-btn${activeTab === "genres" ? " active" : ""}`}
                onClick={() => setActiveTab("genres")}
              >
                {lang === "ru" ? "Жанры" : "Genres"}
                {data.genres.length > 0 && (
                  <span className="taste-tab-count">{data.genres.length}</span>
                )}
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={activeTab === "artists"}
                className={`taste-tab-btn${activeTab === "artists" ? " active" : ""}`}
                onClick={() => setActiveTab("artists")}
              >
                {lang === "ru" ? "Исполнители" : "Artists"}
                {data.clusters.length > 0 && (
                  <span className="taste-tab-count">{data.clusters.length}</span>
                )}
              </button>
            </div>
          </div>

          {activeTab === "genres" ? (
            data.genres.length === 0 ? (
              <div className="sett-group-card taste-empty-card">
                <div className="taste-empty-title">
                  {lang === "ru"
                    ? "Жанры пока собираются"
                    : "Genres are still forming"}
                </div>
                <div className="sett-card-desc">
                  {lang === "ru"
                    ? "Послушайте ещё несколько треков разных артистов — разбивка по жанрам и поджанрам появится здесь автоматически."
                    : "Listen to a few more tracks across artists — your genre and subgenre breakdown will appear here automatically."}
                </div>
              </div>
            ) : (
              <>
                <div className="sett-group-card taste-summary-card">
                  {data.genres.map((group) => {
                    const miniArt = resolveArtworkUrl(group.artists[0]?.artwork_url);
                    const macroTitle = lang === "ru" ? group.title_ru : group.title_en;
                    const subPreview = group.subgenres
                      .slice(0, 3)
                      .map((s) => (lang === "ru" ? s.title_ru : s.title_en))
                      .join(", ");
                    return (
                      <div key={`gsum-${group.macro_genre}`} className="taste-summary-row">
                        <div className="taste-summary-left">
                          <div className="taste-summary-mini">
                            {miniArt ? (
                              <img
                                src={miniArt}
                                alt={group.artists[0]?.display_name || macroTitle}
                              />
                            ) : (
                              <span>♪</span>
                            )}
                          </div>
                          <div className="taste-summary-genre-text">
                            <span className="taste-summary-names">{macroTitle}</span>
                            {subPreview && (
                              <span className="taste-summary-subpreview">
                                {subPreview}
                              </span>
                            )}
                          </div>
                        </div>
                        <span className="taste-summary-pct">{group.percentage} %</span>
                      </div>
                    );
                  })}
                </div>

                <div className="taste-shades-heading">
                  {lang === "ru" ? "Жанры и поджанры" : "Genres & Subgenres"}
                </div>

                <div className="taste-shades-list">
                  {data.genres.map(renderMacroCard)}
                </div>
              </>
            )
          ) : data.clusters.length === 0 ? (
            <div className="sett-group-card taste-empty-card">
              <div className="taste-empty-title">
                {lang === "ru"
                  ? "Оттенки по исполнителям пока формируются"
                  : "Artist shades are still forming"}
              </div>
              <div className="sett-card-desc">
                {lang === "ru"
                  ? "Послушайте немного больше треков — кластеры исполнителей появятся здесь."
                  : "Listen to a few more tracks — artist clusters will appear here."}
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
        </>
      )}
    </div>
  );
}
