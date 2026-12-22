import type { Lang } from "../../i18n";
import { PlatformIcon } from "../PlatformIcon";
import { SlidingSegmentedControl } from "./SlidingSegmentedControl";

export type LikesProvider = "deezer" | "spotify" | "soundcloud" | "yandex" | "vk_music";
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
  { key: "yandex", label: "Yandex" },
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
  const inputBoxStyle = {
    display: "flex",
    background: "var(--elev)",
    border: "1px solid var(--border)",
    borderRadius: "10px",
    padding: "8px 12px",
  } as const;

  const inputStyle = {
    flex: 1,
    background: "transparent",
    border: "none",
    outline: "none",
    color: "var(--text)",
    fontSize: "12px",
  } as const;

  const providerDisplay =
    likesProvider === "deezer"
      ? "Deezer"
      : likesProvider === "spotify"
        ? "Spotify"
        : likesProvider === "vk_music"
          ? "VK Музыка"
          : likesProvider === "yandex"
            ? "Яндекс Музыка"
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
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: "10px",
            background: "var(--elev)",
            border: "1px solid var(--border)",
            borderRadius: "10px",
            padding: "10px 12px",
          }}
        >
          <span style={{ fontSize: "12.5px", color: "var(--text2)" }}>
            {lang === "ru"
              ? "Войдите в аккаунт Spotify, чтобы перенести лайки"
              : "Sign in to Spotify to transfer your liked tracks"}
          </span>
          <button
            type="button"
            onClick={onSpotifyLogin}
            disabled={spotifyAuthOpen}
            style={{
              padding: "6px 12px",
              borderRadius: "8px",
              border: "none",
              background: "#1DB954",
              color: "#000000",
              fontSize: "12px",
              fontWeight: 700,
              cursor: spotifyAuthOpen ? "default" : "pointer",
              whiteSpace: "nowrap",
              flexShrink: 0,
            }}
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
        <div style={inputBoxStyle}>
          <input
            type="text"
            value={likesProfileUrl}
            onChange={(e) => onLikesProfileUrlChange(e.target.value)}
            placeholder="https://soundcloud.com/username (если не авторизован)"
            style={inputStyle}
          />
        </div>
      )}

      {likesProvider === "yandex" && (
        <div style={inputBoxStyle}>
          <input
            type="text"
            value={likesProfileUrl}
            onChange={(e) => onLikesProfileUrlChange(e.target.value)}
            placeholder={
              lang === "ru"
                ? "Логин или ссылка на плейлист «Мне нравится» (если не вошли в Яндекс)"
                : "Username or Liked playlist URL (if not signed in to Yandex)"
            }
            style={inputStyle}
          />
        </div>
      )}

      {likesProvider === "vk_music" && (
        <div style={{ display: "flex", flexDirection: "column", gap: "6px" }}>
          <div style={inputBoxStyle}>
            <input
              type="text"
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
              style={{ ...inputStyle, fontSize: "12.5px" }}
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
        <div style={inputBoxStyle}>
          <input
            type="text"
            maxLength={30}
            value={likesPlaylistTitle}
            onChange={(e) => onLikesPlaylistTitleChange(e.target.value)}
            placeholder={`Лайки ${providerDisplay}`}
            style={{ ...inputStyle, fontSize: "12.5px" }}
          />
        </div>
      )}

      <div style={{ display: "flex", justifyContent: "flex-end", gap: "10px", marginTop: "10px" }}>
        <button
          type="button"
          onClick={onClose}
          style={{
            background: "transparent",
            border: "none",
            color: "var(--text2)",
            padding: "9px 18px",
            borderRadius: "8px",
            fontSize: "13.5px",
            fontWeight: 600,
            cursor: "pointer",
          }}
        >
          {lang === "ru" ? "Отмена" : "Cancel"}
        </button>
        <button
          type="button"
          disabled={importing}
          onClick={onImport}
          style={{
            background: "var(--accent)",
            color: "var(--accent-contrast-text, #000000)",
            border: "none",
            padding: "9px 22px",
            borderRadius: "8px",
            fontSize: "13.5px",
            fontWeight: 700,
            cursor: !importing ? "pointer" : "not-allowed",
            opacity: !importing ? 1 : 0.45,
            transition: "opacity 0.15s ease",
          }}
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
