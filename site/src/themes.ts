
export type ThemeScreen = "home" | "player";

export interface Theme {
  id: string;
  name: string;
}

export const THEMES: Theme[] = [
  { id: "industrial-press", name: "The Daily Edition" },
  { id: "sugar-kitty", name: "Sugar Kitty" },
  { id: "digital-rain", name: "Digital Rain" },
  { id: "frutiger-aero", name: "Frutiger Aero" },
  { id: "opium-archive", name: "Opium Archive" },
];

export const themeShot = (theme: Theme, screen: ThemeScreen) => `shots/theme-${theme.id}-${screen}.webp`;
