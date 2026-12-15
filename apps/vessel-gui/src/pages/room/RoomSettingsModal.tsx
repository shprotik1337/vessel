import { createPortal } from "react-dom";
import type { Lang } from "../../i18n";
import type { RoomDetail } from "../../api/types";

export interface RoomSettingsModalProps {
  open: boolean;
  isHost: boolean;
  room: RoomDetail;
  lang: Lang;
  title: string;
  maxMembers: number;
  isPrivate: boolean;
  saving: boolean;
  onTitleChange: (val: string) => void;
  onMaxMembersChange: (updater: (prev: number) => number) => void;
  onPrivateToggle: () => void;
  onClose: () => void;
  onSubmit: (e: React.FormEvent) => Promise<void>;
}

export function RoomSettingsModal({
  open,
  isHost,
  room,
  lang,
  title,
  maxMembers,
  isPrivate,
  saving,
  onTitleChange,
  onMaxMembersChange,
  onPrivateToggle,
  onClose,
  onSubmit,
}: RoomSettingsModalProps) {
  if (!open || !isHost) return null;

  return createPortal(
    <div
      className="ov vessel-dialog-ov show"
      onMouseDown={(e) => {
        e.stopPropagation();
        if (e.target === e.currentTarget && !saving) {
          onClose();
        }
      }}
    >
      <form
        className="ov-card vessel-dialog-card"
        style={{ width: 390 }}
        onMouseDown={(e) => e.stopPropagation()}
        onClick={(e) => e.stopPropagation()}
        onSubmit={(e) => void onSubmit(e)}
      >
        <div className="vessel-dialog-title">
          {lang === "ru" ? "Настройки комнаты" : "Room settings"}
        </div>
        <div className="vessel-dialog-desc">
          {lang === "ru"
            ? "Изменения сразу применятся для всех участников комнаты."
            : "Changes apply immediately for all room members."}
        </div>

        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <label
            htmlFor="room-settings-title"
            style={{ fontSize: 12.5, fontWeight: 600, color: "var(--text2)" }}
          >
            {lang === "ru" ? "Название комнаты" : "Room title"}
          </label>
          <div className="input-row">
            <input
              id="room-settings-title"
              type="text"
              value={title}
              onChange={(e) => onTitleChange(e.target.value)}
              maxLength={48}
              placeholder={lang === "ru" ? "Введите название..." : "Enter title..."}
              autoFocus
            />
          </div>
        </div>

        <div className="comm-create-row">
          <div style={{ display: "flex", flexDirection: "column", gap: 2 }}>
            <span className="comm-create-label">
              {lang === "ru" ? "Мест в комнате" : "Room seats"}
            </span>
            <span style={{ fontSize: 11.5, color: "var(--text3)" }}>
              {lang === "ru"
                ? `Сейчас в комнате: ${room.members.length}`
                : `Currently in room: ${room.members.length}`}
            </span>
          </div>
          <div className="comm-stepper">
            <button
              type="button"
              className="comm-stepper-btn"
              disabled={maxMembers <= Math.max(2, room.members.length)}
              onClick={() =>
                onMaxMembersChange((m) => Math.max(Math.max(2, room.members.length), m - 1))
              }
            >
              −
            </button>
            <span className="comm-stepper-val">{maxMembers}</span>
            <button
              type="button"
              className="comm-stepper-btn"
              disabled={maxMembers >= 5}
              onClick={() => onMaxMembersChange((m) => Math.min(5, m + 1))}
            >
              +
            </button>
          </div>
        </div>

        <div className="comm-create-row">
          <span className="comm-create-label">
            {lang === "ru" ? "Закрытая (вход по коду)" : "Private (code only)"}
          </span>
          <button
            type="button"
            role="switch"
            aria-checked={isPrivate}
            className={`comm-switch${isPrivate ? " on" : ""}`}
            onClick={onPrivateToggle}
          >
            <span className="comm-switch-thumb" />
          </button>
        </div>

        <div className="btns" style={{ justifyContent: "flex-end", marginTop: 4 }}>
          <button
            type="button"
            className="btn btn-outline"
            disabled={saving}
            onClick={onClose}
          >
            {lang === "ru" ? "Отмена" : "Cancel"}
          </button>
          <button
            type="submit"
            className="btn btn-primary"
            disabled={
              saving ||
              !title.trim() ||
              (title.trim() === room.summary.title &&
                maxMembers === room.summary.max_members &&
                isPrivate === room.summary.is_private)
            }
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
      </form>
    </div>,
    document.body,
  );
}
