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

  // 1. Глубокий AMOLED фон + фирменная цветная аура в верхней части
  ctx.fillStyle = "#060608";
  ctx.fillRect(0, 0, W, H);

  const aura1 = ctx.createRadialGradient(W * 0.25, H * 0.12, 40, W * 0.25, H * 0.12, 760);
  aura1.addColorStop(0, "rgba(124, 92, 255, 0.72)");
  aura1.addColorStop(0.5, "rgba(255, 110, 145, 0.34)");
  aura1.addColorStop(1, "rgba(0, 0, 0, 0)");
  ctx.fillStyle = aura1;
  ctx.fillRect(0, 0, W, H * 0.65);

  const aura2 = ctx.createRadialGradient(W * 0.8, H * 0.18, 30, W * 0.8, H * 0.18, 620);
  aura2.addColorStop(0, "rgba(167, 243, 107, 0.55)");
  aura2.addColorStop(0.55, "rgba(56, 189, 248, 0.28)");
  aura2.addColorStop(1, "rgba(0, 0, 0, 0)");
  ctx.fillStyle = aura2;
  ctx.fillRect(0, 0, W, H * 0.65);

  // 2. Главная обложка (топ артист #1 или топ трек #1)
  const rawCover =
    data.top_artists[0]?.artwork_url ||
    data.top_tracks[0]?.track.artwork_url ||
    null;
  const coverUrl = rawCover ? resolveArtworkUrl(rawCover) : "";
  const coverSize = 620;
  const coverX = (W - coverSize) / 2;
  const coverY = 170;

  ctx.save();
  ctx.shadowColor = "rgba(0,0,0,0.68)";
  ctx.shadowBlur = 70;
  ctx.shadowOffsetY = 30;
  drawRoundedRect(ctx, coverX, coverY, coverSize, coverSize, 36);
  ctx.fillStyle = "#16161b";
  ctx.fill();
  ctx.restore();

  if (coverUrl) {
    const img = await loadImageForCanvas(coverUrl);
    if (img) {
      ctx.save();
      drawRoundedRect(ctx, coverX, coverY, coverSize, coverSize, 36);
      ctx.clip();
      ctx.drawImage(img, coverX, coverY, coverSize, coverSize);
      ctx.restore();
    }
  }

  // 3. Две колонки: Топ исполнителей и Топ треков
  const accent = "#F4A4A4";
  const colY = 900;
  const leftX = 96;
  const rightX = 560;
  const colMaxW = 424;

  ctx.fillStyle = "rgba(255,255,255,0.62)";
  ctx.font = "700 30px Inter, system-ui, sans-serif";
  ctx.fillText(lang === "ru" ? "Топ исполнителей" : "Top Artists", leftX, colY);
  ctx.fillText(lang === "ru" ? "Топ треков" : "Top Songs", rightX, colY);

  ctx.fillStyle = accent;
  ctx.font = "800 38px Inter, system-ui, sans-serif";
  data.top_artists.slice(0, 5).forEach((artist, idx) => {
    const y = colY + 66 + idx * 66;
    const text = `${idx + 1}  ${artist.display_name}`;
    ctx.fillText(truncateText(ctx, text, colMaxW), leftX, y);
  });

  data.top_tracks.slice(0, 5).forEach((item, idx) => {
    const y = colY + 66 + idx * 66;
    const text = `${idx + 1}  ${item.track.title}`;
    ctx.fillText(truncateText(ctx, text, colMaxW), rightX, y);
  });

  // 4. Минуты прослушивания + Главный жанр
  const statsY = 1430;
  ctx.fillStyle = "rgba(255,255,255,0.62)";
  ctx.font = "700 30px Inter, system-ui, sans-serif";
  ctx.fillText(lang === "ru" ? "Минут прослушано" : "Minutes Listened", leftX, statsY);
  ctx.fillText(lang === "ru" ? "Главный жанр" : "Top Genre", rightX, statsY);

  const minutes = Math.max(1, Math.round(data.total_listened_ms / 60_000));
  const formattedMin = minutes.toLocaleString(lang === "ru" ? "ru-RU" : "en-US");
  const topGenre = data.top_genres[0]?.label || (lang === "ru" ? "Свой вайб" : "Your Vibe");

  ctx.fillStyle = accent;
  ctx.font = "900 72px Inter, system-ui, sans-serif";
  ctx.fillText(formattedMin, leftX, statsY + 86);
  ctx.fillText(truncateText(ctx, topGenre, colMaxW), rightX, statsY + 86);

  // 5. Нижний брендинг VESSEL · ИТОГИ 2026
  const footerY = 1790;
  ctx.fillStyle = accent;
  ctx.beginPath();
  ctx.arc(leftX + 34, footerY - 14, 34, 0, Math.PI * 2);
  ctx.fill();
  ctx.fillStyle = "#060608";
  ctx.font = "900 40px Inter, system-ui, sans-serif";
  ctx.fillText("V", leftX + 20, footerY);

  ctx.fillStyle = accent;
  ctx.font = "900 40px Inter, system-ui, sans-serif";
  const badge =
    lang === "ru"
      ? `VESSEL · ИТОГИ ${data.year}`
      : `VESSEL · WRAPPED ${data.year}`;
  const badgeW = ctx.measureText(badge).width;
  ctx.fillText(badge, W - leftX - badgeW, footerY);

  return new Promise((resolve, reject) => {
    canvas.toBlob((blob) => {
      if (blob) resolve(blob);
      else reject(new Error("Не удалось сформировать PNG"));
    }, "image/png");
  });
}
