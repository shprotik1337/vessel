/** Громкость до заглушения: общая для кнопки плеера и клавиши, чтобы звук вернулся туда же. */
let volumeBeforeMute: number | null = null;

export function rememberVolumeBeforeMute(volume: number): void {
  if (volume > 0) volumeBeforeMute = volume;
}

export function volumeAfterUnmute(fallback = 50): number {
  return volumeBeforeMute ?? fallback;
}
