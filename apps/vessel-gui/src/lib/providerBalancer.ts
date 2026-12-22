import type { TrackRef } from "../api/types";
import { normalizeAlbumTitle, trackKey } from "./trackUtils.ts";

export function balanceItemsOrganicRandom<T>(
  items: T[],
  targetCount: number,
  activeProviders?: string[],
  getProvider: (item: T) => string = (item) =>
    ((item as { provider?: string } | null)?.provider) || "unknown",
): T[] {
  if (!items || items.length === 0 || targetCount <= 0) return [];

  const buckets = new Map<string, T[]>();
  for (const item of items) {
    if (!item) continue;
    const p = getProvider(item);
    if (activeProviders && activeProviders.length > 0 && !activeProviders.includes(p)) continue;
    if (!buckets.has(p)) buckets.set(p, []);
    buckets.get(p)!.push(item);
  }

  const providers = Array.from(buckets.keys());
  if (providers.length === 0) return [];
  if (providers.length === 1) return buckets.get(providers[0])!.slice(0, targetCount);

  for (const p of providers) {
    const list = buckets.get(p)!;
    for (let i = list.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [list[i], list[j]] = [list[j], list[i]];
    }
  }

  const result: T[] = [];
  const indices = new Map<string, number>();
  for (const p of providers) indices.set(p, 0);

  const minPerProv = Math.max(1, Math.floor(targetCount / providers.length) - 1);
  const maxPerProv = Math.ceil(targetCount / providers.length) + 1;
  let lastProvider: string | null = null;

  while (result.length < targetCount) {
    let available = providers.filter(
      (p) =>
        (indices.get(p) || 0) < (buckets.get(p)?.length || 0) &&
        (indices.get(p) || 0) < maxPerProv,
    );
    if (available.length === 0) {
      available = providers.filter((p) => (indices.get(p) || 0) < (buckets.get(p)?.length || 0));
    }
    if (available.length === 0) break;

    const underRepresented = available.filter((p) => (indices.get(p) || 0) < minPerProv);
    let pool = underRepresented.length > 0 ? underRepresented : available;

    if (pool.length > 1 && lastProvider) {
      const other = pool.filter((p) => p !== lastProvider);
      if (other.length > 0) pool = other;
    }

    const minPicks = Math.min(...pool.map((p) => indices.get(p) || 0));
    const viable = pool.filter((p) => (indices.get(p) || 0) <= minPicks + 1);
    const nextProvider = viable[Math.floor(Math.random() * viable.length)];

    lastProvider = nextProvider;
    const list = buckets.get(nextProvider)!;
    const curIdx = indices.get(nextProvider)!;
    const remainingInBucket = list.length - curIdx;
    const remainingToTarget = targetCount - result.length;

    const desiredBurst = Math.floor(Math.random() * 3) + 1;
    const maxAllowedForProvider = maxPerProv - curIdx;
    const maxBurst = Math.max(
      1,
      Math.min(
        desiredBurst,
        remainingInBucket,
        remainingToTarget,
        maxAllowedForProvider > 0 ? maxAllowedForProvider : 3,
      ),
    );
    const burst = Math.min(desiredBurst, maxBurst);

    for (let i = 0; i < burst; i++) {
      result.push(list[curIdx + i]);
    }
    indices.set(nextProvider, curIdx + burst);
  }

  return result;
}

export interface BalanceableCollectionItem {
  provider: string;
  id?: string | number | null;
  web_url?: string | null;
  title?: string | null;
  subtitle?: string | null;
  author?: string | null;
  artist?: string | null;
  cover_url?: string | null;
  artwork_url?: string | null;
  coverUrl?: string | null;
}

export function balanceCollectionsOrganic<T extends BalanceableCollectionItem>(
  items: T[],
  targetCount: number,
  activeProviders?: string[],
): T[] {
  const seen = new Set<string>();
  const deduped: T[] = [];

  for (const item of items) {
    if (!item || !item.title) continue;
    const author = item.subtitle || item.author || item.artist || "";
    const titleKey = normalizeAlbumTitle(item.title, author);
    const idKey = `${item.provider}:${item.id || item.web_url}`;
    const artUrl = (item.cover_url || item.artwork_url || item.coverUrl || "").trim();
    const artKey = artUrl.length > 25 ? artUrl : null;

    if (seen.has(idKey)) continue;
    if (titleKey && seen.has(titleKey)) continue;
    if (artKey && seen.has(artKey)) continue;

    seen.add(idKey);
    if (titleKey) seen.add(titleKey);
    if (artKey) seen.add(artKey);

    deduped.push(item);
  }

  return balanceItemsOrganicRandom(deduped, targetCount, activeProviders, (it) => it.provider);
}

