import {
  MAX_CARDS_PER_BOARD,
  compactTrackRef,
  createEmptyBoard,
  isSafeTierArtworkUrl,
  type TierBoard,
  type TierCardItem,
  type TierCardKind,
} from "./types";
import type { TrackRef } from "../../../api/types";

const STORAGE_PREFIX = "vessel:tierlists:v1:";
const MAX_BOARDS = 20;
const MAX_UPLOAD_FILE_BYTES = 10 * 1024 * 1024;
const MAX_UPLOAD_DIMENSION = 8192;
const MAX_UPLOAD_PIXELS = 40_000_000;
const VALID_CARD_KINDS = new Set<TierCardKind>(["track", "album", "artist", "image"]);
const FORBIDDEN_KEYS = new Set(["__proto__", "prototype", "constructor"]);

interface StoredBoardsState {
  activeBoardId: string;
  boards: TierBoard[];
}

function storageKey(userId: string | null): string {
  return `${STORAGE_PREFIX}${userId || "guest"}`;
}

function sanitizeCardItem(key: string, raw: unknown): TierCardItem | null {
  if (FORBIDDEN_KEYS.has(key) || !raw || typeof raw !== "object" || Array.isArray(raw)) {
    return null;
  }
  const obj = raw as Partial<TierCardItem>;
  const id = typeof obj.id === "string" && obj.id && !FORBIDDEN_KEYS.has(obj.id) ? obj.id : key;
  const kind: TierCardKind =
    typeof obj.kind === "string" && VALID_CARD_KINDS.has(obj.kind as TierCardKind)
      ? (obj.kind as TierCardKind)
      : "track";
  const title =
    typeof obj.title === "string" && obj.title.trim()
      ? obj.title.slice(0, 120)
      : "Без названия";
  const subtitle = typeof obj.subtitle === "string" ? obj.subtitle.slice(0, 120) : "";
  const artworkUrl = isSafeTierArtworkUrl(obj.artworkUrl) ? obj.artworkUrl.trim() : null;
  const provider = typeof obj.provider === "string" ? obj.provider.slice(0, 32) : undefined;

  let track: TrackRef | undefined;
  if (
    obj.track &&
    typeof obj.track === "object" &&
    typeof obj.track.id === "string" &&
    typeof obj.track.provider === "string" &&
    typeof obj.track.title === "string"
  ) {
    track = compactTrackRef(obj.track as TrackRef);
  }

  return {
    id,
    kind,
    title,
    subtitle,
    artworkUrl,
    provider,
    track,
  };
}

function sanitizeBoard(raw: unknown): TierBoard | null {
  if (!raw || typeof raw !== "object") return null;
  const obj = raw as Partial<TierBoard>;
  if (typeof obj.id !== "string" || !obj.id) return null;
  if (!Array.isArray(obj.tiers) || obj.tiers.length === 0) return null;

  const rawItems =
    obj.items && typeof obj.items === "object" && !Array.isArray(obj.items)
      ? (obj.items as Record<string, unknown>)
      : {};
  const cleanItems: Record<string, TierCardItem> = Object.create(null);
  let count = 0;
  for (const key of Object.keys(rawItems)) {
    if (count >= MAX_CARDS_PER_BOARD) break;
    const sanitized = sanitizeCardItem(key, rawItems[key]);
    if (sanitized) {
      cleanItems[sanitized.id] = sanitized;
      count += 1;
    }
  }
  const hasItem = (id: string) => Object.prototype.hasOwnProperty.call(cleanItems, id);
  const seenPlaced = new Set<string>();

  const tiers = obj.tiers
    .filter((t): t is TierBoard["tiers"][number] => Boolean(t && typeof t.id === "string"))
    .slice(0, 16)
    .map((t) => {
      const cleanIds: string[] = [];
      if (Array.isArray(t.itemIds)) {
        for (const id of t.itemIds) {
          if (typeof id === "string" && hasItem(id) && !seenPlaced.has(id)) {
            seenPlaced.add(id);
            cleanIds.push(id);
          }
        }
      }
      return {
        id: t.id,
        label: typeof t.label === "string" ? t.label.slice(0, 32) : "?",
        color:
          typeof t.color === "string" && /^#[0-9a-f]{6}$/i.test(t.color)
            ? t.color
            : "#ff7f7f",
        itemIds: cleanIds,
      };
    });

  if (tiers.length === 0) return null;

  const poolIds: string[] = [];
  if (Array.isArray(obj.poolIds)) {
    for (const id of obj.poolIds) {
      if (typeof id === "string" && hasItem(id) && !seenPlaced.has(id)) {
        seenPlaced.add(id);
        poolIds.push(id);
      }
    }
  }
  for (const id of Object.keys(cleanItems)) {
    if (!seenPlaced.has(id)) {
      seenPlaced.add(id);
      poolIds.push(id);
    }
  }

  // Переводим в обычный plain object для JSON.stringify
  const plainItems: Record<string, TierCardItem> = {};
  for (const id of Object.keys(cleanItems)) {
    plainItems[id] = cleanItems[id];
  }

  return {
    id: obj.id,
    title: typeof obj.title === "string" && obj.title.trim() ? obj.title.slice(0, 80) : "Мой тир-лист",
    tiers,
    poolIds,
    items: plainItems,
    showLabels: obj.showLabels !== false,
    updatedAt: typeof obj.updatedAt === "number" ? obj.updatedAt : Date.now(),
  };
}

