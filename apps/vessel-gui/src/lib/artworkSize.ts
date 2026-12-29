/**
 * Площадки отдают обложки в любом размере, а в карточке трека лежит ссылка на самый большой
 * (до 1000×1000). Квадратик в 41 точку распаковывал бы картинку на 4 МБ, поэтому просим
 * размер под место на экране: с запасом, чтобы резкость не менялась.
 */
const SPARE = 1.6;
const LADDER = [120, 200, 300, 400, 500];
/** У этих площадок набор размеров свой и ограниченный. */
const SOUNDCLOUD_LADDER = [120, 200, 300];
const YANDEX_LADDER = [200, 400];

const pick = (ladder: number[], need: number, full: number) =>
  ladder.find((size) => size >= need && size < full);

/** Ссылка на ту же обложку подходящего размера; незнакомые ссылки возвращаются как есть. */
export function sizedArtworkUrl(url: string, shownPx: number, density = 1): string {
  if (!(shownPx > 0) || !/^https:\/\//i.test(url)) return url;
  let host: string;
  try {
    host = new URL(url).hostname.toLowerCase();
  } catch {
    return url;
  }
  const on = (domain: string) => host === domain || host.endsWith(`.${domain}`);
  const need = shownPx * Math.max(1, density) * SPARE;

  if (on("dzcdn.net")) {
    return url.replace(/\/(\d+)x\1-(?=[^/]*$)/, (match, full) => {
      const size = pick(LADDER, need, Number(full));
      return size ? `/${size}x${size}-` : match;
    });
  }
  if (on("googleusercontent.com") || on("ggpht.com")) {
    return url.replace(/=w(\d+)-h\1(?=-|$)/, (match, full) => {
      const size = pick(LADDER, need, Number(full));
      return size ? `=w${size}-h${size}` : match;
    });
  }
  if (on("sndcdn.com")) {
    return url.replace(/-t500x500(?=\.\w+$)/, (match) => {
      const size = pick(SOUNDCLOUD_LADDER, need, 500);
      return size ? `-t${size}x${size}` : match;
    });
  }
  if (host === "avatars.yandex.net") {
    return url.replace(/\/1000x1000$/, (match) => {
      const size = pick(YANDEX_LADDER, need, 1000);
      return size ? `/${size}x${size}` : match;
    });
  }
  if (host === "i.scdn.co" && need <= 300) {
    return url.replace("/ab67616d0000b273", "/ab67616d00001e02");
  }
  return url;
}
