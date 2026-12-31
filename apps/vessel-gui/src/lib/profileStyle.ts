import type { CSSProperties } from "react";
import type { ProfileLink, ProfileShowcaseItem, ProfileStyle } from "../api/types";

export type ProfileLayoutId = "classic" | "sidebar" | "centered" | "immersive";
export type ProfileBackgroundMode = "color" | "custom" | "banner" | "ambient_track" | "none";
export type ProfileNameFontId =
  | "default"
  | "display"
  | "mono"
  | "serif"
  | "handwritten"
  | "pixel"
  | "rounded";
export type ProfileNameEffectId =
  | "none"
  | "shimmer"
  | "glow"
  | "gradient"
  | "outline"
  | "shadow3d";
export type ProfileLinkKind =
  | "telegram"
  | "discord"
  | "vk"
  | "soundcloud"
  | "youtube"
  | "github"
  | "custom";

export const DEFAULT_PROFILE_STYLE: ProfileStyle = {
  accent_color: null,
  banner_pos_x: 50,
  banner_pos_y: 50,
  banner_zoom: 1,
  banner_blur: 0,
  banner_dim: 15,
  background_mode: "banner",
  background_url: null,
  background_color: null,
  background_blur: 0,
  background_dim: 45,
  layout: "classic",
  name_font: "default",
  name_effect: "none",
};

export const PROFILE_ACCENT_SWATCHES: readonly { hex: string; labelRu: string; labelEn: string }[] = [
  { hex: "#ff3864", labelRu: "Малиновый", labelEn: "Crimson" },
  { hex: "#f97316", labelRu: "Янтарный", labelEn: "Amber" },
  { hex: "#eab308", labelRu: "Золотой", labelEn: "Gold" },
  { hex: "#22c55e", labelRu: "Изумрудный", labelEn: "Emerald" },
  { hex: "#06b6d4", labelRu: "Бирюзовый", labelEn: "Cyan" },
  { hex: "#3b82f6", labelRu: "Кобальт", labelEn: "Cobalt" },
  { hex: "#6366f1", labelRu: "Индиго", labelEn: "Indigo" },
  { hex: "#a855f7", labelRu: "Фиолетовый", labelEn: "Violet" },
  { hex: "#ec4899", labelRu: "Розовый", labelEn: "Magenta" },
  { hex: "#f4f4f5", labelRu: "Жемчужный", labelEn: "Pearl" },
];

export const PROFILE_BG_COLOR_SWATCHES: readonly { hex: string; labelRu: string; labelEn: string }[] = [
  { hex: "#2e1065", labelRu: "Глубокий фиолетовый", labelEn: "Deep Violet" },
  { hex: "#4c0519", labelRu: "Бордовый", labelEn: "Burgundy" },
  { hex: "#0c1e35", labelRu: "Полуночный синий", labelEn: "Midnight Blue" },
  { hex: "#052e16", labelRu: "Тёмный изумруд", labelEn: "Deep Emerald" },
  { hex: "#27180c", labelRu: "Тёплый янтарь", labelEn: "Warm Amber" },
  { hex: "#1e1b4b", labelRu: "Ночной индиго", labelEn: "Night Indigo" },
  { hex: "#3b0764", labelRu: "Аметист", labelEn: "Amethyst" },
  { hex: "#18181b", labelRu: "Графит", labelEn: "Graphite" },
];

export const PROFILE_LAYOUT_OPTIONS: readonly {
  id: ProfileLayoutId;
  labelRu: string;
  labelEn: string;
  descRu: string;
  descEn: string;
}[] = [
  {
    id: "classic",
    labelRu: "Классический",
    labelEn: "Classic",
    descRu: "Широкий баннер сверху, статистика и витрина ниже",
    descEn: "Wide banner on top, stats and showcase below",
  },
  {
    id: "sidebar",
    labelRu: "Боковая панель",
    labelEn: "Sidebar Card",
    descRu: "Карточка профиля слева + сетка контента справа",
    descEn: "Left profile card + right content bento grid",
  },
  {
    id: "centered",
    labelRu: "По центру",
    labelEn: "Centered",
    descRu: "Симметричная шапка по центру и крупная витрина",
    descEn: "Centered profile hero with prominent showcase",
  },
  {
    id: "immersive",
    labelRu: "Погружение",
    labelEn: "Immersive",
    descRu: "Панорамная сцена с крупным ником и стеклом",
    descEn: "Full-bleed panoramic hero with editorial typography",
  },
];

