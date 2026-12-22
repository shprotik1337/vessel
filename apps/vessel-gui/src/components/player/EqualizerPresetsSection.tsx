import React, { useState } from "react";
import {
  EQ_PRESETS,
  EQ_MAX_CUSTOM_PRESETS,
  EQ_PRESET_NAME_MAX,
  presetBands,
  type EqCategory,
  type EqCustomPreset,
  type EqPreset,
} from "./equalizerData";
import type { EqBand } from "./equalizerResponse";

interface EqualizerPresetsSectionProps {
  lang: string;
  tab: EqCategory;
  onTabChange: (tab: EqCategory) => void;
  isEnabled: boolean;
  activePreset: EqPreset | null;
  activeCustom: EqCustomPreset | null;
  customPresets: EqCustomPreset[];
  onApplyBands: (bands: EqBand[]) => void;
  onSaveCustom: (name: string) => void;
  onDeleteCustom: (id: string, e: React.MouseEvent) => void;
}

export function EqualizerPresetsSection({
  lang,
  tab,
  onTabChange,
  isEnabled,
  activePreset,
  activeCustom,
  customPresets,
  onApplyBands,
  onSaveCustom,
  onDeleteCustom,
}: EqualizerPresetsSectionProps) {
  const [isNaming, setIsNaming] = useState(false);
  const [draftName, setDraftName] = useState("");
  const canSaveMore = customPresets.length < EQ_MAX_CUSTOM_PRESETS;

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = draftName.trim();
    if (!trimmed) return;
    onSaveCustom(trimmed);
    setDraftName("");
    setIsNaming(false);
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
      <div
        className="eq-tabs"
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(4, 1fr)",
          gap: 2,
          background: "var(--elev)",
          padding: 2,
          borderRadius: 8,
        }}
      >
        {(
          [
            { id: "enhance", label: lang === "ru" ? "Улучшение" : "Enhance" },
            { id: "genre", label: lang === "ru" ? "Жанры" : "Genres" },
            { id: "accent", label: lang === "ru" ? "Акценты" : "Accents" },
            { id: "custom", label: lang === "ru" ? "Мои" : "Custom" },
          ] as const
        ).map((t) => (
          <button
            key={t.id}
            type="button"
            onClick={() => onTabChange(t.id)}
            className={`eq-tab${tab === t.id ? " is-active" : ""}`}
            style={{
              height: 24,
              borderRadius: 6,
              border: "none",
              fontSize: 11,
              fontWeight: 600,
              cursor: "pointer",
              background: tab === t.id ? "var(--card-bg)" : "transparent",
              color: tab === t.id ? "var(--text)" : "var(--text3)",
              boxShadow: tab === t.id ? "0 1px 3px rgba(0,0,0,0.2)" : "none",
              transition: "all 0.15s ease",
            }}
          >
            {t.label}
          </button>
        ))}
      </div>

      {tab !== "custom" ? (
        <div style={{ display: "grid", gridTemplateColumns: "repeat(3, 1fr)", gap: 4 }}>
          {EQ_PRESETS.filter((p) => p.category === tab).map((p) => {
            const active = isEnabled && activePreset?.id === p.id;
            return (
              <button
                key={p.id}
                type="button"
                onClick={() => onApplyBands(presetBands(p))}
                className={`eq-chip${active ? " is-active" : ""}`}
                title={p.hint}
                style={{
                  height: 26,
                  padding: "0 6px",
                  borderRadius: 6,
                  border: "none",
                  fontSize: 11,
                  fontWeight: 600,
                  cursor: "pointer",
                  textOverflow: "ellipsis",
                  overflow: "hidden",
                  whiteSpace: "nowrap",
                  background: active ? "var(--accent)" : "var(--elev)",
                  color: active ? "var(--accent-contrast-text, #ffffff)" : "var(--text2)",
                  transition: "all 0.15s ease",
                }}
              >
                {p.name}
              </button>
            );
          })}
        </div>
      ) : (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          {customPresets.length > 0 && (
            <div style={{ display: "grid", gridTemplateColumns: "repeat(3, 1fr)", gap: 4 }}>
              {customPresets.map((p) => {
                const active = isEnabled && activeCustom?.id === p.id;
                return (
                  <div key={p.id} style={{ position: "relative", minWidth: 0 }}>
                    <button
                      type="button"
                      onClick={() => onApplyBands(p.bands)}
                      className={`eq-chip${active ? " is-active" : ""}`}
                      style={{
                        width: "100%",
                        height: 26,
                        padding: "0 6px",
                        borderRadius: 6,
                        border: "none",
                        fontSize: 11,
                        fontWeight: 600,
                        cursor: "pointer",
                        textOverflow: "ellipsis",
                        overflow: "hidden",
                        whiteSpace: "nowrap",
                        background: active ? "var(--accent)" : "var(--elev)",
                        color: active ? "var(--accent-contrast-text, #ffffff)" : "var(--text2)",
                        transition: "all 0.15s ease",
                      }}
                    >
                      {p.name}
                    </button>
                    <button
                      type="button"
                      onClick={(e) => onDeleteCustom(p.id, e)}
                      title={lang === "ru" ? "Удалить пресет" : "Delete preset"}
                      style={{
                        position: "absolute",
                        top: -3,
                        right: -3,
                        width: 14,
                        height: 14,
                        borderRadius: "50%",
                        border: "none",
                        background: "var(--red, #ef4444)",
                        color: "#ffffff",
                        fontSize: 9,
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "center",
                        cursor: "pointer",
                        padding: 0,
                      }}
                    >
                      ✕
                    </button>
                  </div>
                );
              })}
            </div>
          )}

          {isNaming ? (
            <form onSubmit={handleSubmit} style={{ display: "flex", gap: 4 }}>
              <input
                autoFocus
                value={draftName}
                maxLength={EQ_PRESET_NAME_MAX}
                placeholder={lang === "ru" ? "Название пресета" : "Preset name"}
                onChange={(e) => setDraftName(e.target.value)}
                onBlur={() => {
                  if (!draftName.trim()) setIsNaming(false);
                }}
                style={{
                  flex: 1,
                  height: 26,
                  padding: "0 8px",
                  borderRadius: 6,
                  border: "1px solid var(--border)",
                  background: "var(--elev)",
                  color: "var(--text)",
                  fontSize: 11,
                  outline: "none",
                }}
              />
              <button
                type="submit"
                disabled={!draftName.trim()}
                style={{
                  height: 26,
                  padding: "0 10px",
                  borderRadius: 6,
                  border: "none",
                  background: "var(--accent)",
                  color: "var(--accent-contrast-text, #ffffff)",
                  fontSize: 11,
                  fontWeight: 600,
                  cursor: draftName.trim() ? "pointer" : "not-allowed",
                  opacity: draftName.trim() ? 1 : 0.5,
                }}
              >
                ✓
              </button>
            </form>
          ) : (
            <button
              type="button"
              disabled={!canSaveMore}
              onClick={() => setIsNaming(true)}
              style={{
                height: 26,
                borderRadius: 6,
                border: "1px dashed var(--border)",
                background: "transparent",
                color: "var(--text2)",
                fontSize: 11,
                fontWeight: 600,
                cursor: canSaveMore ? "pointer" : "not-allowed",
                opacity: canSaveMore ? 1 : 0.5,
                display: "flex",
                alignItems: "center",
                justifyContent: "center",
                gap: 4,
              }}
            >
              <span>+</span>
              <span>
                {canSaveMore
                  ? lang === "ru"
                    ? "Сохранить текущий"
                    : "Save current curve"
                  : lang === "ru"
                    ? "Достигнут лимит пресетов"
                    : "Presets limit reached"}
              </span>
            </button>
          )}

          {customPresets.length === 0 && !isNaming && (
            <span style={{ fontSize: 11, color: "var(--text3)", lineHeight: 1.35, textAlign: "center" }}>
              {lang === "ru"
                ? "Настройте полосы и сохраните кривую, чтобы вернуться к ней позже"
                : "Tune the bands and save your curve to use later"}
            </span>
          )}
        </div>
      )}
    </div>
  );
}
