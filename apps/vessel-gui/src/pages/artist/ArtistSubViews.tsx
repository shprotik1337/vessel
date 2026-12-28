import { TrackRow } from "../../components/TrackRow";
import { VirtualTrackList } from "../../components/VirtualTrackList";
import { trackKey } from "../../lib/utils";
import { t, type Lang } from "../../i18n";
import type { ArtistProfile, CollectionItem, TrackRef } from "../../api/types";
import type { PlayTracksOptions } from "../../store";
import { ArtistReleaseCard } from "./ArtistReleaseCard";

export function ArtistSubHeader({
  title,
  mode,
  back,
  lang,
  goBack,
}: {
  title: string;
  mode: "profile" | "releases" | "singles" | "tracks";
  back: boolean;
  lang: Lang;
  goBack: () => void;
}) {
  return (
    <div style={{ marginBottom: 22 }}>
      {back && (
        <div style={{ marginBottom: 16 }}>
          <button className="btn-back-pill" onClick={goBack} title={t(lang, "common.back")}>
            {t(lang, "common.back")}
          </button>
        </div>
      )}
      <div className="big-title" style={{ fontSize: 26, display: "flex", alignItems: "baseline", gap: 10 }}>
        <span>{title}</span>
        {(mode === "releases" || mode === "singles") && (
          <>
            <span style={{ fontSize: 20, fontWeight: 400, color: "var(--text2, rgba(255, 255, 255, 0.4))" }}>
              —
            </span>
            <span style={{ fontSize: 18, fontWeight: 500, color: "var(--text2)" }}>
              {mode === "singles"
                ? (lang === "ru" ? "Синглы и EP" : "Singles & EPs")
                : (lang === "ru" ? "Альбомы" : "Albums")}
            </span>
          </>
        )}
        {mode === "tracks" && (
          <>
            <span style={{ fontSize: 20, fontWeight: 400, color: "var(--text2, rgba(255, 255, 255, 0.4))" }}>
              —
            </span>
            <span style={{ fontSize: 18, fontWeight: 500, color: "var(--text2)" }}>
              {lang === "ru" ? "Все треки" : "All tracks"}
            </span>
          </>
        )}
      </div>
    </div>
  );
}

export function ArtistReleasesView({
  mode,
  items,
  profile,
  artistName,
  loading,
  lang,
  goBack,
  onOpenRelease,
}: {
  mode: "releases" | "singles";
  items: CollectionItem[];
  profile: ArtistProfile | null;
  artistName: string;
  loading: boolean;
  lang: Lang;
  goBack: () => void;
  onOpenRelease: (release: CollectionItem) => void;
}) {
  return (
    <div key={mode} style={{ animation: "fade .18s ease", width: "100%", padding: "24px 32px var(--safe-area-bottom)" }}>
      <ArtistSubHeader title={profile?.name || artistName} mode={mode} back={true} lang={lang} goBack={goBack} />
      {loading && !profile && (
        <div
          className="artist-release-grid"
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(auto-fill, minmax(130px, 140px))",
            gap: "12px 14px",
            justifyContent: "flex-start",
          }}
        >
          {[1, 2, 3, 4, 5, 6, 7].map((i) => (
            <div key={i} style={{ width: 134, minWidth: 134, display: "flex", flexDirection: "column", gap: "6px" }}>
              <div className="skel" style={{ width: "100%", aspectRatio: "1/1", borderRadius: "8px", marginBottom: 0 }} />
              <div className="skel" style={{ width: "80%", height: "13px", borderRadius: "3px", marginBottom: 0 }} />
              <div className="skel" style={{ width: "50%", height: "11px", borderRadius: "3px", marginBottom: 0 }} />
            </div>
          ))}
        </div>
      )}
      {profile && (
        items.length === 0 ? (
          <div className="empty" style={{ padding: "40px 0" }}>
            <div className="t1">{lang === "ru" ? "Нет релизов" : "No releases"}</div>
          </div>
        ) : (
          <div
            className="artist-release-grid"
            style={{
              display: "grid",
              gridTemplateColumns: "repeat(auto-fill, minmax(130px, 140px))",
              gap: "12px 14px",
              justifyContent: "flex-start",
            }}
          >
            {items.map((rel) => (
              <ArtistReleaseCard
                key={`${rel.provider}:${rel.id}`}
                release={rel}
                onOpen={onOpenRelease}
              />
            ))}
          </div>
        )
      )}
    </div>
  );
}

export function ArtistAllTracksView({
  profileName,
  artistName,
  displayedAllTracks,
  loading,
  nowKey,
  lang,
  goBack,
  onPlayTracks,
  onArtistClick,
}: {
  profileName?: string;
  artistName: string;
  displayedAllTracks: TrackRef[] | null;
  loading: boolean;
  nowKey: string | null;
  lang: Lang;
  goBack: () => void;
  onPlayTracks: (
    tracks: TrackRef[],
    start?: number,
    forceNewQueue?: boolean,
    opts?: PlayTracksOptions,
  ) => Promise<void>;
  onArtistClick: (name: string, provider?: string, artistId?: string | null) => void;
}) {
  return (
    <div key="tracks" style={{ animation: "fade .18s ease", width: "100%", padding: "24px 32px var(--safe-area-bottom)" }}>
      <ArtistSubHeader title={profileName || artistName} mode="tracks" back={true} lang={lang} goBack={goBack} />
      {loading && (!displayedAllTracks || displayedAllTracks.length === 0) && (
        <div className="tracklist">
          {[1, 2, 3, 4, 5, 6, 7, 8].map((i) => (
            <div
              key={i}
              style={{
                display: "flex",
                alignItems: "center",
                gap: "14px",
                height: "54px",
                padding: "0 12px",
                borderRadius: "6px",
                background: "var(--elev, rgba(255,255,255,0.03))",
                marginBottom: "4px",
              }}
            >
              <div className="skel" style={{ width: "16px", height: "14px", borderRadius: "3px", marginBottom: 0, flexShrink: 0 }} />
              <div className="skel" style={{ width: "40px", height: "40px", borderRadius: "6px", marginBottom: 0, flexShrink: 0 }} />
              <div style={{ display: "flex", flexDirection: "column", gap: "6px", flex: 1, minWidth: 0 }}>
                <div className="skel" style={{ width: `${35 + (i * 13) % 35}%`, height: "14px", borderRadius: "3px", marginBottom: 0 }} />
                <div className="skel" style={{ width: `${20 + (i * 9) % 20}%`, height: "11px", borderRadius: "3px", marginBottom: 0 }} />
              </div>
              <div className="skel" style={{ width: "36px", height: "12px", borderRadius: "3px", marginBottom: 0, flexShrink: 0 }} />
            </div>
          ))}
        </div>
      )}
      {displayedAllTracks && displayedAllTracks.length > 0 && (
        <VirtualTrackList
          items={displayedAllTracks}
          renderItem={(track, i) => (
            <TrackRow
              key={trackKey(track) + i}
              track={track}
              index={i}
              nowKey={nowKey}
              onPlay={(tr) => {
                const idx = displayedAllTracks.findIndex((x) => trackKey(x) === trackKey(tr));
                void onPlayTracks(displayedAllTracks, idx < 0 ? 0 : idx);
              }}
              onArtistClick={onArtistClick}
            />
          )}
        />
      )}
    </div>
  );
}
