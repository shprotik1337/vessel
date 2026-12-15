import type { ComponentType } from "react";
import { useCustomization } from "../customization/CustomizationContext";
import { SKIN_SLOTS } from "./registry";
import type { ThemeSlotName, ThemeSlotProps } from "./slots";

type Props<K extends ThemeSlotName> = { name: K } & ThemeSlotProps[K];

/** Рисует блок активного скина для указанного места или ничего. */
export function ThemeSlot<K extends ThemeSlotName>({ name, ...props }: Props<K>) {
  const { config } = useCustomization();
  const skin = config.theme.skin;
  const Slot = skin
    ? (SKIN_SLOTS[skin][name] as ComponentType<ThemeSlotProps[K]> | undefined)
    : undefined;
  return Slot ? <Slot {...(props as unknown as ThemeSlotProps[K])} /> : null;
}
