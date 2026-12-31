import {
  contrastColorForHex,
  tierArtworkSrc,
  type TierBoard,
  type TierCardItem,
} from "./types";

const MAX_CONCURRENT_EXPORT_FETCHES = 5;
const FETCH_TIMEOUT_MS = 8000;
const MAX_CANVAS_HEIGHT_PX = 15_000;

function drawRoundedRect(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
) {
  const radius = Math.min(r, w / 2, h / 2);
  ctx.beginPath();
  ctx.moveTo(x + radius, y);
  ctx.arcTo(x + w, y, x + w, y + h, radius);
  ctx.arcTo(x + w, y + h, x, y + h, radius);
  ctx.arcTo(x, y + h, x, y, radius);
  ctx.arcTo(x, y, x + w, y, radius);
  ctx.closePath();
}

function truncateText(ctx: CanvasRenderingContext2D, text: string, maxWidth: number): string {
  if (ctx.measureText(text).width <= maxWidth) return text;
  let s = text;
  while (s.length > 1 && ctx.measureText(`${s}…`).width > maxWidth) {
    s = s.slice(0, -1);
  }
  return `${s}…`;
}

function wrapTwoLines(ctx: CanvasRenderingContext2D, text: string, maxWidth: number): string[] {
  if (ctx.measureText(text).width <= maxWidth) return [text];
  const words = text.split(/\s+/).filter(Boolean);
  if (words.length <= 1) {
    return [truncateText(ctx, text, maxWidth)];
  }
  let line1 = "";
  let idx = 0;
  for (; idx < words.length; idx++) {
    const cand = line1 ? `${line1} ${words[idx]}` : words[idx];
    if (ctx.measureText(cand).width <= maxWidth) {
      line1 = cand;
    } else {
      break;
    }
  }
  if (!line1) {
    line1 = truncateText(ctx, words[0], maxWidth);
    idx = 1;
  }
  const rest = words.slice(idx).join(" ");
  if (!rest) return [line1];
  return [line1, truncateText(ctx, rest, maxWidth)];
}

async function loadImageForCanvas(resolvedUrl: string): Promise<HTMLImageElement | null> {
  if (resolvedUrl.startsWith("data:")) {
    return new Promise((resolve) => {
      const img = new Image();
      img.onload = () => resolve(img);
      img.onerror = () => resolve(null);
      img.src = resolvedUrl;
    });
  }

  const controller = new AbortController();
  const timer = window.setTimeout(() => controller.abort(), FETCH_TIMEOUT_MS);
  try {
    const resp = await fetch(resolvedUrl, { signal: controller.signal });
    if (!resp.ok) return null;
    const blob = await resp.blob();
    const objUrl = URL.createObjectURL(blob);
    try {
      return await new Promise<HTMLImageElement | null>((resolve) => {
        const el = new Image();
        el.onload = () => resolve(el);
        el.onerror = () => resolve(null);
        el.src = objUrl;
      });
    } finally {
      URL.revokeObjectURL(objUrl);
    }
  } catch {
    return null;
  } finally {
    window.clearTimeout(timer);
  }
}

async function loadUniqueUrlsWithConcurrency(
  urls: string[],
  concurrency: number,
): Promise<Map<string, HTMLImageElement | null>> {
  const unique = Array.from(new Set(urls));
  const map = new Map<string, HTMLImageElement | null>();
  let cursor = 0;

  const worker = async () => {
    while (cursor < unique.length) {
      const url = unique[cursor++];
      map.set(url, await loadImageForCanvas(url));
    }
  };

  const workers = Array.from({ length: Math.min(concurrency, unique.length) }, () => worker());
  await Promise.all(workers);
  return map;
}

