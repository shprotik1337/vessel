import { Component, ErrorInfo, ReactNode, Suspense, lazy, memo, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { QueryClientProvider } from "@tanstack/react-query";
import { vesselQueryClient } from "./lib/queryClient";
import { Hotkeys } from "./hotkeys/Hotkeys";
import {
  AppProvider,
  PlaybackProgressProvider,
  useHasActivePlayback,
  useLibrary,
  useNavigation,
  usePlaybackState,
  useRoom,
  useSession,
  useToast,
  useToastActions,
} from "./store";
import { useAccountSubscription } from "./store/AccountContext";
import { APP_CURRENT_VERSION, checkForUpdates, compareVersions, UpdateInfo } from "./services/updater";
import * as api from "./api/commands";
import { subscribeTauriEvent } from "./api/events";
import { Sidebar } from "./components/Sidebar";
import { BottomPlayer } from "./components/BottomPlayer";
import { Home } from "./pages/Home";
import { Titlebar } from "./components/Titlebar";
import { QueueDrawer } from "./components/QueueDrawer";
import { EntitlementGuard } from "./components/EntitlementGuard";
import { TrackContextMenuHost } from "./components/TrackContextMenuHost";
import { VesselTooltipHost } from "./components/VesselTooltipHost";
import {
  CustomizationProvider,
  useCustomization,
  useCustomizationLayout,
  applyLayoutMetrics,
} from "./customization";
import { IconSparkles } from "./components/Icons";
import { parseArtistShareUrl, resolveArtworkUrl, safeCssUrl } from "./lib/utils";
import { onAppEvent } from "./lib/appEvents";
import { closeTopLayer, hasOpenLayer } from "./lib/escapeStack";
import { STORAGE_KEYS } from "./lib/storageKeys";
import { ThemeSlot } from "./themes/ThemeSlot";
import { openSettingsTab } from "./pages/customize/customizeNav";
import { markPageOpening } from "./lib/pageOpening";
import { applyLyricsTypography, loadLyricsTypography } from "./components/fullscreen/lyricsTypography";

const loadSearch = () => import("./pages/Search").then((m) => ({ default: m.Search }));
const loadLibrary = () => import("./pages/Library").then((m) => ({ default: m.Library }));
const loadPlaylistDetail = () => import("./pages/Playlist").then((m) => ({ default: m.PlaylistDetail }));
const loadArtist = () => import("./pages/Artist").then((m) => ({ default: m.Artist }));
const loadPlayerPage = () => import("./pages/PlayerPage").then((m) => ({ default: m.PlayerPage }));
const loadFullscreenPlayer = () =>
  import("./components/FullscreenPlayer").then((m) => ({ default: m.FullscreenPlayer }));

const Search = lazy(loadSearch);
const Library = lazy(loadLibrary);
const PlaylistDetail = lazy(loadPlaylistDetail);
const Queue = lazy(() => import("./pages/Queue").then((m) => ({ default: m.Queue })));
const Favorites = lazy(() => import("./pages/Favorites").then((m) => ({ default: m.Favorites })));
const Downloads = lazy(() => import("./pages/Downloads").then((m) => ({ default: m.Downloads })));
const LocalTracks = lazy(() => import("./pages/LocalTracks").then((m) => ({ default: m.LocalTracks })));
const Recent = lazy(() => import("./pages/Recent").then((m) => ({ default: m.Recent })));
const Settings = lazy(() => import("./pages/Settings").then((m) => ({ default: m.Settings })));
const Artist = lazy(loadArtist);
const PlayerPage = lazy(loadPlayerPage);
const Community = lazy(() => import("./pages/Community").then((m) => ({ default: m.Community })));
const Workshop = lazy(() => import("./pages/Workshop").then((m) => ({ default: m.Workshop })));
const TierList = lazy(() => import("./pages/TierList").then((m) => ({ default: m.TierList })));
const Room = lazy(() => import("./pages/Room").then((m) => ({ default: m.Room })));
const UserProfile = lazy(() => import("./pages/UserProfile").then((m) => ({ default: m.UserProfile })));
const FullscreenPlayer = lazy(loadFullscreenPlayer);
const AuthPage = lazy(() => import("./pages/AuthPage").then((m) => ({ default: m.AuthPage })));
const UserSelector = lazy(() =>
  import("./components/UserSelector").then((m) => ({ default: m.UserSelector })),
);
const UpdateModal = lazy(() =>
  import("./components/UpdateModal").then((m) => ({ default: m.UpdateModal })),
);
const WrappedModal = lazy(() =>
  import("./components/wrapped/WrappedModal").then((m) => ({ default: m.WrappedModal })),
);
const WrappedInviteModal = lazy(() =>
  import("./components/wrapped/WrappedInviteModal").then((m) => ({
    default: m.WrappedInviteModal,
  })),
);
const ReleaseGratitudeModal = lazy(() =>
  import("./components/ReleaseGratitudeModal").then((m) => ({
    default: m.ReleaseGratitudeModal,
  })),
);

const BETA_RELEASE_CUTOFF_MS = Date.parse("2026-12-31T00:00:00+03:00");
const BETA_GRATITUDE_END_MS = Date.parse("2027-01-31T23:59:59+03:00");

interface ErrorBoundaryProps {
  children: ReactNode;
}

interface ErrorBoundaryState {
  hasError: boolean;
  error: Error | null;
}

class ErrorBoundary extends Component<ErrorBoundaryProps, ErrorBoundaryState> {
  constructor(props: ErrorBoundaryProps) {
    super(props);
    this.state = { hasError: false, error: null };
  }

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return { hasError: true, error };
  }

  componentDidCatch(error: Error, errorInfo: ErrorInfo) {
    console.error("Vessel React Error:", error, errorInfo);
  }

  render() {
    if (this.state.hasError) {
      return (
        <div style={{
          display: "flex",
          flexDirection: "column",
          alignItems: "center",
          justifyContent: "center",
          height: "100vh",
          backgroundColor: "var(--app-bg, #121214)",
          color: "var(--text, #ffffff)",
          padding: "24px",
          fontFamily: "var(--user-font, system-ui, -apple-system, sans-serif)",
          textAlign: "center"
        }}>
          <h2 style={{ marginBottom: "12px", color: "var(--red, #f87171)" }}>Ошибка интерфейса Vessel</h2>
          <pre style={{
            background: "var(--card-bg, #1c1c20)",
            padding: "16px",
            borderRadius: "8px",
            maxWidth: "600px",
            overflowX: "auto",
            marginBottom: "20px",
            fontSize: "13px",
            color: "var(--text2, #e2e8f0)"
          }}>
            {this.state.error?.message || "Unknown error"}
          </pre>
          <div style={{ display: "flex", gap: "12px" }}>
            <button
              onClick={() => {
                localStorage.removeItem(STORAGE_KEYS.CUSTOMIZATION);
                localStorage.removeItem(STORAGE_KEYS.CUSTOMIZATION_LEGACY);
                window.location.reload();
              }}
              style={{
                padding: "8px 16px",
                background: "var(--accent, #3b82f6)",
                color: "var(--accent-contrast-text, #000000)",
                border: "none",
                borderRadius: "6px",
                cursor: "pointer",
                fontWeight: "bold"
              }}
            >
              Сбросить настройки и перезагрузить
            </button>
            <button
              onClick={() => window.location.reload()}
              style={{
                padding: "8px 16px",
                background: "var(--sett-surface, #27272a)",
                color: "var(--text, #ffffff)",
                border: "none",
                borderRadius: "6px",
                cursor: "pointer"
              }}
            >
              Перезагрузить
            </button>
          </div>
        </div>
      );
    }
    return this.props.children;
  }
}


