import React, { useState, useRef, useEffect } from "react";
import type { TrackRef } from "../api/types";
import * as api from "../api/commands";
import { useApp } from "../store";
import { PlatformIcon } from "./PlatformIcon";
import { getPlatformColor } from "./player/playerIcons";
import { providerLabel } from "../lib/utils";

export interface PlatformSwitchMenuProps {
  track: TrackRef | null | undefined;
  positionMs: number;
  size?: number;
  iconSize?: number;
  direction?: "up" | "down";
  className?: string;
  style?: React.CSSProperties;
  transparent?: boolean;
  /**
   * `icon` — квадратная кнопка с логотипом (комнаты); `pill` — нейтральная пилюля
   * «логотип + короткое имя + шеврон», открывает список с названиями, как в поиске комнаты.
   */
  variant?: "icon" | "pill";
}

/** Короткое имя платформы для пилюли-переключателя. */
function shortPlatformLabel(id: string, lang: string): string {
  switch (id) {
    case "youtube_music":
      return "YouTube";
    case "yandex_music":
      return lang === "ru" ? "Яндекс" : "Yandex";
    case "vk_music":
      return "VK";
    case "soundcloud":
      return "SoundCloud";
    case "deezer":
      return "Deezer";
    case "spotify":
      return "Spotify";
    default:
      return providerLabel(id);
  }
}

const PILL_CHEVRON_SVG = (
  <svg className="platform-switch-pill-chevron" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <polyline points="6 15 12 9 18 15" />
  </svg>
);

interface PlatformItem {
  id: string;
  label: string;
  color: string;
}

const BASE_PLATFORMS: PlatformItem[] = [
  { id: "soundcloud", label: "SoundCloud", color: "#ff5500" },
  { id: "youtube_music", label: "YouTube Music", color: "#ff0000" },
  { id: "deezer", label: "Deezer", color: "#a238ff" },
];
const YANDEX_PLATFORM: PlatformItem = {
  id: "yandex_music",
  label: "Yandex Music",
  color: "#ffcc00",
};
const VK_PLATFORM: PlatformItem = {
  id: "vk_music",
  label: "VK Музыка",
  color: "#0077ff",
};

