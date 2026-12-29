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
      <div className="plm-field-box">
        <input
          type="text"
          className="plm-input"
          value={importUrl}
          onChange={(e) => onImportUrlChange(e.target.value)}
          placeholder="https://open.spotify.com/... or https://music.youtube.com/..."
          onKeyDown={(e) => {
            if (e.key === "Enter" && importUrl.trim()) onImport();
          }}
          autoFocus
        />
      </div>
      <span style={{ fontSize: "11.5px", color: "var(--text3)", lineHeight: 1.45 }}>
        {lang === "ru"
          ? "Поддерживаются ссылки на плейлисты, альбомы и «Мне нравится» (Яндекс Музыка) из Spotify, YouTube Music, Deezer, SoundCloud, Yandex Music и VK Музыки"
          : "Supports playlists, albums and Liked tracks (Yandex Music) from Spotify, YouTube Music, Deezer, SoundCloud, Yandex Music & VK Music"}
      </span>

      <div className="plm-footer">
        <button type="button" className="btn btn-outline" onClick={onClose}>
          {lang === "ru" ? "Отмена" : "Cancel"}
        </button>
        <button
          type="button"
          className="btn btn-primary"
          disabled={!canImport}
          onClick={onImport}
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
