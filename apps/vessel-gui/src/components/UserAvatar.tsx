import { useEffect, useState } from "react";
import { useRoom } from "../store";
import { resolveArtworkUrl } from "../lib/utils";
import type { CommunityUser } from "../api/types";

export function pluralRu(n: number, one: string, few: string, many: string): string {
  const mod10 = n % 10;
  const mod100 = n % 100;
  if (mod10 === 1 && mod100 !== 11) return one;
  if (mod10 >= 2 && mod10 <= 4 && (mod100 < 12 || mod100 > 14)) return few;
  return many;
}

export function formatDurationBadge(totalMs: number, lang: "ru" | "en"): string {
  const safeMs = Math.max(0, totalMs);
  if (safeMs > 0 && safeMs < 60_000) {
    const secs = Math.max(1, Math.round(safeMs / 1000));
    return lang === "ru" ? `${secs} с` : `${secs}s`;
  }
  const mins = Math.round(safeMs / 60_000);
  if (mins < 60) {
    return lang === "ru" ? `${mins} м` : `${mins} m`;
  }
  const hours = Math.floor(mins / 60);
  const formatted = hours.toLocaleString(lang === "ru" ? "ru-RU" : "en-US");
  return lang === "ru" ? `${formatted} ч` : `${formatted} h`;
}

export function formatPlays(plays: number, lang: "ru" | "en"): string {
  const num = plays.toLocaleString(lang === "ru" ? "ru-RU" : "en-US");
  if (lang === "ru") {
    return `${num} ${pluralRu(plays, "прослушивание", "прослушивания", "прослушиваний")}`;
  }
  return `${num} ${plays === 1 ? "play" : "plays"}`;
}

export function userDisplayName(u: CommunityUser): string {
  return (u.display_name || u.username || "User").trim();
}

export function resolveRoomMemberAvatar(
  user: CommunityUser | null | undefined,
  members?: Array<{ user: CommunityUser }> | null,
): string | null | undefined {
  if (user?.avatar_url && user.avatar_url.trim().length > 0) {
    return user.avatar_url;
  }
  if (!user?.id || !members?.length) {
    return user?.avatar_url;
  }
  const member = members.find((m) => m.user.id === user.id);
  return member?.user.avatar_url ?? user.avatar_url;
}

export function UserAvatar({
  user,
  size = 36,
  showOnline = false,
  members,
}: {
  user: CommunityUser;
  size?: number;
  showOnline?: boolean;
  members?: Array<{ user: CommunityUser }> | null;
}) {
  const { activeRoom } = useRoom();
  const [imgErr, setImgErr] = useState(false);
  const rawAvatarUrl = resolveRoomMemberAvatar(user, members ?? activeRoom?.members);
  const url = resolveArtworkUrl(rawAvatarUrl);
  const letter = userDisplayName(user).slice(0, 1).toUpperCase() || "?";

  useEffect(() => {
    setImgErr(false);
  }, [url]);

  return (
    <div
      className="comm-avatar-wrap"
      style={{ width: size, height: size }}
    >
      {url && !imgErr ? (
        <img
          src={url}
          alt={userDisplayName(user)}
          className="comm-avatar-img"
          onError={() => setImgErr(true)}
        />
      ) : (
        <span
          className="comm-avatar-fallback"
          style={{ fontSize: Math.max(11, Math.round(size * 0.42)) }}
        >
          {letter}
        </span>
      )}
      {showOnline && user.online && <span className="comm-online-dot" />}
    </div>
  );
}
