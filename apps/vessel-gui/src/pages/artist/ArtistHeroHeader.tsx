import { resolveArtworkUrl } from "../../lib/utils";
import { t, type Lang } from "../../i18n";
import { ThemeSlot } from "../../themes/ThemeSlot";
import type { ArtistProfile, GeniusArtistInfo, TrackRef } from "../../api/types";
import type { PlayTracksOptions } from "../../store";

interface ArtistHeroHeaderProps {
  profile: ArtistProfile;
  geniusData: GeniusArtistInfo | null;
  artistAmbientUrl: string | null;
  popular: TrackRef[];
  isFollowed: boolean;
  followLoading: boolean;
  isTasteExcluded: boolean;
  tasteExcludeLoading: boolean;
  lang: Lang;
  goBack: () => void;
  onPlayPopular: (track: TrackRef) => void;
  onPlayTracks: (
    tracks: TrackRef[],
    start?: number,
    forceNewQueue?: boolean,
    opts?: PlayTracksOptions,
  ) => Promise<void>;
  onToggleFollow: () => Promise<void>;
  onToggleTasteExclude: () => Promise<void>;
  onOpenBioModal: () => void;
}

export function ArtistHeroHeader({
  profile,
  geniusData,
  artistAmbientUrl,
  popular,
  isFollowed,
  followLoading,
  isTasteExcluded,
  tasteExcludeLoading,
  lang,
  goBack,
  onPlayPopular,
  onPlayTracks,
  onToggleFollow,
  onToggleTasteExclude,
  onOpenBioModal,
}: ArtistHeroHeaderProps) {
  const heroBannerUrl = artistAmbientUrl;
  const avatarUrl = resolveArtworkUrl(profile.avatar_url || heroBannerUrl);

  return (
    <>
      {/* Top Bar with Back Button */}
      <div className="artist-hero-top">
        <button
          className="artist-back-btn"
          onClick={goBack}
          title={t(lang, "common.back")}
        >
          {t(lang, "common.back")}
        </button>
      </div>

      {/* Artist Header Info: Circular Avatar + Name/Stats/Actions */}
      <div className="artist-header-row">
        <div className="artist-hero-main">
          {/* Round Avatar in a Circle (Large, No Border) */}
          <div className="artist-round-avatar">
            {avatarUrl ? (
              <img src={avatarUrl} alt={profile.name} />
            ) : (
              <div className="artist-round-avatar-fallback">
                {profile.name.charAt(0).toUpperCase()}
              </div>
            )}
          </div>

          {/* Artist Details */}
          <div className="artist-hero-details">
            <ThemeSlot name="artist.head" artist={profile.name} />
            <div className="artist-hero-title">
              <h1 className="artist-hero-name">{profile.name}</h1>
              {profile.verified && (
                <span className="artist-hero-verified" title={lang === "ru" ? "Верифицированный исполнитель" : "Verified Artist"}>
                  <svg width="20" height="20" viewBox="0 0 24 24" fill="#3b82f6">
                    <circle cx="12" cy="12" r="10" />
                    <path d="M9 12l2 2 4-4" stroke="#ffffff" strokeWidth="2.5" fill="none" strokeLinecap="round" strokeLinejoin="round" />
                  </svg>
                </span>
              )}
            </div>

            {profile.monthly_listeners != null && (
              <div className="artist-hero-listeners">
                {profile.monthly_listeners >= 1_000_000
                  ? `${(profile.monthly_listeners / 1_000_000).toFixed(2)}M`
                  : profile.monthly_listeners >= 1_000
                    ? `${(profile.monthly_listeners / 1_000).toFixed(profile.monthly_listeners >= 100_000 ? 0 : 1)}K`
                    : profile.monthly_listeners.toLocaleString()}{" "}
                {lang === "ru" ? "слушателей за месяц" : "monthly listeners"}
              </div>
            )}

            {/* Action buttons row */}
            <div className="artist-hero-actions">
              {popular.length > 0 && (
                <button
                  className="artist-hero-play"
                  onClick={() => onPlayPopular(popular[0])}
                >
                  <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor">
                    <polygon points="6 4 20 12 6 20 6 4" />
                  </svg>
                  <span>{lang === "ru" ? "Играть" : "Play"}</span>
                </button>
              )}

              {popular.length > 0 && (
                <button
                  className="artist-hero-btn"
                  onClick={() => {
                    const shuffled = [...popular].sort(() => Math.random() - 0.5);
                    void onPlayTracks(shuffled, 0, true);
                  }}
                  title={lang === "ru" ? "Перемешать" : "Shuffle"}
                >
                  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
                    <polyline points="16 3 21 3 21 8" />
                    <line x1="4" y1="20" x2="21" y2="3" />
                    <polyline points="21 16 21 21 16 21" />
                    <line x1="15" y1="15" x2="21" y2="21" />
                    <line x1="4" y1="4" x2="9" y2="9" />
                  </svg>
                </button>
              )}

              <button
                className={`artist-hero-btn ${isFollowed ? "is-active" : ""}`}
                onClick={() => void onToggleFollow()}
                disabled={followLoading}
                title={isFollowed ? (lang === "ru" ? "В библиотеке" : "In library") : (lang === "ru" ? "Сохранить в библиотеку" : "Save to library")}
              >
                {isFollowed ? (
                  <svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor">
                    <path d="M19 21l-7-5-7 5V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2z" />
                  </svg>
                ) : (
                  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
                    <path d="M19 21l-7-5-7 5V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2z" />
                  </svg>
                )}
              </button>

              <button
                type="button"
                className={`artist-hero-btn ${isTasteExcluded ? "is-excluded" : ""}`}
                onClick={() => void onToggleTasteExclude()}
                disabled={tasteExcludeLoading}
                title={
                  isTasteExcluded
                    ? lang === "ru"
                      ? "Исключён из вкуса (нажмите, чтобы вернуть)"
                      : "Excluded from taste (click to restore)"
                    : lang === "ru"
                      ? "Исключить из вкуса"
                      : "Exclude from taste"
                }
              >
                <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.1" strokeLinecap="round" strokeLinejoin="round">
                  <circle cx="12" cy="12" r="9" />
                  <line x1="5.6" y1="5.6" x2="18.4" y2="18.4" />
                </svg>
              </button>
            </div>
          </div>
        </div>

        {/* Bio Card (Floating Glass on Right) */}
        {(geniusData?.biography || profile.biography) && (
          <div className="artist-bio-card">
            <div className="artist-bio-head">
              <span className="artist-bio-label">
                {lang === "ru" ? "Об исполнителе" : "About the artist"}
              </span>
              <button className="artist-bio-more" onClick={onOpenBioModal}>
                {lang === "ru" ? "Показать всё" : "Show all"} →
              </button>
            </div>
            <div className="artist-bio-text">
              {geniusData?.biography || profile.biography}
            </div>
          </div>
        )}
      </div>
    </>
  );
}
