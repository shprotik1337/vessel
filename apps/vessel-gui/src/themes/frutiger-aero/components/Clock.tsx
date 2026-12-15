const HOURS = Array.from({ length: 12 }, (_, i) => i * 30);

/** Стеклянные часы, как гаджет боковой панели. */
export function Clock({ time }: { time: Date }) {
  const minutes = time.getMinutes();
  const hours = time.getHours() + minutes / 60;
  return (
    <svg className="fa-clock" viewBox="0 0 64 64" aria-hidden="true">
      <defs>
        <linearGradient id="fa-clock-rim" x2="0" y2="1">
          <stop offset="0" stopColor="#fff" />
          <stop offset=".5" stopColor="#8fb0c4" />
          <stop offset="1" stopColor="#f3fbff" />
        </linearGradient>
        <radialGradient id="fa-clock-face" cy=".9" r=".95">
          <stop offset="0" stopColor="#7fe0ff" />
          <stop offset=".55" stopColor="#1d8fdc" />
          <stop offset="1" stopColor="#084a86" />
        </radialGradient>
      </defs>
      <circle cx="32" cy="32" r="31" fill="url(#fa-clock-rim)" />
      <circle cx="32" cy="32" r="27" fill="url(#fa-clock-face)" stroke="#0a4674" />
      {HOURS.map((angle) => (
        <path
          key={angle}
          d={angle % 90 === 0 ? "M32 8v5" : "M32 8v2.5"}
          stroke="#fff"
          strokeWidth={angle % 90 === 0 ? 2 : 1}
          transform={`rotate(${angle} 32 32)`}
        />
      ))}
      <path d="M32 34V18.5" stroke="#fff" strokeWidth="3" strokeLinecap="round" transform={`rotate(${hours * 30} 32 32)`} />
      <path d="M32 35V12.5" stroke="#fff" strokeWidth="1.8" strokeLinecap="round" transform={`rotate(${minutes * 6} 32 32)`} />
      <circle cx="32" cy="32" r="2.4" fill="#ffd23c" />
      <path d="M9 29C11 14 21 7 32 7s21 7 23 22c-13-7-33-7-46 0Z" fill="#fff" opacity=".34" />
    </svg>
  );
}
