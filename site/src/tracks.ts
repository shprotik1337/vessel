import type { PlatformId } from "./logos";

export type RGB = [number, number, number];

export interface Track {
  title: string;
  artist: string;
  cover: string;
  platform: PlatformId;
  /** Снимок плеера с этим треком. */
  shot: string;
  /** Два цвета, снятых с обложки: полоса нижнего плеера и запасной фон без WebGL. */
  light: [RGB, RGB];
  /** Насколько затемнить фон из этой обложки (0–1): светлым больше, иначе не прочесть текст. */
  veil: number;
}

export const TRACKS: Track[] = [
  { title: "Too Fast 4 You!", artist: "OsamaSon", cover: "covers/osamason.jpg", shot: "shots/player-osamason.webp", platform: "soundcloud", light: [[24, 150, 232], [22, 58, 156]], veil: 0.5 },
  { title: "Sophie", artist: "2hollis", cover: "covers/sophie.png", shot: "shots/player-sophie.webp", platform: "spotify", light: [[226, 44, 62], [198, 104, 122]], veil: 0.72 },
  { title: "Rock N Roll", artist: "Ken Carson", cover: "covers/kencarson.jpg", shot: "shots/player-kencarson.webp", platform: "yandex", light: [[48, 152, 84], [22, 88, 58]], veil: 0.58 },
  { title: "Reality Surf", artist: "Bladee", cover: "covers/bladee.jpg", shot: "shots/player-bladee.webp", platform: "soundcloud", light: [[232, 140, 186], [104, 166, 214]], veil: 0.7 },
  { title: "ALL RED", artist: "Playboi Carti", cover: "covers/playboicarti.jpg", shot: "shots/player-playboicarti.webp", platform: "spotify", light: [[220, 30, 22], [118, 14, 14]], veil: 0.32 },
  { title: "2093", artist: "Yeat", cover: "covers/yeat.jpg", shot: "shots/player-yeat.webp", platform: "youtube_music", light: [[66, 166, 146], [176, 160, 84]], veil: 0.48 },
  { title: "Agony", artist: "Yung Lean", cover: "covers/yunglean.jpg", shot: "shots/player-yunglean.webp", platform: "deezer", light: [[222, 52, 20], [104, 18, 14]], veil: 0.32 },
];

/** Каждый заход на сайт начинается с нового трека. */
export const randomTrack = () => Math.floor(Math.random() * TRACKS.length);

/** Место в карусели может быть любым целым числом, трек по нему — по кругу. */
export const trackAt = (spot: number) => TRACKS[((spot % TRACKS.length) + TRACKS.length) % TRACKS.length];
