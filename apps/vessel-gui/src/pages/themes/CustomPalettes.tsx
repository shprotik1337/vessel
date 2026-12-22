import { useState } from "react";
import { useSession, useToastActions } from "../../store";
import {
  DARK_THEME_PRESET,
  LIGHT_THEME_PRESET,
  sanitizeHexColor,
  useCustomization,
  type ThemeColors,
} from "../../customization";
import { IconSparkles } from "../../components/Icons";

const ACCENTS = ["#6366f1", "#3b82f6", "#10b981", "#f59e0b", "#ec4899", "#8b5cf6", "#06b6d4", "#f43f5e", "#14b8a6", "#e11d48"];
const DARK_BACKGROUNDS = ["#09090b", "#0b0c10", "#090d16", "#070c0e", "#100914", "#050505", "#0e0e12"];

const pickRandom = (list: string[]) => list[Math.floor(Math.random() * list.length)];

interface CustomPalettesProps {
  editorOpen: boolean;
  onEditorOpenChange: (open: boolean) => void;
  onApplySlot: (slot: number) => void;
}

/** Сохранённые палитры Custom и редактор новой. */
export function CustomPalettes({ editorOpen, onEditorOpenChange, onApplySlot }: CustomPalettesProps) {
  const { lang } = useSession();
  const { showToast } = useToastActions();
  const { savedTheme, activeThemeId, userPresets, saveToUserSlot, deleteUserSlot, restoreUserSlot } = useCustomization();
  const slotsFull = userPresets.length >= 3 && userPresets.slice(0, 3).every((preset) => preset !== null);
  const slotsFullHint =
    lang === "ru"
      ? "Все 3 слота заняты — удалите или отредактируйте палитру"
      : "All 3 slots are taken — delete or edit a palette first";

  const defaultName = lang === "ru" ? "Моя тема" : "My Theme";
  const [name, setName] = useState(defaultName);
  const [colors, setColors] = useState<ThemeColors>(() => ({ ...savedTheme }));

  const toggleEditor = () => {
    if (!editorOpen) {
      setColors({ ...savedTheme });
      setName(defaultName);
    }
    onEditorOpenChange(!editorOpen);
  };

  const applyBase = (base: "light" | "dark") => {
    const preset = base === "light" ? LIGHT_THEME_PRESET : DARK_THEME_PRESET;
    setColors((prev) => ({
      ...prev,
      accentColor: preset.accentColor,
      appBgColor: preset.appBgColor,
      sidebarBgColor: preset.sidebarBgColor,
      playerBgColor: preset.playerBgColor,
      cardBgColor: preset.cardBgColor,
      textColor: preset.textColor,
    }));
  };

  const randomize = () => {
    const background = pickRandom(DARK_BACKGROUNDS);
    setColors((prev) => ({
      ...prev,
      accentColor: pickRandom(ACCENTS),
      appBgColor: background,
      sidebarBgColor: background,
      playerBgColor: background,
      cardBgColor: "#18181b",
      textColor: "#f4f4f5",
    }));
  };

  const save = () => {
    const firstEmpty = userPresets.findIndex((preset) => preset === null);
    const emptySlot = firstEmpty !== -1 ? firstEmpty : userPresets.length < 3 ? userPresets.length : -1;
    if (emptySlot === -1) {
      // Никогда не перезаписываем чужую палитру молча.
      showToast(slotsFullHint, true);
      return;
    }
    const title = name.trim() || (lang === "ru" ? "Своя тема" : "Custom Theme");
    saveToUserSlot(emptySlot, title, {
      themeMode: "custom",
      accentColor: colors.accentColor,
      appBgColor: colors.appBgColor,
      sidebarBgColor: colors.sidebarBgColor,
      playerBgColor: colors.playerBgColor,
      cardBgColor: colors.cardBgColor,
      textColor: colors.textColor,
    });
    onEditorOpenChange(false);
    showToast(lang === "ru" ? `Тема «${title}» сохранена` : `Theme "${title}" saved`);
  };

  const saved = userPresets.flatMap((preset, slot) => (preset ? [{ preset, slot }] : []));

  return (
    <div className="sett-group-card">
      <div className="sett-row-col">
        <div className="sett-row-top">
          <div className="sett-row-info">
            <div className="sett-row-title">{lang === "ru" ? "Палитры Custom" : "Custom palettes"}</div>
            <div className="sett-row-desc">
              {lang === "ru"
                ? "Цвета акцента, текста и поверхностей. Хранятся до трёх палитр."
                : "Accent, text and surface colours. Up to three palettes are kept."}
            </div>
          </div>
          <button
            type="button"
            className="sett-btn-secondary"
            onClick={toggleEditor}
            disabled={!editorOpen && slotsFull}
            title={!editorOpen && slotsFull ? slotsFullHint : undefined}
          >
            {editorOpen
              ? lang === "ru" ? "Закрыть редактор" : "Close editor"
              : lang === "ru" ? "+ Создать тему" : "+ Create theme"}
          </button>
        </div>

        {slotsFull && !editorOpen && (
          <div className="sett-row-desc" style={{ marginTop: 8 }}>{slotsFullHint}</div>
        )}

        {saved.length > 0 && (
          <div className="sett-custom-themes-row" style={{ marginTop: 12 }}>
            {saved.map(({ preset, slot }) => {
              const isActive =
                activeThemeId === "custom" &&
                savedTheme.accentColor === preset.accentColor &&
                savedTheme.appBgColor === preset.appBgColor;
              return (
                <div
                  key={preset.id}
                  className={`sett-custom-chip ${isActive ? "active" : ""}`}
                  role="button"
                  tabIndex={0}
                  aria-pressed={isActive}
                  onClick={() => onApplySlot(slot)}
                  onKeyDown={(e) => {
                    if (e.target !== e.currentTarget) return;
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      onApplySlot(slot);
                    }
                  }}
                >
                  <span
                    className="sett-custom-chip-swatch"
                    style={{
                      background: `linear-gradient(135deg, ${sanitizeHexColor(preset.appBgColor, "#000000")} 50%, ${sanitizeHexColor(preset.accentColor, "#ffffff")} 50%)`,
                    }}
                  />
                  <span className="sett-custom-chip-name">{preset.name}</span>
                  <button
                    type="button"
                    className="sett-custom-chip-del"
                    onClick={(e) => {
                      e.stopPropagation();
                      const removed = preset;
                      deleteUserSlot(slot);
                      showToast(
                        lang === "ru" ? `Палитра «${removed.name}» удалена` : `Palette "${removed.name}" deleted`,
                        false,
                        6000,
                        {
                          label: lang === "ru" ? "Отменить" : "Undo",
                          onClick: () => restoreUserSlot(slot, removed),
                        },
                      );
                    }}
                    title={lang === "ru" ? "Удалить" : "Delete"}
                  >
                    ✕
                  </button>
                </div>
              );
            })}
          </div>
        )}

        {editorOpen && (
          <div className="sett-custom-editor">
            <div className="sett-custom-editor-head">
              <input
                type="text"
                className="sett-input"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder={lang === "ru" ? "Название темы" : "Theme name"}
              />
              <div className="sett-pill-switch">
                <button type="button" className="sett-pill-opt" onClick={() => applyBase("light")}>
                  {lang === "ru" ? "Светлая база" : "Light base"}
                </button>
                <button type="button" className="sett-pill-opt" onClick={() => applyBase("dark")}>
                  {lang === "ru" ? "Тёмная база" : "Dark base"}
                </button>
              </div>
              <button
                type="button"
                className="sett-icon-btn"
                onClick={randomize}
                title={lang === "ru" ? "Случайная палитра" : "Random palette"}
              >
                <IconSparkles size={15} />
              </button>
            </div>

            <div className="sett-color-grid">
              {[
                { key: "accentColor" as const, label: lang === "ru" ? "Акцент" : "Accent" },
                { key: "textColor" as const, label: lang === "ru" ? "Текст" : "Text" },
                { key: "appBgColor" as const, label: lang === "ru" ? "Фон окна" : "Window BG" },
                { key: "sidebarBgColor" as const, label: lang === "ru" ? "Панель" : "Sidebar" },
                { key: "cardBgColor" as const, label: lang === "ru" ? "Карточки" : "Cards" },
                { key: "playerBgColor" as const, label: lang === "ru" ? "Плеер" : "Player" },
              ].map(({ key, label }) => (
                <label key={key} className="sett-color-item">
                  <span className="sett-color-dot" style={{ backgroundColor: colors[key] }}>
                    <input
                      type="color"
                      value={colors[key]}
                      onChange={(e) => setColors((prev) => ({ ...prev, [key]: e.target.value }))}
                    />
                  </span>
                  <span className="sett-color-label">{label}</span>
                </label>
              ))}
            </div>

            <div className="sett-custom-editor-actions">
              <button type="button" className="sett-btn-secondary" onClick={() => onEditorOpenChange(false)}>
                {lang === "ru" ? "Отмена" : "Cancel"}
              </button>
              <button type="button" className="sett-btn-primary" onClick={save}>
                {lang === "ru" ? "Сохранить и применить" : "Save & apply"}
              </button>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
