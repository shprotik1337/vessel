import { formatAudienceLabel, resolveArtworkUrl } from "../../lib/utils";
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
  shareUrl: string | null;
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
  onShareArtist: () => void;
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
  shareUrl,
  lang,
  goBack,
  onPlayPopular,
  onPlayTracks,
  onToggleFollow,
  onToggleTasteExclude,
  onShareArtist,
  onOpenBioModal,
}: ArtistHeroHeaderProps) {
  const heroBannerUrl = artistAmbientUrl;
  const avatarUrl = resolveArtworkUrl(profile.avatar_url || heroBannerUrl);
  const audienceLabel = formatAudienceLabel(profile.monthly_listeners, profile.followers, lang);
  const bioSnippet = (profile.biography || geniusData?.biography || "").trim();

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

      {/* Artist Header Info: Circular Avatar + Name/Stats/Inline Bio/Actions */}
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

            {audienceLabel && (
              <div className="artist-hero-listeners">{audienceLabel}</div>
            )}

            {bioSnippet && (
              <div className="artist-bio-card">
                <div className="artist-bio-text">{bioSnippet}</div>
                <div className="artist-bio-head">
                  <button
                    type="button"
                    className="artist-bio-more"
                    onClick={onOpenBioModal}
                  >
                    {lang === "ru" ? "Показать все" : "Show all"}
                  </button>
                </div>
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

              {shareUrl && (
                <button
                  type="button"
                  className="artist-hero-btn"
                  onClick={onShareArtist}
                  title={lang === "ru" ? "Поделиться исполнителем" : "Share artist"}
                  aria-label={lang === "ru" ? "Поделиться исполнителем" : "Share artist"}
                >
                  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.1" strokeLinecap="round" strokeLinejoin="round">
                    <path d="M15 5l5 5-5 5" />
                    <path d="M4 19v-2a7 7 0 0 1 7-7h9" />
                  </svg>
                </button>
              )}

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
      </div>
    </>
  );
}
