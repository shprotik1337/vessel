import { useCustomization } from "../../customization";
import { withThemeTransition } from "./themeTransition";

const LAST_PALETTE_KEY = "vessel_last_custom_palette";

/** Какую сохранённую палитру включает Custom: последнюю выбранную, а если её удалили — любую. */
export function useCustomSlot() {
  const { userPresets, loadFromUserSlot } = useCustomization();
  const lastSlot = Number(localStorage.getItem(LAST_PALETTE_KEY) ?? 0);

  const applySlot = (slot: number) => {
    localStorage.setItem(LAST_PALETTE_KEY, String(slot));
    withThemeTransition(() => loadFromUserSlot(slot));
  };

  return {
    /** -1, если палитр ещё нет. */
    slotToApply: userPresets[lastSlot] ? lastSlot : userPresets.findIndex(Boolean),
    applySlot,
  };
}
