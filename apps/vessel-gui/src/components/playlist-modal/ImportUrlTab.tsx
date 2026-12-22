import type { Lang } from "../../i18n";

interface ImportUrlTabProps {
  lang: Lang;
  importUrl: string;
  onImportUrlChange: (val: string) => void;
  importing: boolean;
  onImport: () => void;
  onClose: () => void;
}

export function ImportUrlTab({
  lang,
  importUrl,
  onImportUrlChange,
  importing,
  onImport,
  onClose,
}: ImportUrlTabProps) {
  const canImport = Boolean(importUrl.trim()) && !importing;

  return (
    <div className="modal-tab-content-anim" style={{ display: "flex", flexDirection: "column", gap: "10px" }}>
      <div
        style={{
          display: "flex",
          background: "var(--elev)",
          border: "1px solid var(--border)",
          borderRadius: "10px",
          padding: "10px 14px",
        }}
      >
        <input
          type="text"
          value={importUrl}
          onChange={(e) => onImportUrlChange(e.target.value)}
          placeholder="https://open.spotify.com/... or https://music.youtube.com/..."
          onKeyDown={(e) => {
            if (e.key === "Enter" && importUrl.trim()) onImport();
          }}
          autoFocus
          style={{
            flex: 1,
            background: "transparent",
            border: "none",
            outline: "none",
            color: "var(--text)",
            fontSize: "13px",
          }}
        />
      </div>
      <span style={{ fontSize: "11.5px", color: "var(--text3)" }}>
        {lang === "ru"
          ? "Поддерживаются ссылки на плейлисты, альбомы и «Мне нравится» (Яндекс Музыка) из Spotify, YouTube Music, Deezer, SoundCloud, Yandex Music и VK Музыки"
          : "Supports playlists, albums and Liked tracks (Yandex Music) from Spotify, YouTube Music, Deezer, SoundCloud, Yandex Music & VK Music"}
      </span>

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
          disabled={!canImport}
          onClick={onImport}
          style={{
            background: "var(--accent)",
            color: "var(--accent-contrast-text, #000000)",
            border: "none",
            padding: "9px 22px",
            borderRadius: "8px",
            fontSize: "13.5px",
            fontWeight: 700,
            cursor: canImport ? "pointer" : "not-allowed",
            opacity: canImport ? 1 : 0.45,
            transition: "opacity 0.15s ease",
          }}
        >
          {importing
            ? lang === "ru"
              ? "Импорт..."
              : "Importing..."
            : lang === "ru"
              ? "Импортировать"
              : "Import"}
        </button>
      </div>
    </div>
  );
}
