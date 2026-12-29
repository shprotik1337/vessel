import { useLayoutEffect, useRef, useState, type ReactNode } from "react";

export interface SegmentedOption<T extends string> {
  key: T;
  label: ReactNode;
}

interface SlidingSegmentedControlProps<T extends string> {
  options: readonly SegmentedOption<T>[];
  value: T;
  onChange: (value: T) => void;
  visible?: boolean;
  size?: "md" | "sm" | "provider";
}

export function SlidingSegmentedControl<T extends string>({
  options,
  value,
  onChange,
  visible = true,
  size = "md",
}: SlidingSegmentedControlProps<T>) {
  const containerRef = useRef<HTMLDivElement>(null);
  const btnRefs = useRef<Record<string, HTMLButtonElement | null>>({});
  const [slider, setSlider] = useState({ left: 0, width: 0, opacity: 0 });

  useLayoutEffect(() => {
    if (!visible) return;
    const updateSlider = () => {
      const el = btnRefs.current[value];
      if (el) {
        setSlider({ left: el.offsetLeft, width: el.offsetWidth, opacity: 1 });
      }
    };
    updateSlider();
    const container = containerRef.current;
    if (!container || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(updateSlider);
    ro.observe(container);
    return () => ro.disconnect();
  }, [visible, value, options.length]);

  const trackClass =
    size === "sm"
      ? "plm-seg-track plm-seg-sm"
      : size === "provider"
        ? "plm-seg-track plm-seg-provider"
        : "plm-seg-track";

  return (
    <div ref={containerRef} className={trackClass}>
      <div
        className="plm-seg-thumb"
        style={{
          left: slider.left,
          width: slider.width,
          opacity: slider.opacity,
        }}
      />
      {options.map((opt) => {
        const active = value === opt.key;
        return (
          <button
            key={opt.key}
            type="button"
            ref={(el) => {
              btnRefs.current[opt.key] = el;
            }}
            onClick={() => onChange(opt.key)}
            className={`plm-seg-btn${active ? " is-active" : ""}`}
          >
            {opt.label}
          </button>
        );
      })}
    </div>
  );
}
