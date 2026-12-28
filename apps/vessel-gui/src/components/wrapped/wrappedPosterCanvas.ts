import type { WrappedResponse } from "../../api/types";
import { resolveArtworkUrl } from "../../lib/utils";

function loadImageForCanvas(url: string): Promise<HTMLImageElement | null> {
  return new Promise((resolve) => {
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => resolve(img);
    img.onerror = () => resolve(null);
    img.src = url;
  });
}

function drawRoundedRect(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
) {
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
}

function truncateText(ctx: CanvasRenderingContext2D, text: string, maxWidth: number): string {
  if (ctx.measureText(text).width <= maxWidth) return text;
  let out = text;
  while (out.length > 1 && ctx.measureText(`${out}…`).width > maxWidth) {
    out = out.slice(0, -1);
  }
  return `${out}…`;
}

function extractCoverPalette(img: HTMLImageElement | null): [[number, number, number], [number, number, number]] {
  const fallback: [[number, number, number], [number, number, number]] = [
    [98, 118, 198],
    [152, 92, 168],
  ];
  if (!img) return fallback;
  try {
    const sample = document.createElement("canvas");
    sample.width = 24;
    sample.height = 24;
    const sctx = sample.getContext("2d");
    if (!sctx) return fallback;
    sctx.drawImage(img, 0, 0, 24, 24);
    const data = sctx.getImageData(0, 0, 24, 24).data;
    let r1 = 0, g1 = 0, b1 = 0, c1 = 0;
    let r2 = 0, g2 = 0, b2 = 0, c2 = 0;
    for (let y = 0; y < 24; y++) {
      for (let x = 0; x < 24; x++) {
        const idx = (y * 24 + x) * 4;
        const r = data[idx], g = data[idx + 1], b = data[idx + 2];
        const lum = 0.299 * r + 0.587 * g + 0.114 * b;
        if (lum < 22 || lum > 245) continue;
        if (y < 12) {
          r1 += r; g1 += g; b1 += b; c1++;
        } else {
          r2 += r; g2 += g; b2 += b; c2++;
        }
      }
    }
    const p1: [number, number, number] = c1 > 0 ? [Math.round(r1 / c1), Math.round(g1 / c1), Math.round(b1 / c1)] : fallback[0];
    const p2: [number, number, number] = c2 > 0 ? [Math.round(r2 / c2), Math.round(g2 / c2), Math.round(b2 / c2)] : p1;
    return [p1, p2];
  } catch {
    return fallback;
  }
}