export const PROFILE_FONT_OPTIONS: readonly {
  id: ProfileNameFontId;
  labelRu: string;
  labelEn: string;
}[] = [
  { id: "default", labelRu: "По умолчанию", labelEn: "Default" },
  { id: "display", labelRu: "Акцентный", labelEn: "Display" },
  { id: "mono", labelRu: "Моно", labelEn: "Mono" },
  { id: "serif", labelRu: "Антиква", labelEn: "Serif" },
  { id: "handwritten", labelRu: "Рукописный", labelEn: "Handwritten" },
  { id: "pixel", labelRu: "Пиксель", labelEn: "Pixel" },
  { id: "rounded", labelRu: "Округлый", labelEn: "Rounded" },
];

export const PROFILE_EFFECT_OPTIONS: readonly {
  id: ProfileNameEffectId;
  labelRu: string;
  labelEn: string;
}[] = [
  { id: "none", labelRu: "Обычный", labelEn: "None" },
  { id: "shimmer", labelRu: "Перелив", labelEn: "Shimmer" },
  { id: "glow", labelRu: "Неон", labelEn: "Neon Glow" },
  { id: "gradient", labelRu: "Градиент", labelEn: "Gradient" },
  { id: "outline", labelRu: "Контур", labelEn: "Outline" },
  { id: "shadow3d", labelRu: "Объём 3D", labelEn: "3D Depth" },
];

export const PROFILE_LINK_PRESETS: readonly {
  kind: ProfileLinkKind;
  label: string;
  placeholder: string;
  prefix: string;
}[] = [
  { kind: "telegram", label: "Telegram", placeholder: "https://t.me/username", prefix: "https://t.me/" },
  { kind: "discord", label: "Discord", placeholder: "https://discord.gg/...", prefix: "https://discord.gg/" },
  { kind: "vk", label: "VK", placeholder: "https://vk.com/username", prefix: "https://vk.com/" },
  { kind: "soundcloud", label: "SoundCloud", placeholder: "https://soundcloud.com/...", prefix: "https://soundcloud.com/" },
  { kind: "youtube", label: "YouTube", placeholder: "https://youtube.com/@...", prefix: "https://youtube.com/@" },
  { kind: "github", label: "GitHub", placeholder: "https://github.com/...", prefix: "https://github.com/" },
  { kind: "custom", label: "Своя ссылка", placeholder: "https://example.com", prefix: "https://" },
];

export function normalizeProfileStyle(raw?: ProfileStyle | null): ProfileStyle {
  if (!raw) return { ...DEFAULT_PROFILE_STYLE };
  const rawLayout = raw.layout === "editorial" ? "immersive" : raw.layout;
  return {
    accent_color: isValidHexColor(raw.accent_color) ? raw.accent_color!.toLowerCase() : null,
    banner_pos_x: clampNumber(raw.banner_pos_x, 0, 100, 50),
    banner_pos_y: clampNumber(raw.banner_pos_y, 0, 100, 50),
    banner_zoom: clampNumber(raw.banner_zoom, 1, 2.2, 1),
    banner_blur: clampNumber(raw.banner_blur, 0, 16, 0),
    banner_dim: clampNumber(raw.banner_dim, 0, 75, 15),
    background_mode: isValidBgMode(raw.background_mode) ? raw.background_mode : "banner",
    background_url: raw.background_url?.trim() || null,
    background_color: isValidHexColor(raw.background_color) ? raw.background_color!.toLowerCase() : null,
    background_blur: clampNumber(raw.background_blur, 0, 24, 0),
    background_dim: clampNumber(raw.background_dim, 0, 85, 45),
    layout: isValidLayout(rawLayout) ? rawLayout : "classic",
    name_font: isValidFont(raw.name_font) ? raw.name_font : "default",
    name_effect: isValidEffect(raw.name_effect) ? raw.name_effect : "none",
  };
}

