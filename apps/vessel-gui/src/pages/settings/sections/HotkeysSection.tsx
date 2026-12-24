import { useEffect, useMemo, useState, type ReactNode } from "react";
import { useSession, useToastActions } from "../../../store";
import { IconSearch } from "../../../components/Icons";
import { actionsFor, type HotkeyAction, type HotkeyActionId, type HotkeyScope } from "../../../hotkeys/actions";
import { VOLUME_STEPS, comboOf } from "../../../hotkeys/bindings";
import { canBeGlobal, comboFromEvent, comboLabels } from "../../../hotkeys/keys";
import {
  resetHotkeys,
  setHotkey,
  setHotkeyRecording,
  setVolumeKeys,
  useHotkeyState,
} from "../../../hotkeys/store";
import styles from "./HotkeysSection.module.css";

const stroke = {
  width: 18,
  height: 18,
  viewBox: "0 0 24 24",
  fill: "none",
  stroke: "currentColor",
  strokeWidth: 1.9,
  strokeLinecap: "round" as const,
  strokeLinejoin: "round" as const,
  "aria-hidden": true,
};

const ACTION_ICONS: Record<HotkeyActionId, ReactNode> = {
  toggle: (
    <svg {...stroke}>
      <path d="M5 5.5v13l8-6.5z" />
      <path d="M16 6v12M20 6v12" />
    </svg>
  ),
  next: (
    <svg {...stroke}>
      <path d="M5 6v12l9-6z" />
      <path d="M18 6v12" />
    </svg>
  ),
  previous: (
    <svg {...stroke}>
      <path d="M19 6v12l-9-6z" />
      <path d="M6 6v12" />
    </svg>
  ),
  "seek-forward": (
    <svg {...stroke}>
      <path d="M4 7v10l7-5zM12 7v10l7-5z" />
    </svg>
  ),
  "seek-back": (
    <svg {...stroke}>
      <path d="M20 7v10l-7-5zM12 7v10l-7-5z" />
    </svg>
  ),
  "volume-up": (
    <svg {...stroke}>
      <path d="M11 5 6 9H3v6h3l5 4z" />
      <path d="M15.5 9.5a4 4 0 0 1 0 5M19 7a8 8 0 0 1 0 10" />
    </svg>
  ),
  "volume-down": (
    <svg {...stroke}>
      <path d="M11 5 6 9H3v6h3l5 4z" />
      <path d="M15.5 9.5a4 4 0 0 1 0 5" />
    </svg>
  ),
  mute: (
    <svg {...stroke}>
      <path d="M11 5 6 9H3v6h3l5 4z" />
      <path d="m16 9 5 6M21 9l-5 6" />
    </svg>
  ),
  favorite: (
    <svg {...stroke}>
      <path d="M20.8 4.6a5.5 5.5 0 0 0-7.8 0L12 5.6l-1-1a5.5 5.5 0 0 0-7.8 7.8l1 1L12 21l7.8-7.6 1-1a5.5 5.5 0 0 0 0-7.8z" />
    </svg>
  ),
  shuffle: (
    <svg {...stroke}>
      <path d="M16 3h5v5M4 20 21 3M21 16v5h-5M15 15l6 6M4 4l5 5" />
    </svg>
  ),
  repeat: (
    <svg {...stroke}>
      <path d="m17 1 4 4-4 4M3 11V9a4 4 0 0 1 4-4h14M7 23l-4-4 4-4M21 13v2a4 4 0 0 1-4 4H3" />
    </svg>
  ),
  search: (
    <svg {...stroke}>
      <circle cx="11" cy="11" r="7" />
      <path d="m20 20-4-4" />
    </svg>
  ),
  queue: (
    <svg {...stroke}>
      <path d="M3 6h13M3 12h13M3 18h8M18 14v7M21 17.5l-3 3.5-3-3.5" />
    </svg>
  ),
  fullscreen: (
    <svg {...stroke}>
      <path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5" />
    </svg>
  ),
};

const RESET_ICON = (
  <svg {...stroke} width={16} height={16}>
    <path d="M3 12a9 9 0 1 0 3-6.7L3 8" />
    <path d="M3 3v5h5" />
  </svg>
);

interface Recording {
  id: HotkeyActionId;
  error: string | null;
}

