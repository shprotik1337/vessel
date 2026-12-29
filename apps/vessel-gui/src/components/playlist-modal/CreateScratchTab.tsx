import type { Lang } from "../../i18n";

interface CreateScratchTabProps {
  lang: Lang;
  title: string;
  onTitleChange: (val: string) => void;
  showDesc: boolean;
  onShowDesc: () => void;
  description: string;
  onDescriptionChange: (val: string) => void;
  isPublic: boolean;
  onPublicChange: (val: boolean) => void;
  creating: boolean;
  onCreate: () => void;
  onClose: () => void;
}

export function CreateScratchTab({
  lang,
  title,
  onTitleChange,
  showDesc,
  onShowDesc,
  description,
  onDescriptionChange,
  isPublic,
  onPublicChange,
  creating,
  onCreate,
  onClose,
}: CreateScratchTabProps) {
  const canCreate = Boolean(title.trim()) && !creating;

  return (
    <div className="modal-tab-content-anim" style={{ display: "flex", flexDirection: "column", gap: "12px" }}>
      <div className="plm-field-box">
        <input
          type="text"
          className="plm-input"
          value={title}
          onChange={(e) => onTitleChange(e.target.value)}
          placeholder={lang === "ru" ? "Название плейлиста" : "Playlist title"}
          onKeyDown={(e) => {
            if (e.key === "Enter" && title.trim()) onCreate();
          }}
          autoFocus
        />
      </div>

      {!showDesc ? (
        <button
          type="button"
          className="plm-link-btn"
          onClick={onShowDesc}
        >
          + {lang === "ru" ? "Описание (необязательно)" : "Description (optional)"}
        </button>
      ) : (
        <div className="plm-field-box">
          <textarea
            rows={2}
            maxLength={160}
            className="plm-textarea"
            value={description}
            onChange={(e) => onDescriptionChange(e.target.value)}
            placeholder={lang === "ru" ? "Описание плейлиста..." : "Playlist description..."}
          />
        </div>
      )}

      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: "12px", padding: "2px 4px" }}>
        <div style={{ display: "flex", flexDirection: "column", gap: 2 }}>
          <span style={{ fontSize: "13.5px", fontWeight: 600 }}>{lang === "ru" ? "Публичный" : "Public"}</span>
          <span style={{ fontSize: "12px", color: "var(--text2)" }}>
            {lang === "ru" ? "Может попасть в Чарты, его увидят другие." : "Can appear in Charts where others see it."}
          </span>
        </div>
        <label className="sett-switch">
          <input
            type="checkbox"
            checked={isPublic}
            onChange={(e) => onPublicChange(e.target.checked)}
            aria-label={lang === "ru" ? "Публичный" : "Public"}
          />
          <span className="sett-slider" />
        </label>
      </div>

      <div className="plm-footer">
        <button type="button" className="btn btn-outline" onClick={onClose}>
          {lang === "ru" ? "Отмена" : "Cancel"}
        </button>
        <button
          type="button"
          className="btn btn-primary"
          disabled={!canCreate}
          onClick={onCreate}
        >
          {creating
            ? lang === "ru"
              ? "Создание..."
              : "Creating..."
            : lang === "ru"
              ? "Создать"
              : "Create"}
        </button>
      </div>
    </div>
  );
}
