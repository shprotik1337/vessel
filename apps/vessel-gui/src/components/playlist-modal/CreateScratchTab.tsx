import type { Lang } from "../../i18n";

interface CreateScratchTabProps {
  lang: Lang;
  title: string;
  onTitleChange: (val: string) => void;
  showDesc: boolean;
  onShowDesc: () => void;
  description: string;
  onDescriptionChange: (val: string) => void;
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
  creating,
  onCreate,
  onClose,
}: CreateScratchTabProps) {
  const canCreate = Boolean(title.trim()) && !creating;

  return (
    <div className="modal-tab-content-anim" style={{ display: "flex", flexDirection: "column", gap: "12px" }}>
      <div
        style={{
          position: "relative",
          display: "flex",
          alignItems: "center",
          background: "var(--elev)",
          border: "1px solid var(--border)",
          borderRadius: "10px",
          padding: "10px 14px",
        }}
      >
        <input
          type="text"
          value={title}
          onChange={(e) => onTitleChange(e.target.value)}
          placeholder={lang === "ru" ? "Название плейлиста" : "Playlist title"}
          onKeyDown={(e) => {
            if (e.key === "Enter" && title.trim()) onCreate();
          }}
          autoFocus
          style={{
            flex: 1,
            background: "transparent",
            border: "none",
            outline: "none",
            color: "var(--text)",
            fontSize: "14px",
            fontWeight: 500,
          }}
        />
      </div>

      {!showDesc ? (
        <button
          type="button"
          onClick={onShowDesc}
          style={{
            background: "none",
            border: "none",
            color: "var(--text2)",
            fontSize: "12.5px",
            cursor: "pointer",
            textAlign: "left",
            padding: "2px 4px",
            fontWeight: 500,
            display: "inline-block",
          }}
        >
          + {lang === "ru" ? "Описание (необязательно)" : "Description (optional)"}
        </button>
      ) : (
        <div
          style={{
            display: "flex",
            background: "var(--elev)",
            border: "1px solid var(--border)",
            borderRadius: "10px",
            padding: "10px 14px",
          }}
        >
          <textarea
            rows={2}
            maxLength={160}
            value={description}
            onChange={(e) => onDescriptionChange(e.target.value)}
            placeholder={lang === "ru" ? "Описание плейлиста..." : "Playlist description..."}
            style={{
              flex: 1,
              background: "transparent",
              border: "none",
              outline: "none",
              color: "var(--text)",
              fontSize: "13px",
              resize: "none",
              fontFamily: "inherit",
            }}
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
          disabled={!canCreate}
          onClick={onCreate}
          style={{
            background: "var(--accent)",
            color: "var(--accent-contrast-text, #000000)",
            border: "none",
            padding: "9px 22px",
            borderRadius: "8px",
            fontSize: "13.5px",
            fontWeight: 700,
            cursor: canCreate ? "pointer" : "not-allowed",
            opacity: canCreate ? 1 : 0.45,
            transition: "opacity 0.15s ease",
          }}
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
