import type { CSSProperties } from "react";

/** Короткая надпись, отпечатанная на машинке: буквы появляются по одной. */
export function Typed({ text, className }: { text: string; className?: string }) {
  return (
    <span
      key={text}
      className={className ? `ip-typed ${className}` : "ip-typed"}
      style={{ "--ip-chars": text.length } as CSSProperties}
    >
      {text}
    </span>
  );
}