export function isValidHexColor(v?: string | null): boolean {
  return typeof v === "string" && /^#[0-9a-fA-F]{6}$/.test(v.trim());
}

export function computeContrastText(hex: string): string {
  const clean = hex.replace("#", "");
  const r = parseInt(clean.slice(0, 2), 16) / 255;
  const g = parseInt(clean.slice(2, 4), 16) / 255;
  const b = parseInt(clean.slice(4, 6), 16) / 255;
  const lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
  return lum > 0.56 ? "#0b0b0e" : "#ffffff";
}

function clampNumber(val: unknown, min: number, max: number, fallback: number): number {
  if (typeof val !== "number" || !Number.isFinite(val)) return fallback;
  return Math.min(max, Math.max(min, val));
}

function isValidBgMode(v: string): v is ProfileBackgroundMode {
  return v === "color" || v === "banner" || v === "ambient_track" || v === "custom" || v === "none";
}

function isValidLayout(v: string): v is ProfileLayoutId {
  return v === "classic" || v === "sidebar" || v === "centered" || v === "immersive";
}

function isValidFont(v: string): v is ProfileNameFontId {
  return (
    v === "default" ||
    v === "display" ||
    v === "mono" ||
    v === "serif" ||
    v === "handwritten" ||
    v === "pixel" ||
    v === "rounded"
  );
}

function isValidEffect(v: string): v is ProfileNameEffectId {
  return (
    v === "none" ||
    v === "shimmer" ||
    v === "glow" ||
    v === "gradient" ||
    v === "outline" ||
    v === "shadow3d"
  );
}

export function profileBannerImgStyle(style: ProfileStyle): CSSProperties {
  const x = clampNumber(style.banner_pos_x, 0, 100, 50);
  const y = clampNumber(style.banner_pos_y, 0, 100, 50);
  const zoom = clampNumber(style.banner_zoom, 1, 2.2, 1);
  const blur = clampNumber(style.banner_blur, 0, 16, 0);
  return {
    objectPosition: `${x.toFixed(1)}% ${y.toFixed(1)}%`,
    transform: zoom > 1.001 ? `scale(${zoom.toFixed(3)})` : blur > 0.1 ? "scale(1.06)" : undefined,
    transformOrigin: `${x.toFixed(1)}% ${y.toFixed(1)}%`,
    filter: blur > 0.1 ? `blur(${blur.toFixed(1)}px)` : undefined,
  };
}

export function profileBackgroundImgStyle(style: ProfileStyle): CSSProperties {
  const blur = clampNumber(style.background_blur, 0, 24, 0);
  if (blur > 0.1) {
    return {
      filter: `blur(${blur.toFixed(1)}px)`,
      transform: "scale(1.06)",
    };
  }
  return {};
}

export function profileAccentCssVar(accentColor?: string | null): CSSProperties | undefined {
  if (!isValidHexColor(accentColor)) return undefined;
  const hex = accentColor!.toLowerCase();
  return {
    "--prof-accent": hex,
    "--prof-accent-contrast": computeContrastText(hex),
  } as CSSProperties;
}

export function profileStyleCssVars(style: ProfileStyle): CSSProperties {
  const vars: Record<string, string> = {
    "--prof-bg-blur": `${clampNumber(style.background_blur, 0, 24, 0).toFixed(1)}px`,
    "--prof-bg-dim": (clampNumber(style.background_dim, 0, 85, 45) / 100).toFixed(2),
    "--prof-banner-blur": `${clampNumber(style.banner_blur, 0, 16, 0).toFixed(1)}px`,
    "--prof-banner-dim": (clampNumber(style.banner_dim, 0, 75, 15) / 100).toFixed(2),
  };
  if (isValidHexColor(style.accent_color)) {
    const hex = style.accent_color!.toLowerCase();
    vars["--prof-accent"] = hex;
    vars["--prof-accent-contrast"] = computeContrastText(hex);
  }
  const bgHex = isValidHexColor(style.background_color)
    ? style.background_color!.toLowerCase()
    : isValidHexColor(style.accent_color)
      ? style.accent_color!.toLowerCase()
      : null;
  if (bgHex) {
    vars["--prof-bg-color"] = bgHex;
  }
  return vars as CSSProperties;
}

