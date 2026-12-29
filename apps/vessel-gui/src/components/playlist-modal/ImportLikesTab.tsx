import type { Lang } from "../../i18n";
import { PlatformIcon } from "../PlatformIcon";
import { SlidingSegmentedControl } from "./SlidingSegmentedControl";

export type LikesProvider = "deezer" | "spotify" | "soundcloud" | "vk_music";
export type LikesTarget = "favorites" | "playlist";

interface ImportLikesTabProps {
  lang: Lang;
  visible: boolean;
  likesProvider: LikesProvider;
  onLikesProviderChange: (p: LikesProvider) => void;
  likesTarget: LikesTarget;
  onLikesTargetChange: (t: LikesTarget) => void;
  likesPlaylistTitle: string;
  onLikesPlaylistTitleChange: (val: string) => void;
  likesProfileUrl: string;
  onLikesProfileUrlChange: (val: string) => void;
  spotifyConnected: boolean;
  spotifyAuthOpen: boolean;
  onSpotifyLogin: () => void;
  importing: boolean;
  importProgress?: { loaded: number; synced: number } | null;
  onImport: () => void;
  onClose: () => void;
}

const PROVIDER_OPTIONS: ReadonlyArray<{ key: LikesProvider; label: string }> = [
  { key: "spotify", label: "Spotify" },
  { key: "deezer", label: "Deezer" },
  { key: "soundcloud", label: "SoundCloud" },
  { key: "vk_music", label: "VK" },
];

export function ImportLikesTab({
  lang,
  visible,
  likesProvider,
  onLikesProviderChange,
  likesTarget,
  onLikesTargetChange,
  likesPlaylistTitle,
  onLikesPlaylistTitleChange,
  likesProfileUrl,
  onLikesProfileUrlChange,
  spotifyConnected,
  spotifyAuthOpen,
  onSpotifyLogin,
  importing,
  importProgress,
  onImport,
  onClose,
}: ImportLikesTabProps) {
  const providerDisplay =
    likesProvider === "deezer"
      ? "Deezer"
      : likesProvider === "spotify"
        ? "Spotify"
        : likesProvider === "vk_music"
          ? "VK Музыка"
          : "SoundCloud";

  return (
    <div className="modal-tab-content-anim" style={{ display: "flex", flexDirection: "column", gap: "12px" }}>
      <div style={{ fontSize: "12px", color: "var(--text2)", fontWeight: 500 }}>
        {lang === "ru" ? "Выберите сервис:" : "Select service:"}
      </div>

      <SlidingSegmentedControl
        visible={visible}
        size="provider"
        value={likesProvider}
        onChange={onLikesProviderChange}
        options={PROVIDER_OPTIONS.map((prov) => ({
          key: prov.key,
          label: (
            <>
              <PlatformIcon kind={prov.key} size={15} />
              <span>{prov.label}</span>
            </>
          ),
        }))}
      />

      {likesProvider === "spotify" && !spotifyConnected && (
        <div className="plm-info-card">
          <span style={{ fontSize: "12.5px", color: "var(--text2)" }}>
            {lang === "ru"
              ? "Войдите в аккаунт Spotify, чтобы перенести лайки"
              : "Sign in to Spotify to transfer your liked tracks"}
          </span>
          <button
            type="button"
            className="plm-spotify-btn"
            onClick={onSpotifyLogin}
            disabled={spotifyAuthOpen}
          >
            {spotifyAuthOpen
              ? lang === "ru"
                ? "Ожидание входа..."
                : "Signing in..."
              : lang === "ru"
                ? "Войти в Spotify"
                : "Sign in to Spotify"}
          </button>
        </div>
      )}

      {likesProvider === "soundcloud" && (
        <div className="plm-field-box plm-field-compact">
          <input
            type="text"
            className="plm-input"
            value={likesProfileUrl}
            onChange={(e) => onLikesProfileUrlChange(e.target.value)}
            placeholder="https://soundcloud.com/username (если не авторизован)"
          />
        </div>
      )}

      {likesProvider === "vk_music" && (
        <div style={{ display: "flex", flexDirection: "column", gap: "6px" }}>
          <div className="plm-field-box plm-field-compact">
            <input
              type="text"
              className="plm-input"
              value={likesProfileUrl}
              onChange={(e) => onLikesProfileUrlChange(e.target.value)}
              placeholder={
                lang === "ru"
                  ? "Ваш юзернейм или ссылка ВК (например, durov или vk.com/durov)"
                  : "Your VK username or profile URL (e.g. durov)"
              }
              onKeyDown={(e) => {
                if (e.key === "Enter" && likesProfileUrl.trim() && !importing) {
                  onImport();
                }
              }}
            />
          </div>
          <span style={{ fontSize: "11.5px", color: "var(--text3)", lineHeight: 1.45 }}>
            {lang === "ru"
              ? "Вход в ВК не нужен. Откройте на 1 минуту в ВК «Настройки → Приватность → Кто видит список моих аудиозаписей → Все пользователи», перенесите треки и закройте обратно."
              : "No VK sign-in required. Temporarily set VK Privacy → Who can see my audio list → Everyone for 1 minute, import your tracks, then switch it back."}
          </span>
        </div>
      )}

      <div style={{ fontSize: "12px", color: "var(--text2)", fontWeight: 500, marginTop: "4px" }}>
        {lang === "ru" ? "Куда сохранить:" : "Save to:"}
      </div>

      <SlidingSegmentedControl
        visible={visible}
        size="sm"
        value={likesTarget}
        onChange={onLikesTargetChange}
        options={[
          { key: "favorites", label: lang === "ru" ? "В Избранное" : "Favorites" },
          { key: "playlist", label: lang === "ru" ? "В отдельный плейлист" : "Separate playlist" },
        ]}
      />

      {likesTarget === "playlist" && (
        <div className="plm-field-box plm-field-compact">
          <input
            type="text"
            className="plm-input"
            maxLength={30}
            value={likesPlaylistTitle}
            onChange={(e) => onLikesPlaylistTitleChange(e.target.value)}
            placeholder={`Лайки ${providerDisplay}`}
          />
        </div>
      )}

      <div className="plm-footer">
        <button type="button" className="btn btn-outline" onClick={onClose}>
          {lang === "ru" ? "Отмена" : "Cancel"}
        </button>
        <button
          type="button"
          className="btn btn-primary"
          disabled={importing}
          onClick={onImport}
        >
          {importing
            ? importProgress && importProgress.loaded > 0
              ? lang === "ru"
                ? `Перенесено ${importProgress.loaded}…`
                : `Transferred ${importProgress.loaded}…`
              : lang === "ru"
                ? "Перенос..."
                : "Transferring..."
            : lang === "ru"
              ? "Перенести лайки"
              : "Transfer likes"}
        </button>
      </div>
    </div>
  );
}
