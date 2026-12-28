import type { Lang } from "../../../../i18n";
import css from "./ProfileEditor.module.css";

interface Props {
  lang: Lang;
  saving: boolean;
  onReset: () => void;
  onSave: () => void;
}

export function UnsavedChangesBar({ lang, saving, onReset, onSave }: Props) {
  return (
    <div className={css.unsavedBar}>
      <span className={css.unsavedText}>
        {lang === "ru" ? "Есть несохранённые изменения" : "You have unsaved changes"}
      </span>
      <div className={css.unsavedActions}>
        <button
          type="button"
          className="sett-btn-secondary"
          disabled={saving}
          onClick={onReset}
        >
          {lang === "ru" ? "Сбросить" : "Reset"}
        </button>
        <button
          type="button"
          className="sett-btn-primary"
          disabled={saving}
          onClick={onSave}
        >
          {saving
            ? lang === "ru"
              ? "Сохранение..."
              : "Saving..."
            : lang === "ru"
              ? "Сохранить"
              : "Save"}
        </button>
      </div>
    </div>
  );
}