function AppToasts({ showBottomPlayer }: { showBottomPlayer: boolean }) {
  const { toast, toastError, toastAction, dismissToast } = useToast();
  const { cacheProgress } = useLibrary();
  const { lang } = useSession();
  return (
    <>
      {cacheProgress && (
        <div
          className="toast-wrap"
          style={{
            bottom: !showBottomPlayer ? (toast ? "74px" : "24px") : (toast ? "154px" : "104px"),
            transition: "bottom 0.2s ease",
          }}
        >
          <div className="toast cache-toast">
            <span className="cache-spinner" />
            <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
              {lang === "ru"
                ? `[${cacheProgress.completed}/${cacheProgress.total}] ${cacheProgress.title} (скачано: ${cacheProgress.downloaded}, в кэше: ${cacheProgress.skipped}${cacheProgress.failed > 0 ? `, сбоев: ${cacheProgress.failed}` : ""})`
                : `[${cacheProgress.completed}/${cacheProgress.total}] ${cacheProgress.title} (downloaded: ${cacheProgress.downloaded}, cached: ${cacheProgress.skipped}${cacheProgress.failed > 0 ? `, failed: ${cacheProgress.failed}` : ""})`}
            </span>
          </div>
        </div>
      )}
      {toast && (
        <div
          className="toast-wrap"
          style={{
            bottom: !showBottomPlayer ? "24px" : undefined,
            transition: "bottom 0.2s ease",
          }}
        >
          <div className={`toast ${toastError ? "error" : ""}`}>
            <span>{toast}</span>
            {toastAction && (
              <button
                type="button"
                className="toast-action-btn"
                onClick={() => {
                  const fn = toastAction.onClick;
                  dismissToast();
                  fn();
                }}
              >
                {toastAction.label}
              </button>
            )}
          </div>
        </div>
      )}
    </>
  );
}

interface MainPageViewProps {
  view: string;
  playlistId: string | null;
  artist: string | null;
  artistProvider: string | null;
  artistId: string | null;
  targetUserId: string | null;
}

const MainPageView = memo(function MainPageView({
  view,
  playlistId,
  artist,
  artistProvider,
  artistId,
  targetUserId,
}: MainPageViewProps) {
  switch (view) {
    case "home":
      return <Home />;
    case "search":
      return <Search />;
    case "library":
    case "playlists":
      return <Library />;
    case "playlist":
      return playlistId ? <PlaylistDetail playlistId={playlistId} /> : <Library />;
    case "artist":
      return artist || (artistProvider && artistId) ? (
        <Artist
          key={`${artistProvider || ""}:${artistId || ""}:${artist || ""}`}
          artist={artist || ""}
          provider={artistProvider}
          artistId={artistId}
          mode="profile"
        />
      ) : (
        <Home />
      );
    case "artist-releases":
      return artist || (artistProvider && artistId) ? (
        <Artist
          key={`${artistProvider || ""}:${artistId || ""}:${artist || ""}`}
          artist={artist || ""}
          provider={artistProvider}
          artistId={artistId}
          mode="releases"
        />
      ) : (
        <Home />
      );
    case "artist-singles":
      return artist || (artistProvider && artistId) ? (
        <Artist
          key={`${artistProvider || ""}:${artistId || ""}:${artist || ""}`}
          artist={artist || ""}
          provider={artistProvider}
          artistId={artistId}
          mode="singles"
        />
      ) : (
        <Home />
      );
    case "artist-tracks":
      return artist || (artistProvider && artistId) ? (
        <Artist
          key={`${artistProvider || ""}:${artistId || ""}:${artist || ""}`}
          artist={artist || ""}
          provider={artistProvider}
          artistId={artistId}
          mode="tracks"
        />
      ) : (
        <Home />
      );
    case "queue":
      return <Queue />;
    case "favorites":
      return <Favorites />;
    case "downloads":
      return <Downloads />;
    case "local":
      return <LocalTracks />;
    case "recent":
      return <Recent />;
    case "settings":
      return <Home />;
    case "wave":
    case "player":
      return <PlayerPage />;
    case "community":
      return <Community />;
    case "workshop":
      return <Workshop />;
    case "tierlist":
      return <TierList />;
    case "customize":
    case "themes":
      // Сюда не попадаем: navigateTo("customize"/"themes") открывает Настройки → Темы
      return <Home />;
    case "room":
      return <Room />;
    case "user-profile":
      return targetUserId ? <UserProfile key={targetUserId} userId={targetUserId} /> : <Community />;
    default:
      return <Home />;
  }
});

