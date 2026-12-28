import type { CSSProperties } from "react";
import type { ProfileLink, ProfileShowcaseItem, ProfileStyle } from "../api/types";

export type ProfileLayoutId = "classic" | "centered" | "editorial" | "immersive";
export type ProfileBackgroundMode = "banner" | "ambient_track" | "custom" | "none";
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
  background_mode: "banner",
  background_url: null,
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
    descRu: "Широкий баннер и аватар слева",
    descEn: "Wide banner with left avatar",
  },
  {
    id: "centered",
    labelRu: "По центру",
    labelEn: "Centered",
    descRu: "Симметричная шапка по центру",
    descEn: "Symmetrical centered hero",
  },
  {
    id: "editorial",
    labelRu: "Журнальный",
    labelEn: "Editorial",
    descRu: "Крупный ник и компактный аватар",
    descEn: "Bold display name & compact avatar",
  },
  {
    id: "immersive",
    labelRu: "Погружение",
    labelEn: "Immersive",
    descRu: "Баннер на всю карточку со стеклом",
    descEn: "Full-bleed glass card backdrop",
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
  return {
    accent_color: isValidHexColor(raw.accent_color) ? raw.accent_color!.toLowerCase() : null,
    banner_pos_x: clampNumber(raw.banner_pos_x, 0, 100, 50),
    banner_pos_y: clampNumber(raw.banner_pos_y, 0, 100, 50),
    banner_zoom: clampNumber(raw.banner_zoom, 1, 2.2, 1),
    background_mode: isValidBgMode(raw.background_mode) ? raw.background_mode : "banner",
    background_url: raw.background_url?.trim() || null,
    layout: isValidLayout(raw.layout) ? raw.layout : "classic",
    name_font: isValidFont(raw.name_font) ? raw.name_font : "default",
    name_effect: isValidEffect(raw.name_effect) ? raw.name_effect : "none",
  };
}

export function isValidHexColor(v?: string | null): boolean {
  return typeof v === "string" && /^#[0-9a-fA-F]{6}$/.test(v.trim());
}

function clampNumber(val: unknown, min: number, max: number, fallback: number): number {
  if (typeof val !== "number" || !Number.isFinite(val)) return fallback;
  return Math.min(max, Math.max(min, val));
}

function isValidBgMode(v: string): v is ProfileBackgroundMode {
  return v === "banner" || v === "ambient_track" || v === "custom" || v === "none";
}

function isValidLayout(v: string): v is ProfileLayoutId {
  return v === "classic" || v === "centered" || v === "editorial" || v === "immersive";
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
  return {
    objectPosition: `${x.toFixed(1)}% ${y.toFixed(1)}%`,
    transform: zoom > 1.001 ? `scale(${zoom.toFixed(3)})` : undefined,
    transformOrigin: `${x.toFixed(1)}% ${y.toFixed(1)}%`,
  };
}

export function profileAccentCssVar(accentColor?: string | null): CSSProperties | undefined {
  if (!isValidHexColor(accentColor)) return undefined;
  return { "--prof-accent": accentColor!.toLowerCase() } as CSSProperties;
}

export function profileNameClassNames(
  font: string | undefined,
  effect: string | undefined,
  hasAccent: boolean,
): string {
  const safeFont = font && isValidFont(font) ? font : "default";
  const safeEffect = effect && isValidEffect(effect) ? effect : "none";
  const classes = [`prof-font-${safeFont}`, `prof-fx-${safeEffect}`];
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
  },
): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}