export function profileNameClassNames(
  font: string | undefined | null,
  effect: string | undefined | null,
  hasAccent: boolean,
): string {
  const safeFont = font && isValidFont(font) ? font : "default";
  const safeEffect = effect && isValidEffect(effect) ? effect : "none";
  const classes = ["prof-styled-name", `prof-font-${safeFont}`, `prof-fx-${safeEffect}`];
  if (hasAccent) classes.push("prof-has-accent");
  return classes.join(" ");
}

export function normalizeLinkUrlInput(kind: ProfileLinkKind, raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed) return "";
  if (/^https:\/\//i.test(trimmed)) return trimmed;
  if (/^http:\/\//i.test(trimmed)) return `https://${trimmed.slice(7)}`;
  const cleanedHandle = trimmed.replace(/^@+/, "");
  switch (kind) {
    case "telegram":
      return `https://t.me/${cleanedHandle}`;
    case "vk":
      return `https://vk.com/${cleanedHandle}`;
    case "github":
      return `https://github.com/${cleanedHandle}`;
    case "soundcloud":
      return `https://soundcloud.com/${cleanedHandle}`;
    case "youtube":
      return `https://youtube.com/@${cleanedHandle}`;
    case "discord":
      return trimmed.includes(".") ? `https://${trimmed}` : `https://discord.gg/${cleanedHandle}`;
    default:
      return `https://${trimmed}`;
  }
}

export function isAnimatedImageFile(file: File): boolean {
  const type = file.type.toLowerCase();
  const name = file.name.toLowerCase();
  return type === "image/gif" || name.endsWith(".gif");
}

export async function isAnimatedWebpBytes(buf: ArrayBuffer): Promise<boolean> {
  const bytes = new Uint8Array(buf);
  if (bytes.length < 20) return false;
  if (
    bytes[0] !== 0x52 ||
    bytes[1] !== 0x49 ||
    bytes[2] !== 0x46 ||
    bytes[3] !== 0x46 ||
    bytes[8] !== 0x57 ||
    bytes[9] !== 0x45 ||
    bytes[10] !== 0x42 ||
    bytes[11] !== 0x50
  ) {
    return false;
  }
  let pos = 12;
  while (pos + 8 <= bytes.length) {
    const tag = String.fromCharCode(bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]);
    const size =
      bytes[pos + 4] |
      (bytes[pos + 5] << 8) |
      (bytes[pos + 6] << 16) |
      (bytes[pos + 7] << 24);
    if (tag === "VP8X" && pos + 9 <= bytes.length && (bytes[pos + 8] & 0x02) !== 0) {
      return true;
    }
    if (tag === "ANIM" || tag === "ANMF") return true;
    const padded = size + (size & 1);
    const next = pos + 8 + padded;
    if (next <= pos) break;
    pos = next;
  }
  return false;
}

export function fileToDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result || ""));
    reader.onerror = () => reject(new Error("Не удалось прочитать файл"));
    reader.readAsDataURL(file);
  });
}

export function areProfileStatesEqual(
  a: {
    displayName: string;
    avatarUrl: string;
    bannerUrl: string;
    status: string;
    bio: string;
    style: ProfileStyle;
    links: ProfileLink[];
    showcase: ProfileShowcaseItem[];
    favoriteArtists?: ProfileShowcaseItem[];
  },
  b: {
    displayName: string;
    avatarUrl: string;
    bannerUrl: string;
    status: string;
    bio: string;
    style: ProfileStyle;
    links: ProfileLink[];
    showcase: ProfileShowcaseItem[];
    favoriteArtists?: ProfileShowcaseItem[];
  },
): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}
