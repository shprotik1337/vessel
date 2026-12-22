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

  const radius = size === "sm" ? "6px" : "8px";
  const outerRadius = size === "sm" ? "8px" : "10px";
  const padding = size === "provider" ? "8px 8px" : size === "sm" ? "6px 12px" : "7px 12px";
  const fontSize = size === "md" ? "13px" : size === "provider" ? "12px" : "12.5px";

  return (
    <div
      ref={containerRef}
      style={{
        position: "relative",
        display: "flex",
        width: "100%",
        minWidth: 0,
        boxSizing: "border-box",
        background: "transparent",
        border: "none",
        borderRadius: outerRadius,
        padding: "0",
        gap: "4px",
      }}
    >
      <div
        style={{
          position: "absolute",
          top: 0,
          bottom: 0,
          left: slider.left,
          width: slider.width,
          opacity: slider.opacity,
          background: "var(--card-bg)",
          border: "1px solid var(--border)",
          borderRadius: radius,
          boxShadow: size === "sm" ? "0 2px 6px rgba(0, 0, 0, 0.35)" : "0 2px 8px rgba(0, 0, 0, 0.4)",
          transition:
            "left 0.25s cubic-bezier(0.16, 1, 0.3, 1), width 0.25s cubic-bezier(0.16, 1, 0.3, 1), opacity 0.15s ease",
          pointerEvents: "none",
          zIndex: 1,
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
            style={{
              position: "relative",
              zIndex: 2,
              flex: size === "provider" ? "1 1 auto" : 1,
              minWidth: 0,
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              gap: size === "provider" ? "6px" : undefined,
              padding,
              border: "none",
              borderRadius: radius,
              background: "transparent",
              color: active ? "var(--text)" : size === "provider" ? "var(--text2)" : "var(--text3)",
              fontWeight: 600,
              fontSize,
              whiteSpace: "nowrap",
              cursor: "pointer",
              transition: "color 0.15s ease",
            }}
          >
            {opt.label}
          </button>
        );
      })}
    </div>
  );
}
