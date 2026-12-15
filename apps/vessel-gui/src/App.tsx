import { Component, ErrorInfo, ReactNode, useEffect, useRef, useState } from "react";
import { Hotkeys } from "./hotkeys/Hotkeys";
import { AppProvider, PlaybackProgressProvider, useApp } from "./store";
import { UpdateModal } from "./components/UpdateModal";
import { checkForUpdates, UpdateInfo } from "./services/updater";
import { Sidebar } from "./components/Sidebar";
import { BottomPlayer } from "./components/BottomPlayer";
import { Home } from "./pages/Home";
import { Search } from "./pages/Search";
import { Library } from "./pages/Library";
import { PlaylistDetail } from "./pages/Playlist";
import { Queue } from "./pages/Queue";
import { Favorites } from "./pages/Favorites";
import { Downloads } from "./pages/Downloads";
import { LocalTracks } from "./pages/LocalTracks";
import { Recent } from "./pages/Recent";
import { Settings } from "./pages/Settings";
import { Artist } from "./pages/Artist";
import { PlayerPage } from "./pages/PlayerPage";
import { Community } from "./pages/Community";
import { Themes } from "./pages/Themes";
import { Workshop } from "./pages/Workshop";
import { Room } from "./pages/Room";
import { UserProfile } from "./pages/UserProfile";
import { UserSelector } from "./components/UserSelector";
import { FullscreenPlayer } from "./components/FullscreenPlayer";
import { Titlebar } from "./components/Titlebar";
import { QueueDrawer } from "./components/QueueDrawer";
import {
  CustomizationProvider,
  useCustomization,
} from "./customization";
import { IconSparkles } from "./components/Icons";
import { resolveArtworkUrl, safeCssUrl } from "./lib/utils";
import { AuthPage } from "./pages/AuthPage";
import { MigrationModal } from "./components/MigrationModal";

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
          backgroundColor: "#121214",
          color: "#ffffff",
          padding: "24px",
          fontFamily: "system-ui, -apple-system, sans-serif",
          textAlign: "center"
        }}>
          <h2 style={{ marginBottom: "12px", color: "#f87171" }}>Ошибка интерфейса Vessel</h2>
          <pre style={{
            background: "#1c1c20",
            padding: "16px",
            borderRadius: "8px",
            maxWidth: "600px",
            overflowX: "auto",
            marginBottom: "20px",
            fontSize: "13px",
            color: "#e2e8f0"
          }}>
            {this.state.error?.message || "Unknown error"}
          </pre>
          <div style={{ display: "flex", gap: "12px" }}>
            <button
              onClick={() => {
                localStorage.removeItem("vessel_customization_v2");
                localStorage.removeItem("vessel_customization_v1");
                window.location.reload();
              }}
              style={{
                padding: "8px 16px",
                background: "#3b82f6",
                color: "#fff",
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
                background: "#27272a",
                color: "#fff",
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


function AppContent() {
  const {
    state,
    view,
    playlistId,
    artist,
    artistProvider,
    artistId,
    targetUserId,
    toast,
    toastError,
    toastAction,
    dismissToast,
    cacheProgress,
    lang,
    navigateTo,
    isSettingsOpen,
    closeSettings,
    showToast,
    isMigrationModalOpen,
    setIsMigrationModalOpen,
    refresh,
    resetSessionCaches,
    syncCloudSettings,
    goBack,
    goForward,
    activeRoom,
  } = useApp();

  useEffect(() => {
    const handleMouseUp = (e: MouseEvent) => {
      if (view === "auth") return;
      if (e.button === 3) {
        e.preventDefault();
        e.stopPropagation();
        goBack();
      } else if (e.button === 4) {
        e.preventDefault();
        e.stopPropagation();
        goForward();
      }
    };
    window.addEventListener("mouseup", handleMouseUp);
    return () => window.removeEventListener("mouseup", handleMouseUp);
  }, [goBack, goForward, view]);

  const {
    config,
    isPreviewActive,
    previewPreset,
    applyPreview,
    cancelPreview,
  } = useCustomization();

  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [isUpdateModalOpen, setIsUpdateModalOpen] = useState(false);
  const contentRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    const el = contentRef.current;
    if (el) {
      el.scrollTop = 0;
    }
  }, [view, playlistId, artist, artistId, targetUserId]);

  useEffect(() => {
    const handleScrollTop = () => {
      const el = contentRef.current;
      if (el) {
        el.scrollTo({ top: 0, behavior: "smooth" });
      }
    };
    window.addEventListener("vessel:scroll-content-top", handleScrollTop);
    return () => window.removeEventListener("vessel:scroll-content-top", handleScrollTop);
  }, []);

  useEffect(() => {
    let active = true;
    void checkForUpdates().then((info) => {
      if (active && info) {
        setUpdateInfo(info);
        if (info.hasUpdate) {
          setIsUpdateModalOpen(true);
        }
      }
    });
    return () => {
      active = false;
    };
  }, []);

  const renderPage = () => {
    switch (view) {
      case "home":
        return <Home />;
      case "search":
        return <Search />;
      case "library":
        return <Library />;
      case "playlists":
        return <Library />;
      case "playlist":
        return playlistId ? <PlaylistDetail playlistId={playlistId} /> : <Library />;
      case "artist":
        return artist ? (
          <Artist
            key={`${artistProvider || ""}:${artistId || ""}:${artist}`}
            artist={artist}
            provider={artistProvider}
            artistId={artistId}
            mode="profile"
          />
        ) : (
          <Home />
        );
      case "artist-releases":
        return artist ? (
          <Artist
            key={`${artistProvider || ""}:${artistId || ""}:${artist}`}
            artist={artist}
            provider={artistProvider}
            artistId={artistId}
            mode="releases"
          />
        ) : (
          <Home />
        );
      case "artist-singles":
        return artist ? (
          <Artist
            key={`${artistProvider || ""}:${artistId || ""}:${artist}`}
            artist={artist}
            provider={artistProvider}
            artistId={artistId}
            mode="singles"
          />
        ) : (
          <Home />
        );
      case "artist-tracks":
        return artist ? (
          <Artist
            key={`${artistProvider || ""}:${artistId || ""}:${artist}`}
            artist={artist}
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
        return <PlayerPage />;
      case "player":
        return <PlayerPage />;
      case "community":
        return <Community />;
      case "workshop":
        return <Workshop />;
      case "themes":
        return <Themes />;
      case "room":
        return <Room />;
      case "user-profile":
        return targetUserId ? <UserProfile key={targetUserId} userId={targetUserId} /> : <Community />;
      default:
        return <Home />;
    }
  };

  const safeWallpaperUrl = resolveArtworkUrl(config.theme?.wallpaperData);
  const hasWallpaper = Boolean(safeWallpaperUrl);
  const isGlass = Boolean(config.theme?.glassMode) || (config.theme?.glassOpacity ?? 1) < 0.98 || ((config.theme?.windowOpacity ?? 100) < 100);
  const isSidebarRight = config.sidebar?.position === "right";
  const isSidebarTop = config.sidebar?.position === "top";
  const isSidebarBottom = config.sidebar?.position === "bottom";
  const isSidebarLeft = !isSidebarRight && !isSidebarTop && !isSidebarBottom;
  const isPlayerTop = config.player?.position === "top";
  const isPlaybackActive = Boolean(state?.now_playing);
  const isInsideRoom = view === "room" && Boolean(activeRoom);
  const isPlayerPage = view === "player" || view === "wave";
  const showBottomPlayer = !isPlayerPage && !isInsideRoom && isPlaybackActive;
  const isProgressFill = config.player?.style === "progress_fill";
  const effectivePlayerHeight = showBottomPlayer ? (isProgressFill ? 66 : 68) : 0;

  useEffect(() => {
    if (typeof document === "undefined") return;
    const root = document.documentElement;
    root.style.setProperty("--sidebar-width", isSidebarLeft ? "58px" : "0px");
    root.style.setProperty("--player-height", `${effectivePlayerHeight}px`);
    if (!showBottomPlayer) {
      root.style.setProperty("--safe-area-bottom", "24px");
    } else {
      root.style.setProperty("--safe-area-bottom", `${Math.max(180, effectivePlayerHeight + 112)}px`);
    }
  }, [showBottomPlayer, effectivePlayerHeight, isSidebarLeft]);

  const isIsland = config.sidebar?.style === "island" || config.sidebar?.style === "floating";
  const autoHide = Boolean(config.sidebar?.autoHide);
  const islandSafeClass = (isIsland && !autoHide)
    ? isSidebarLeft
      ? "island-safe-left"
      : isSidebarRight
      ? "island-safe-right"
      : isSidebarTop
      ? ""
      : "island-safe-bottom"
    : "";

  const globalAmbientArt = resolveArtworkUrl(state?.now_playing?.artwork_url);

  const appFlexDirection = (isSidebarTop || isSidebarBottom) ? "column" : "row";

  return (
    <div
      className={`app-shell view-${view} ${hasWallpaper ? "has-wallpaper" : ""} ${
        isGlass ? "glass-active" : ""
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
      {/* Root Ambient Glow Layer: Portaled from active page */}
      <div id="vessel-glow-root" className="vessel-glow-root" />
      {/* Seamless Ambient Backdrop (fullscreen player only, disabled when custom wallpaper is set) */}
      {!hasWallpaper && config.theme?.ambientMode !== "off" && isPlayerPage && (
        config.theme?.ambientMode === "theme" ? (
          <div className="app-ambient-backdrop-theme app-ambient-backdrop-fs" />
        ) : globalAmbientArt ? (
          <div
            className="app-ambient-backdrop app-ambient-backdrop-fs"
            style={{ backgroundImage: safeCssUrl(globalAmbientArt) }}
          />
        ) : (
          <div className="app-ambient-backdrop-fallback app-ambient-backdrop-fs" />
        )
      )}
      <Titlebar
        hasUpdate={Boolean(updateInfo?.hasUpdate)}
        onOpenUpdate={() => setIsUpdateModalOpen(true)}
      />
      {isPreviewActive && (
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
                navigateTo("themes");
              }}
            >
              {lang === "ru" ? "Применить" : "Apply"}
            </button>
            <button
              type="button"
              className="preview-btn-back"
              onClick={() => {
                cancelPreview();
                navigateTo("themes");
              }}
            >
              {lang === "ru" ? "Назад к темам" : "Back to themes"}
            </button>
          </div>
        </div>
      )}
      {view === "auth" ? (
        <AuthPage
          onSuccess={(hasLocalData, isRegister) => {
            resetSessionCaches("login");
            void refresh().then(() => syncCloudSettings());
            if (hasLocalData) {
              setIsMigrationModalOpen(true);
            } else {
              showToast(isRegister ? "Аккаунт успешно создан" : "Вход выполнен успешно");
            }
            navigateTo("home");
          }}
        />
      ) : (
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
          style={{
            flexDirection: appFlexDirection,
          }}
        >
          <Sidebar />
          <div
            className={`app-main ${islandSafeClass} ${showBottomPlayer && isPlayerTop ? "player-at-top" : ""} ${
              showBottomPlayer && config.player?.position === "left" ? "player-at-left" : ""
            } ${showBottomPlayer && config.player?.position === "right" ? "player-at-right" : ""}`}
          >
            <main
              ref={contentRef}
              className={`content ${showBottomPlayer && isPlayerTop ? "player-dock-top" : ""} ${
                showBottomPlayer && config.player?.position === "left" ? "player-dock-left" : ""
              } ${showBottomPlayer && config.player?.position === "right" ? "player-dock-right" : ""} ${
                !showBottomPlayer ? "no-player-bottom" : ""
              }`}
            >
              {Boolean(state?.server_offline && state?.account_state?.kind === "authenticated") && (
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
              {renderPage()}
            </main>
            {showBottomPlayer && <BottomPlayer />}
          </div>
        </div>
      )}
      <FullscreenPlayer />
      <Hotkeys />
      {isSettingsOpen && <Settings onClose={closeSettings} />}
      <QueueDrawer />
      {state?.needs_user_selection && <UserSelector />}
      <MigrationModal
        isOpen={isMigrationModalOpen}
        onClose={() => {
          setIsMigrationModalOpen(false);
          void refresh();
        }}
        onSuccess={() => {
          setIsMigrationModalOpen(false);
          void refresh();
          showToast("Данные успешно перенесены в облако");
        }}
      />
      <UpdateModal
        isOpen={isUpdateModalOpen}
        updateInfo={updateInfo}
        onClose={() => setIsUpdateModalOpen(false)}
      />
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
    </div>
  );
}

export default function App() {
  return (
    <ErrorBoundary>
      <AppProvider>
        <PlaybackProgressProvider>
          <CustomizationProvider>
            <AppContent />
          </CustomizationProvider>
        </PlaybackProgressProvider>
      </AppProvider>
    </ErrorBoundary>
  );
}