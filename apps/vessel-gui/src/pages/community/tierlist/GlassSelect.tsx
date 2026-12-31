import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import styles from "./TierList.module.css";

export interface GlassSelectOption {
  value: string;
  label: string;
  badge?: string;
}

interface GlassSelectProps {
  value: string;
  options: GlassSelectOption[];
  onChange: (value: string) => void;
  ariaLabel?: string;
  minWidth?: number;
  maxWidth?: number;
}

export function GlassSelect({
  value,
  options,
  onChange,
  ariaLabel,
  minWidth = 170,
  maxWidth = 240,
}: GlassSelectProps) {
  const [open, setOpen] = useState(false);
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const menuRef = useRef<HTMLDivElement | null>(null);
  const [pos, setPos] = useState<{ left: number; top?: number; bottom?: number; width: number; maxHeight: number } | null>(null);

  const selected = options.find((o) => o.value === value) ?? options[0];

  useLayoutEffect(() => {
    if (!open) {
      setPos(null);
      return;
    }
    const update = () => {
      const btn = triggerRef.current;
      if (!btn) return;
      const rect = btn.getBoundingClientRect();
      const vw = window.innerWidth;
      const vh = window.innerHeight;
      const margin = 12;
      const bottomSafe = 90;
      const width = Math.min(Math.max(rect.width, 230), Math.min(320, vw - margin * 2));
      const left = Math.max(margin, Math.min(rect.left, vw - width - margin));
      const spaceBelow = vh - bottomSafe - (rect.bottom + 6);
      const spaceAbove = rect.top - 6 - margin;

      if (spaceBelow < 200 && spaceAbove > spaceBelow) {
        setPos({
          left,
          bottom: Math.max(margin, vh - rect.top + 6),
          width,
          maxHeight: Math.min(320, Math.max(150, Math.floor(spaceAbove))),
        });
      } else {
        setPos({
          left,
          top: Math.max(margin, rect.bottom + 6),
          width,
          maxHeight: Math.min(320, Math.max(150, Math.floor(spaceBelow))),
        });
      }
    };
    update();
    const scrollEl = triggerRef.current?.closest(".content");
    window.addEventListener("resize", update);
    scrollEl?.addEventListener("scroll", update, { passive: true });
    return () => {
      window.removeEventListener("resize", update);
      scrollEl?.removeEventListener("scroll", update);
    };
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onMouseDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (triggerRef.current?.contains(target) || menuRef.current?.contains(target)) return;
      setOpen(false);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setOpen(false);
      }
    };
    window.addEventListener("mousedown", onMouseDown, true);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("mousedown", onMouseDown, true);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [open]);

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        className={`${styles.glassSelectBtn} ${open ? styles.glassSelectBtnOpen : ""}`}
        style={{ minWidth, maxWidth }}
        aria-label={ariaLabel}
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
      >
        <span className={styles.glassSelectLabel}>
          <span className={styles.glassSelectText}>{selected?.label ?? ""}</span>
          {selected?.badge && <span className={styles.glassSelectBadge}>{selected.badge}</span>}
        </span>
        <svg
          className={`${styles.glassSelectChevron} ${open ? styles.glassSelectChevronOpen : ""}`}
          width="14"
          height="14"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          strokeWidth="2.2"
          strokeLinecap="round"
          strokeLinejoin="round"
          aria-hidden="true"
        >
          <polyline points="6 9 12 15 18 9" />
        </svg>
      </button>

      {open && pos && createPortal(
        <div
          ref={menuRef}
          role="listbox"
          className={styles.glassSelectMenu}
          style={{
            left: pos.left,
            top: pos.top,
            bottom: pos.bottom,
            width: pos.width,
            maxHeight: pos.maxHeight,
          }}
        >
          {options.map((opt) => {
            const active = opt.value === value;
            return (
              <button
                key={opt.value}
                type="button"
                role="option"
                aria-selected={active}
                className={`${styles.glassSelectOption} ${active ? styles.glassSelectOptionActive : ""}`}
                onClick={() => {
                  onChange(opt.value);
                  setOpen(false);
                }}
              >
                <span className={styles.glassSelectOptionText}>{opt.label}</span>
                <span className={styles.glassSelectOptionRight}>
                  {opt.badge && <span className={styles.glassSelectBadge}>{opt.badge}</span>}
                  {active && (
                    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round">
                      <polyline points="5 12.5 10 17.5 19 7" />
                    </svg>
                  )}
                </span>
              </button>
            );
          })}
        </div>,
        document.body,
      )}
    </>
  );
}
