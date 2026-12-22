import { useCallback, useEffect, useState } from "react";
import * as api from "../../api/commands";
import { applyUserFont } from "../../lib/format";
import { STORAGE_KEYS } from "../../lib/storageKeys";
import { notifySettingsDirty } from "../../customization/useCustomizationSync";

/** Событие: масштаб или шрифт сменились где-то ещё (сброс настроек, пресет). */
export const UI_SCALE_FONT_EVENT = "vessel:ui-scale-font";

function readScale(): number {
  const saved = localStorage.getItem("vessel_scale") || localStorage.getItem("vessel_scale_windowed");
  const n = saved ? Number(saved) : 100;
  return Number.isFinite(n) ? n : 100;
}

function readFont(): string {
  return localStorage.getItem("vessel_font") || "Inter";
}

export function notifyUiScaleFontChanged(): void {
  window.dispatchEvent(new Event(UI_SCALE_FONT_EVENT));
}

/** Масштаб интерфейса и шрифт: одно состояние для «Кастомизации» и сброса в настройках. */
export function useUiScaleFont() {
  const [scale, setScaleState] = useState(readScale);
  const [font, setFontState] = useState(readFont);

  useEffect(() => {
    const sync = () => {
      setScaleState(readScale());
      setFontState(readFont());
    };
    window.addEventListener(UI_SCALE_FONT_EVENT, sync);
    return () => window.removeEventListener(UI_SCALE_FONT_EVENT, sync);
  }, []);

  const setScale = useCallback((val: number) => {
    setScaleState(val);
    try {
      localStorage.setItem(STORAGE_KEYS.SCALE, String(val));
      localStorage.removeItem(STORAGE_KEYS.SCALE_FULLSCREEN);
      localStorage.removeItem(STORAGE_KEYS.SCALE_WINDOWED);
    } catch {}
    void api.windowSetZoom(val / 100).catch(() => {});
    document.documentElement.style.removeProperty("zoom");
    document.documentElement.style.fontSize = "";
  }, []);

  const setFont = useCallback((next: string) => {
    setFontState(next);
    try {
      localStorage.setItem(STORAGE_KEYS.FONT, next);
    } catch {}
    applyUserFont(next);
    notifySettingsDirty();
  }, []);

  return { scale, font, setScale, setFont };
}
