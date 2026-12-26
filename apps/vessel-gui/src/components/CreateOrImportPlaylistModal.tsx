import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { subscribeTauriEvent } from "../api/events";
import { useNavigation, useSession, useToastActions } from "../store";
import * as api from "../api/commands";
import { t } from "../i18n";
import { SlidingSegmentedControl } from "./playlist-modal/SlidingSegmentedControl";
import { CreateScratchTab } from "./playlist-modal/CreateScratchTab";
import { ImportUrlTab } from "./playlist-modal/ImportUrlTab";
import {
  ImportLikesTab,
  type LikesProvider,
  type LikesTarget,
} from "./playlist-modal/ImportLikesTab";

interface CreateOrImportPlaylistModalProps {
  isOpen: boolean;
  onClose: () => void;
  onSuccess?: (playlistId?: string) => void;
}

type TabType = "scratch" | "import";
type ImportMode = "url" | "likes";

export function CreateOrImportPlaylistModal({
  isOpen,
  onClose,
  onSuccess,
}: CreateOrImportPlaylistModalProps) {
  const { lang, providers, refresh } = useSession();
  const { showToast } = useToastActions();
  const { navigateTo } = useNavigation();

  const [activeTab, setActiveTab] = useState<TabType>("scratch");
  const [title, setTitle] = useState("");
  const [showDesc, setShowDesc] = useState(false);
  const [description, setDescription] = useState("");
  const [creating, setCreating] = useState(false);
  const [isPublic, setIsPublic] = useState(false);

  const [importMode, setImportMode] = useState<ImportMode>("url");
  const [importUrl, setImportUrl] = useState("");
  const [importing, setImporting] = useState(false);

  const [likesProvider, setLikesProvider] = useState<LikesProvider>("spotify");
  const [likesTarget, setLikesTarget] = useState<LikesTarget>("favorites");
  const [likesPlaylistTitle, setLikesPlaylistTitle] = useState("");
  const [likesProfileUrl, setLikesProfileUrl] = useState("");
  const [spotifyAuthOpen, setSpotifyAuthOpen] = useState(false);
  const [likesProgress, setLikesProgress] = useState<{ loaded: number; synced: number } | null>(null);

  const spotifyConnected = Boolean(
    providers.find((p) => p.kind === "spotify")?.has_credentials,
  );

  useEffect(() => {
    if (!isOpen || !spotifyAuthOpen) return;
    let cancelled = false;
    const unlisten = subscribeTauriEvent("vessel:auth-window-closed", (provider) => {
      if (provider === "spotify") setSpotifyAuthOpen(false);
    });
    void api
      .spotifyLoginWindowOpen()
      .then((stillOpen) => {
        if (!cancelled && !stillOpen) setSpotifyAuthOpen(false);
      })
      .catch(() => {
        if (!cancelled) setSpotifyAuthOpen(false);
      });
    return () => {
      cancelled = true;
      unlisten();
    };
  }, [isOpen, spotifyAuthOpen]);

  useEffect(() => {
    if (!isOpen || !importing) {
      setLikesProgress(null);
      return;
    }
    return subscribeTauriEvent("likes-import-progress", (payload) => {
      if (payload.done) {
        setLikesProgress(null);
      } else {
        setLikesProgress({ loaded: payload.loaded, synced: payload.synced });
      }
    });
  }, [isOpen, importing]);

  useEffect(() => {
    if (!isOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [isOpen, onClose]);

  if (!isOpen) return null;

  const handleCreate = async () => {
    const trimmed = title.trim();
    if (!trimmed || creating) return;
    setCreating(true);
    try {
      const pl = await api.createPlaylist(trimmed, isPublic);
      const trimmedDesc = description.trim();
      if (trimmedDesc) {
        await api.setPlaylistDescription(pl.id, trimmedDesc).catch(() => {});
      }
      setTitle("");
      setDescription("");
      setIsPublic(false);
      showToast(`${t(lang, "common.created")} ${trimmed}`);
      onClose();
      if (onSuccess) onSuccess(pl.id);
      else navigateTo("playlist", { playlistId: pl.id });
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setCreating(false);
    }
  };

  const handleImportUrl = async () => {
    const trimmed = importUrl.trim();
    if (!trimmed) return;
    setImporting(true);
    try {
      const pl = await api.importPlaylistUrl(trimmed);
      showToast(
        `${t(lang, "common.imported")} ${pl.title} (${pl.tracks.length} ${t(lang, "playlists.tracks")})`,
      );
      onClose();
      if (onSuccess) onSuccess(pl.id);
      else navigateTo("playlist", { playlistId: pl.id });
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setImporting(false);
    }
  };

  const handleImportLikes = async () => {
    const scHasCredentials = providers.find((p) => p.kind === "soundcloud")?.has_credentials;
    if (likesProvider === "soundcloud" && !likesProfileUrl.trim() && !scHasCredentials) {
      showToast(t(lang, "playlists.likesProfileHint"), true);
      return;
    }
    if (likesProvider === "vk_music" && !likesProfileUrl.trim()) {
      showToast(
        lang === "ru"
          ? "Введите ваш юзернейм или ссылку на профиль ВКонтакте (например, durov)"
          : "Enter your VK username or profile URL (e.g. durov)",
        true,
      );
      return;
    }
    setImporting(true);
    try {
      const likesProviderLabel =
        likesProvider === "deezer"
          ? "Deezer"
          : likesProvider === "spotify"
            ? "Spotify"
            : likesProvider === "vk_music"
              ? "VK Музыка"
              : "SoundCloud";
      const titleTarget =
        likesTarget === "playlist"
          ? likesPlaylistTitle.trim() || `Лайки ${likesProviderLabel}`
          : undefined;
      const profileArg =
        (likesProvider === "soundcloud" || likesProvider === "vk_music") &&
        likesProfileUrl.trim()
          ? likesProfileUrl.trim()
          : null;
      const count = await api.importLikes(likesProvider, likesTarget, profileArg, titleTarget);
      await refresh().catch(() => {});
      showToast(`${t(lang, "playlists.likesImported")} ${count}`);
      onClose();
      if (likesTarget === "favorites") navigateTo("favorites");
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setImporting(false);
    }
  };

  const handleSpotifyLogin = async () => {
    try {
      setSpotifyAuthOpen(true);
      await api.spotifyBrowserLogin();
    } catch (err) {
      setSpotifyAuthOpen(false);
      showToast(String(err), true);
    }
  };

  return createPortal(
    <div
      className="ov show create-import-playlist-backdrop"
      style={{
        position: "fixed",
        inset: 0,
        zIndex: "var(--z-dialog)",
        background: "rgba(0, 0, 0, 0.72)",
        backdropFilter: "blur(12px)",
        WebkitBackdropFilter: "blur(12px)",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        padding: "20px",
        boxSizing: "border-box",
      }}
      onMouseDown={onClose}
    >
      <div
        className="create-import-playlist-card"
        style={{
          width: "440px",
          maxWidth: "92vw",
          background: "var(--card-bg)",
          border: "1px solid var(--border)",
          borderRadius: "16px",
          boxShadow: "0 24px 64px rgba(0, 0, 0, 0.75)",
          padding: "24px",
          display: "flex",
          flexDirection: "column",
          gap: "18px",
          color: "var(--text)",
          boxSizing: "border-box",
        }}
        onMouseDown={(e) => e.stopPropagation()}
      >
        <div style={{ display: "flex", flexDirection: "column", gap: "4px" }}>
          <h2 style={{ margin: 0, fontSize: "19px", fontWeight: 700, letterSpacing: "-0.01em" }}>
            {activeTab === "scratch"
              ? lang === "ru"
                ? "Новый плейлист"
                : "New playlist"
              : lang === "ru"
                ? "Импорт"
                : "Import"}
          </h2>
          <span style={{ fontSize: "13px", color: "var(--text2)" }}>
            {activeTab === "scratch"
              ? lang === "ru"
                ? "Создать новый пустой плейлист"
                : "Create a new empty playlist"
              : lang === "ru"
                ? "Импортировать по ссылке или перенести лайки"
                : "Import via link or transfer your likes"}
          </span>
        </div>

        <SlidingSegmentedControl
          visible={isOpen}
          value={activeTab}
          onChange={setActiveTab}
          options={[
            { key: "scratch", label: lang === "ru" ? "С нуля" : "From scratch" },
            { key: "import", label: lang === "ru" ? "Импорт" : "Import" },
          ]}
        />

        {activeTab === "scratch" ? (
          <CreateScratchTab
            lang={lang}
            title={title}
            onTitleChange={setTitle}
            showDesc={showDesc}
            onShowDesc={() => setShowDesc(true)}
            description={description}
            onDescriptionChange={setDescription}
            isPublic={isPublic}
            onPublicChange={setIsPublic}
            creating={creating}
            onCreate={() => void handleCreate()}
            onClose={onClose}
          />
        ) : (
          <div className="modal-tab-content-anim" style={{ display: "flex", flexDirection: "column", gap: "14px" }}>
            <SlidingSegmentedControl
              visible={isOpen && activeTab === "import"}
              size="sm"
              value={importMode}
              onChange={setImportMode}
              options={[
                { key: "url", label: lang === "ru" ? "По ссылке" : "By URL" },
                { key: "likes", label: lang === "ru" ? "Перенос лайков" : "Transfer likes" },
              ]}
            />

            {importMode === "url" ? (
              <ImportUrlTab
                lang={lang}
                importUrl={importUrl}
                onImportUrlChange={setImportUrl}
                importing={importing}
                onImport={() => void handleImportUrl()}
                onClose={onClose}
              />
            ) : (
              <ImportLikesTab
                lang={lang}
                visible={isOpen && activeTab === "import" && importMode === "likes"}
                likesProvider={likesProvider}
                onLikesProviderChange={setLikesProvider}
                likesTarget={likesTarget}
                onLikesTargetChange={setLikesTarget}
                likesPlaylistTitle={likesPlaylistTitle}
                onLikesPlaylistTitleChange={setLikesPlaylistTitle}
                likesProfileUrl={likesProfileUrl}
                onLikesProfileUrlChange={setLikesProfileUrl}
                spotifyConnected={spotifyConnected}
                spotifyAuthOpen={spotifyAuthOpen}
                onSpotifyLogin={() => void handleSpotifyLogin()}
                importing={importing}
                importProgress={likesProgress}
                onImport={() => void handleImportLikes()}
                onClose={onClose}
              />
            )}
          </div>
        )}
      </div>
    </div>,
    document.body,
  );
}
