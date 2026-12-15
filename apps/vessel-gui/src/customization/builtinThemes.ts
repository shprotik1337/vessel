import type { ThemePreset } from "./types";

/** Образец палитры для превью карточки «Своя» на экране «Темы». */
export const BUILTIN_THEMES: ThemePreset[] = [
  {
    id: "nord",
    name: "Nord",
    desc: "Ледяной нордический лазурный стиль",
    accentColor: "#38bdf8",
    secondaryColor: "#0369a1",
    appBgColor: "#060f17",
    sidebarBgColor: "#0a1724",
    playerBgColor: "#0a1724",
    cardBgColor: "#102336",
    textColor: "#f0f9ff",
    glassMode: true,
    glassOpacity: 0.72,
  },
];

export const DARK_THEME_PRESET: ThemePreset = {
  id: "dark",
  name: "Тёмная",
  desc: "Глубокая тёмная палитра (AMOLED)",
  themeMode: "dark",
  accentColor: "#ffffff",
  secondaryColor: "#000000",
  appBgColor: "#000000",
  sidebarBgColor: "#000000",
  playerBgColor: "#000000",
  cardBgColor: "#000000",
  textColor: "#ffffff",
  glassMode: true,
  glassOpacity: 0.35,
  windowOpacity: 35,
  glassForce: 55,
  backdropBlur: 10,
  ambientMode: "dynamic",
};

export const LIGHT_THEME_PRESET: ThemePreset = {
  id: "light",
  name: "Светлая",
  desc: "Чистая светлая палитра",
  themeMode: "light",
  accentColor: "#111114",
  secondaryColor: "#e4e4e7",
  appBgColor: "#ffffff",
  sidebarBgColor: "#ffffff",
  playerBgColor: "#ffffff",
  cardBgColor: "#f4f4f6",
  textColor: "#111114",
  glassMode: true,
  glassOpacity: 0.35,
  windowOpacity: 35,
  glassForce: 55,
  backdropBlur: 10,
  ambientMode: "dynamic",
};
