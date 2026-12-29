import { useEffect, useRef, useState } from "react";
import { PageAmbientBackdrop } from "../components/PageAmbientBackdrop";
import { useLibrary, useNavigation, usePlaybackState, useSession, useToastActions } from "../store";
import { TrackRow } from "../components/TrackRow";
import { LoadError } from "../components/LoadError";
import { ArtistBioModal } from "../components/ArtistBioModal";
import { buildArtistShareUrl, trackKey } from "../lib/utils";
import { t } from "../i18n";
import type { CollectionItem, Playlist, TrackRef } from "../api/types";
import * as api from "../api/commands";
import { ArtistHeroHeader } from "./artist/ArtistHeroHeader";
import { ArtistHeroSkeleton } from "./artist/ArtistHeroSkeleton";
import { ArtistReleaseCard } from "./artist/ArtistReleaseCard";
import { ArtistReleasePreview } from "./artist/ArtistReleasePreview";
import { ArtistAllTracksView, ArtistReleasesView } from "./artist/ArtistSubViews";
import { INITIAL_RELEASES, INITIAL_TRACKS, sanitizeArtistTracks } from "./artist/artistUtils";
import { useArtistData } from "./artist/useArtistData";

interface ArtistProps {
  artist: string;
  provider: string | null;
  artistId: string | null;
  mode: "profile" | "releases" | "singles" | "tracks";
}

