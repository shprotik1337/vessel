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
      <div
        className="artist-hero-top"
        style={{
          position: "relative",
          zIndex: 2,
          padding: "16px 36px 16px 36px",
          display: "flex",
          alignItems: "center",
        }}
      >
        <button
          className="artist-back-btn"
          onClick={goBack}
          title={t(lang, "common.back")}
          style={{
            background: "var(--card-bg, rgba(0, 0, 0, 0.45))",
            backdropFilter: "blur(12px)",
            WebkitBackdropFilter: "blur(12px)",
            border: "1px solid var(--border, rgba(255, 255, 255, 0.15))",
            borderRadius: "20px",
            color: "var(--text, #ffffff)",
            padding: "6px 14px",
            fontSize: "13px",
            fontWeight: 600,
            cursor: "pointer",
            display: "flex",
            alignItems: "center",
            gap: "6px",
            transition: "transform 0.12s ease, background 0.12s ease",
          }}
          onMouseEnter={(e) => (e.currentTarget.style.background = "var(--hover, rgba(255, 255, 255, 0.15))")}
          onMouseLeave={(e) => (e.currentTarget.style.background = "var(--card-bg, rgba(0, 0, 0, 0.45))")}
        >
          {t(lang, "common.back")}
        </button>
      </div>

      {/* Artist Header Info: Circular Avatar + Name/Stats/Actions (Ref Kai Angel) */}
      <div
        className="artist-header-row"
        style={{
          position: "relative",
          zIndex: 2,
          padding: "0 36px 44px 36px",
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          gap: "28px",
          flexWrap: "wrap",
        }}
      >
        <div className="artist-hero-main" style={{ display: "flex", alignItems: "center", gap: "18px", minWidth: 0, flex: 1 }}>
          {/* Round Avatar in a Circle (Large, No Border) */}
          <div
            className="artist-round-avatar"
            style={{
              width: "136px",
              height: "136px",
              borderRadius: "50%",
              overflow: "hidden",
              border: "none",
              boxShadow: "none",
              flexShrink: 0,
              background: "#18181b",
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            {avatarUrl ? (
              <img
                src={avatarUrl}
                alt={profile.name}
                style={{
                  width: "100%",
                  height: "100%",
                  objectFit: "cover",
                  display: "block",
                }}
              />
            ) : (
              <div
                style={{
                  width: "100%",
                  height: "100%",
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "center",
                  color: "var(--text3)",
                  fontSize: "44px",
                  fontWeight: 700,
                }}
              >
                {profile.name.charAt(0).toUpperCase()}
              </div>
            )}
          </div>

          {/* Artist Details */}
          <div className="artist-hero-details" style={{ display: "flex", flexDirection: "column", gap: "8px", minWidth: 0 }}>
            <ThemeSlot name="artist.head" artist={profile.name} />
            <div className="artist-hero-title" style={{ display: "flex", alignItems: "center", gap: "12px", flexWrap: "wrap" }}>
              <h1
                className="artist-hero-name"
                style={{
                  fontSize: "36px",
                  fontWeight: 800,
                  color: "var(--text, #ffffff)",
                  margin: 0,
                  letterSpacing: "-0.5px",
                  lineHeight: 1.15,
                }}
              >
                {profile.name}
              </h1>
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
              <div className="artist-hero-listeners" style={{ fontSize: "14px", fontWeight: 500, color: "var(--text2, rgba(255, 255, 255, 0.72))" }}>
                {profile.monthly_listeners >= 1_000_000
                  ? `${(profile.monthly_listeners / 1_000_000).toFixed(2)}M`
                  : profile.monthly_listeners >= 1_000
                    ? `${(profile.monthly_listeners / 1_000).toFixed(profile.monthly_listeners >= 100_000 ? 0 : 1)}K`
                    : profile.monthly_listeners.toLocaleString()}{" "}
                {lang === "ru" ? "слушателей за месяц" : "monthly listeners"}
              </div>
            )}

            {/* Action buttons row */}
            <div className="artist-hero-actions" style={{ display: "flex", alignItems: "center", gap: "10px", marginTop: "8px", flexWrap: "wrap" }}>
              {popular.length > 0 && (
                <button
                  className="artist-hero-play"
                  onClick={() => onPlayPopular(popular[0])}
                  style={{
                    background: "var(--accent, #ffffff)",
                    color: "var(--accent-contrast-text, #000000)",
                    border: "none",
                    borderRadius: "20px",
                    height: "40px",
                    padding: "0 22px",
                    fontWeight: 700,
                    fontSize: "14px",
                    display: "flex",
                    alignItems: "center",
                    gap: "8px",
                    cursor: "pointer",
                    boxShadow: "0 4px 14px rgba(0, 0, 0, 0.25)",
                    transition: "transform 0.16s ease",
                  }}
                  onMouseEnter={(e) => (e.currentTarget.style.transform = "scale(1.04)")}
                  onMouseLeave={(e) => (e.currentTarget.style.transform = "scale(1)")}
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
                  style={{
                    background: "var(--card-bg, rgba(255, 255, 255, 0.1))",
                    color: "var(--text, #ffffff)",
                    border: "1px solid var(--border, transparent)",
                    borderRadius: "10px",
                    width: "40px",
                    height: "40px",
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "center",
                    cursor: "pointer",
                    backdropFilter: "blur(8px)",
                    WebkitBackdropFilter: "blur(8px)",
                    transition: "all 0.16s ease",
                  }}
                  onMouseEnter={(e) => (e.currentTarget.style.background = "var(--hover, rgba(255, 255, 255, 0.18))")}
                  onMouseLeave={(e) => (e.currentTarget.style.background = "var(--card-bg, rgba(255, 255, 255, 0.1))")}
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
                style={{
                  background: isFollowed ? "var(--sett-active-pill, rgba(255, 255, 255, 0.2))" : "var(--card-bg, rgba(255, 255, 255, 0.1))",
                  color: "var(--text, #ffffff)",
                  border: "1px solid var(--border, transparent)",
                  borderRadius: "10px",
                  width: "40px",
                  height: "40px",
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "center",
                  cursor: "pointer",
                  backdropFilter: "blur(8px)",
                  WebkitBackdropFilter: "blur(8px)",
                  transition: "all 0.16s ease",
                }}
                onMouseEnter={(e) => (e.currentTarget.style.background = "var(--hover, rgba(255, 255, 255, 0.22))")}
                onMouseLeave={(e) => (e.currentTarget.style.background = isFollowed ? "var(--sett-active-pill, rgba(255, 255, 255, 0.2))" : "var(--card-bg, rgba(255, 255, 255, 0.1))")}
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
                style={{
                  background: isTasteExcluded
                    ? "rgba(239, 68, 68, 0.22)"
                    : "var(--card-bg, rgba(255, 255, 255, 0.1))",
                  color: isTasteExcluded ? "#f87171" : "var(--text, #ffffff)",
                  border: "1px solid var(--border, transparent)",
                  borderRadius: "10px",
                  width: "40px",
                  height: "40px",
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "center",
                  cursor: "pointer",
                  backdropFilter: "blur(8px)",
                  WebkitBackdropFilter: "blur(8px)",
                  transition: "all 0.16s ease",
                }}
                onMouseEnter={(e) =>
                  (e.currentTarget.style.background = isTasteExcluded
                    ? "rgba(239, 68, 68, 0.32)"
                    : "var(--hover, rgba(255, 255, 255, 0.22))")
                }
                onMouseLeave={(e) =>
                  (e.currentTarget.style.background = isTasteExcluded
                    ? "rgba(239, 68, 68, 0.22)"
                    : "var(--card-bg, rgba(255, 255, 255, 0.1))")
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
          <div
            className="artist-bio-card"
            style={{
              width: "300px",
              maxWidth: "100%",
              background: "var(--card-bg, rgba(255, 255, 255, 0.06))",
              backdropFilter: "blur(20px)",
              WebkitBackdropFilter: "blur(20px)",
              border: "1px solid var(--border, transparent)",
              borderRadius: "14px",
              padding: "14px 16px",
              display: "flex",
              flexDirection: "column",
              gap: "6px",
              boxShadow: "0 8px 24px rgba(0, 0, 0, 0.16)",
            }}
          >
            <div className="artist-bio-head" style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <span style={{ fontSize: "11px", fontWeight: 700, color: "var(--text, rgba(255, 255, 255, 0.85))", textTransform: "uppercase", letterSpacing: "0.5px" }}>
                {lang === "ru" ? "Об исполнителе" : "About the artist"}
              </span>
              <button
                onClick={onOpenBioModal}
                style={{
                  background: "transparent",
                  border: "none",
                  color: "var(--accent, #ffffff)",
                  fontSize: "12px",
                  fontWeight: 600,
                  cursor: "pointer",
                  padding: 0,
                }}
              >
                {lang === "ru" ? "Показать всё" : "Show all"} →
              </button>
            </div>
            <div
              className="artist-bio-text"
              style={{
                fontSize: "12.5px",
                lineHeight: "1.4",
                color: "var(--text2, rgba(255, 255, 255, 0.72))",
                display: "-webkit-box",
                WebkitLineClamp: 2,
                WebkitBoxOrient: "vertical",
                overflow: "hidden",
              }}
            >
              {geniusData?.biography || profile.biography}
            </div>
          </div>
        )}
      </div>
    </>
  );
}
