import { useState, useEffect } from "react";
import { useLibrary, useNavigation, usePlaybackState, useToastActions } from "../../store";
import { PageAmbientBackdrop } from "../../components/PageAmbientBackdrop";
import { ThemeSlot } from "../../themes/ThemeSlot";
import { PlaylistCover } from "../../components/PlaylistCover";
import { VirtualTrackList } from "../../components/VirtualTrackList";
import { TrackRow } from "../../components/TrackRow";
import { trackKey, formatDuration, artistLabel } from "../../lib/utils";
import { t } from "../../i18n";
import type { MixItem, TrackRef } from "../../api/types";
import * as api from "../../api/commands";

type SortMode = "custom" | "title" | "artist";
type SortDir = "asc" | "desc";

export function HomeMixPageView({
  mix,
  onBack,
  lang,
  nowKey,
}: {
  mix: MixItem;
  onBack: () => void;
  lang: import("../../i18n").Lang;
  nowKey: string | null;
  isLive?: boolean;
}) {
  const { player, playTracks, smartShuffle, setActiveMixContext } = usePlaybackState();
  const { playlists, cacheProgress } = useLibrary();
  const { navigateTo } = useNavigation();
  const { showToast } = useToastActions();

  const [sort, setSort] = useState<SortMode>("custom");
  const [dir, setDir] = useState<SortDir>("desc");
  const [sortDropdownOpen, setSortDropdownOpen] = useState(false);
  const [savingPlaylist, setSavingPlaylist] = useState(false);

  const isSaved = Boolean(
    playlists.some((p) => p.title.toLowerCase() === mix.title.toLowerCase()),
  );

  useEffect(() => {
    if (!sortDropdownOpen) return;
    const close = () => setSortDropdownOpen(false);
    window.addEventListener("click", close);
    return () => window.removeEventListener("click", close);
  }, [sortDropdownOpen]);

  const totalMs = mix.tracks.reduce((sum, track) => sum + (track.duration_ms ?? 0), 0);

  const sortTracks = (tracks: TrackRef[]): TrackRef[] => {
    if (sort === "custom") return tracks;
    const arr = [...tracks];
    const mult = dir === "asc" ? 1 : -1;
    arr.sort((a, b) => {
      switch (sort) {
        case "title":
          return a.title.localeCompare(b.title) * mult;
        case "artist":
          return artistLabel(a.artists).localeCompare(artistLabel(b.artists)) * mult;
        default:
          return 0;
      }
    });
    return arr;
  };

  const visible = sortTracks(mix.tracks);

  const sortOptions: { mode: SortMode; label: string }[] = [
    { mode: "custom", label: lang === "ru" ? "По умолчанию" : "Default" },
    { mode: "title", label: t(lang, "playlist.titleSort") },
    { mode: "artist", label: t(lang, "playlist.artistSort") },
  ];

  const toggleSort = (mode: SortMode) => {
    if (sort === mode) {
      setDir((d) => (d === "asc" ? "desc" : "asc"));
    } else {
      setSort(mode);
      setDir("desc");
    }
  };

  const playOne = (track: TrackRef) => {
    const idx = visible.findIndex((item) => trackKey(item) === trackKey(track));
    setActiveMixContext({ title: mix.title, artists: mix.relatedArtists, tracks: visible });
    void playTracks(visible, idx < 0 ? 0 : idx, false, { preserveMix: true });
  };

  const playAll = () => {
    if (visible.length === 0) return;
    setActiveMixContext({ title: mix.title, artists: mix.relatedArtists, tracks: visible });
    void playTracks(visible, 0, true, { preserveMix: true });
  };

  const shufflePlay = async () => {
    if (visible.length === 0) return;
    if (!player?.shuffle && !smartShuffle) {
      try {
        await api.setShuffle(true);
      } catch {}
    }
    setActiveMixContext({ title: mix.title, artists: mix.relatedArtists, tracks: visible });
    void playTracks(visible, Math.floor(Math.random() * visible.length), true, {
      preserveShuffle: true,
      preserveMix: true,
    });
  };

  const handleSaveToPlaylists = async () => {
    if (savingPlaylist || isSaved) return;
    setSavingPlaylist(true);
    try {
      const pl = await api.createPlaylist(mix.title);
      for (const track of mix.tracks) {
        await api.addToPlaylist(pl.id, track);
      }
      showToast(lang === "ru" ? "Микс сохранён в ваши плейлисты!" : "Mix saved to your playlists!");
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setSavingPlaylist(false);
    }
  };

  const downloadAll = async () => {
    if (visible.length === 0 || cacheProgress) return;
    try {
      showToast(lang === "ru" ? "Запуск кэширования…" : "Starting caching…");
      const res = await api.downloadAllToCache(visible);
      if (res.downloaded === 0 && res.failed === 0) {
        showToast(
          lang === "ru"
            ? `Все треки уже в кэше (${res.skipped})`
            : `All tracks are already cached (${res.skipped})`,
          false,
          5000,
        );
      } else {
        const parts: string[] = [];
        if (res.downloaded > 0) {
          parts.push(lang === "ru" ? `Скачано: ${res.downloaded}` : `Downloaded: ${res.downloaded}`);
        }
        if (res.skipped > 0) {
          parts.push(lang === "ru" ? `в кэше: ${res.skipped}` : `already cached: ${res.skipped}`);
        }
        if (res.failed > 0) {
          parts.push(lang === "ru" ? `сбоев: ${res.failed}` : `failed: ${res.failed}`);
        }
        showToast(parts.join(" · "), res.failed > 0 && res.downloaded === 0, 5500);
      }
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const subtitle = mix.relatedArtists.length > 0
    ? `${lang === "ru" ? "Персональный микс" : "Personal mix"} · ${mix.relatedArtists.join(", ")}`
    : (lang === "ru" ? "Персональный микс" : "Personal mix");

  return (
    <div className="view">
      <div style={{ marginBottom: 18 }}>
        <button className="btn-back-pill" onClick={onBack} title={t(lang, "common.back")}>
          {t(lang, "common.back")}
        </button>
      </div>
      <div className="page-panel">
        <PageAmbientBackdrop
          url={mix.coverUrl || mix.tracks[0]?.artwork_url}
          className="page-ambient-collection"
        />
        <div className="page-panel-header">
          <div className="hero-ref">
            <div className="hero-ref-cover">
              <PlaylistCover
                tracks={mix.tracks}
                coverUrl={mix.coverUrl}
                size={260}
                borderRadius={20}
              />
            </div>
            <div className="hero-ref-info">
              <ThemeSlot
                name="edition.head"
                kind="mix"
                id={String(mix.id)}
                title={mix.title}
                tracks={mix.tracks}
              />
              <div className="hero-ref-title" style={{ maxWidth: 650, wordBreak: "break-word" }}>
                {mix.title}
              </div>
              <div className="hero-ref-subtitle">{subtitle}</div>
              <div className="hero-ref-meta">
                <span>{mix.tracks.length} {t(lang, "common.tracks")}</span>
                <span>·</span>
                <span>{formatDuration(totalMs)}</span>
              </div>
              <div className="hero-ref-actions">
                <button className="btn-pill btn-pill-primary" onClick={playAll}>
                  <svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><polygon points="5 3 19 12 5 21 5 3" /></svg>
                  <span>{t(lang, "playlist.play")}</span>
                </button>
                <button className="btn-pill" onClick={shufflePlay}>
                  <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round"><polyline points="16 3 21 3 21 8" /><line x1="4" y1="20" x2="21" y2="3" /><polyline points="21 16 21 21 16 21" /><line x1="15" y1="15" x2="21" y2="21" /><line x1="4" y1="4" x2="9" y2="9" /></svg>
                  <span>{t(lang, "favorites.shuffle")}</span>
                </button>
                {!isSaved ? (
                  <button className="btn-pill" onClick={handleSaveToPlaylists} disabled={savingPlaylist}>
                    <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
                      <path d="M12 5v14M5 12h14" />
                    </svg>
                    <span>
                      {savingPlaylist
                        ? (lang === "ru" ? "Добавление…" : "Adding…")
                        : (lang === "ru" ? "Добавить в плейлисты" : "Save to library")}
                    </span>
                  </button>
                ) : (
                  <button
                    className="btn-pill"
                    style={{
                      cursor: "default",
                      opacity: 0.9,
                      color: "var(--text)",
                    }}
                    title={lang === "ru" ? "Плейлист уже в медиатеке" : "Playlist in library"}
                  >
                    <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round">
                      <polyline points="20 6 9 17 4 12" />
                    </svg>
                    <span>{lang === "ru" ? "В медиатеке" : "In library"}</span>
                  </button>
                )}
                <button
                  className="btn-pill"
                  onClick={downloadAll}
                  disabled={Boolean(cacheProgress)}
                >
                  <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" /><polyline points="7 10 12 15 17 10" /><line x1="12" y1="15" x2="12" y2="3" /></svg>
                  <span>
                    {cacheProgress
                      ? (lang === "ru"
                          ? `Кэширование ${cacheProgress.completed}/${cacheProgress.total}…`
                          : `Caching ${cacheProgress.completed}/${cacheProgress.total}…`)
                      : t(lang, "playlist.cache")}
                  </span>
                </button>
                <div className="sort-dropdown-wrap" onClick={(e) => e.stopPropagation()}>
                  <button
                    className={`btn-pill ${sort !== "custom" ? "btn-pill-active" : ""}`}
                    onClick={() => setSortDropdownOpen((v) => !v)}
                  >
                    <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round"><path d="M7 15l5 5 5-5M7 9l5-5 5 5" /></svg>
                    <span>
                      {sort === "custom"
                        ? (lang === "ru" ? "Сортировка" : "Sort")
                        : (sortOptions.find((o) => o.mode === sort)?.label ?? "")}
                      {sort !== "custom" && (dir === "asc" ? " ↑" : " ↓")}
                    </span>
                    <span style={{ fontSize: 9, opacity: 0.7, marginLeft: 2 }}>▾</span>
                  </button>
                  {sortDropdownOpen && (
                    <div className="sort-dropdown-menu">
                      {sortOptions.map((opt) => (
                        <div
                          key={opt.mode}
                          className={`sort-dropdown-item ${sort === opt.mode ? "active" : ""}`}
                          onClick={() => {
                            toggleSort(opt.mode);
                            setSortDropdownOpen(false);
                          }}
                        >
                          <span>{opt.label}</span>
                          {sort === opt.mode && opt.mode !== "custom" && (
                            <span className="sort-dropdown-badge">
                              {dir === "asc" ? "↑" : "↓"}
                            </span>
                          )}
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              </div>
            </div>
          </div>
        </div>
        <div className="page-panel-body">
          {mix.tracks.length === 0 ? (
            <div className="empty">
              <div className="t1">{t(lang, "playlist.empty1")}</div>
              <div className="t2">{t(lang, "playlist.empty2")}</div>
            </div>
          ) : (
            <VirtualTrackList
              items={visible}
              renderItem={(track, i) => (
                <TrackRow
                  key={trackKey(track) + i}
                  track={track}
                  index={i}
                  nowKey={nowKey}
                  onPlay={playOne}
                  onArtistClick={(name, provider, artistId) => navigateTo("artist", { artist: name, provider, artistId: artistId ?? undefined })}
                />
              )}
            />
          )}
        </div>
      </div>
    </div>
  );
}