export function balanceProvidersOrganic(tracks: TrackRef[], targetCount: number): TrackRef[] {
  const buckets = new Map<string, TrackRef[]>();
  const perProviderSeen = new Map<string, Set<string>>();

  const getSemanticKey = (t: TrackRef) => {
    const artist = (t.artists && t.artists.length > 0 ? t.artists[0] : "").toLowerCase().trim();
    const title = (t.title || "").toLowerCase().trim();
    if (!artist && !title) return "";
    return `${artist}:::${title}`;
  };

  for (const t of tracks) {
    const p = t.provider;
    if (!buckets.has(p)) {
      buckets.set(p, []);
      perProviderSeen.set(p, new Set());
    }
    const seenSet = perProviderSeen.get(p)!;
    const k = trackKey(t);
    const sk = getSemanticKey(t);

    if (seenSet.has(k) || (sk !== "" && seenSet.has(sk))) continue;
    seenSet.add(k);
    if (sk !== "") seenSet.add(sk);

    buckets.get(p)!.push(t);
  }

  const providers = Array.from(buckets.keys());
  if (providers.length === 0) return [];

  const normalizeArt = (s: string) => s.toLowerCase().replace(/[^a-zа-я0-9]/gi, "").trim();
  const getArts = (t: TrackRef) => {
    const res: string[] = [];
    if (Array.isArray(t.artists)) {
      for (const a of t.artists) {
        const n = normalizeArt(a);
        if (n.length >= 2) res.push(n);
      }
    }
    return res;
  };
  const sharesArtist = (a: TrackRef, b: TrackRef) => {
    const artsA = getArts(a);
    const artsB = getArts(b);
    return artsA.some((art) => artsB.includes(art));
  };

  const maxPerArtist = targetCount <= 15 ? 2 : Math.max(2, Math.floor(targetCount / 8));
  const artistCounts = new Map<string, number>();

  const getArtistPrimary = (t: TrackRef) => {
    const arts = getArts(t);
    return arts[0] || normalizeArt(t.artists?.[0] || "");
  };

  const globalSeenKey = new Set<string>();
  const globalSeenSk = new Set<string>();

  const canAddTrack = (
    t: TrackRef,
    current: TrackRef[],
    enforceStreak = true,
    capLimit: number = maxPerArtist,
  ) => {
    const k = trackKey(t);
    if (globalSeenKey.has(k)) return false;
    const sk = getSemanticKey(t);
    if (sk !== "" && globalSeenSk.has(sk)) return false;

    if (enforceStreak && current.length > 0) {
      const prev = current[current.length - 1];
      if (sharesArtist(prev, t)) return false;
    }
    const primary = getArtistPrimary(t);
    if (primary && (artistCounts.get(primary) || 0) >= capLimit) {
      return false;
    }
    const arts = getArts(t);
    for (const a of arts) {
      if ((artistCounts.get(a) || 0) >= capLimit) return false;
    }
    return true;
  };

  const recordArtist = (t: TrackRef) => {
    const arts = getArts(t);
    if (arts.length === 0) {
      const p = getArtistPrimary(t);
      if (p) artistCounts.set(p, (artistCounts.get(p) || 0) + 1);
    } else {
      for (const a of arts) {
        artistCounts.set(a, (artistCounts.get(a) || 0) + 1);
      }
    }
  };

  for (const p of providers) {
    const list = buckets.get(p)!;
    for (let i = list.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [list[i], list[j]] = [list[j], list[i]];
    }
  }

  const result: TrackRef[] = [];
  const indices = new Map<string, number>();
  for (const p of providers) indices.set(p, 0);

  let lastProvider: string | null = null;
  let currentStreak = 0;

  for (const [enforceStreak, capLimit] of [
    [true, maxPerArtist],
    [false, maxPerArtist],
    [false, maxPerArtist + 1],
    [false, maxPerArtist + 2],
    [false, Math.max(4, maxPerArtist + 3)],
  ] as [boolean, number][]) {
    while (result.length < targetCount) {
      const available = providers.filter((p) => {
        const list = buckets.get(p) || [];
        let idx = indices.get(p) || 0;
        while (idx < list.length && !canAddTrack(list[idx], result, enforceStreak, capLimit)) {
          idx++;
        }
        return idx < list.length;
      });

      if (available.length === 0) break;

      let nextProvider: string;
      if (available.length === 1) {
        nextProvider = available[0];
      } else {
        const candidates = available.filter((p) => p !== lastProvider);
        const poolToPick = candidates.length > 0 ? candidates : available;
        const minPicks = Math.min(...poolToPick.map((p) => indices.get(p) || 0));
        const viable = poolToPick.filter((p) => (indices.get(p) || 0) <= minPicks + 1);
        nextProvider = viable[Math.floor(Math.random() * viable.length)];
      }

      if (nextProvider !== lastProvider) {
        currentStreak = 0;
        lastProvider = nextProvider;
      }

      const list = buckets.get(nextProvider)!;
      let curIdx = indices.get(nextProvider)!;

      while (curIdx < list.length && !canAddTrack(list[curIdx], result, enforceStreak, capLimit)) {
        curIdx++;
      }

      if (curIdx >= list.length) {
        indices.set(nextProvider, curIdx);
        continue;
      }

      const picked = list[curIdx];
      result.push(picked);
      globalSeenKey.add(trackKey(picked));
      const pickedSk = getSemanticKey(picked);
      if (pickedSk !== "") globalSeenSk.add(pickedSk);
      recordArtist(picked);
      indices.set(nextProvider, curIdx + 1);
      currentStreak++;

      const maxStreak = Math.floor(Math.random() * 2) + 1;
      if (currentStreak >= maxStreak) {
        currentStreak = 0;
        lastProvider = null;
      }
    }
  }

  return result;
}

export function balanceProvidersRoundRobin(tracks: TrackRef[], targetCount: number): TrackRef[] {
  return balanceProvidersOrganic(tracks, targetCount);
}