export function Artist({ artist, provider, artistId, mode }: ArtistProps) {
  const { nowPlaying, playTracks } = usePlaybackState();
  const { playlists, setExternalPlaylist } = useLibrary();
  const { lang } = useSession();
  const { goBack, navigateTo } = useNavigation();
  const { showToast } = useToastActions();
  const [bioModalOpen, setBioModalOpen] = useState(false);
  const [showAllPopular, setShowAllPopular] = useState(false);
  const [preview, setPreview] = useState<{
    playlist: Playlist | null;
    loading: boolean;
    provider: string | null;
  } | null>(null);
  const mountedRef = useRef(true);
  const releaseReqRef = useRef(0);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const {
    profile,
    geniusData,
    loading,
    error,
    retry,
    isFollowed,
    followLoading,
    isTasteExcluded,
    tasteExcludeLoading,
    activeTargetState,
    releases,
    popular,
    displayedAllTracks,
    albums,
    singles,
    artistAmbientUrl,
    handleToggleTasteExclude,
    handleToggleFollow,
  } = useArtistData({ artist, provider, artistId, mode, lang, showToast });

  const nowKey = nowPlaying ? trackKey(nowPlaying) : null;
  const isOwned = (url: string) => playlists.some((p) => p.source_url === url);
  const shareUrl = buildArtistShareUrl(
    activeTargetState?.provider ?? provider,
    activeTargetState?.id ?? artistId,
  );

  const handleShareArtist = () => {
    if (!shareUrl) return;
    navigator.clipboard
      .writeText(shareUrl)
      .then(() => {
        showToast(
          lang === "ru"
            ? "Ссылка на исполнителя скопирована"
            : "Artist link copied",
        );
      })
      .catch(() => {
        showToast(
          lang === "ru" ? "Не удалось скопировать ссылку" : "Failed to copy link",
          true,
        );
      });
  };

  const playPopular = (track: TrackRef) => {
    const idx = popular.findIndex((tr) => trackKey(tr) === trackKey(track));
    void playTracks(popular, idx < 0 ? 0 : idx);
  };

  async function openReleasePreview(release: CollectionItem) {
    const webUrl = release.web_url?.trim();
    if (!webUrl) {
      showToast(lang === "ru" ? "Ссылка на релиз недоступна" : "Release link unavailable", true);
      return;
    }
    const reqId = ++releaseReqRef.current;
    try {
      const pl = await api.previewPlaylistUrl(webUrl);
      if (!mountedRef.current || releaseReqRef.current !== reqId) return;
      if (pl && pl.tracks && pl.tracks.length > 0) {
        sanitizeArtistTracks(pl.tracks, profile?.name, profile?.releases, profile?.avatar_url);
        pl.is_album = true;
        setExternalPlaylist(pl);
        navigateTo("playlist", { playlistId: "external" });
        return;
      }
      setPreview({ playlist: pl ?? null, loading: false, provider: release.provider });
    } catch (err) {
      if (!mountedRef.current || releaseReqRef.current !== reqId) return;
      showToast(String(err), true);
      setPreview(null);
    }
  }

  async function addPreviewed() {
    if (!preview?.playlist) return;
    const pl = preview.playlist;
    try {
      await api.saveImportedPlaylist(pl);
      showToast(`Добавлено: ${pl.title} (${pl.tracks.length} треков)`);
      setPreview(null);
    } catch (err) {
      showToast(String(err), true);
    }
  }

  if (preview) {
    return (
      <ArtistReleasePreview
        preview={preview}
        profileName={profile?.name}
        nowKey={nowKey}
        lang={lang}
        isOwned={isOwned}
        onBack={() => setPreview(null)}
        onAddToLibrary={() => void addPreviewed()}
        onPlayTracks={playTracks}
        onArtistClick={(name, prov, aid) => navigateTo("artist", { artist: name, provider: prov, artistId: aid ?? undefined })}
      />
    );
  }

  return (
    <div className="view artist-view" style={{ padding: 0, position: "relative", minHeight: "100%", background: "transparent" }}>
      <PageAmbientBackdrop url={artistAmbientUrl} />
      {mode === "profile" && (
        <div key="profile" style={{ animation: "fade .18s ease", width: "100%" }}>
          {loading && !profile && (
            <ArtistHeroSkeleton artistName={artist} goBack={goBack} lang={lang} />
          )}

          {error && !loading && !profile && (
            <LoadError lang={lang} onRetry={retry} />
          )}

          {profile && (
            <>
              <ArtistHeroHeader
                profile={profile}
                geniusData={geniusData}
                artistAmbientUrl={artistAmbientUrl}
                popular={popular}
                isFollowed={isFollowed}
                followLoading={followLoading}
                isTasteExcluded={isTasteExcluded}
                tasteExcludeLoading={tasteExcludeLoading}
                shareUrl={shareUrl}
                lang={lang}
                goBack={goBack}
                onPlayPopular={playPopular}
                onPlayTracks={playTracks}
                onToggleFollow={handleToggleFollow}
                onToggleTasteExclude={handleToggleTasteExclude}
                onShareArtist={handleShareArtist}
                onOpenBioModal={() => setBioModalOpen(true)}
              />

              {/* Page content below banner */}
              <div className="artist-content" style={{ padding: "0 32px var(--safe-area-bottom)", position: "relative", zIndex: 2 }}>
                {/* Popular Tracks Section (Top 5 + Show all toggle) */}
                {popular.length > 0 && (
                  <div className="section" style={{ marginBottom: "32px" }}>
                    <div className="sec-head" style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "14px" }}>
                      <span className="sec-title">
                        {t(lang, "artist.popular")}
                      </span>
                      {popular.length > 5 && (
                        <span
                          className="sec-link"
                          onClick={() => setShowAllPopular((prev) => !prev)}
                          style={{ cursor: "pointer", fontSize: "13px", color: "var(--text2, rgba(255, 255, 255, 0.7))", fontWeight: 500 }}
                        >
                          {showAllPopular
                            ? (lang === "ru" ? "Свернуть" : "Collapse")
                            : `${t(lang, "artist.showAll")} (${popular.length})`}
                        </span>
                      )}
                    </div>
                    <div className="tracklist">
                      {(showAllPopular ? popular : popular.slice(0, 5)).map((track, i) => (
                        <TrackRow
                          key={trackKey(track) + i}
                          track={track}
                          index={i}
                          nowKey={nowKey}
                          showPlayCount={true}
                          primaryArtistName={profile.name || artist}
                          onPlay={playPopular}
                          onArtistClick={(name, prov, aid) =>
                            navigateTo("artist", { artist: name, provider: prov, artistId: aid ?? undefined })
                          }
                        />
                      ))}
                    </div>
                  </div>
                )}

                {/* Albums Section (Dense Grid) */}
                {albums.length > 0 && (
                  <div className="section" style={{ marginBottom: "32px" }}>
                    <div className="sec-head" style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "14px" }}>
                      <span className="sec-title">
                        {lang === "ru" ? "Альбомы" : "Albums"}
                      </span>
                      {albums.length > INITIAL_RELEASES && (
                        <span
                          className="sec-link"
                          onClick={() => navigateTo("artist-releases")}
                          style={{ cursor: "pointer", fontSize: "13px", color: "var(--text2, rgba(255, 255, 255, 0.7))", fontWeight: 500 }}
                        >
                          {t(lang, "artist.showAll")} ({albums.length})
                        </span>
                      )}
                    </div>
                    <div
                      className="artist-release-grid"
                      style={{
                        display: "grid",
                        gridTemplateColumns: "repeat(auto-fill, minmax(130px, 140px))",
                        gap: "12px 14px",
                        justifyContent: "flex-start",
                      }}
                    >
                      {albums.slice(0, INITIAL_RELEASES).map((rel) => (
                        <ArtistReleaseCard
                          key={`${rel.provider}:${rel.id}`}
                          release={rel}
                          isSingle={false}
                          onOpen={(item) => void openReleasePreview(item)}
                        />
                      ))}
                    </div>
                  </div>
                )}

                {/* Singles and EPs Section (Dense Grid) */}
                {singles.length > 0 && (
                  <div className="section" style={{ marginBottom: "32px" }}>
                    <div className="sec-head" style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "14px" }}>
                      <span className="sec-title">
                        {lang === "ru" ? "Синглы и EP" : "Singles & EPs"}
                      </span>
                      {singles.length > INITIAL_RELEASES && (
                        <span
                          className="sec-link"
                          onClick={() => navigateTo("artist-singles")}
                          style={{ cursor: "pointer", fontSize: "13px", color: "var(--text2, rgba(255, 255, 255, 0.7))", fontWeight: 500 }}
                        >
                          {t(lang, "artist.showAll")} ({singles.length})
                        </span>
                      )}
                    </div>
                    <div
                      className="artist-release-grid"
                      style={{
                        display: "grid",
                        gridTemplateColumns: "repeat(auto-fill, minmax(130px, 140px))",
                        gap: "12px 14px",
                        justifyContent: "flex-start",
                      }}
                    >
                      {singles.slice(0, INITIAL_RELEASES).map((rel) => (
                        <ArtistReleaseCard
                          key={`${rel.provider}:${rel.id}`}
                          release={rel}
                          isSingle={true}
                          onOpen={(item) => void openReleasePreview(item)}
                        />
                      ))}
                    </div>
                  </div>
                )}

                {(() => {
                  const previewMusicTracks = displayedAllTracks ?? popular;
                  const canExpandAllMusic = Boolean(
                    activeTargetState && !loading && (displayedAllTracks == null || displayedAllTracks.length > INITIAL_TRACKS),
                  );
                  if (previewMusicTracks.length === 0 && !canExpandAllMusic) return null;
                  return (
                    <div className="section">
                      <div className="sec-head">
                        <span className="sec-title">{t(lang, "artist.music")}</span>
                        {canExpandAllMusic && (
                          <span
                            className="sec-link"
                            onClick={() => navigateTo("artist-tracks")}
                          >
                            {displayedAllTracks != null
                              ? `${t(lang, "artist.showAll")} (${displayedAllTracks.length})`
                              : t(lang, "artist.showAll")}
                          </span>
                        )}
                      </div>
                      <div className="tracklist">
                        {previewMusicTracks.slice(0, INITIAL_TRACKS).map((track, i) => (
                          <TrackRow
                            key={trackKey(track) + i}
                            track={track}
                            index={i}
                            nowKey={nowKey}
                            onPlay={(tr) => {
                              const idx = previewMusicTracks.findIndex(
                                (x) => trackKey(x) === trackKey(tr),
                              );
                              void playTracks(previewMusicTracks, idx < 0 ? 0 : idx);
                            }}
                            onArtistClick={(name, prov, aid) =>
                              navigateTo("artist", { artist: name, provider: prov, artistId: aid ?? undefined })
                            }
                          />
                        ))}
                      </div>
                    </div>
                  );
                })()}

                {popular.length === 0 &&
                  releases.length === 0 &&
                  (displayedAllTracks == null || displayedAllTracks.length === 0) &&
                  !loading && (
                    <div className="empty">
                      <div className="t1">{t(lang, "artist.empty1")}</div>
                      <div className="t2">{t(lang, "artist.empty2")}</div>
                    </div>
                  )}
              </div>
            </>
          )}
        </div>
      )}

      {(mode === "releases" || mode === "singles") && (
        <ArtistReleasesView
          mode={mode}
          items={mode === "singles" ? singles : albums}
          profile={profile}
          artistName={artist}
          loading={loading}
          lang={lang}
          goBack={goBack}
          onOpenRelease={(rel) => void openReleasePreview(rel)}
        />
      )}

      {mode === "tracks" && (
        <ArtistAllTracksView
          profileName={profile?.name}
          artistName={artist}
          displayedAllTracks={displayedAllTracks}
          loading={loading}
          nowKey={nowKey}
          lang={lang}
          goBack={goBack}
          onPlayTracks={playTracks}
          onArtistClick={(name, prov, aid) => navigateTo("artist", { artist: name, provider: prov, artistId: aid ?? undefined })}
        />
      )}

      <ArtistBioModal
        isOpen={bioModalOpen}
        onClose={() => setBioModalOpen(false)}
        name={profile?.name || artist}
        avatarUrl={profile?.avatar_url}
        headerImageUrl={profile?.header_image_url || profile?.avatar_url}
        biography={profile?.biography || geniusData?.biography}
        biographyDom={!profile?.biography ? (geniusData?.biography_dom || geniusData?.biographyDom) : undefined}
        monthlyListeners={profile?.monthly_listeners}
        followers={profile?.followers}
        socialLinks={
          profile?.external_links?.length
            ? profile.external_links
            : geniusData?.social_links?.length
              ? geniusData.social_links
              : geniusData?.socialLinks
        }
        onArtistClick={(artistName) => {
          setBioModalOpen(false);
          navigateTo("artist", {
            artist: artistName,
            provider: activeTargetState?.provider || provider || undefined,
          });
        }}
        lang={lang}
      />
    </div>
  );
}