export function loadTierBoards(userId: string | null, defaultTitle: string): StoredBoardsState {
  try {
    const raw = localStorage.getItem(storageKey(userId));
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<StoredBoardsState>;
      const boards = Array.isArray(parsed.boards)
        ? parsed.boards.map(sanitizeBoard).filter((b): b is TierBoard => b !== null).slice(0, MAX_BOARDS)
        : [];
      if (boards.length > 0) {
        const activeBoardId =
          typeof parsed.activeBoardId === "string" &&
          boards.some((b) => b.id === parsed.activeBoardId)
            ? parsed.activeBoardId
            : boards[0].id;
        return { activeBoardId, boards };
      }
    }
  } catch {
    // ignore storage errors
  }
  const initial = createEmptyBoard(defaultTitle);
  return { activeBoardId: initial.id, boards: [initial] };
}

export function saveTierBoards(userId: string | null, state: StoredBoardsState): boolean {
  try {
    const trimmed: StoredBoardsState = {
      activeBoardId: state.activeBoardId,
      boards: state.boards.slice(0, MAX_BOARDS),
    };
    localStorage.setItem(storageKey(userId), JSON.stringify(trimmed));
    return true;
  } catch {
    return false;
  }
}

/** Сжимает локальную картинку в квадратный 220×220 data URL с защитой от image-бомб */
export async function compressImageFileToDataUrl(file: File): Promise<string> {
  if (file.size <= 0 || file.size > MAX_UPLOAD_FILE_BYTES) {
    throw new Error("Файл слишком большой (максимум 10 МБ)");
  }
  const objectUrl = URL.createObjectURL(file);
  try {
    const img = await new Promise<HTMLImageElement>((resolve, reject) => {
      const el = new Image();
      el.onload = () => resolve(el);
      el.onerror = () => reject(new Error("Не удалось прочитать изображение"));
      el.src = objectUrl;
    });
    const w = img.naturalWidth || img.width;
    const h = img.naturalHeight || img.height;
    if (
      w <= 0 ||
      h <= 0 ||
      w > MAX_UPLOAD_DIMENSION ||
      h > MAX_UPLOAD_DIMENSION ||
      w * h > MAX_UPLOAD_PIXELS
    ) {
      throw new Error("Слишком высокое разрешение изображения");
    }

    const size = 220;
    const canvas = document.createElement("canvas");
    canvas.width = size;
    canvas.height = size;
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("Canvas недоступен");

    const minSide = Math.min(w, h);
    const sx = (w - minSide) / 2;
    const sy = (h - minSide) / 2;
    ctx.drawImage(img, sx, sy, minSide, minSide, 0, 0, size, size);
    const webp = canvas.toDataURL("image/webp", 0.86);
    if (webp.startsWith("data:image/webp")) return webp;
    return canvas.toDataURL("image/jpeg", 0.86);
  } finally {
    URL.revokeObjectURL(objectUrl);
  }
}
