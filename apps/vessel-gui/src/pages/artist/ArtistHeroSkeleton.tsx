import { t, type Lang } from "../../i18n";

export function ArtistHeroSkeleton({
  artistName,
  goBack,
  lang,
}: {
  artistName: string;
  goBack: () => void;
  lang: Lang;
}) {
  return (
    <div className="artist-skeleton-view" style={{ width: "100%", animation: "fade .15s ease" }}>
      {/* Top Bar with Back Button */}
      <div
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
          }}
        >
          {t(lang, "common.back")}
        </button>
      </div>

      {/* Artist Header Skeleton Row (Circle Avatar + Details) */}
      <div
        className="artist-skeleton-row"
        style={{
          position: "relative",
          zIndex: 2,
          padding: "0 36px 52px 36px",
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          gap: "24px",
          flexWrap: "wrap",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: "18px", minWidth: 0, flex: 1 }}>
          <div
            className="skel"
            style={{
              width: "136px",
              height: "136px",
              borderRadius: "50%",
              flexShrink: 0,
              marginBottom: 0,
            }}
          />
          <div style={{ display: "flex", flexDirection: "column", gap: "10px", minWidth: 0 }}>
            <h1
              style={{
                fontSize: "36px",
                fontWeight: 800,
                color: "var(--text, #ffffff)",
                margin: 0,
                letterSpacing: "-0.5px",
                lineHeight: 1.15,
                opacity: 0.88,
              }}
            >
              {artistName}
            </h1>
            <div
              className="skel"
              style={{
                width: "140px",
                height: "16px",
                borderRadius: "4px",
                marginBottom: 0,
              }}
            />
            <div style={{ display: "flex", alignItems: "center", gap: "12px", marginTop: "6px" }}>
              <div className="skel" style={{ width: "90px", height: "32px", borderRadius: "20px", marginBottom: 0 }} />
              <div className="skel" style={{ width: "34px", height: "34px", borderRadius: "50%", marginBottom: 0 }} />
              <div className="skel" style={{ width: "34px", height: "34px", borderRadius: "50%", marginBottom: 0 }} />
              <div className="skel" style={{ width: "34px", height: "34px", borderRadius: "50%", marginBottom: 0 }} />
            </div>
          </div>
        </div>

        {/* Glass bio card placeholder */}
        <div
          style={{
            width: "300px",
            maxWidth: "100%",
            background: "var(--card-bg, rgba(255, 255, 255, 0.05))",
            backdropFilter: "blur(20px)",
            WebkitBackdropFilter: "blur(20px)",
            border: "1px solid var(--border, transparent)",
            borderRadius: "14px",
            padding: "14px 16px",
            display: "flex",
            flexDirection: "column",
            gap: "8px",
            boxShadow: "0 8px 24px rgba(0, 0, 0, 0.16)",
          }}
        >
          <div className="skel" style={{ width: "90px", height: "12px", borderRadius: "3px", marginBottom: 0 }} />
          <div className="skel" style={{ width: "100%", height: "13px", borderRadius: "3px", marginBottom: 0 }} />
          <div className="skel" style={{ width: "70%", height: "13px", borderRadius: "3px", marginBottom: 0 }} />
        </div>
      </div>

      {/* Main Content Area Skeletons */}
      <div className="artist-content" style={{ padding: "28px 32px" }}>
        {/* Popular Tracks Section Skeleton */}
        <div className="section" style={{ marginBottom: "32px" }}>
          <div className="sec-head" style={{ marginBottom: "14px" }}>
            <div className="skel" style={{ width: "150px", height: "22px", borderRadius: "4px", marginBottom: 0 }} />
          </div>
          <div className="tracklist">
            {[1, 2, 3, 4, 5].map((i) => (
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
        </div>

        {/* Albums / Releases Skeleton */}
        <div className="section">
          <div className="sec-head" style={{ marginBottom: "14px" }}>
            <div className="skel" style={{ width: "110px", height: "22px", borderRadius: "4px", marginBottom: 0 }} />
          </div>
          <div
            style={{
              display: "grid",
              gridTemplateColumns: "repeat(auto-fill, minmax(130px, 140px))",
              gap: "12px 14px",
              justifyContent: "flex-start",
            }}
          >
            {[1, 2, 3, 4, 5, 6, 7].map((i) => (
              <div
                key={i}
                style={{
                  width: 134,
                  minWidth: 134,
                  display: "flex",
                  flexDirection: "column",
                  gap: "6px",
                }}
              >
                <div className="skel" style={{ width: "100%", aspectRatio: "1/1", borderRadius: "8px", marginBottom: 0 }} />
                <div className="skel" style={{ width: "80%", height: "13px", borderRadius: "3px", marginBottom: 0 }} />
                <div className="skel" style={{ width: "50%", height: "11px", borderRadius: "3px", marginBottom: 0 }} />
              </div>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}
