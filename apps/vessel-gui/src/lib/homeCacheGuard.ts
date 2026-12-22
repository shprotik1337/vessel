export interface ArtworkLike {
  artwork_url?: string | null;
  cover_url?: string | null;
  coverUrl?: string | null;
}

export function hasArtworkUrl(item: ArtworkLike | null | undefined): boolean {
  if (!item) return false;
  const raw = item.artwork_url ?? item.cover_url ?? item.coverUrl;
  return typeof raw === "string" && raw.trim().length > 0;
}

export function isCacheableHomeRecs(
  tracks: ReadonlyArray<{ artwork_url?: string | null }> | null | undefined,
  isOffline: boolean,
): boolean {
  if (isOffline || !Array.isArray(tracks) || tracks.length === 0) return false;
  return tracks.some((t) => hasArtworkUrl(t));
}

export function isCacheableExploreResult(
  albums: ReadonlyArray<ArtworkLike> | null | undefined,
  artists: ReadonlyArray<{ avatarUrl?: string | null; artwork_url?: string | null }> | null | undefined,
  isOffline: boolean,
): boolean {
  if (isOffline) return false;
  const alb = Array.isArray(albums) ? albums : [];
  const art = Array.isArray(artists) ? artists : [];
  if (alb.length === 0 && art.length === 0) return false;
  return (
    alb.some((a) => hasArtworkUrl(a)) ||
    art.some((a) => {
      const url = a?.avatarUrl ?? a?.artwork_url;
      return typeof url === "string" && url.trim().length > 0;
    })
  );
}

export function isCacheablePersonalMixes(
  mixes:
    | ReadonlyArray<{
        tracks?: ReadonlyArray<{ artwork_url?: string | null }>;
        cover_url?: string | null;
        coverUrl?: string | null;
      }>
    | null
    | undefined,
  isOffline: boolean,
): boolean {
  if (isOffline || !Array.isArray(mixes) || mixes.length === 0) return false;
  return mixes.some(
    (m) =>
      hasArtworkUrl({ artwork_url: m?.coverUrl ?? m?.cover_url ?? null }) ||
      (Array.isArray(m?.tracks) && m.tracks.some((t: ArtworkLike) => hasArtworkUrl(t))),
  );
}