export async function renderWrappedPosterBlob(
  data: WrappedResponse,
  lang: "ru" | "en",
): Promise<Blob> {
  const W = 1080;
  const H = 1920;
  const canvas = document.createElement("canvas");
  canvas.width = W;
  canvas.height = H;
  const ctx = canvas.getContext("2d");
  if (!ctx) {
    throw new Error("Canvas 2D unavailable");
  }

  const rawCover =
    data.top_artists[0]?.artwork_url ||
    data.top_tracks[0]?.track.artwork_url ||
    null;
  const coverUrl = rawCover ? resolveArtworkUrl(rawCover) : "";
  const img = coverUrl ? await loadImageForCanvas(coverUrl) : null;
  const [[r1, g1, b1], [r2, g2, b2]] = extractCoverPalette(img);

  // 1. Глубокий AMOLED-фон Vessel + мягкая размытая подложка из самой обложки #1
  ctx.fillStyle = "#040406";
  ctx.fillRect(0, 0, W, H);

  if (img) {
    ctx.save();
    ctx.filter = "blur(95px) saturate(165%) brightness(0.62)";
    ctx.drawImage(img, -180, -180, W + 360, H + 360);
    ctx.restore();
  } else {
    const aura1 = ctx.createRadialGradient(W * 0.25, H * 0.18, 40, W * 0.25, H * 0.18, 820);
    aura1.addColorStop(0, `rgba(${r1}, ${g1}, ${b1}, 0.62)`);
    aura1.addColorStop(1, "rgba(0, 0, 0, 0)");
    ctx.fillStyle = aura1;
    ctx.fillRect(0, 0, W, H);

    const aura2 = ctx.createRadialGradient(W * 0.78, H * 0.78, 30, W * 0.78, H * 0.78, 760);
    aura2.addColorStop(0, `rgba(${r2}, ${g2}, ${b2}, 0.48)`);
    aura2.addColorStop(1, "rgba(0, 0, 0, 0)");
    ctx.fillStyle = aura2;
    ctx.fillRect(0, 0, W, H);
  }

  // Тёмная AMOLED-виньетка для читаемости
  const vig = ctx.createLinearGradient(0, 0, 0, H);
  vig.addColorStop(0, "rgba(0, 0, 0, 0.35)");
  vig.addColorStop(0.5, "rgba(0, 0, 0, 0.48)");
  vig.addColorStop(1, "rgba(0, 0, 0, 0.82)");
  ctx.fillStyle = vig;
  ctx.fillRect(0, 0, W, H);

  // 2. Стеклянная карточка Vessel без обводок
  const cardX = 72;
  const cardY = 120;
  const cardW = W - cardX * 2;
  const cardH = H - 240;
  ctx.save();
  drawRoundedRect(ctx, cardX, cardY, cardW, cardH, 54);
  ctx.fillStyle = "rgba(10, 10, 14, 0.62)";
  ctx.shadowColor = "rgba(0, 0, 0, 0.65)";
  ctx.shadowBlur = 90;
  ctx.shadowOffsetY = 28;
  ctx.fill();
  ctx.restore();

  // 3. Главная обложка
  const coverSize = 540;
  const coverX = (W - coverSize) / 2;
  const coverY = cardY + 92;

  ctx.save();
  ctx.shadowColor = "rgba(0,0,0,0.65)";
  ctx.shadowBlur = 64;
  ctx.shadowOffsetY = 24;
  drawRoundedRect(ctx, coverX, coverY, coverSize, coverSize, 38);
  ctx.fillStyle = "#16161b";
  ctx.fill();
  ctx.restore();

  if (img) {
    ctx.save();
    drawRoundedRect(ctx, coverX, coverY, coverSize, coverSize, 38);
    ctx.clip();
    ctx.drawImage(img, coverX, coverY, coverSize, coverSize);
    ctx.restore();
  }

  // 4. Две колонки: Топ исполнителей и Топ треков (с жёстким truncate по ширине колонки)
  const colY = coverY + coverSize + 92;
  const leftX = cardX + 64;
  const colGap = 48;
  const colMaxW = (cardW - 128 - colGap) / 2;
  const rightX = leftX + colMaxW + colGap;

  ctx.fillStyle = "rgba(255,255,255,0.56)";
  ctx.font = "700 26px Inter, system-ui, sans-serif";
  ctx.fillText(lang === "ru" ? "ТОП АРТИСТОВ" : "TOP ARTISTS", leftX, colY);
  ctx.fillText(lang === "ru" ? "ТОП ТРЕКОВ" : "TOP SONGS", rightX, colY);

  ctx.font = "800 34px Inter, system-ui, sans-serif";
  data.top_artists.slice(0, 5).forEach((artist, idx) => {
    const y = colY + 62 + idx * 62;
    ctx.fillStyle = "rgba(255,255,255,0.5)";
    ctx.fillText(`${idx + 1}`, leftX, y);
    ctx.fillStyle = "#ffffff";
    ctx.fillText(truncateText(ctx, artist.display_name, colMaxW - 38), leftX + 38, y);
  });

  data.top_tracks.slice(0, 5).forEach((item, idx) => {
    const y = colY + 62 + idx * 62;
    ctx.fillStyle = "rgba(255,255,255,0.5)";
    ctx.fillText(`${idx + 1}`, rightX, y);
    ctx.fillStyle = "#ffffff";
    ctx.fillText(truncateText(ctx, item.track.title, colMaxW - 38), rightX + 38, y);
  });

  // Разделительная линия
  const dividerY = colY + 390;
  ctx.fillStyle = "rgba(255,255,255,0.14)";
  ctx.fillRect(leftX, dividerY, cardW - 128, 2);

  // 5. Минуты прослушивания + Главный жанр
  const statsY = dividerY + 64;
  ctx.fillStyle = "rgba(255,255,255,0.56)";
  ctx.font = "700 26px Inter, system-ui, sans-serif";
  ctx.fillText(lang === "ru" ? "МИНУТ ПРОСЛУШАНО" : "MINUTES LISTENED", leftX, statsY);
  ctx.fillText(lang === "ru" ? "ГЛАВНЫЙ ЖАНР" : "TOP GENRE", rightX, statsY);

  const minutes = Math.max(1, Math.round(data.total_listened_ms / 60_000));
  const formattedMin = minutes.toLocaleString(lang === "ru" ? "ru-RU" : "en-US");
  const topGenre = data.top_genres[0]?.label || (lang === "ru" ? "Свой вайб" : "Your Vibe");

  ctx.fillStyle = "#ffffff";
  ctx.font = "900 66px Inter, system-ui, sans-serif";
  ctx.fillText(formattedMin, leftX, statsY + 78);
  ctx.font = "900 52px Inter, system-ui, sans-serif";
  ctx.fillText(truncateText(ctx, topGenre, colMaxW), rightX, statsY + 74);

  // 6. Нижний брендинг VESSEL · ИТОГИ 2026
  const footerY = cardY + cardH - 68;
  ctx.fillStyle = "#ffffff";
  ctx.beginPath();
  ctx.arc(leftX + 26, footerY - 12, 26, 0, Math.PI * 2);
  ctx.fill();
  ctx.fillStyle = "#060608";
  ctx.font = "900 32px Inter, system-ui, sans-serif";
  ctx.fillText("V", leftX + 15, footerY - 1);

  ctx.fillStyle = "rgba(255,255,255,0.78)";
  ctx.font = "800 30px Inter, system-ui, sans-serif";
  const badge =
    lang === "ru"
      ? `VESSEL · ИТОГИ ${data.year}`
      : `VESSEL · WRAPPED ${data.year}`;
  const badgeW = ctx.measureText(badge).width;
  ctx.fillText(badge, cardX + cardW - 64 - badgeW, footerY - 2);

  return new Promise((resolve, reject) => {
    canvas.toBlob((blob) => {
      if (blob) resolve(blob);
      else reject(new Error("Не удалось сформировать PNG"));
    }, "image/png");
  });
}
