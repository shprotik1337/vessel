import { useEffect, useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { resolveArtworkUrl } from "../../lib/utils";
import { queryKeys } from "../../lib/queryClient";
import type { Lang } from "../../i18n";
import type { ArtistProfile, GeniusArtistInfo } from "../../api/types";
import * as api from "../../api/commands";
import {
  fetchArtistBioFallback,
  isSingleOrEp,
  sanitizeArtistTracks,
} from "./artistUtils";
import { useArtistActions } from "./useArtistActions";

const ARTIST_STALE_MS = 10 * 60_000;
const BIO_SOFT_WAIT_MS = 650;

function normalizeGenius(gData: GeniusArtistInfo): GeniusArtistInfo {
  const dom = gData.biography_dom || gData.biographyDom || null;
  const links = gData.social_links || gData.socialLinks || [];
  return {
    name: gData.name,
    biography: gData.biography || null,
    biography_dom: dom,
    biographyDom: dom,
    social_links: links,
    socialLinks: links,
  };
}

export function useArtistData({
  artist,
  provider,
  artistId,
  mode,
  lang,
  showToast,
}: {
  artist: string;
  provider: string | null;
  artistId: string | null;
  mode: "profile" | "releases" | "singles" | "tracks";
  lang: Lang;
  showToast: (message: string, error?: boolean) => void;
}) {
  const profileQuery = useQuery({
    queryKey: queryKeys.artistProfile(artist, provider, artistId),
    staleTime: ARTIST_STALE_MS,
    queryFn: async () => {
      const resolved = await api.resolveArtistProfile(artist, provider, artistId);
      const loadedProfile = resolved.profile;
      if (loadedProfile.popular_tracks) {
        sanitizeArtistTracks(
          loadedProfile.popular_tracks,
          loadedProfile.name,
          loadedProfile.releases,
          loadedProfile.avatar_url,
        );
      }
      return {
        profile: loadedProfile,
        activeTarget: resolved.target
          ? { provider: resolved.target.provider, id: resolved.target.id }
          : null,
        fallbackTracks: resolved.fallback_tracks ?? null,
      };
    },
  });

  const baseProfile = profileQuery.data?.profile ?? null;
  const activeTargetState = profileQuery.data?.activeTarget ?? null;
  const fallbackTracks = profileQuery.data?.fallbackTracks ?? null;

  // Стабильное имя для Genius: если входное `artist` совпадает по нормализованному виду с `baseProfile.name`,
  // не меняем ключ запроса после ответа профиля (избегаем повторного запроса уже после рендера карточки).
  const initialArtistTrim = artist.trim();
  const profileNameTrim = baseProfile?.name?.trim() ?? "";
  const extrasName =
    initialArtistTrim &&
    (!profileNameTrim ||
      profileNameTrim.toLowerCase() === initialArtistTrim.toLowerCase())
      ? initialArtistTrim
      : profileNameTrim || initialArtistTrim;

  const extrasQuery = useQuery({
    queryKey: queryKeys.artistExtras(extrasName),
    enabled: Boolean(extrasName),
    staleTime: 10 * 60_000,
    queryFn: async () => {
      const gData = await api.getArtistExtras(extrasName);
      return gData ? normalizeGenius(gData) : null;
    },
  });

  // Wikipedia-фолбэк запускается ТОЛЬКО если нет нативной биографии И Genius уже ответил без биографии,
  // чтобы медленная Wikipedia никогда не перезаписывала био от Genius на глазах у пользователя.
  const hasNativeBio = Boolean(baseProfile?.biography?.trim());
  const hasGeniusBio = Boolean(extrasQuery.data?.biography?.trim());
  const geniusSettled = !extrasName || !extrasQuery.isPending;
  const needsBioFallback = Boolean(
    baseProfile &&
      !hasNativeBio &&
      geniusSettled &&
      !hasGeniusBio &&
      ((baseProfile.popular_tracks?.length ?? 0) > 0 || (baseProfile.releases?.length ?? 0) > 0),
  );
  const bioQuery = useQuery({
    queryKey: queryKeys.artistBioFallback(baseProfile?.name ?? "", lang),
    enabled: needsBioFallback,
    staleTime: 30 * 60_000,
    queryFn: () => fetchArtistBioFallback(baseProfile!.name, lang),
  });

  // Короткий мягкий бюджет ожидания биографии (~650ms) только для профилей без нативного био:
  // карточка появляется сразу вместе с описанием (без прыжка кнопок вниз после загрузки),
  // но при медленной сети не задерживает открытие дольше 650ms.
  const artistRouteKey = `${provider ?? ""}:${artistId ?? ""}:${artist}`;
  const [bioBudgetElapsed, setBioBudgetElapsed] = useState(false);
  useEffect(() => {
    setBioBudgetElapsed(false);
    const timer = window.setTimeout(() => setBioBudgetElapsed(true), BIO_SOFT_WAIT_MS);
    return () => window.clearTimeout(timer);
  }, [artistRouteKey]);

  const waitingForInitialBio = Boolean(
    baseProfile &&
      !hasNativeBio &&
      !hasGeniusBio &&
      !bioQuery.data &&
      !bioBudgetElapsed &&
      (extrasQuery.isPending || (needsBioFallback && bioQuery.isPending)),
  );

  // Ленивая подгрузка полного каталога треков: НЕ запускаем тяжёлый artistAllTracks
  // на экране профиля (`mode === "profile"`), грузим только когда пользователь открыл «Показать все».
  const allTracksQuery = useQuery({
    queryKey: queryKeys.artistAllTracks(
      activeTargetState?.provider ?? "",
      activeTargetState?.id ?? "",
    ),
    enabled: Boolean(
      activeTargetState &&
        !fallbackTracks &&
        mode === "tracks",
    ),
    staleTime: ARTIST_STALE_MS,
    queryFn: async () => {
      const tracks = await api.artistAllTracks(
        activeTargetState!.provider,
        activeTargetState!.id,
      );
      return Array.isArray(tracks) ? tracks : [];
    },
  });

  const profile: ArtistProfile | null = useMemo(() => {
    if (!baseProfile) return null;
    if (!baseProfile.biography && bioQuery.data) {
      return { ...baseProfile, biography: bioQuery.data };
    }
    return baseProfile;
  }, [baseProfile, bioQuery.data]);

  const rawAllTracks =
    fallbackTracks ??
    allTracksQuery.data ??
    (baseProfile && !activeTargetState ? baseProfile.popular_tracks ?? [] : null);

  const releases = profile?.releases ?? [];
  const popular = useMemo(
    () =>
      sanitizeArtistTracks(
        [...(profile?.popular_tracks ?? [])],
        profile?.name,
        releases,
        profile?.avatar_url,
      ),
    [profile?.popular_tracks, releases, profile?.avatar_url, profile?.name],
  );
  const displayedAllTracks = useMemo(
    () =>
      rawAllTracks
        ? sanitizeArtistTracks([...rawAllTracks], profile?.name, releases, profile?.avatar_url)
        : null,
    [rawAllTracks, releases, profile?.avatar_url, profile?.name],
  );
  const albums = useMemo(() => releases.filter((r) => !isSingleOrEp(r)), [releases]);
  const singles = useMemo(() => releases.filter((r) => isSingleOrEp(r)), [releases]);
  const actions = useArtistActions({
    artist,
    provider,
    artistId,
    profile,
    activeTarget: activeTargetState,
    lang,
    showToast,
  });
  const artistAmbientUrl = profile
    ? resolveArtworkUrl(
        profile.header_image_url ||
          profile.avatar_url ||
          profile.popular_tracks?.[0]?.artwork_url ||
          profile.releases?.[0]?.artwork_url,
      ) ?? null
    : null;

  return {
    profile: waitingForInitialBio ? null : profile,
    geniusData: extrasQuery.data ?? null,
    loading: profileQuery.isLoading || waitingForInitialBio,
    error: profileQuery.isError ? String(profileQuery.error) : null,
    retry: () => void profileQuery.refetch(),
    activeTargetState,
    releases,
    popular,
    displayedAllTracks,
    albums,
    singles,
    artistAmbientUrl,
    ...actions,
  };
}
