import { useEffect, useState } from "react";
import { PageAmbientBackdrop } from "../../components/PageAmbientBackdrop";
import { TrackRow } from "../../components/TrackRow";
import { PlaylistCover } from "../../components/PlaylistCover";
import { ThemeSlot } from "../../themes/ThemeSlot";
import { trackKey, formatDuration, artistLabel, buildCollectionPlaybackOptions } from "../../lib/utils";
import { t, type Lang } from "../../i18n";
import type { PlayTracksOptions } from "../../store";
import type { Playlist, TrackRef } from "../../api/types";

interface ArtistReleasePreviewProps {
  preview: {
    playlist: Playlist | null;
    loading: boolean;
    provider: string | null;
  };
  profileName?: string;
  nowKey: string | null;
  lang: Lang;
  isOwned: (url: string) => boolean;
  onBack: () => void;
  onAddToLibrary: () => void;
  onPlayTracks: (
    tracks: TrackRef[],
    start?: number,
    forceNewQueue?: boolean,
    opts?: PlayTracksOptions,
  ) => Promise<void>;
  onArtistClick: (name: string, provider?: string, artistId?: string | null) => void;
}

export function ArtistReleasePreview({
  preview,
  profileName,
  nowKey,
  lang,
  isOwned,
  onBack,
  onAddToLibrary,
  onPlayTracks,
  onArtistClick,
}: ArtistReleasePreviewProps) {
  const [previewSort, setPreviewSort] = useState<"custom" | "title" | "artist">("custom");
  const [previewDir, setPreviewDir] = useState<"asc" | "desc">("asc");
  const [sortOpen, setSortOpen] = useState(false);

  useEffect(() => {
    if (!sortOpen) return;
    const close = () => setSortOpen(false);
    window.addEventListener("click", close);
    return () => window.removeEventListener("click", close);
  }, [sortOpen]);

  const previewTracks = (tracks: TrackRef[]): TrackRef[] => {
    if (previewSort === "custom") return tracks;
    const arr = [...tracks];
    const mult = previewDir === "asc" ? 1 : -1;
    arr.sort((a, b) => {
      if (previewSort === "title") {
        return a.title.localeCompare(b.title) * mult;
      }
      return artistLabel(a.artists).localeCompare(artistLabel(b.artists)) * mult;
    });
    return arr;
  };

  const pl = preview.playlist;
  const totalMs = pl?.tracks.reduce((sum, tr) => sum + (tr.duration_ms ?? 0), 0) ?? 0;
  const owned = pl?.source_url ? isOwned(pl.source_url) : false;
  const previewOpts = pl ? buildCollectionPlaybackOptions(pl, { forceIsAlbum: true }) : undefined;

  return (
    <div className="view artist-view">
      <div style={{ marginBottom: 18 }}>
        <button className="btn-back-pill" onClick={onBack}>
          {t(lang, "common.back")}
        </button>
      </div>
      {preview.loading || !pl ? (
        <div className="tracklist">
          <div className="skel" />
          <div className="skel" />
          <div className="skel" />
          <div className="skel" />
        </div>
      ) : (
        <div className="page-panel">
          <PageAmbientBackdrop
            url={pl.cover_url || pl.tracks[0]?.artwork_url}
            className="page-ambient-collection"
          />
          <div className="page-panel-header">
            <div className="hero-ref">
              <div className="hero-ref-cover">
                <PlaylistCover tracks={pl.tracks} coverUrl={pl.cover_url} size={260} borderRadius={20} />
              </div>
              <div className="hero-ref-info">
                <ThemeSlot
                  name="edition.head"
                  kind="album"
                  id={pl.source_url || pl.id}
                  title={pl.title}
                  tracks={pl.tracks}
                />
                <div className="hero-ref-title">{pl.title}</div>
                <div className="hero-ref-subtitle">
                  {profileName || t(lang, "artist.playlist")}
                </div>
                <div className="hero-ref-meta">
                  <span>{pl.tracks.length} {t(lang, "common.tracks")}</span>
                  <span>·</span>
                  <span>{formatDuration(totalMs)}</span>
                </div>
                <div className="hero-ref-actions">
                  {pl.tracks.length > 0 && (
                    <button
                      className="btn-pill btn-pill-primary"
                      onClick={() => void onPlayTracks(previewTracks(pl.tracks), 0, true, previewOpts)}
                    >
                      <svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><polygon points="5 3 19 12 5 21 5 3"/></svg>
                      <span>{t(lang, "artist.play")}</span>
                    </button>
                  )}
                  {pl.tracks.length > 0 && (
                    <button
                      className="btn-pill"
                      onClick={() => {
                        const arr = [...pl.tracks].sort(() => Math.random() - 0.5);
                        void onPlayTracks(arr, 0, true, { preserveShuffle: true, ...previewOpts });
                      }}
                    >
                      <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round"><polyline points="16 3 21 3 21 8"/><line x1="4" y1="20" x2="21" y2="3"/><polyline points="21 16 21 21 16 21"/><line x1="15" y1="15" x2="21" y2="21"/><line x1="4" y1="4" x2="9" y2="9"/></svg>
                      <span>{t(lang, "favorites.shuffle")}</span>
                    </button>
                  )}
                  {pl.source_url && !owned && (
                    <button className="btn-pill" onClick={onAddToLibrary}>
                      <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>
                      <span>{t(lang, "artist.addToLibrary")}</span>
                    </button>
                  )}
                  {owned && (
                    <span className="btn-pill btn-pill-active" style={{ cursor: "default" }}>
                      ✓ {t(lang, "artist.alreadyInLibrary")}
                    </span>
                  )}
                  <div className="sort-dropdown-wrap" onClick={(e) => e.stopPropagation()}>
                    <button
                      className={`btn-pill ${previewSort !== "custom" ? "btn-pill-active" : ""}`}
                      onClick={() => setSortOpen((v) => !v)}
                    >
                      <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round"><path d="M7 15l5 5 5-5M7 9l5-5 5 5"/></svg>
                      <span>
                        {previewSort === "custom"
                          ? (lang === "ru" ? "Сортировка" : "Sort")
                          : (previewSort === "title" ? t(lang, "artist.titleSort") : t(lang, "artist.artistSort"))}
                        {previewSort !== "custom" && (previewDir === "asc" ? " ↑" : " ↓")}
                      </span>
                      <span style={{ fontSize: 9, opacity: 0.7, marginLeft: 2 }}>▾</span>
                    </button>
                    {sortOpen && (
                      <div className="sort-dropdown-menu">
                        {([
                          { mode: "custom", label: t(lang, "artist.customOrder") },
                          { mode: "title", label: t(lang, "artist.titleSort") },
                          { mode: "artist", label: t(lang, "artist.artistSort") },
                        ] as const).map((opt) => (
                          <div
                            key={opt.mode}
                            className={`sort-dropdown-item ${previewSort === opt.mode ? "active" : ""}`}
                            onClick={() => {
                              if (previewSort === opt.mode) {
                                setPreviewDir((d) => (d === "asc" ? "desc" : "asc"));
                              } else {
                                setPreviewSort(opt.mode);
                                setPreviewDir("asc");
                              }
                              setSortOpen(false);
                            }}
                          >
                            <span>{opt.label}</span>
                            {previewSort === opt.mode && (
                              <span className="sort-dropdown-badge">
                                {previewDir === "asc" ? "↑" : "↓"}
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
            {pl.tracks.length === 0 ? (
              <div className="empty">
                <div className="t1">{t(lang, "artist.emptyPlaylist")}</div>
              </div>
            ) : (
              <div className="tracklist">
                {previewTracks(pl.tracks).map((track, i) => (
                  <TrackRow
                    key={trackKey(track) + i}
                    track={track}
                    index={i}
                    nowKey={nowKey}
                    onPlay={(tr) => {
                      const idx = pl.tracks.findIndex((x) => trackKey(x) === trackKey(tr));
                      void onPlayTracks(pl.tracks, idx < 0 ? 0 : idx, false, previewOpts);
                    }}
                    onArtistClick={onArtistClick}
                  />
                ))}
              </div>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
