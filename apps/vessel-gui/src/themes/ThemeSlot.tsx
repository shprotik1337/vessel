import { useEffect, useSyncExternalStore, type ComponentType } from "react";
import { useCustomization } from "../customization/CustomizationContext";
import {
  getLoadedSkinSlots,
  getSkinLoadVersion,
  loadSkin,
  subscribeSkinLoaded,
} from "./loader";
import type { ThemeSlotName, ThemeSlotProps } from "./slots";

type Props<K extends ThemeSlotName> = { name: K } & ThemeSlotProps[K];

/** Рисует блок активного скина для указанного места или ничего. */
export function ThemeSlot<K extends ThemeSlotName>({ name, ...props }: Props<K>) {
  const { config } = useCustomization();
  const skin = config.theme.skin;
  useSyncExternalStore(subscribeSkinLoaded, getSkinLoadVersion, getSkinLoadVersion);

  useEffect(() => {
    if (skin && !getLoadedSkinSlots(skin)) {
      void loadSkin(skin);
    }
  }, [skin]);

  const slots = getLoadedSkinSlots(skin);
  const Slot = slots
    ? (slots[name] as ComponentType<ThemeSlotProps[K]> | undefined)
    : undefined;
  return Slot ? <Slot {...(props as unknown as ThemeSlotProps[K])} /> : null;
}
