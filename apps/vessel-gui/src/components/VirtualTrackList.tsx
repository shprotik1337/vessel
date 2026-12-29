import React, { useState, useLayoutEffect, useRef, useCallback, useMemo } from "react";

interface VirtualTrackListProps<T> {
  items: T[];
  renderItem: (item: T, index: number) => React.ReactNode;
  /** Шаг строк до первого замера; дальше список меряет его сам, темы задают разный. */
  itemHeight?: number;
  overscan?: number;
  className?: string;
  style?: React.CSSProperties;
  onMouseMove?: (e: React.MouseEvent) => void;
  onMouseUp?: (e: React.MouseEvent) => void;
  onMouseLeave?: (e: React.MouseEvent) => void;
}

function findScrollParent(element: HTMLElement | null): HTMLElement | Window {
  if (!element) return window;
  let parent = element.parentElement;
  while (parent) {
    const style = window.getComputedStyle(parent);
    const overflowY = style.overflowY;
    if (overflowY === "auto" || overflowY === "scroll") {
      return parent;
    }
    parent = parent.parentElement;
  }
  return window;
}

interface RowMetrics {
  /** От верха строки до верха следующей. */
  step: number;
  /** Промежуток flex-контейнера: он добавляется и после распорки. null — ещё не мерили. */
  gap: number | null;
}

function measureRows(container: HTMLElement, known: RowMetrics): RowMetrics {
  const rows = container.querySelectorAll(":scope > :not([data-virtual-spacer])");
  if (rows.length < 2) return known;
  const step = rows[1].getBoundingClientRect().top - rows[0].getBoundingClientRect().top;
  if (step <= 0 || (known.gap !== null && Math.abs(step - known.step) < 0.05)) return known;
  return { step, gap: parseFloat(getComputedStyle(container).rowGap) || 0 };
}

export function VirtualTrackList<T>({
  items,
  renderItem,
  itemHeight = 62,
  overscan = 8,
  className = "tracklist",
  style,
  onMouseMove,
  onMouseUp,
  onMouseLeave,
}: VirtualTrackListProps<T>) {
  const containerRef = useRef<HTMLDivElement>(null);
  const scrollParentRef = useRef<HTMLElement | Window | null>(null);
  const [range, setRange] = useState<{ start: number; end: number }>({
    start: 0,
    end: Math.min(items.length, 30),
  });

  const [metrics, setMetrics] = useState<RowMetrics>({ step: itemHeight, gap: null });
  const metricsRef = useRef(metrics);

  const totalCount = items.length;

  const updateRange = useCallback(() => {
    if (!containerRef.current || totalCount === 0) return;

    // Для списков до 25 элементов виртуализация не требуется — рендерим всё напрямую
    if (totalCount <= 25) {
      setRange((prev) => {
        if (prev.start === 0 && prev.end === totalCount) return prev;
        return { start: 0, end: totalCount };
      });
      return;
    }

    const container = containerRef.current;
    // Используем закэшированный scrollParent (ноль `getComputedStyle` на rAF скролла).
    const scrollParent = scrollParentRef.current ?? (scrollParentRef.current = findScrollParent(container));

    const measured = measureRows(container, metricsRef.current);
    if (measured !== metricsRef.current) {
      metricsRef.current = measured;
      setMetrics(measured);
    }
    const { step } = measured;

    let scrollTop = 0;
    let viewportHeight = window.innerHeight;
    let containerOffsetTop = 0;

    if (scrollParent === window) {
      scrollTop = window.scrollY || window.pageYOffset;
      viewportHeight = window.innerHeight;
      containerOffsetTop = container.getBoundingClientRect().top + scrollTop;
    } else {
      const parentEl = scrollParent as HTMLElement;
      scrollTop = parentEl.scrollTop;
      viewportHeight = parentEl.clientHeight;
      const parentRect = parentEl.getBoundingClientRect();
      const containerRect = container.getBoundingClientRect();
      containerOffsetTop = containerRect.top - parentRect.top + scrollTop;
    }

    const relativeScroll = Math.max(0, scrollTop - containerOffsetTop);

    // Начало среза нечётное: вместе с распоркой чётность строк не меняется, и полосы не мигают
    const first = Math.max(0, Math.floor(relativeScroll / step) - overscan);
    const start = first > 0 && first % 2 === 0 ? first - 1 : first;
    const end = Math.min(
      totalCount,
      Math.ceil((relativeScroll + viewportHeight) / step) + overscan
    );

    setRange((prev) => {
      if (prev.start === start && prev.end === end) return prev;
      return { start, end };
    });
  }, [totalCount, overscan]);

  useLayoutEffect(() => {
    const container = containerRef.current;
    if (!container) return;
    const scrollParent = findScrollParent(container);
    scrollParentRef.current = scrollParent;
    updateRange();

    let rafId: number | null = null;
    const onScroll = () => {
      if (rafId !== null) return;
      rafId = window.requestAnimationFrame(() => {
        rafId = null;
        updateRange();
      });
    };

    const target: EventTarget = scrollParent;
    target.addEventListener("scroll", onScroll, { passive: true });
    window.addEventListener("resize", onScroll, { passive: true });
    const ro =
      typeof ResizeObserver !== "undefined" && scrollParent instanceof HTMLElement
        ? new ResizeObserver(onScroll)
        : null;
    if (ro && scrollParent instanceof HTMLElement) {
      ro.observe(scrollParent);
    }

    return () => {
      if (rafId !== null) window.cancelAnimationFrame(rafId);
      ro?.disconnect();
      target.removeEventListener("scroll", onScroll);
      window.removeEventListener("resize", onScroll);
      scrollParentRef.current = null;
    };
  }, [updateRange]);

  const { start, end } = range;
  const safeStart = Math.min(start, totalCount);
  const safeEnd = Math.min(Math.max(end, safeStart), totalCount);

  const spacer = (count: number) => (count > 0 ? count * metrics.step - (metrics.gap ?? 0) : 0);
  const paddingTop = spacer(safeStart);
  const paddingBottom = spacer(totalCount - safeEnd);

  const visibleSlice = useMemo(() => {
    return items.slice(safeStart, safeEnd);
  }, [items, safeStart, safeEnd]);

  return (
    <div
      ref={containerRef}
      className={className}
      style={{
        boxSizing: "border-box",
        position: "relative",
        ...style,
      }}
      onMouseMove={onMouseMove}
      onMouseUp={onMouseUp}
      onMouseLeave={onMouseLeave}
    >
      {paddingTop > 0 && (
        <div
          aria-hidden="true"
          data-virtual-spacer=""
          style={{ height: `${paddingTop}px`, flexShrink: 0, pointerEvents: "none" }}
        />
      )}
      {visibleSlice.map((item, localIndex) => {
        const absoluteIndex = safeStart + localIndex;
        return renderItem(item, absoluteIndex);
      })}
      {paddingBottom > 0 && (
        <div
          aria-hidden="true"
          data-virtual-spacer=""
          style={{ height: `${paddingBottom}px`, flexShrink: 0, pointerEvents: "none" }}
        />
      )}
    </div>
  );
}