export function PlatformSwitchMenu({
  track,
  positionMs,
  size = 42,
  iconSize: explicitIconSize,
  direction = "up",
  className = "",
  style = {},
  transparent = false,
  variant = "icon",
}: PlatformSwitchMenuProps) {
  const { state, showToast, refresh, lang } = useApp();
  const [isOpen, setIsOpen] = useState(false);
  const [loadingPlatform, setLoadingPlatform] = useState<string | null>(null);
  const isLoading = Boolean(loadingPlatform);
  const containerRef = useRef<HTMLDivElement>(null);

  // Close when clicking outside or pressing Escape
  useEffect(() => {
    if (!isOpen) return;

    const handlePointerDownOutside = (e: MouseEvent | TouchEvent) => {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setIsOpen(false);
      }
    };

    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setIsOpen(false);
      }
    };

    document.addEventListener("mousedown", handlePointerDownOutside);
    document.addEventListener("touchstart", handlePointerDownOutside);
    document.addEventListener("keydown", handleKeyDown);

    return () => {
      document.removeEventListener("mousedown", handlePointerDownOutside);
      document.removeEventListener("touchstart", handlePointerDownOutside);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [isOpen]);

  if (!track) return null;

  const currentProvider = track.provider?.toLowerCase() || "";
  const normCurrentProvider = currentProvider === "you_tube_music" ? "youtube_music" : currentProvider;
  const currentBrandColor = getPlatformColor(track.provider);

  const yandexConnected = Boolean(state?.providers?.some((p) => p.kind === "yandex" && p.connected));
  const vkConnected = Boolean(state?.providers?.some((p) => p.kind === "vk_music" && p.connected));
  const PLATFORMS = [
    ...BASE_PLATFORMS,
    ...(yandexConnected ? [YANDEX_PLATFORM] : []),
    ...(vkConnected ? [VK_PLATFORM] : []),
  ];

  const isCurrentPlatform = (platformId: string) => {
    return (
      normCurrentProvider === platformId ||
      (platformId === "youtube_music" && normCurrentProvider === "you_tube_music") ||
      ((platformId === "yandex" || platformId === "yandex_music") && normCurrentProvider === "yandex_music") ||
      ((platformId === "vk" || platformId === "vk_music") && normCurrentProvider === "vk_music")
    );
  };

  const handleSwitch = async (platformId: string) => {
    const normTarget = platformId === "you_tube_music" ? "youtube_music" : platformId;
    if (normTarget === normCurrentProvider) {
      setIsOpen(false);
      return;
    }

    const targetMeta = PLATFORMS.find((p) => p.id === platformId);
    const targetName = targetMeta?.label || providerLabel(platformId);

    setLoadingPlatform(platformId);
    setIsOpen(false);

    try {
      const rawTitle = track.title;
      // Чистим заголовок от скобок продюсеров, фитов, официальных видео-тегов
      const cleanTitle = rawTitle
        .replace(
          /\s*[\(\[](official\s*(music\s*)?video|official\s*audio|visualizer|lyric\s*video|explicit|clean|hq|hd|audio|clip|video|prod\..*?|produced\s*by.*?|feat\..*?|ft\..*?)[\)\]]/gi,
          ""
        )
        .replace(/\s*-\s*(official\s*(music\s*)?video|official\s*audio|visualizer|lyric\s*video)/gi, "")
        .trim();

      const primaryArtist = track.artists?.[0] || "";
      let candidateTracks: TrackRef[] = [];

      const titleMatches = (targetTitle: string, candTitle: string): boolean => {
        const normTarget = targetTitle.toLowerCase().trim();
        const normCand = candTitle.toLowerCase().trim();
        if (!normTarget || !normCand) return false;
        if (normCand === normTarget) return true;
        if (normCand.includes(normTarget) || normTarget.includes(normCand)) return true;
        const cleanT = normTarget.replace(/[^\p{L}\p{N}\s]/gu, "").replace(/\s+/g, " ").trim();
        const cleanC = normCand.replace(/[^\p{L}\p{N}\s]/gu, "").replace(/\s+/g, " ").trim();
        if (cleanT && cleanC && (cleanC.includes(cleanT) || cleanT.includes(cleanC))) return true;
        return false;
      };

      const isRelevant = (t: TrackRef) =>
        titleMatches(cleanTitle, t.title) || titleMatches(rawTitle, t.title);

      // Шаг 1: Поиск строго по "Исполнитель + Трек"
      const query1 = primaryArtist
        ? `${primaryArtist} ${rawTitle}`.trim()
        : rawTitle.trim();
      let outcome = await api.search(query1, platformId).catch(() => null);
      if (outcome?.tracks && outcome.tracks.length > 0) {
        const valid = outcome.tracks.filter(isRelevant);
        if (valid.length > 0) {
          candidateTracks = valid;
        }
      }

      // Шаг 2 (если название содержало лишние теги в скобках): "Исполнитель + Чистое название"
      if (candidateTracks.length === 0 && cleanTitle.length > 1 && cleanTitle !== rawTitle) {
        const query2 = primaryArtist
          ? `${primaryArtist} ${cleanTitle}`.trim()
          : cleanTitle.trim();
        outcome = await api.search(query2, platformId).catch(() => null);
        if (outcome?.tracks && outcome.tracks.length > 0) {
          const valid = outcome.tracks.filter(isRelevant);
          if (valid.length > 0) {
            candidateTracks = valid;
          }
        }
      }

      if (candidateTracks.length === 0) {
        showToast(
          lang === "ru"
            ? `Трек «${track.title}» не найден на ${targetName}`
            : `Track "${track.title}" not found on ${targetName}`,
          true
        );
        return;
      }

      const matchedTrack = candidateTracks[0];
      const resumePos = positionMs;
      const currentQueue = state?.queue || [];
      const queueIdx = state?.queue_index ?? 0;

      // Обновляем трек в текущей очереди, сохраняя остальной плейлист
      const nextQueue = [...currentQueue];
      if (queueIdx >= 0 && queueIdx < nextQueue.length) {
        nextQueue[queueIdx] = matchedTrack;
      } else {
        nextQueue.push(matchedTrack);
      }

      await api.playTracks(nextQueue, queueIdx >= 0 && queueIdx < nextQueue.length ? queueIdx : 0);
      await refresh();

      // Восстанавливаем позицию проигрывания, если трек играл более 2 секунд
      if (resumePos > 2000) {
        setTimeout(async () => {
          try {
            await api.seek(resumePos);
          } catch {}
        }, 350);
      }

      showToast(
        lang === "ru"
          ? `Переключено на ${targetName}`
          : `Switched to ${targetName}`
      );
    } catch (err) {
      showToast(
        lang === "ru"
          ? `Не удалось переключить на ${targetName}`
          : `Failed to switch to ${targetName}`,
        true
      );
    } finally {
      setLoadingPlatform(null);
    }
  };

  // Разделяем платформы: текущая внизу, остальные сверху (как на скриншоте 2)
  const otherPlatforms = PLATFORMS.filter((p) => !isCurrentPlatform(p.id));
  const activePlatform = PLATFORMS.find((p) => isCurrentPlatform(p.id)) || {
    id: normCurrentProvider,
    label: providerLabel(track.provider),
    color: currentBrandColor,
  };

  const iconSize = explicitIconSize || Math.max(18, Math.round(size * 0.6));
  const capsuleWidth = Math.max(38, Math.max(size + 2, iconSize + 14));
  const itemSize = Math.max(28, Math.min(38, Math.max(size - 2, iconSize + 8)));
  const isPill = variant === "pill";
  const switchLabel = lang === "ru" ? "Сменить платформу" : "Switch music platform";
  const triggerTitle = isLoading
    ? (lang === "ru" ? "Поиск на платформе…" : "Searching on platform…")
    : (lang === "ru"
        ? `Источник: ${providerLabel(track.provider)} (сменить платформу)`
        : `Source: ${providerLabel(track.provider)} (switch platform)`);

  return (
    <div
      ref={containerRef}
      className={`platform-switch-wrap ${isPill ? "is-pill" : ""} ${className}`}
      style={{
        position: "relative",
        display: "inline-flex",
        alignItems: "center",
        justifyContent: "center",
        width: isPill ? undefined : size,
        height: size,
        flexShrink: 0,
        ...style,
      }}
    >
      {isPill ? (
        <button
          type="button"
          className={`platform-switch-btn platform-switch-pill ${isOpen ? "active" : ""} ${isLoading ? "loading" : ""}`}
          onClick={() => !isLoading && setIsOpen((prev) => !prev)}
          style={{ height: size, cursor: isLoading ? "wait" : "pointer" }}
          title={triggerTitle}
          aria-label={switchLabel}
          aria-haspopup="menu"
          aria-expanded={isOpen}
        >
          {isLoading ? (
            <span className="platform-switch-spinner" />
          ) : (
            <PlatformIcon kind={normCurrentProvider} size={iconSize} color={currentBrandColor} />
          )}
          <span className="platform-switch-pill-label">{shortPlatformLabel(normCurrentProvider, lang)}</span>
          {PILL_CHEVRON_SVG}
        </button>
      ) : (
      /* Trigger Button: squircle matching Screenshot 3 */
      <button
        type="button"
        className={`platform-switch-btn ${isOpen ? "active" : ""} ${isLoading ? "loading" : ""} ${transparent ? "transparent" : ""}`}
        onClick={() => !isLoading && setIsOpen((prev) => !prev)}
        style={{
          width: size,
          height: size,
          borderRadius: 14,
          display: "flex",
          alignItems: "center",
          justifyContent: "center",
          cursor: isLoading ? "wait" : "pointer",
          background: transparent ? "transparent" : "var(--elev, rgba(255, 255, 255, 0.08))",
          border: transparent ? "none" : "1px solid var(--border, rgba(255, 255, 255, 0.12))",
          padding: 0,
          opacity: isOpen ? 0 : 1,
          pointerEvents: isOpen ? "none" : "auto",
          transition: "transform 0.15s ease, background 0.15s ease, opacity 0.12s ease",
        }}
        title={triggerTitle}
        aria-label={switchLabel}
        aria-haspopup="menu"
        aria-expanded={isOpen}
      >
        {isLoading ? (
          <span className="platform-switch-spinner" />
        ) : (
          <PlatformIcon
            kind={normCurrentProvider}
            size={iconSize}
            color={currentBrandColor}
          />
        )}
      </button>
      )}

      {/* Пилюля: список «логотип + название», как выбор площадки в поиске комнаты */}
      {isOpen && isPill && (
        <div className={`platform-switch-popover platform-switch-list ${direction}`} role="menu">
          {PLATFORMS.map((platform) => {
            const current = isCurrentPlatform(platform.id);
            return (
              <button
                key={platform.id}
                type="button"
                role="menuitemradio"
                aria-checked={current}
                className={`platform-switch-opt ${current ? "active" : ""}`}
                onClick={() => void handleSwitch(platform.id)}
              >
                <PlatformIcon kind={platform.id} size={16} color={platform.color} />
                <span>{platform.label}</span>
              </button>
            );
          })}
        </div>
      )}

      {/* Vertical Popover Capsule: expands directly from the button upwards/downwards */}
      {isOpen && !isPill && (
        <div
          className={`platform-switch-popover ${direction} ${transparent ? "transparent-glass" : ""}`}
          style={{
            position: "absolute",
            [direction === "up" ? "bottom" : "top"]: 0,
            left: "50%",
            transform: "translateX(-50%)",
            width: capsuleWidth,
            maxHeight: "min(280px, calc(100vh - 180px))",
            overflowY: "auto",
            overflowX: "hidden",
            zIndex: 9999,
            display: "flex",
            flexDirection: "column",
            alignItems: "center",
            gap: itemSize < 34 ? 5 : 8,
            padding: itemSize < 34 ? "6px 2px" : "8px 3px 6px 3px",
            background: transparent ? "var(--elev, rgba(255, 255, 255, 0.08))" : "var(--card-bg, #000000)",
            backdropFilter: "blur(28px) saturate(160%)",
            WebkitBackdropFilter: "blur(28px) saturate(160%)",
            border: "1px solid var(--border, rgba(255, 255, 255, 0.14))",
            borderRadius: Math.round(capsuleWidth / 2),
            boxShadow: transparent
              ? "0 18px 48px rgba(0, 0, 0, 0.35), 0 0 0 1px var(--border, rgba(255, 255, 255, 0.05))"
              : "0 18px 48px rgba(0, 0, 0, 0.85), 0 0 0 1px var(--border, rgba(255, 255, 255, 0.05))",
            transformOrigin: direction === "up" ? "bottom center" : "top center",
            animation: "platformPopoverAppear 0.18s cubic-bezier(0.16, 1, 0.3, 1)",
          }}
        >
          {/* When direction is down, current platform anchors at top and others expand downwards */}
          {direction === "down" && (
            <>
              {/* Current active platform at the top (anchors exactly over the trigger button) */}
              <button
                type="button"
                onClick={() => setIsOpen(false)}
                className="platform-switch-item current"
                style={{
                  width: itemSize,
                  height: itemSize,
                  borderRadius: "50%",
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "center",
                  background: "transparent",
                  border: "none",
                  cursor: "pointer",
                  padding: 0,
                  flexShrink: 0,
                }}
                title={`${activePlatform.label}${lang === "ru" ? " (Сейчас играет)" : " (Current)"}`}
              >
                <PlatformIcon kind={activePlatform.id} size={iconSize} color={activePlatform.color} />
              </button>

              {/* Subtle separator line */}
              <div
                style={{
                  width: Math.min(22, itemSize - 6),
                  height: 1,
                  background: "var(--border, rgba(255, 255, 255, 0.14))",
                  margin: "2px 0",
                  flexShrink: 0,
                }}
              />

              {/* Other platforms below */}
              {otherPlatforms.map((platform) => (
                <button
                  key={platform.id}
                  type="button"
                  onClick={() => void handleSwitch(platform.id)}
                  className="platform-switch-item"
                  style={{
                    width: itemSize,
                    height: itemSize,
                    borderRadius: "50%",
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "center",
                    background: "transparent",
                    border: "none",
                    cursor: "pointer",
                    padding: 0,
                    flexShrink: 0,
                  }}
                  title={platform.label}
                >
                  <PlatformIcon kind={platform.id} size={iconSize} color={platform.color} />
                </button>
              ))}
            </>
          )}

          {/* When direction is up, other platforms on top, current platform at bottom */}
          {direction !== "down" && (
            <>
              {/* Other platforms on top */}
              {otherPlatforms.map((platform) => (
                <button
                  key={platform.id}
                  type="button"
                  onClick={() => void handleSwitch(platform.id)}
                  className="platform-switch-item"
                  style={{
                    width: itemSize,
                    height: itemSize,
                    borderRadius: "50%",
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "center",
                    background: "transparent",
                    border: "none",
                    cursor: "pointer",
                    padding: 0,
                    flexShrink: 0,
                  }}
                  title={platform.label}
                >
                  <PlatformIcon kind={platform.id} size={iconSize} color={platform.color} />
                </button>
              ))}

              {/* Subtle separator line */}
              <div
                style={{
                  width: Math.min(22, itemSize - 6),
                  height: 1,
                  background: "var(--border, rgba(255, 255, 255, 0.14))",
                  margin: "2px 0",
                  flexShrink: 0,
                }}
              />

              {/* Current active platform at the bottom (anchors exactly over the trigger button) */}
              <button
                type="button"
                onClick={() => setIsOpen(false)}
                className="platform-switch-item current"
                style={{
                  width: itemSize,
                  height: itemSize,
                  borderRadius: "50%",
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "center",
                  background: "transparent",
                  border: "none",
                  cursor: "pointer",
                  padding: 0,
                  flexShrink: 0,
                }}
                title={`${activePlatform.label}${lang === "ru" ? " (Сейчас играет)" : " (Current)"}`}
              >
                <PlatformIcon kind={activePlatform.id} size={iconSize} color={activePlatform.color} />
              </button>
            </>
          )}
        </div>
      )}
    </div>
  );
}