export async function renderTierBoardToPngBlob(board: TierBoard): Promise<Blob> {
  const padX = 28;
  const padTop = 26;
  const padBottom = 24;
  const headerH = 54;
  const labelW = 104;
  const rowGap = 8;
  const cellPad = 10;
  const cardGap = 8;
  const cardW = 86;
  const cardImgH = 86;
  const cardTextH = board.showLabels ? 28 : 0;
  const cardH = cardImgH + cardTextH;
  const cardsPerRow = 8;
  const contentW = cardsPerRow * cardW + (cardsPerRow - 1) * cardGap + cellPad * 2;
  const totalW = padX * 2 + labelW + contentW;

  // Предзагрузка обложек по единому кэшируемому URL (tierArtworkSrc) с дедупликацией и лимитом параллельности
  const placedItems: TierCardItem[] = [];
  const urlsToFetch: string[] = [];
  const itemUrlMap = new Map<string, string>();
  for (const tier of board.tiers) {
    for (const id of tier.itemIds) {
      const item = board.items[id];
      if (!item) continue;
      placedItems.push(item);
      const src = tierArtworkSrc(item.artworkUrl);
      if (src) {
        itemUrlMap.set(item.id, src);
        urlsToFetch.push(src);
      }
    }
  }

  const imageByUrl = await loadUniqueUrlsWithConcurrency(
    urlsToFetch,
    MAX_CONCURRENT_EXPORT_FETCHES,
  );

  // Расчёт высоты каждой строки
  const rowHeights = board.tiers.map((tier) => {
    const count = tier.itemIds.filter((id) => Boolean(board.items[id])).length;
    const lines = Math.max(1, Math.ceil(count / cardsPerRow));
    return Math.max(106, cellPad * 2 + lines * cardH + (lines - 1) * cardGap);
  });

  const boardHeight =
    rowHeights.reduce((sum, h) => sum + h, 0) +
    Math.max(0, board.tiers.length - 1) * rowGap;
  const totalH = padTop + headerH + boardHeight + padBottom;

  // Защита от превышения максимального размера GPU/2D-canvas в Chromium (16384px)
  const scale = Math.max(0.5, Math.min(2, MAX_CANVAS_HEIGHT_PX / Math.max(1, totalH)));

  const canvas = document.createElement("canvas");
  canvas.width = Math.round(totalW * scale);
  canvas.height = Math.round(totalH * scale);
  const ctx = canvas.getContext("2d");
  if (!ctx) {
    throw new Error("Canvas context недоступен");
  }
  ctx.scale(scale, scale);

  // AMOLED-фон с мягким верхним свечением
  ctx.fillStyle = "#08080a";
  ctx.fillRect(0, 0, totalW, totalH);
  const glow = ctx.createRadialGradient(totalW * 0.18, 0, 10, totalW * 0.18, 0, totalW * 0.7);
  glow.addColorStop(0, "rgba(255, 198, 92, 0.10)");
  glow.addColorStop(1, "rgba(8, 8, 10, 0)");
  ctx.fillStyle = glow;
  ctx.fillRect(0, 0, totalW, totalH);

  // Шапка
  ctx.fillStyle = "#ffffff";
  ctx.font = "800 24px Inter, system-ui, -apple-system, sans-serif";
  ctx.textBaseline = "middle";
  ctx.textAlign = "left";
  ctx.fillText(truncateText(ctx, board.title || "Тир-лист", totalW - padX * 2 - 190), padX, padTop + 18);

  ctx.fillStyle = "rgba(255, 255, 255, 0.50)";
  ctx.font = "600 12px Inter, system-ui, -apple-system, sans-serif";
  ctx.textAlign = "right";
  ctx.fillText("Vessel · Елисей Pro", totalW - padX, padTop + 18);

  // Строки тиров
  let cursorY = padTop + headerH;
  for (let i = 0; i < board.tiers.length; i++) {
    const tier = board.tiers[i];
    const rowH = rowHeights[i];

    ctx.save();
    drawRoundedRect(ctx, padX, cursorY, totalW - padX * 2, rowH, 12);
    ctx.fillStyle = "#121216";
    ctx.fill();
    ctx.clip();

    // Левая плашка тира
    ctx.fillStyle = tier.color;
    ctx.fillRect(padX, cursorY, labelW, rowH);

    // Текст плашки (перенос до 2 строк при длинном названии)
    const labelText = tier.label.trim() || "?";
    ctx.fillStyle = contrastColorForHex(tier.color);
    const fontSize = labelText.length <= 2 ? 28 : labelText.length <= 6 ? 18 : 13.5;
    ctx.font = `800 ${fontSize}px Inter, system-ui, -apple-system, sans-serif`;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    const labelLines = wrapTwoLines(ctx, labelText, labelW - 14);
    const lineHeight = fontSize * 1.2;
    const startY = cursorY + rowH / 2 - ((labelLines.length - 1) * lineHeight) / 2;
    labelLines.forEach((ln, li) => {
      ctx.fillText(ln, padX + labelW / 2, startY + li * lineHeight);
    });

    // Карточки в строке
    const validItems = tier.itemIds
      .map((id) => board.items[id])
      .filter((it): it is TierCardItem => Boolean(it));

    for (let idx = 0; idx < validItems.length; idx++) {
      const item = validItems[idx];
      const col = idx % cardsPerRow;
      const line = Math.floor(idx / cardsPerRow);
      const cx = padX + labelW + cellPad + col * (cardW + cardGap);
      const cy = cursorY + cellPad + line * (cardH + cardGap);

      ctx.save();
      drawRoundedRect(ctx, cx, cy, cardW, cardImgH, 9);
      ctx.fillStyle = "#1e1e24";
      ctx.fill();
      ctx.clip();

      const url = itemUrlMap.get(item.id);
      const img = url ? imageByUrl.get(url) : null;
      if (img && img.naturalWidth > 0 && img.naturalHeight > 0) {
        const minSide = Math.min(img.naturalWidth, img.naturalHeight);
        const sx = (img.naturalWidth - minSide) / 2;
        const sy = (img.naturalHeight - minSide) / 2;
        ctx.drawImage(img, sx, sy, minSide, minSide, cx, cy, cardW, cardImgH);
      } else {
        ctx.fillStyle = "rgba(255,255,255,0.45)";
        ctx.font = "700 22px Inter, system-ui, sans-serif";
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText((item.title[0] || "♪").toUpperCase(), cx + cardW / 2, cy + cardImgH / 2);
      }
      ctx.restore();

      if (board.showLabels) {
        ctx.textAlign = "left";
        ctx.textBaseline = "top";
        ctx.fillStyle = "#f4f4f5";
        ctx.font = "600 10.5px Inter, system-ui, sans-serif";
        ctx.fillText(truncateText(ctx, item.title, cardW), cx, cy + cardImgH + 4);
        if (item.subtitle) {
          ctx.fillStyle = "rgba(255,255,255,0.56)";
          ctx.font = "500 9.5px Inter, system-ui, sans-serif";
          ctx.fillText(truncateText(ctx, item.subtitle, cardW), cx, cy + cardImgH + 16);
        }
      }
    }

    ctx.restore();
    cursorY += rowH + rowGap;
  }

  return new Promise<Blob>((resolve, reject) => {
    canvas.toBlob(
      (blob) => {
        if (blob) resolve(blob);
        else reject(new Error("Не удалось сформировать PNG"));
      },
      "image/png",
    );
  });
}

export function triggerBlobDownload(blob: Blob, filename: string): void {
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 4000);
}
