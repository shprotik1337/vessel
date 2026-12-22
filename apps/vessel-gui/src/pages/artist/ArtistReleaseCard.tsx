import { Artwork } from "../../components/Artwork";
import type { CollectionItem } from "../../api/types";
import { formatReleaseSubtitle, isSingleOrEp } from "./artistUtils";

export function ArtistReleaseCard({
  release,
  isSingle,
  onOpen,
}: {
  release: CollectionItem;
  isSingle?: boolean;
  onOpen: (release: CollectionItem) => void;
}) {
  const single = isSingle ?? isSingleOrEp(release);
  return (
    <div
      key={`${release.provider}:${release.id}`}
      className="artist-release-item"
      title={release.title}
      onClick={() => onOpen(release)}
      style={{
        width: 134,
        minWidth: 134,
        cursor: "pointer",
        display: "flex",
        flexDirection: "column",
        gap: 6,
        background: "transparent",
        padding: 0,
        border: "none",
        boxShadow: "none",
      }}
    >
      <div className="artist-release-art" style={{ position: "relative", width: "100%", aspectRatio: "1/1", borderRadius: 8, overflow: "hidden" }}>
        <Artwork
          url={release.artwork_url}
          alt={release.title}
          seed={release.id.length}
          square={false}
          style={{ width: "100%", height: "100%", objectFit: "cover", borderRadius: 8 }}
        />
      </div>
      <div className="artist-release-title" style={{ fontSize: 13, fontWeight: 700, color: "var(--text, #ffffff)", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
        {release.title}
      </div>
      <div className="artist-release-sub" style={{ fontSize: 12, fontWeight: 500, color: "var(--text2, rgba(255, 255, 255, 0.6))", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", display: "flex", alignItems: "center", gap: 4 }}>
        {"explicit" in release && Boolean((release as { explicit?: boolean }).explicit) && (
          <span style={{ fontSize: 10, padding: "1px 4px", borderRadius: 3, background: "var(--elev, rgba(255,255,255,0.2))", border: "1px solid var(--border, transparent)", color: "var(--text2, #fff)", fontWeight: 700 }}>E</span>
        )}
        <span>{formatReleaseSubtitle(release, single)}</span>
      </div>
    </div>
  );
}