/** Изолированный ambient-фон для PlayerPage: подписка на nowPlaying не триггерит ре-рендер AppContent. */
function PlayerAmbientBackdrop({ hasWallpaper, ambientMode }: { hasWallpaper: boolean; ambientMode?: string }) {
  const { nowPlaying } = usePlaybackState();
  if (hasWallpaper || ambientMode === "off") return null;
  if (ambientMode === "theme") {
    return <div className="app-ambient-backdrop-theme app-ambient-backdrop-fs" />;
  }
  const globalAmbientArt = resolveArtworkUrl(nowPlaying?.artwork_url);
  if (globalAmbientArt) {
    return (
      <div
        className="app-ambient-backdrop app-ambient-backdrop-fs"
        style={{ backgroundImage: safeCssUrl(globalAmbientArt) }}
      />
    );
  }
  return <div className="app-ambient-backdrop-fallback app-ambient-backdrop-fs" />;
}

/** Изолированная панель предпросмотра темы и 3-минутной примерки скина. */
function PreviewFloatingBar() {
  const {
    isPreviewActive,
    previewPreset,
    applyPreview,
    cancelPreview,
    skinTrial,
    stopSkinTrial,
  } = useCustomization();
  const { navigateTo } = useNavigation();
  const { lang } = useSession();
  const [nowMs, setNowMs] = useState(() => Date.now());

  useEffect(() => {
    if (!skinTrial) return;
    setNowMs(Date.now());
    const id = window.setInterval(() => setNowMs(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, [skinTrial]);

  if (skinTrial) {
    const remainingSec = Math.max(0, Math.ceil((skinTrial.expiresAt - nowMs) / 1000));
    const mins = Math.floor(remainingSec / 60);
    const secs = String(remainingSec % 60).padStart(2, "0");
    return (
      <div className="preview-floating-bar">
        <div className="preview-floating-info">
          <span className="preview-pill-eye"><IconSparkles size={15} /></span>
          <span className="preview-pill-text">
            {lang === "ru" ? "Примерка темы: " : "Trying theme: "}
            <strong>{skinTrial.name}</strong>
            {" · "}
            {mins}:{secs}
          </span>
        </div>
        <div className="preview-floating-actions">
          <button
            type="button"
            className="preview-btn-apply"
            onClick={() => openSettingsTab(navigateTo, "account_subscription")}
          >
            {lang === "ru" ? "Оформить Vessel+" : "Get Vessel+"}
          </button>
          <button
            type="button"
            className="preview-btn-back"
            onClick={stopSkinTrial}
          >
            {lang === "ru" ? "Завершить" : "Exit"}
          </button>
        </div>
      </div>
    );
  }

  if (!isPreviewActive) return null;
  return (
    <div className="preview-floating-bar">
      <div className="preview-floating-info">
        <span className="preview-pill-eye"><IconSparkles size={15} /></span>
        <span className="preview-pill-text">
          {lang === "ru" ? "Предпросмотр темы: " : "Previewing theme: "}
          <strong>{previewPreset?.name || "Тема"}</strong>
        </span>
      </div>
      <div className="preview-floating-actions">
        <button
          type="button"
          className="preview-btn-apply"
          onClick={() => {
            applyPreview();
            navigateTo("customize");
          }}
        >
          {lang === "ru" ? "Применить" : "Apply"}
        </button>
        <button
          type="button"
          className="preview-btn-back"
          onClick={() => {
            cancelPreview();
            navigateTo("customize");
          }}
        >
          {lang === "ru" ? "Назад к темам" : "Back to themes"}
        </button>
      </div>
    </div>
  );
}

/** Стоит на месте страницы, пока та рисуется впервые. */
function PageOpening() {
  useLayoutEffect(() => markPageOpening(), []);
  return null;
}

/**
 * Double-rAF stage для переходов страниц: фиксирует стартовую позицию на кадре 0
 * после React-коммита и запускает плавный 60/120fps GPU-переход без выпадения кадров.
 */
function PageTransitionStage({
  direction,
  noTransform,
  children,
}: {
  direction: string;
  noTransform: boolean;
  children: ReactNode;
}) {
  const [entered, setEntered] = useState(() => {
    try {
      return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    } catch {
      return false;
    }
  });

  useEffect(() => {
    if (entered) return;
    let raf2: number | null = null;
    const raf1 = requestAnimationFrame(() => {
      raf2 = requestAnimationFrame(() => {
        setEntered(true);
      });
    });
    return () => {
      cancelAnimationFrame(raf1);
      if (raf2 !== null) cancelAnimationFrame(raf2);
    };
  }, [entered]);

  return (
    <div
      className={`page-stage dir-${direction} ${noTransform ? "no-transform" : ""} ${
        entered ? "is-entered" : "is-entering"
      }`}
    >
      {children}
    </div>
  );
}

/** Настоящий React.lazy для FullscreenPlayer: чанк загружается и монтируется только при fullscreenOpen. */
function FullscreenPlayerHost() {
  const { fullscreenOpen } = useNavigation();
  const [mounted, setMounted] = useState(fullscreenOpen);

  useEffect(() => {
    if (fullscreenOpen) {
      setMounted(true);
    }
  }, [fullscreenOpen]);

  const handleExited = useCallback(() => {
    setMounted(false);
  }, []);

  if (!mounted) return null;

  return (
    <ErrorBoundary>
      <Suspense fallback={<PageOpening />}>
        <FullscreenPlayer onExited={handleExited} />
      </Suspense>
    </ErrorBoundary>
  );
}

/** Изолированный shell-layout: подписан только на структурный layout-слайс (слайдеры цвета/blur/dim не ре-рендерят chrome). */
function AppShellFrame({
  view,
  isPlayerPage,
  showBottomPlayer,
  children,
}: {
  view: string;
  isPlayerPage: boolean;
  showBottomPlayer: boolean;
  children: ReactNode;
}) {
  const layout = useCustomizationLayout();
  const safeWallpaperUrl = resolveArtworkUrl(layout.wallpaperData);
  const hasWallpaper = Boolean(safeWallpaperUrl);
  const isSidebarLeft =
    layout.sidebarPosition !== "right" &&
    layout.sidebarPosition !== "top" &&
    layout.sidebarPosition !== "bottom";
  const isProgressFill = layout.playerStyle === "progress_fill";
  const effectivePlayerHeight = showBottomPlayer ? (isProgressFill ? 66 : 68) : 0;

  useEffect(() => {
    applyLayoutMetrics({
      sidebarWidth: isSidebarLeft ? 58 : 0,
      playerHeight: effectivePlayerHeight,
      safeAreaBottom: showBottomPlayer ? Math.max(180, effectivePlayerHeight + 112) : 24,
    });
  }, [showBottomPlayer, effectivePlayerHeight, isSidebarLeft]);

  return (
    <div
      className={`app-shell view-${view} ${hasWallpaper ? "has-wallpaper" : ""} ${
        layout.isGlass ? "glass-active" : ""
      } ${!showBottomPlayer ? "no-player" : ""}`}
    >
      {safeWallpaperUrl && view !== "auth" && (
        <div
          className="vessel-wallpaper-layer"
          style={{
            backgroundImage: safeCssUrl(safeWallpaperUrl),
            filter: `blur(var(--wp-blur, 14px))`,
            opacity: `calc(1 - var(--wp-dim, 0.45))`,
          }}
        />
      )}
      <div id="vessel-glow-root" className="vessel-glow-root" />
      <ThemeSlot name="app.backdrop" />
      {isPlayerPage && (
        <PlayerAmbientBackdrop
          hasWallpaper={hasWallpaper}
          ambientMode={layout.ambientMode}
        />
      )}
      {children}
    </div>
  );
}

function AppWorkspaceLayout({
  showBottomPlayer,
  contentRef,
  children,
}: {
  showBottomPlayer: boolean;
  contentRef: React.RefObject<HTMLElement>;
  children: ReactNode;
}) {
  const layout = useCustomizationLayout();
  const isSidebarRight = layout.sidebarPosition === "right";
  const isSidebarTop = layout.sidebarPosition === "top";
  const isSidebarBottom = layout.sidebarPosition === "bottom";
  const isSidebarLeft = !isSidebarRight && !isSidebarTop && !isSidebarBottom;
  const isPlayerTop = layout.playerPosition === "top";
  const isIsland = layout.sidebarStyle === "island" || layout.sidebarStyle === "floating";
  const islandSafeClass =
    isIsland && !layout.sidebarAutoHide
      ? isSidebarLeft
        ? "island-safe-left"
        : isSidebarRight
          ? "island-safe-right"
          : isSidebarTop
            ? "island-safe-top"
            : "island-safe-bottom"
      : "";
  const appFlexDirection: "row" | "column" = isSidebarTop || isSidebarBottom ? "column" : "row";

  return (
    <div
      className={`app ${
        isSidebarTop
          ? "sidebar-dock-top"
          : isSidebarBottom
            ? "sidebar-dock-bottom"
            : isSidebarRight
              ? "sidebar-dock-right"
              : "sidebar-dock-left"
      }`}
      style={{ flexDirection: appFlexDirection }}
    >
      <Sidebar />
      <div
        className={`app-main ${islandSafeClass} ${showBottomPlayer && isPlayerTop ? "player-at-top" : ""} ${
          showBottomPlayer && layout.playerPosition === "left" ? "player-at-left" : ""
        } ${showBottomPlayer && layout.playerPosition === "right" ? "player-at-right" : ""}`}
      >
        <main
          ref={contentRef}
          className={`content ${showBottomPlayer && isPlayerTop ? "player-dock-top" : ""} ${
            showBottomPlayer && layout.playerPosition === "left" ? "player-dock-left" : ""
          } ${showBottomPlayer && layout.playerPosition === "right" ? "player-dock-right" : ""} ${
            !showBottomPlayer ? "no-player-bottom" : ""
          }`}
        >
          {children}
        </main>
        {showBottomPlayer && <BottomPlayer />}
      </div>
    </div>
  );
}

/** Сколько ждать, пока страница догрузится до сохранённой высоты. */
const SCROLL_RESTORE_MS = 3000;
const MAX_SAVED_SCROLLS = 200;

/** Помнит скролл каждой записи истории: новая страница открывается сверху, «Назад» — там, где её оставили. */
function useScrollMemory(contentRef: React.RefObject<HTMLElement>, routeKey: string) {
  const savedRef = useRef(new Map<string, number>());

  useLayoutEffect(() => {
    const el = contentRef.current;
    if (!el) return;
    const saved = savedRef.current;
    const target = saved.get(routeKey) ?? 0;
    const startedAt = performance.now();
    let raf = 0;
    let restoring = true;

    const stop = () => {
      restoring = false;
      cancelAnimationFrame(raf);
    };
    // Списки грузятся не сразу: повторяем, пока высоты не хватит
    const step = () => {
      el.scrollTop = target;
      if (Math.abs(el.scrollTop - target) <= 1 || performance.now() - startedAt > SCROLL_RESTORE_MS) {
        stop();
        return;
      }
      raf = requestAnimationFrame(step);
    };
    step();

    const onScroll = () => {
      if (restoring) return;
      saved.delete(routeKey);
      saved.set(routeKey, el.scrollTop);
      if (saved.size > MAX_SAVED_SCROLLS) saved.delete(saved.keys().next().value as string);
    };
    // Alt держат ради Alt+←: его автоповтор восстановлению не мешает
    const onUserInput = (event: Event) => {
      if (event instanceof KeyboardEvent && (event.altKey || event.key === "Alt")) return;
      stop();
    };
    const userEvents = ["wheel", "touchstart", "pointerdown", "keydown"] as const;
    el.addEventListener("scroll", onScroll, { passive: true });
    for (const name of userEvents) window.addEventListener(name, onUserInput, { passive: true });
    return () => {
      stop();
      el.removeEventListener("scroll", onScroll);
      for (const name of userEvents) window.removeEventListener(name, onUserInput);
    };
  }, [contentRef, routeKey]);
}

function AppContent() {
  const {
    view,
    entryId,
    navDirection,
    playlistId,
    artist,
    artistProvider,
    artistId,
    targetUserId,
    navigateTo,
    resetToView,
    isSettingsOpen,
    closeSettings,
    goBack,
    goForward,
  } = useNavigation();
  const isPlaybackActive = useHasActivePlayback();
  const {
    lang,
    accountState,
    serverOffline,
    needsUserSelection,
    refresh,
    resetSessionCaches,
    syncCloudSettings,
  } = useSession();
  const { activeRoom } = useRoom();
  const { playTracks } = usePlaybackState();
  const { showToast } = useToastActions();
  const { entitlements, loading: entitlementsLoading } = useAccountSubscription();
  const [wrappedOpenYear, setWrappedOpenYear] = useState<number | null>(null);
  const [wrappedInviteYear, setWrappedInviteYear] = useState<number | null>(null);
  const [wrappedInviteCover, setWrappedInviteCover] = useState<string | null>(null);
  const [showBetaGratitude, setShowBetaGratitude] = useState(false);
  const [gratitudeGateDone, setGratitudeGateDone] = useState(false);
  const gratitudeWasShownRef = useRef(false);

  const authUserId = accountState?.kind === "authenticated" ? accountState.user_id : null;
  const prevAuthUserIdRef = useRef<string | null>(authUserId);

  useEffect(() => {
    if (prevAuthUserIdRef.current !== authUserId) {
      prevAuthUserIdRef.current = authUserId;
      setShowBetaGratitude(false);
      setGratitudeGateDone(false);
      gratitudeWasShownRef.current = false;
    }
  }, [authUserId]);

  const handleCloseBetaGratitude = useCallback(() => {
    if (authUserId) {
      try {
        localStorage.setItem(`vessel:release-beta-gratitude-v1:${authUserId}`, "1");
      } catch {}
    }
    setShowBetaGratitude(false);
    setGratitudeGateDone(true);
  }, [authUserId]);

  // Открытие Итогов года, предпросмотр окна 30 декабря и письма релиза по глобальным событиям
  useEffect(() => {
    const onOpenWrapped = (ev: Event) => {
      const detail = (ev as CustomEvent<{ year?: number }>).detail;
      setWrappedInviteYear(null);
      setWrappedOpenYear(detail?.year ?? 2026);
    };
    const onOpenWrappedInvite = (ev: Event) => {
      const detail = (ev as CustomEvent<{ year?: number }>).detail;
      const y = detail?.year ?? 2026;
      setWrappedOpenYear(null);
      setWrappedInviteYear(y);
      void api
        .getUserWrapped(y)
        .then((resp) => {
          const raw = resp.top_tracks[0]?.track.artwork_url ?? resp.top_artists[0]?.artwork_url ?? null;
          setWrappedInviteCover(raw ? (resolveArtworkUrl(raw) ?? null) : null);
        })
        .catch(() => {});
    };
    const onOpenReleaseGratitude = () => {
      setShowBetaGratitude(true);
    };
    window.addEventListener("vessel:open-wrapped", onOpenWrapped);
    window.addEventListener("vessel:open-wrapped-invite", onOpenWrappedInvite);
    window.addEventListener("vessel:open-release-gratitude", onOpenReleaseGratitude);
    return () => {
      window.removeEventListener("vessel:open-wrapped", onOpenWrapped);
      window.removeEventListener("vessel:open-wrapped-invite", onOpenWrappedInvite);
      window.removeEventListener("vessel:open-release-gratitude", onOpenReleaseGratitude);
    };
  }, []);

  // Одноразовое благодарственное письмо участникам беты (показывается ПЕРЕД «Итогами 2026»)
  useEffect(() => {
    if (!authUserId || serverOffline || needsUserSelection) return;
    if (gratitudeGateDone || showBetaGratitude) return;
    if (entitlementsLoading && !entitlements) return;

    const previewFlag = (() => {
      try {
        return localStorage.getItem("vessel:gratitude-preview") === "1";
      } catch {
        return false;
      }
    })();
    const seenKey = `vessel:release-beta-gratitude-v1:${authUserId}`;
    const alreadySeen = (() => {
      try {
        return localStorage.getItem(seenKey) === "1";
      } catch {
        return false;
      }
    })();

    if (
      !previewFlag &&
      (alreadySeen || Date.now() > BETA_GRATITUDE_END_MS || !entitlements?.is_paid)
    ) {
      setGratitudeGateDone(true);
      return;
    }

    let cancelled = false;
    const timer = window.setTimeout(() => {
      void api
        .authGetProfile()
        .then((profile) => {
          if (cancelled) return;
          if (!previewFlag && profile.created_at_ms > BETA_RELEASE_CUTOFF_MS) {
            setGratitudeGateDone(true);
            return;
          }
          gratitudeWasShownRef.current = true;
          setShowBetaGratitude(true);
        })
        .catch(() => {
          if (!cancelled) setGratitudeGateDone(true);
        });
    }, 1100);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [
    authUserId,
    serverOffline,
    needsUserSelection,
    gratitudeGateDone,
    showBetaGratitude,
    entitlements,
    entitlementsLoading,
  ]);

  // Автопоказ праздничного окна «Итоги 2026» 1 раз начиная с 30 декабря 2026 — строго после письма релиза
  useEffect(() => {
    if (
      !authUserId ||
      serverOffline ||
      needsUserSelection ||
      !gratitudeGateDone ||
      showBetaGratitude
    ) {
      return;
    }
    const now = Date.now();
    const startMs = Date.parse("2026-12-30T00:00:00");
    const endMs = Date.parse("2027-01-20T23:59:59");
    const previewFlag = (() => {
      try {
        return localStorage.getItem("vessel:wrapped-preview") === "1";
      } catch {
        return false;
      }
    })();
    if (!previewFlag && (now < startMs || now > endMs)) return;
    const seenKey = `vessel:wrapped-2026-release-seen:${authUserId}`;
    try {
      if (!previewFlag && localStorage.getItem(seenKey) === "1") return;
    } catch {}

    let cancelled = false;
    const delayMs = gratitudeWasShownRef.current ? 650 : 2200;
    const timer = window.setTimeout(() => {
      void api
        .getUserWrapped(2026)
        .then((resp) => {
          if (cancelled || !resp.eligible) return;
          const raw = resp.top_tracks[0]?.track.artwork_url ?? resp.top_artists[0]?.artwork_url ?? null;
          setWrappedInviteCover(raw ? (resolveArtworkUrl(raw) ?? null) : null);
          setWrappedInviteYear(2026);
          try {
            localStorage.setItem(seenKey, "1");
          } catch {}
        })
        .catch(() => {});
    }, delayMs);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [authUserId, serverOffline, needsUserSelection, gratitudeGateDone, showBetaGratitude]);

  // Обработка входящих ссылок vessel://track/{provider}/{id} и vessel://room/{code}
  const handleDeepLink = useCallback(
    async (rawUrl: string) => {
      const trimmed = rawUrl.trim();
      if (!trimmed.startsWith("vessel://")) return;
      if (trimmed.startsWith("vessel://track/")) {
        const parts = trimmed
          .slice("vessel://track/".length)
          .split(/[?#]/)[0]
          .split("/")
          .filter(Boolean);
        if (parts.length >= 2) {
          try {
            const track = await api.resolveTrackById(parts[0], parts[1]);
            await playTracks([track], 0, false);
            showToast(
              lang === "ru"
                ? `Включаем: ${track.title}`
                : `Playing: ${track.title}`,
            );
          } catch (err) {
            showToast(
              lang === "ru"
                ? `Не удалось открыть трек по ссылке: ${String(err)}`
                : `Failed to open track link: ${String(err)}`,
              true,
            );
          }
        }
        return;
      }
      if (trimmed.startsWith("vessel://artist/")) {
        const parsed = parseArtistShareUrl(trimmed);
        if (parsed) {
          navigateTo("artist", {
            artist: parsed.name || "",
            provider: parsed.provider,
            artistId: parsed.id,
          });
        }
        return;
      }
      if (trimmed.startsWith("vessel://room/")) {
        const code = trimmed
          .slice("vessel://room/".length)
          .split(/[?#/]/)[0]
          .trim()
          .toUpperCase();
        if (code.length >= 4) {
          try {
            await api.communityRoomJoin({ code });
            navigateTo("room");
          } catch (err) {
            showToast(
              lang === "ru"
                ? `Не удалось войти в комнату ${code}: ${String(err)}`
                : `Failed to join room ${code}: ${String(err)}`,
              true,
            );
          }
        }
      }
    },
    [playTracks, showToast, lang, navigateTo],
  );

  useEffect(() => {
    if (accountState?.kind !== "authenticated" || serverOffline) return;
    void api
      .takePendingDeepLink()
      .then((pending) => {
        if (pending) void handleDeepLink(pending);
      })
      .catch(() => {});
    return subscribeTauriEvent("vessel:deep-link", (url) => {
      if (typeof url === "string") {
        void handleDeepLink(url);
      }
    });
  }, [accountState?.kind, serverOffline, handleDeepLink]);

  useEffect(() => {
    // Сначала закрываем верхний слой (окно, меню, очередь, полноэкранный плеер), страницы под ним не листаем
    const back = () => {
      if (!closeTopLayer()) goBack();
    };
    const forward = () => {
      if (!hasOpenLayer()) goForward();
    };
    const handleMouseUp = (e: MouseEvent) => {
      if (view === "auth") return;
      if (e.button === 3) {
        e.preventDefault();
        e.stopPropagation();
        back();
      } else if (e.button === 4) {
        e.preventDefault();
        e.stopPropagation();
        forward();
      }
    };
    // Alt+← / Alt+→ — как в браузере
    const handleKeyDown = (e: KeyboardEvent) => {
      if (view === "auth" || !e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
      if (e.key === "ArrowLeft") {
        e.preventDefault();
        back();
      } else if (e.key === "ArrowRight") {
        e.preventDefault();
        forward();
      }
    };
    window.addEventListener("mouseup", handleMouseUp);
    window.addEventListener("keydown", handleKeyDown);
    return () => {
      window.removeEventListener("mouseup", handleMouseUp);
      window.removeEventListener("keydown", handleKeyDown);
    };
  }, [goBack, goForward, view]);

  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const lastVerifiedVersionRef = useRef<string | null>(null);
  const lastPushVersionRef = useRef<string | null>(null);
  const lastPushCheckAtRef = useRef<number>(0);
  const updateCheckInFlightRef = useRef(false);
  const lastFallbackUpdateCheckRef = useRef<number>(0);
  const contentRef = useRef<HTMLElement | null>(null);

  // Номер записи истории различает и два внешних альбома: у обоих playlistId === "external"
  const routeKey = `${view}:${entryId}`;
  useScrollMemory(contentRef, routeKey);

  useEffect(() => {
    return onAppEvent("vessel:scroll-content-top", () => {
      const el = contentRef.current;
      if (el) {
        el.scrollTo({ top: 0, behavior: "smooth" });
      }
    });
  }, []);

  useEffect(() => {
    let active = true;
    let pushJitterTimer: number | null = null;

    const runUpdateCheck = () => {
      if (updateCheckInFlightRef.current) return;
      updateCheckInFlightRef.current = true;
      lastFallbackUpdateCheckRef.current = Date.now();
      void checkForUpdates()
        .then((info) => {
          if (!active || !info) return;
          if (info.latestVersion) {
            lastVerifiedVersionRef.current = info.latestVersion;
          }
          setUpdateInfo(info);
        })
        .finally(() => {
          updateCheckInFlightRef.current = false;
        });
    };

    runUpdateCheck();

    const unlistenPush = subscribeTauriEvent("vessel:app-update-available", (incomingVersion) => {
      if (!active || !incomingVersion) return;
      if (compareVersions(incomingVersion, APP_CURRENT_VERSION) <= 0) return;
      if (lastVerifiedVersionRef.current === incomingVersion) return;

      const now = Date.now();
      // Защита от Reconnect Storm для одной и той же версии (для нового релиза срабатываем сразу с лёгким jitter)
      if (
        lastPushVersionRef.current === incomingVersion &&
        now - lastPushCheckAtRef.current < 5 * 60_000
      ) {
        return;
      }

      lastPushVersionRef.current = incomingVersion;
      lastPushCheckAtRef.current = now;
      if (pushJitterTimer !== null) {
        window.clearTimeout(pushJitterTimer);
      }
      // Распределяем запросы клиентов в окно 1–8 сек, чтобы исключить Thundering Herd по GitHub API
      const jitterMs = 1_000 + Math.floor(Math.random() * 7_000);
      pushJitterTimer = window.setTimeout(() => {
        pushJitterTimer = null;
        if (active) runUpdateCheck();
      }, jitterMs);
    });

    const unlistenReconnect = subscribeTauriEvent("server-reconnected", () => {
      if (!active) return;
      if (Date.now() - lastFallbackUpdateCheckRef.current < 10 * 60_000) return;
      runUpdateCheck();
    });

    const fallbackInterval = window.setInterval(() => {
      if (!active || document.visibilityState !== "visible") return;
      runUpdateCheck();
    }, 30 * 60_000);

    return () => {
      active = false;
      if (pushJitterTimer !== null) {
        window.clearTimeout(pushJitterTimer);
      }
      unlistenPush();
      unlistenReconnect();
      window.clearInterval(fallbackInterval);
    };
  }, []);

  const isInsideRoom = view === "room" && Boolean(activeRoom);
  const isPlayerPage = view === "player" || view === "wave";
  const showBottomPlayer = !isPlayerPage && !isInsideRoom && isPlaybackActive;

  // Предзагружаем основные чанки (PlayerPage, FullscreenPlayer, Search, Library, Artist, Playlist)
  // и прогреваем CSS-переменные текста в idle, чтобы самое первое открытие Плеера и страниц
  // шло мгновенно без парсинга бандлов и пересчёта стилей на :root.
  useEffect(() => {
    const warmCoreChunks = () => {
      try {
        applyLyricsTypography(loadLyricsTypography());
      } catch {}
      void loadPlayerPage().catch(() => {});
      void loadFullscreenPlayer().catch(() => {});
      void loadSearch().catch(() => {});
      void loadLibrary().catch(() => {});
      void loadArtist().catch(() => {});
      void loadPlaylistDetail().catch(() => {});
    };
    const w = window as Window & {
      requestIdleCallback?: (cb: () => void, opts?: { timeout: number }) => number;
      cancelIdleCallback?: (id: number) => void;
    };
    if (typeof w.requestIdleCallback === "function") {
      const id = w.requestIdleCallback(warmCoreChunks, { timeout: 2000 });
      return () => w.cancelIdleCallback?.(id);
    }
    const timer = window.setTimeout(warmCoreChunks, 700);
    return () => window.clearTimeout(timer);
  }, []);

  return (
    <AppShellFrame
      view={view}
      isPlayerPage={isPlayerPage}
      showBottomPlayer={showBottomPlayer}
    >
      <Titlebar
        hasUpdate={Boolean(updateInfo?.hasUpdate)}
      />
      <PreviewFloatingBar />
      <EntitlementGuard />
      {view === "auth" ? (
        <Suspense fallback={null}>
          <AuthPage
            onSuccess={(_hasLocalData, isRegister) => {
              resetSessionCaches("login");
              void refresh().then(() => syncCloudSettings(true));
              showToast(isRegister ? "Аккаунт успешно создан" : "Вход выполнен успешно");
              resetToView("home");
            }}
          />
        </Suspense>
      ) : (
        <AppWorkspaceLayout showBottomPlayer={showBottomPlayer} contentRef={contentRef}>
          {Boolean(serverOffline && accountState?.kind === "authenticated") && (
            <div className="server-offline-banner" role="status" aria-live="polite">
              <div className="server-offline-banner-left">
                <div className="server-offline-banner-icon" aria-hidden="true">
                  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                    <path d="M22.61 16.95A5 5 0 0 0 18 10h-1.26a8 8 0 0 0-7.05-6M5 5a8 8 0 0 0 4 15h9a5 5 0 0 0 1.7-.3" />
                    <line x1="1" y1="1" x2="23" y2="23" />
                  </svg>
                </div>
                <div className="server-offline-banner-copy">
                  <span className="server-offline-banner-title">
                    {lang === "ru"
                      ? "Нет связи с сервером — офлайн-режим"
                      : "Server unavailable — offline mode"}
                  </span>
                  <span className="server-offline-banner-sub">
                    {lang === "ru"
                      ? "Доступны кэшированные и локальные треки. Повторная проверка идёт автоматически."
                      : "Cached and local tracks remain playable. Reconnecting automatically."}
                  </span>
                </div>
              </div>
              <div className="server-offline-banner-actions">
                {view !== "downloads" && (
                  <button
                    type="button"
                    className="server-offline-banner-btn"
                    onClick={() => navigateTo("downloads")}
                  >
                    {lang === "ru" ? "Загрузки" : "Downloads"}
                  </button>
                )}
                {view !== "local" && (
                  <button
                    type="button"
                    className="server-offline-banner-btn"
                    onClick={() => navigateTo("local")}
                  >
                    {lang === "ru" ? "Локальные" : "Local files"}
                  </button>
                )}
              </div>
            </div>
          )}
          <ErrorBoundary key={view}>
            <Suspense fallback={<PageOpening />}>
              <PageTransitionStage
                key={routeKey}
                direction={navDirection}
                noTransform={view === "room" || view === "user-profile"}
              >
                <MainPageView
                  view={view}
                  playlistId={playlistId}
                  artist={artist}
                  artistProvider={artistProvider}
                  artistId={artistId}
                  targetUserId={targetUserId}
                />
              </PageTransitionStage>
            </Suspense>
          </ErrorBoundary>
        </AppWorkspaceLayout>
      )}
      <FullscreenPlayerHost />
      <Hotkeys />
      <TrackContextMenuHost />
      <VesselTooltipHost />
      {isSettingsOpen && (
        <ErrorBoundary>
          <Suspense fallback={<PageOpening />}>
            <Settings onClose={closeSettings} />
          </Suspense>
        </ErrorBoundary>
      )}
      <QueueDrawer />
          {needsUserSelection && (
            <ErrorBoundary>
              <Suspense fallback={null}>
                <UserSelector />
              </Suspense>
            </ErrorBoundary>
          )}
          {Boolean(updateInfo?.hasUpdate) && (
            <ErrorBoundary>
              <Suspense fallback={null}>
                <UpdateModal
                  isOpen={Boolean(updateInfo?.hasUpdate)}
                  updateInfo={updateInfo}
                />
              </Suspense>
            </ErrorBoundary>
          )}
          {showBetaGratitude && (
            <ErrorBoundary>
              <Suspense fallback={null}>
                <ReleaseGratitudeModal
                  planCode={entitlements?.plan_code}
                  onClose={handleCloseBetaGratitude}
                />
              </Suspense>
            </ErrorBoundary>
          )}
          {!showBetaGratitude && wrappedInviteYear !== null && wrappedOpenYear === null && (
            <ErrorBoundary>
              <Suspense fallback={null}>
                <WrappedInviteModal
                  year={wrappedInviteYear}
                  coverUrl={wrappedInviteCover}
                  onDismiss={() => setWrappedInviteYear(null)}
                  onOpenWrapped={() => {
                    const y = wrappedInviteYear;
                    setWrappedInviteYear(null);
                    setWrappedOpenYear(y);
                  }}
                />
              </Suspense>
            </ErrorBoundary>
          )}
          {wrappedOpenYear !== null && (
            <ErrorBoundary>
              <Suspense fallback={null}>
                <WrappedModal
                  year={wrappedOpenYear}
                  onClose={() => setWrappedOpenYear(null)}
                />
              </Suspense>
            </ErrorBoundary>
          )}
      <AppToasts showBottomPlayer={showBottomPlayer} />
    </AppShellFrame>
  );
}

export default function App() {
  return (
    <ErrorBoundary>
      <QueryClientProvider client={vesselQueryClient}>
        <AppProvider>
          <PlaybackProgressProvider>
            <CustomizationProvider>
              <AppContent />
            </CustomizationProvider>
          </PlaybackProgressProvider>
        </AppProvider>
      </QueryClientProvider>
    </ErrorBoundary>
  );
}
