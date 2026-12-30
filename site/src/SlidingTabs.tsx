import { useLayoutEffect, useRef, useState, type ReactNode } from "react";

export interface SlidingTabItem<T extends string> {
  id: T;
  label: ReactNode;
}

interface SlidingTabsProps<T extends string> {
  items: SlidingTabItem<T>[];
  value: T;
  onChange: (next: T) => void;
  ariaLabel?: string;
  className?: string;
  role?: "tablist" | "group";
}

export function SlidingTabs<T extends string>({
  items,
  value,
  onChange,
  ariaLabel,
  className = "",
  role = "group",
}: SlidingTabsProps<T>) {
  const wrapRef = useRef<HTMLDivElement>(null);
  const btnRefs = useRef<Record<string, HTMLButtonElement | null>>({});
  const [thumb, setThumb] = useState<{ x: number; w: number; ready: boolean }>({ x: 0, w: 0, ready: false });

  useLayoutEffect(() => {
    const measure = () => {
      const btn = btnRefs.current[value];
      if (!btn) return;
      setThumb({ x: btn.offsetLeft, w: btn.offsetWidth, ready: true });
    };
    measure();
    const wrap = wrapRef.current;
    if (!wrap || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(measure);
    ro.observe(wrap);
    return () => ro.disconnect();
  }, [value, items.length]);

  return (
    <div className={`seg-switch ${className}`.trim()} ref={wrapRef} role={role} aria-label={ariaLabel}>
      {thumb.ready && (
        <span
          className="seg-thumb"
          aria-hidden="true"
          style={{ transform: `translate3d(${thumb.x}px, 0, 0)`, width: `${thumb.w}px` }}
        />
      )}
      {items.map((item) => {
        const active = item.id === value;
        return (
          <button
            key={item.id}
            ref={(el) => { btnRefs.current[item.id] = el; }}
            type="button"
            role={role === "tablist" ? "tab" : undefined}
            aria-selected={role === "tablist" ? active : undefined}
            aria-pressed={role === "group" ? active : undefined}
            data-active={active}
            onClick={() => onChange(item.id)}
          >
            {item.label}
          </button>
        );
      })}
    </div>
  );
}