export function HotkeysSection() {
  const { lang } = useSession();
  const { showToast } = useToastActions();
  const ru = lang === "ru";
  const { settings, busy } = useHotkeyState();
  const [scope, setScope] = useState<HotkeyScope>("app");
  const [query, setQuery] = useState("");
  const [recording, setRecording] = useState<Recording | null>(null);

  const actionName = (action: HotkeyAction) => (ru ? action.ru : action.en);

  const visible = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return actionsFor(scope).filter((action) => {
      if (!needle) return true;
      const keys = comboLabels(comboOf(settings, scope, action.id) ?? "").join(" ").toLowerCase();
      return action.ru.toLowerCase().includes(needle) || action.en.toLowerCase().includes(needle) || keys.includes(needle);
    });
  }, [query, scope, settings]);

  const assignedCount = (target: HotkeyScope) =>
    actionsFor(target).filter((action) => comboOf(settings, target, action.id)).length;

  useEffect(() => {
    setHotkeyRecording(recording !== null);
    if (!recording) return;
    const { id } = recording;
    const onKeyDown = (event: KeyboardEvent) => {
      event.preventDefault();
      event.stopImmediatePropagation();
      if (event.key === "Escape") {
        setRecording(null);
        return;
      }
      const combo = comboFromEvent(event);
      if (!combo) return;
      if (scope === "global" && !canBeGlobal(combo)) {
        setRecording({
          id,
          error: ru
            ? "Добавьте Ctrl или Alt · Esc — отмена"
            : "Add Ctrl or Alt · Esc to cancel",
        });
        return;
      }
      const takenFrom = setHotkey(scope, id, combo);
      setRecording(null);
      if (takenFrom) {
        const from = actionsFor(scope).find((action) => action.id === takenFrom);
        if (from) showToast(ru ? `Сочетание снято с «${from.ru}»` : `Shortcut removed from "${from.en}"`);
      }
    };
    const onPointerDown = (event: PointerEvent) => {
      if (!(event.target instanceof Element) || !event.target.closest(`[data-hotkey="${id}"]`)) setRecording(null);
    };
    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("pointerdown", onPointerDown, true);
    const onBlur = () => setRecording(null);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("blur", onBlur);
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("pointerdown", onPointerDown, true);
    };
  }, [recording, scope, ru, showToast]);

  useEffect(() => () => setHotkeyRecording(false), []);

  const switchScope = (next: HotkeyScope) => {
    setRecording(null);
    setScope(next);
  };

  const caption = (action: HotkeyAction, isRecording: boolean) => {
    if (isRecording) return recording?.error ?? (ru ? "Нажмите сочетание · Esc — отмена" : "Press keys · Esc to cancel");
    if (scope === "global" && busy.includes(action.id) && comboOf(settings, "global", action.id)) {
      if (/linux/i.test(navigator.userAgent)) {
        return ru ? "Недоступно: Wayland или занято" : "Unavailable: Wayland or taken";
      }
      return ru ? "Занято другой программой" : "Taken by another app";
    }
    return scope === "app" ? (ru ? "В приложении" : "In app") : ru ? "Везде в системе" : "System-wide";
  };

  return (
    <div className={`${styles.page} hotkeys-page`}>
      <div className="sett-page-header">
        <h1 className="sett-page-title">{ru ? "Горячие клавиши" : "Hotkeys"}</h1>
        <p className="sett-page-sub">
          {ru
            ? "Нажмите на действие и затем нужное сочетание клавиш."
            : "Click an action, then press the key combination you want."}
        </p>
      </div>

      <div className={styles.toolbar}>
        <div className="sett-pill-switch hotkeys-scope" role="tablist" aria-label={ru ? "Где действуют" : "Scope"}>
          {(["app", "global"] as const).map((target) => (
            <button
              key={target}
              type="button"
              role="tab"
              aria-selected={scope === target}
              className={`sett-pill-opt ${scope === target ? "active" : ""}`}
              onClick={() => switchScope(target)}
            >
              {target === "app" ? (ru ? "Приложение" : "In app") : ru ? "Глобальные" : "Global"}
              <span className={`${styles.count} hotkeys-count`}>{assignedCount(target)}</span>
            </button>
          ))}
        </div>

        <label className={`sett-sidebar-search ${styles.search} hotkeys-search`}>
          <span className="sett-sidebar-search-icon">
            <IconSearch size={14} />
          </span>
          <input
            type="text"
            className="sett-sidebar-search-input"
            placeholder={ru ? "Поиск действия или клавиши…" : "Search actions or keys…"}
            value={query}
            onChange={(event) => setQuery(event.target.value)}
          />
        </label>

        <button
          type="button"
          className="sett-icon-btn"
          onClick={() => {
            setRecording(null);
            resetHotkeys(scope);
            showToast(ru ? "Клавиши сброшены" : "Hotkeys reset");
          }}
          title={scope === "app" ? (ru ? "Вернуть клавиши по умолчанию" : "Restore default keys") : ru ? "Убрать все глобальные клавиши" : "Remove all global keys"}
          aria-label={ru ? "Сбросить клавиши" : "Reset hotkeys"}
        >
          {RESET_ICON}
        </button>
      </div>

      {scope === "global" && (
        <p className={`${styles.note} hotkeys-note`}>
          {ru
            ? "Работают, даже когда Vessel свёрнут или вы в другой программе. Нужен Ctrl или Alt, либо F1–F24 и медиаклавиши."
            : "Work even when Vessel is minimised or another app is active. Use Ctrl or Alt, or F1–F24 and media keys."}
        </p>
      )}

      <div className={styles.grid}>
        {visible.map((action) => {
          const combo = comboOf(settings, scope, action.id);
          const isRecording = recording?.id === action.id;
          const isBusy = scope === "global" && Boolean(combo) && busy.includes(action.id);
          const state = isRecording ? (recording?.error ? "error" : "recording") : isBusy ? "busy" : undefined;
          return (
            <div key={action.id} className={`${styles.card} hotkey-card`} data-hotkey={action.id} data-state={state}>
              <button
                type="button"
                className={styles.cardMain}
                onClick={() => setRecording(isRecording ? null : { id: action.id, error: null })}
                aria-label={`${actionName(action)}: ${combo ? comboLabels(combo).join(" + ") : ru ? "нет клавиши" : "not set"}`}
              >
                <span className={`${styles.icon} hotkey-icon`}>{ACTION_ICONS[action.id]}</span>
                <span className={styles.text}>
                  <span className={styles.name}>{actionName(action)}</span>
                  <span className={`${styles.caption} hotkey-caption`}>{caption(action, isRecording)}</span>
                </span>
                <span className={styles.keys}>
                  {isRecording ? (
                    <kbd className={`${styles.cap} ${styles.capWaiting} hotkey-cap`}>…</kbd>
                  ) : combo ? (
                    comboLabels(combo).map((label) => (
                      <kbd key={label} className={`${styles.cap} hotkey-cap`}>
                        {label}
                      </kbd>
                    ))
                  ) : (
                    <span className={`${styles.empty} hotkey-empty`}>{ru ? "Назначить" : "Assign"}</span>
                  )}
                </span>
              </button>
              {combo && !isRecording && (
                <button
                  type="button"
                  className={`${styles.clear} hotkey-clear`}
                  onClick={() => setHotkey(scope, action.id, null)}
                  title={ru ? "Убрать клавишу" : "Remove key"}
                  aria-label={ru ? `Убрать клавишу: ${action.ru}` : `Remove key: ${action.en}`}
                >
                  ×
                </button>
              )}
            </div>
          );
        })}
        {visible.length === 0 && <p className={styles.nothing}>{ru ? "Ничего не найдено" : "Nothing found"}</p>}
      </div>

      <h2 className="sett-section-title">{ru ? "Клавиши громкости" : "Volume keys"}</h2>
      <div className="sett-group-card">
        <div className="sett-row">
          <div className="sett-row-info">
            <div className="sett-row-title">{ru ? "Если удерживать клавишу" : "When the key is held"}</div>
            <div className="sett-row-desc">
              {ru
                ? "Менять громкость, пока клавиша зажата, или на один шаг за нажатие."
                : "Keep changing the volume while the key is held, or one step per press."}
            </div>
          </div>
          <div className="sett-pill-switch">
            <button
              type="button"
              className={`sett-pill-opt ${settings.volumeHold ? "active" : ""}`}
              onClick={() => setVolumeKeys({ volumeHold: true })}
            >
              {ru ? "Менять дальше" : "Keep changing"}
            </button>
            <button
              type="button"
              className={`sett-pill-opt ${!settings.volumeHold ? "active" : ""}`}
              onClick={() => setVolumeKeys({ volumeHold: false })}
            >
              {ru ? "Один шаг" : "One step"}
            </button>
          </div>
        </div>
        <div className="sett-row">
          <div className="sett-row-info">
            <div className="sett-row-title">{ru ? "Шаг громкости" : "Volume step"}</div>
            <div className="sett-row-desc">
              {ru ? "Насколько меняется громкость за одно нажатие." : "How much one press changes the volume."}
            </div>
          </div>
          <div className="sett-pill-switch">
            {VOLUME_STEPS.map((step) => (
              <button
                key={step}
                type="button"
                className={`sett-pill-opt ${settings.volumeStep === step ? "active" : ""}`}
                onClick={() => setVolumeKeys({ volumeStep: step })}
              >
                {step}%
              </button>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}
