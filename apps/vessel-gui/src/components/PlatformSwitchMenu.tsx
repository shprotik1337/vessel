import React, { useState, useRef, useEffect, useLayoutEffect } from "react";
import { createPortal } from "react-dom";
import type { TrackRef } from "../api/types";
import * as api from "../api/commands";
import { usePlaybackState, useSession, useToastActions } from "../store";
import { PlatformIcon } from "./PlatformIcon";
import { getPlatformColor } from "./player/playerIcons";
import { providerLabel, trackKey } from "../lib/utils";

export interface PlatformSwitchMenuProps {
  track: TrackRef | null | undefined;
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
  size = 42,
  iconSize: explicitIconSize,
  direction = "up",
  className = "",
  style = {},
  transparent = false,
  variant = "icon",
}: PlatformSwitchMenuProps) {
  const { nowPlaying } = usePlaybackState();
  const { providers, lang } = useSession();
  const { showToast } = useToastActions();
  const [isOpen, setIsOpen] = useState(false);
  const [loadingPlatform, setLoadingPlatform] = useState<string | null>(null);
  const isLoading = Boolean(loadingPlatform);
  const containerRef = useRef<HTMLDivElement>(null);
  const popoverRef = useRef<HTMLDivElement>(null);
  const [coords, setCoords] = useState<{
    left: number;
    top?: number;
    bottom?: number;
    actualDir: "up" | "down";
    alignRight: boolean;
    inFullscreen: boolean;
  } | null>(null);

  const isPill = variant === "pill";
  const iconSize = explicitIconSize || Math.max(18, Math.round(size * 0.6));
  const capsuleWidth = Math.max(38, Math.max(size + 2, iconSize + 14));
  const yandexConnected = Boolean(providers.some((p) => p.kind === "yandex" && p.connected));
  const vkConnected = Boolean(providers.some((p) => p.kind === "vk_music" && p.connected));
  const platformCount = BASE_PLATFORMS.length + (yandexConnected ? 1 : 0) + (vkConnected ? 1 : 0);

  useLayoutEffect(() => {
    if (!isOpen) {
      setCoords(null);
      return;
    }
    const VIEWPORT_MARGIN = 12;
    const GAP = 6;
    const updatePosition = () => {
      const el = containerRef.current;
      const rect = el?.getBoundingClientRect();
      if (!rect || !el) return;
      const inFullscreen = Boolean(el.closest(".fs-overlay, .room-platform-switch"));
      const pop = popoverRef.current;
      // Используем нетрансформированные offsetWidth/offsetHeight (не зависят от scale(0.96) в анимации)
      const menuWidth = isPill
        ? (pop && pop.offsetWidth > 0 ? pop.offsetWidth : 196)
        : capsuleWidth;
      const menuHeight = isPill
        ? (pop && pop.offsetHeight > 0 ? pop.offsetHeight : platformCount * 36 + 10)
        : (pop && pop.offsetHeight > 0 ? pop.offsetHeight : Math.min(280, platformCount * 42 + 24));

      const alignRight = isPill && rect.left + rect.width / 2 > window.innerWidth / 2;
      const rawLeft = isPill
        ? (alignRight ? rect.right - menuWidth : rect.left)
        : rect.left + rect.width / 2 - menuWidth / 2;
      const clampedLeft = Math.max(
        VIEWPORT_MARGIN,
        Math.min(rawLeft, window.innerWidth - menuWidth - VIEWPORT_MARGIN),
      );

      const spaceAbove = rect.top - VIEWPORT_MARGIN - GAP;
      const spaceBelow = window.innerHeight - rect.bottom - VIEWPORT_MARGIN - GAP;
      let actualDir: "up" | "down" = direction;
      if (direction === "down" && spaceBelow < menuHeight && spaceAbove > spaceBelow) {
        actualDir = "up";
      } else if (direction === "up" && spaceAbove < menuHeight && spaceBelow > spaceAbove) {
        actualDir = "down";
      }

      const nextCoords =
        actualDir === "up"
          ? {
              left: Math.round(clampedLeft),
              bottom: Math.max(
                VIEWPORT_MARGIN,
                Math.round(isPill ? window.innerHeight - rect.top + GAP : window.innerHeight - rect.bottom),
              ),
              actualDir,
              alignRight,
              inFullscreen,
            }
          : {
              left: Math.round(clampedLeft),
              top: Math.max(VIEWPORT_MARGIN, Math.round(isPill ? rect.bottom + GAP : rect.top)),
              actualDir,
              alignRight,
              inFullscreen,
            };

      setCoords((prev) =>
        prev &&
        prev.left === nextCoords.left &&
        prev.top === nextCoords.top &&
        prev.bottom === nextCoords.bottom &&
        prev.actualDir === nextCoords.actualDir &&
        prev.alignRight === nextCoords.alignRight &&
        prev.inFullscreen === nextCoords.inFullscreen
          ? prev
          : nextCoords,
      );
    };
    updatePosition();
    window.addEventListener("resize", updatePosition);
    window.addEventListener("scroll", updatePosition, true);
    return () => {
      window.removeEventListener("resize", updatePosition);
      window.removeEventListener("scroll", updatePosition, true);
    };
  }, [isOpen, direction, size, isPill, capsuleWidth, platformCount]);

  // Синхронная подгонка до отрисовки кадра после монтирования портала (по реальному offsetWidth/Height)
  useLayoutEffect(() => {
    if (!isOpen || !coords || !popoverRef.current || !containerRef.current) return;
    const rect = containerRef.current.getBoundingClientRect();
    const pop = popoverRef.current;
    const menuWidth = isPill ? pop.offsetWidth : capsuleWidth;
    const menuHeight = pop.offsetHeight;
    if (menuWidth <= 0 || menuHeight <= 0) return;

    const VIEWPORT_MARGIN = 12;
    const GAP = 6;
    const alignRight = isPill && rect.left + rect.width / 2 > window.innerWidth / 2;
    const rawLeft = isPill
      ? (alignRight ? rect.right - menuWidth : rect.left)
      : rect.left + rect.width / 2 - menuWidth / 2;
    const clampedLeft = Math.round(
      Math.max(VIEWPORT_MARGIN, Math.min(rawLeft, window.innerWidth - menuWidth - VIEWPORT_MARGIN)),
    );
    const spaceAbove = rect.top - VIEWPORT_MARGIN - GAP;
    const spaceBelow = window.innerHeight - rect.bottom - VIEWPORT_MARGIN - GAP;
    let actualDir: "up" | "down" = direction;
    if (direction === "down" && spaceBelow < menuHeight && spaceAbove > spaceBelow) {
      actualDir = "up";
    } else if (direction === "up" && spaceAbove < menuHeight && spaceBelow > spaceAbove) {
      actualDir = "down";
    }
    const nextTop = actualDir === "down" ? Math.max(VIEWPORT_MARGIN, Math.round(isPill ? rect.bottom + GAP : rect.top)) : undefined;
    const nextBottom = actualDir === "up" ? Math.max(VIEWPORT_MARGIN, Math.round(isPill ? window.innerHeight - rect.top + GAP : window.innerHeight - rect.bottom)) : undefined;

    if (
      coords.left !== clampedLeft ||
      coords.top !== nextTop ||
      coords.bottom !== nextBottom ||
      coords.actualDir !== actualDir ||
      coords.alignRight !== alignRight
    ) {
      setCoords({
        left: clampedLeft,
        top: nextTop,
        bottom: nextBottom,
        actualDir,
        alignRight,
        inFullscreen: coords.inFullscreen,
      });
    }
  }, [isOpen, coords, isPill, capsuleWidth, direction]);

  // Close when clicking outside, blurring, or pressing Escape (capture phase)
  useEffect(() => {
    if (!isOpen) return;

    const handlePointerDownOutside = (e: MouseEvent | TouchEvent) => {
      const target = e.target as Node;
      const inTrigger = containerRef.current?.contains(target) ?? false;
      const inPopover = popoverRef.current?.contains(target) ?? false;
      if (!inTrigger && !inPopover) {
        setIsOpen(false);
      }
    };

    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setIsOpen(false);
      }
    };

    const handleBlur = () => setIsOpen(false);

    document.addEventListener("mousedown", handlePointerDownOutside, true);
    document.addEventListener("touchstart", handlePointerDownOutside, true);
    window.addEventListener("keydown", handleKeyDown, true);
    window.addEventListener("blur", handleBlur);

    return () => {
      document.removeEventListener("mousedown", handlePointerDownOutside, true);
      document.removeEventListener("touchstart", handlePointerDownOutside, true);
      window.removeEventListener("keydown", handleKeyDown, true);
      window.removeEventListener("blur", handleBlur);
    };
  }, [isOpen]);

  if (!track) return null;

  const currentProvider = track.provider?.toLowerCase() || "";
  const normCurrentProvider = currentProvider === "you_tube_music" ? "youtube_music" : currentProvider;
  const currentBrandColor = getPlatformColor(track.provider);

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
    const startedOn = nowPlaying ? trackKey(nowPlaying) : null;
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

      // Пока шёл поиск, могли включить другой трек или плейлист: старую очередь не возвращаем
      const fresh = await api.getState();
      const currentQueue = fresh.queue;
      const queueIdx = fresh.queue_index ?? 0;
      if (!fresh.now_playing || trackKey(fresh.now_playing) !== startedOn) return;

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
      const resumePos = fresh.player.position_ms;

      // Обновляем трек в текущей очереди, сохраняя остальной плейлист
      const nextQueue = [...currentQueue];
      if (queueIdx >= 0 && queueIdx < nextQueue.length) {
        nextQueue[queueIdx] = matchedTrack;
      } else {
        nextQueue.push(matchedTrack);
      }

      await api.playTracks(
        nextQueue,
        queueIdx >= 0 && queueIdx < nextQueue.length ? queueIdx : 0,
        undefined,
        undefined,
        undefined,
        true,
      );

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

  const itemSize = Math.max(28, Math.min(38, Math.max(size - 2, iconSize + 8)));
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

      {/* Пилюля: список «логотип + название» в портале с точным клэмпингом и авто-направлением */}
      {isOpen && isPill && coords && createPortal(
        <div
          ref={popoverRef}
          className={`platform-switch-popover platform-switch-list ${coords.actualDir} ${coords.inFullscreen ? "fs-portal" : ""}`}
          role="menu"
          style={{
            position: "fixed",
            ...(coords.bottom !== undefined ? { bottom: coords.bottom } : { top: coords.top }),
            left: coords.left,
            right: "auto",
            transformOrigin: `${coords.actualDir === "down" ? "top" : "bottom"} ${coords.alignRight ? "right" : "left"}`,
            zIndex: "var(--z-update-modal)",
          }}
        >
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
        </div>,
        document.body
      )}

      {/* Vertical Popover Capsule: portaled to document.body to avoid ancestor overflow clipping */}
      {isOpen && !isPill && coords && createPortal(
        <div
          ref={popoverRef}
          className={`platform-switch-popover ${coords.actualDir} ${transparent ? "transparent-glass" : ""}`}
          style={{
            position: "fixed",
            ...(coords.bottom !== undefined ? { bottom: coords.bottom } : { top: coords.top }),
            left: coords.left,
            width: capsuleWidth,
            maxHeight: "min(280px, calc(100vh - 180px))",
            overflowY: "auto",
            overflowX: "hidden",
            zIndex: "var(--z-update-modal)",
            display: "flex",
            flexDirection: "column",
            alignItems: "center",
            gap: itemSize < 34 ? 5 : 8,
            padding: itemSize < 34 ? "6px 2px" : "8px 3px 6px 3px",
            background: transparent ? "var(--elev, rgba(255, 255, 255, 0.08))" : "var(--platform-menu-bg)",
            backdropFilter: "blur(28px) saturate(160%)",
            WebkitBackdropFilter: "blur(28px) saturate(160%)",
            border: "1px solid var(--border, rgba(255, 255, 255, 0.14))",
            borderRadius: Math.round(capsuleWidth / 2),
            boxShadow: transparent
              ? "0 18px 48px rgba(0, 0, 0, 0.35), 0 0 0 1px var(--border, rgba(255, 255, 255, 0.05))"
              : "0 18px 48px rgba(0, 0, 0, 0.85), 0 0 0 1px var(--border, rgba(255, 255, 255, 0.05))",
            transformOrigin: coords.actualDir === "up" ? "bottom center" : "top center",
            animation: "platformPopoverAppear 0.18s cubic-bezier(0.16, 1, 0.3, 1)",
          }}
        >
          {/* When actualDir is down, current platform anchors at top and others expand downwards */}
          {coords.actualDir === "down" && (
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

          {/* When actualDir is up, other platforms on top, current platform at bottom */}
          {coords.actualDir !== "down" && (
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
        </div>,
        document.body
      )}
    </div>
  );
}
