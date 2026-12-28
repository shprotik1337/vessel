import { useEffect, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import type { Lang } from "../../i18n";
import type { ArtistProfile } from "../../api/types";
import * as api from "../../api/commands";
import { STORAGE_KEYS } from "../../lib/storageKeys";

export function useArtistActions({
  artist,
  provider,
  artistId,
  profile,
  activeTarget,
  lang,
  showToast,
}: {
  artist: string;
  provider: string | null;
  artistId: string | null;
  profile: ArtistProfile | null;
  activeTarget: { provider: string; id: string } | null;
  lang: Lang;
  showToast: (message: string, error?: boolean) => void;
}) {
  const queryClient = useQueryClient();
  const [isFollowed, setIsFollowed] = useState(false);
  const [followLoading, setFollowLoading] = useState(false);
  const [isTasteExcluded, setIsTasteExcluded] = useState(false);
  const [tasteExcludeLoading, setTasteExcludeLoading] = useState(false);

  const currentArtistName = (profile?.name || artist || "").trim();

  const tasteQuery = useQuery({
    queryKey: ["user-taste"] as const,
    enabled: Boolean(currentArtistName),
    staleTime: 60_000,
    queryFn: () => api.getUserTaste(),
  });

  useEffect(() => {
    const checkId = activeTarget?.id || artistId || profile?.name || artist;
    if (!checkId) return;
    let alive = true;
    void api
      .isArtistFollowed(checkId, profile?.name || artist)
      .then((followed) => {
        if (alive) setIsFollowed(followed);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [activeTarget?.id, artistId, profile?.name, artist]);

  useEffect(() => {
    if (!currentArtistName) return;
    const normTarget = currentArtistName.toLowerCase();
    const list = tasteQuery.data?.excluded_artists ?? [];
    setIsTasteExcluded(list.some((n) => n.trim().toLowerCase() === normTarget));
  }, [currentArtistName, tasteQuery.data]);

  useEffect(() => {
    const onTasteChanged = () => {
      void queryClient.invalidateQueries({ queryKey: ["user-taste"] });
    };
    window.addEventListener("vessel:taste-changed", onTasteChanged);
    return () => {
      window.removeEventListener("vessel:taste-changed", onTasteChanged);
    };
  }, [queryClient]);

  const handleToggleTasteExclude = async () => {
    if (!currentArtistName || tasteExcludeLoading) return;
    const nextExcluded = !isTasteExcluded;
    setTasteExcludeLoading(true);
    try {
      await api.excludeArtistFromTaste(currentArtistName, nextExcluded);
      setIsTasteExcluded(nextExcluded);
      try {
        localStorage.removeItem(STORAGE_KEYS.WAVE_CACHE);
        localStorage.removeItem(STORAGE_KEYS.HOME_RECS);
        localStorage.removeItem(STORAGE_KEYS.HOME_EXPLORE);
      } catch {}
      window.dispatchEvent(new CustomEvent("vessel:taste-changed"));
      showToast(
        nextExcluded
          ? lang === "ru"
            ? `${currentArtistName} исключён из вкуса`
            : `${currentArtistName} excluded from taste`
          : lang === "ru"
            ? `${currentArtistName} возвращён во вкус`
            : `${currentArtistName} restored to taste`,
      );
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setTasteExcludeLoading(false);
    }
  };

  const handleToggleFollow = async () => {
    if (!profile) return;
    const targetId = activeTarget?.id || artistId || artist;
    const rawProv = activeTarget?.provider || provider;
    const targetProv = !rawProv || rawProv === "spotify" ? "youtube_music" : rawProv;
    const artistName = profile.name || artist;
    setFollowLoading(true);
    try {
      if (isFollowed) {
        const unfollowId = artistId || targetId;
        const unfollowProv = artistId ? (provider || targetProv) : targetProv;
        await api.unfollowArtist(unfollowId, unfollowProv, artistName);
        setIsFollowed(false);
      } else {
        await api.followArtist({
          id: targetId,
          provider: targetProv as import("../../api/types").ProviderKind,
          name: profile.name,
          avatar_url: profile.avatar_url,
          header_image_url: profile.header_image_url,
          monthly_listeners: profile.monthly_listeners ?? null,
          verified: Boolean(profile.verified),
          added_at_ms: Date.now(),
        });
        setIsFollowed(true);
      }
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setFollowLoading(false);
    }
  };

  return {
    isFollowed,
    followLoading,
    isTasteExcluded,
    tasteExcludeLoading,
    handleToggleTasteExclude,
    handleToggleFollow,
  };
}
