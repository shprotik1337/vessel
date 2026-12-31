import {
  memo,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type MouseEvent as ReactMouseEvent,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { createPortal } from "react-dom";
import { usePlaybackState, usePlayingTrackKey, useSession, useToastActions } from "../../../store";
import { ConfirmModal } from "../../../components/Modal";
import * as api from "../../../api/commands";
import { trackKey } from "../../../lib/utils";
import type { TrackRef } from "../../../api/types";
import { renderTierBoardToPngBlob, triggerBlobDownload } from "./exportPng";
import { loadTierBoards, saveTierBoards } from "./storage";
import { GlassSelect } from "./GlassSelect";
import { TierPoolSources } from "./TierPoolSources";
import {
  MAX_CARDS_PER_BOARD,
  TIER_COLOR_PALETTE,
  contrastColorForHex,
  createEmptyBoard,
  makeId,
  tierArtworkSrc,
  type TierBoard,
  type TierCardItem,
} from "./types";
import styles from "./TierList.module.css";

const POOL_CONTAINER = "__pool__";
const POOL_PAGE_SIZE = 48;
const AUTOSCROLL_EDGE_PX = 72;
const AUTOSCROLL_MAX_STEP_PX = 16;

interface DragState {
  itemId: string;
  originContainer: string;
  startX: number;
  startY: number;
  active: boolean;
  hoverContainer: string | null;
  hoverBeforeId: string | null;
}

interface TierPopoverState {
  tierId: string;
  left: number;
  top: number;
}

interface CardCtxMenuState {
  itemId: string;
  container: string;
  left: number;
  top: number;
}

type ConfirmAction = null | "delete-board" | "clear-pool";

function clampPopover(x: number, y: number, w: number, h: number): { left: number; top: number } {
  const margin = 12;
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  const left = Math.max(margin, Math.min(x, vw - w - margin));
  const top = Math.max(margin, Math.min(y, vh - h - margin));
  return { left, top };
}

interface TierCardProps {
  item: TierCardItem;
  container: string;
  showLabels: boolean;
  isDraggingThis: boolean;
  isDropBefore: boolean;
  isPlaying: boolean;
  ru: boolean;
  onStartDrag: (e: ReactPointerEvent<HTMLDivElement>, itemId: string, originContainer: string) => void;
  onContextMenu: (e: ReactMouseEvent<HTMLDivElement>, itemId: string, container: string) => void;
  onPlayTrack: (track: TrackRef) => void;
  onRemove: (itemId: string, container: string, forceDelete: boolean) => void;
}

const TierCard = memo(function TierCard({
  item,
  container,
  showLabels,
  isDraggingThis,
  isDropBefore,
  isPlaying,
  ru,
  onStartDrag,
  onContextMenu,
  onPlayTrack,
  onRemove,
}: TierCardProps) {
  const art = tierArtworkSrc(item.artworkUrl);

  return (
    <div
      data-tier-card-id={item.id}
      className={`${styles.card} ${isDraggingThis ? styles.cardDragging : ""} ${
        isDropBefore ? styles.cardDropBefore : ""
      } ${isPlaying ? styles.cardPlaying : ""}`}
      onPointerDown={(e) => onStartDrag(e, item.id, container)}
      onContextMenu={(e) => onContextMenu(e, item.id, container)}
      title={item.subtitle ? `${item.title} — ${item.subtitle}` : item.title}
    >
      <div className={styles.cardArtWrap}>
        {art ? (
          <img
            className={styles.cardArt}
            src={art}
            alt=""
            draggable={false}
            loading="lazy"
            decoding="async"
          />
        ) : (
          <span className={styles.cardArtFallback}>{(item.title[0] || "♪").toUpperCase()}</span>
        )}

        {item.track && (
          <div className={styles.cardOverlay}>
            <button
              type="button"
              className={styles.cardPlayBtn}
              onClick={(e) => {
                e.stopPropagation();
                onPlayTrack(item.track!);
              }}
              aria-label={isPlaying ? (ru ? "Пауза" : "Pause") : ru ? "Слушать трек" : "Play track"}
            >
              {isPlaying ? (
                <svg width="13" height="13" viewBox="0 0 24 24" fill="currentColor">
                  <rect x="6" y="4" width="4" height="16" rx="1.2" />
                  <rect x="14" y="4" width="4" height="16" rx="1.2" />
                </svg>
              ) : (
                <svg
                  width="13"
                  height="13"
                  viewBox="0 0 24 24"
                  fill="currentColor"
                  style={{ marginLeft: 1.5 }}
                >
                  <polygon points="7 4 20 12 7 20 7 4" />
                </svg>
              )}
            </button>
          </div>
        )}

        <button
          type="button"
          className={styles.cardRemoveBtn}
          onClick={(e) => {
            e.stopPropagation();
            onRemove(item.id, container, false);
          }}
          aria-label={
            container === POOL_CONTAINER
              ? ru
                ? "Удалить"
                : "Delete"
              : ru
                ? "Вернуть в пул"
                : "Move to pool"
          }
        >
          <svg
            width="11"
            height="11"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            strokeWidth="2.6"
            strokeLinecap="round"
          >
            <line x1="18" y1="6" x2="6" y2="18" />
            <line x1="6" y1="6" x2="18" y2="18" />
          </svg>
        </button>
      </div>

      {showLabels && (
        <div className={styles.cardMeta}>
          <div className={styles.cardTitle}>{item.title}</div>
          {item.subtitle && <div className={styles.cardSub}>{item.subtitle}</div>}
        </div>
      )}
    </div>
  );
});

export function TierListEditor() {
  const { accountState, lang } = useSession();
  const { nowPlaying, playTracks } = usePlaybackState();
  const playingTrackKey = usePlayingTrackKey();
  const { showToast } = useToastActions();
  const ru = lang === "ru";

  const userId = accountState?.kind === "authenticated" ? accountState.user_id : null;
  const defaultTitle = ru ? "Мой тир-лист" : "My Tier List";
  const defaultTitleRef = useRef(defaultTitle);
  defaultTitleRef.current = defaultTitle;

  const [store, setStore] = useState(() => loadTierBoards(userId, defaultTitle));
  const [editingTierLabelId, setEditingTierLabelId] = useState<string | null>(null);
  const [tierPopover, setTierPopover] = useState<TierPopoverState | null>(null);
  const [cardCtx, setCardCtx] = useState<CardCtxMenuState | null>(null);
  const [drag, setDrag] = useState<DragState | null>(null);
  const [exporting, setExporting] = useState<"png" | "copy" | null>(null);
  const [confirmAction, setConfirmAction] = useState<ConfirmAction>(null);
  const [poolVisibleCount, setPoolVisibleCount] = useState(POOL_PAGE_SIZE);

  const popoverRef = useRef<HTMLDivElement | null>(null);
  const cardCtxRef = useRef<HTMLDivElement | null>(null);
  const dragGhostRef = useRef<HTMLDivElement | null>(null);
  const pointerPosRef = useRef<{ x: number; y: number }>({ x: 0, y: 0 });
  const dragRef = useRef<DragState | null>(null);
  dragRef.current = drag;

  // Защита от перезаписи чужого localStorage при переключении аккаунта (M1)
  const loadedUserIdRef = useRef<string | null>(userId);
  const storeRef = useRef(store);
  storeRef.current = store;
  const userIdRef = useRef(userId);
  userIdRef.current = userId;
  const dirtySaveRef = useRef(false);
  const isInitialMountRef = useRef(true);

  // Перезагружаем доски при смене пользователя (с предварительным flush предыдущего)
  useEffect(() => {
    if (loadedUserIdRef.current === userId) return;
    if (dirtySaveRef.current) {
      saveTierBoards(loadedUserIdRef.current, storeRef.current);
      dirtySaveRef.current = false;
    }
    loadedUserIdRef.current = userId;
    setStore(loadTierBoards(userId, defaultTitleRef.current));
    setPoolVisibleCount(POOL_PAGE_SIZE);
    setTierPopover(null);
    setCardCtx(null);
    setConfirmAction(null);
  }, [userId]);

  // Дебаунс-автосохранение в localStorage (400ms) только если стор соответствует текущему userId
  useEffect(() => {
    if (isInitialMountRef.current) {
      isInitialMountRef.current = false;
      return;
    }
    if (loadedUserIdRef.current !== userId) return;
    dirtySaveRef.current = true;
    const timer = window.setTimeout(() => {
      if (loadedUserIdRef.current !== userId) return;
      dirtySaveRef.current = false;
      const ok = saveTierBoards(userId, store);
      if (!ok) {
        showToast(
          ru
            ? "Локальное хранилище переполнено — часть картинок может не сохраниться"
            : "Local storage is full — some images may not persist",
          true,
        );
      }
    }, 400);
    return () => window.clearTimeout(timer);
  }, [store, userId, ru, showToast]);

  // Синхронный flush несохранённых изменений при размонтировании / закрытии окна
  useEffect(() => {
    const flushNow = () => {
      if (dirtySaveRef.current && loadedUserIdRef.current === userIdRef.current) {
        dirtySaveRef.current = false;
        saveTierBoards(userIdRef.current, storeRef.current);
      }
    };
    window.addEventListener("pagehide", flushNow);
    window.addEventListener("beforeunload", flushNow);
    return () => {
      window.removeEventListener("pagehide", flushNow);
      window.removeEventListener("beforeunload", flushNow);
      flushNow();
    };
  }, []);

  const board = useMemo(
    () => store.boards.find((b) => b.id === store.activeBoardId) ?? store.boards[0],
    [store],
  );

  // Сброс пагинации пула при смене активной доски
  useEffect(() => {
    setPoolVisibleCount(POOL_PAGE_SIZE);
  }, [board.id]);

  const boardTiersLenRef = useRef(board.tiers.length);
  boardTiersLenRef.current = board.tiers.length;

  const updateBoard = useCallback((updater: (prev: TierBoard) => TierBoard) => {
    setStore((prev) => ({
      ...prev,
      boards: prev.boards.map((b) =>
        b.id === prev.activeBoardId ? { ...updater(b), updatedAt: Date.now() } : b,
      ),
    }));
  }, []);

  const existingIds = useMemo(() => new Set(Object.keys(board.items)), [board.items]);
  const nowPlayingKey = nowPlaying ? trackKey(nowPlaying) : null;

  const moveItem = useCallback(
    (itemId: string, targetContainer: string, beforeItemId: string | null = null) => {
      updateBoard((prev) => {
        if (!Object.prototype.hasOwnProperty.call(prev.items, itemId)) return prev;
        if (beforeItemId === itemId) return prev;

        const nextTiers = prev.tiers.map((t) => ({
          ...t,
          itemIds: t.itemIds.filter((id) => id !== itemId),
        }));
        let nextPool = prev.poolIds.filter((id) => id !== itemId);

        const insertInto = (arr: string[]): string[] => {
          if (beforeItemId) {
            const idx = arr.indexOf(beforeItemId);
            if (idx >= 0) {
              const copy = arr.slice();
              copy.splice(idx, 0, itemId);
              return copy;
            }
          }
          return [...arr, itemId];
        };

        if (targetContainer === POOL_CONTAINER) {
          nextPool = insertInto(nextPool);
        } else {
          const tIdx = nextTiers.findIndex((t) => t.id === targetContainer);
          if (tIdx >= 0) {
            nextTiers[tIdx] = {
              ...nextTiers[tIdx],
              itemIds: insertInto(nextTiers[tIdx].itemIds),
            };
          } else {
            nextPool = [...nextPool, itemId];
          }
        }

        return {
          ...prev,
          tiers: nextTiers,
          poolIds: nextPool,
        };
      });
    },
    [updateBoard],
  );

  const removeOrReturnItem = useCallback(
    (itemId: string, fromContainer: string, forceDelete = false) => {
      updateBoard((prev) => {
        if (!Object.prototype.hasOwnProperty.call(prev.items, itemId)) return prev;
        if (!forceDelete && fromContainer !== POOL_CONTAINER) {
          // Из тира кнопка × мягко возвращает карточку в пул
          return {
            ...prev,
            tiers: prev.tiers.map((t) => ({
              ...t,
              itemIds: t.itemIds.filter((id) => id !== itemId),
            })),
            poolIds: prev.poolIds.includes(itemId) ? prev.poolIds : [itemId, ...prev.poolIds],
          };
        }
        const nextItems = { ...prev.items };
        delete nextItems[itemId];
        return {
          ...prev,
          items: nextItems,
          tiers: prev.tiers.map((t) => ({
            ...t,
            itemIds: t.itemIds.filter((id) => id !== itemId),
          })),
          poolIds: prev.poolIds.filter((id) => id !== itemId),
        };
      });
    },
    [updateBoard],
  );

  const handleAddCards = useCallback(
    (cards: TierCardItem[]) => {
      if (cards.length === 0) return;
      let hitCap = false;
      updateBoard((prev) => {
        const currentCount = Object.keys(prev.items).length;
        const remaining = Math.max(0, MAX_CARDS_PER_BOARD - currentCount);
        if (remaining === 0) {
          hitCap = true;
          return prev;
        }
        const nextItems = { ...prev.items };
        const addedIds: string[] = [];
        for (const card of cards) {
          if (Object.prototype.hasOwnProperty.call(nextItems, card.id)) continue;
          if (addedIds.length >= remaining) {
            hitCap = true;
            break;
          }
          nextItems[card.id] = card;
          addedIds.push(card.id);
        }
        if (addedIds.length === 0) return prev;
        return {
          ...prev,
          items: nextItems,
          poolIds: [...prev.poolIds, ...addedIds],
        };
      });
      if (hitCap) {
        showToast(
          ru
            ? `Достигнут лимит ${MAX_CARDS_PER_BOARD} карточек на доску`
            : `Board limit of ${MAX_CARDS_PER_BOARD} cards reached`,
        );
      }
    },
    [updateBoard, showToast, ru],
  );

  const handlePlayTrack = useCallback(
    (track: TrackRef) => {
      const key = trackKey(track);
      if (nowPlayingKey && nowPlayingKey === key) {
        void api.togglePlayback();
      } else {
        void playTracks([track], 0, false, { context: "search" });
      }
    },
    [nowPlayingKey, playTracks],
  );

  const hasDrag = drag !== null;
  const isDragActive = Boolean(drag?.active);

  // Pointer Drag & Drop: координаты ghost обновляются напрямую в DOM (без ре-рендера React на каждый px)
  useEffect(() => {
    if (!hasDrag) return;

    const handleMove = (e: PointerEvent) => {
      const cur = dragRef.current;
      if (!cur) return;

      pointerPosRef.current = { x: e.clientX, y: e.clientY };

      const dx = e.clientX - cur.startX;
      const dy = e.clientY - cur.startY;
      const active = cur.active || Math.hypot(dx, dy) > 5;
      if (!active) return;

      if (dragGhostRef.current) {
        dragGhostRef.current.style.transform = `translate3d(${e.clientX - 45}px, ${e.clientY - 45}px, 0) scale(1.06)`;
      }

      const el = document.elementFromPoint(e.clientX, e.clientY) as HTMLElement | null;
      const cardEl = el?.closest("[data-tier-card-id]") as HTMLElement | null;
      const dropEl = el?.closest("[data-tier-drop-container]") as HTMLElement | null;
      const hoverContainer = dropEl?.getAttribute("data-tier-drop-container") ?? null;
      const rawCardId = cardEl?.getAttribute("data-tier-card-id") ?? null;
      const hoverBeforeId = rawCardId && rawCardId !== cur.itemId ? rawCardId : null;

      if (
        !cur.active ||
        cur.hoverContainer !== hoverContainer ||
        cur.hoverBeforeId !== hoverBeforeId
      ) {
        setDrag({
          ...cur,
          active: true,
          hoverContainer,
          hoverBeforeId,
        });
      }
    };

    const handleUp = () => {
      const cur = dragRef.current;
      setDrag(null);
      if (cur && cur.active && cur.hoverContainer) {
        moveItem(cur.itemId, cur.hoverContainer, cur.hoverBeforeId);
      }
    };

    // pointercancel и blur всегда отменяют перетаскивание без коммита
    const handleCancel = () => {
      setDrag(null);
    };

    const handleKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setDrag(null);
      }
    };

    window.addEventListener("pointermove", handleMove);
    window.addEventListener("pointerup", handleUp);
    window.addEventListener("pointercancel", handleCancel);
    window.addEventListener("blur", handleCancel);
    window.addEventListener("keydown", handleKey);
    return () => {
      window.removeEventListener("pointermove", handleMove);
      window.removeEventListener("pointerup", handleUp);
      window.removeEventListener("pointercancel", handleCancel);
      window.removeEventListener("blur", handleCancel);
      window.removeEventListener("keydown", handleKey);
    };
  }, [hasDrag, moveItem]);

  // Автоскролл контейнера .content при перетаскивании у верхнего / нижнего края
  useEffect(() => {
    if (!isDragActive) return;
    let rafId = 0;

    const tick = () => {
      const scrollEl = document.querySelector<HTMLElement>(".content");
      const y = pointerPosRef.current.y;
      if (scrollEl) {
        const rect = scrollEl.getBoundingClientRect();
        const topZone = rect.top + AUTOSCROLL_EDGE_PX;
        const bottomZone = rect.bottom - AUTOSCROLL_EDGE_PX;
        if (y < topZone) {
          const factor = Math.min(1, (topZone - y) / AUTOSCROLL_EDGE_PX);
          scrollEl.scrollTop -= Math.ceil(factor * AUTOSCROLL_MAX_STEP_PX);
        } else if (y > bottomZone) {
          const factor = Math.min(1, (y - bottomZone) / AUTOSCROLL_EDGE_PX);
          scrollEl.scrollTop += Math.ceil(factor * AUTOSCROLL_MAX_STEP_PX);
        }
      }
      rafId = window.requestAnimationFrame(tick);
    };

    rafId = window.requestAnimationFrame(tick);
    return () => window.cancelAnimationFrame(rafId);
  }, [isDragActive]);

  // Закрытие портальных поповеров по клику вне / Escape / скроллу контейнера
  useEffect(() => {
    if (!tierPopover && !cardCtx) return;
    const onMouseDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (tierPopover && popoverRef.current?.contains(target)) return;
      if (cardCtx && cardCtxRef.current?.contains(target)) return;
      setTierPopover(null);
      setCardCtx(null);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setTierPopover(null);
        setCardCtx(null);
      }
    };
    const onScroll = () => {
      setTierPopover(null);
      setCardCtx(null);
    };
    const scrollEl = document.querySelector<HTMLElement>(".content");
    window.addEventListener("mousedown", onMouseDown, true);
    window.addEventListener("keydown", onKeyDown, true);
    scrollEl?.addEventListener("scroll", onScroll, { passive: true });
    return () => {
      window.removeEventListener("mousedown", onMouseDown, true);
      window.removeEventListener("keydown", onKeyDown, true);
      scrollEl?.removeEventListener("scroll", onScroll);
    };
  }, [tierPopover, cardCtx]);

  const startCardDrag = useCallback(
    (e: ReactPointerEvent<HTMLDivElement>, itemId: string, originContainer: string) => {
      if (e.button !== 0) return;
      if ((e.target as HTMLElement).closest("button")) return;
      setCardCtx(null);
      setTierPopover(null);
      pointerPosRef.current = { x: e.clientX, y: e.clientY };
      setDrag({
        itemId,
        originContainer,
        startX: e.clientX,
        startY: e.clientY,
        active: false,
        hoverContainer: originContainer,
        hoverBeforeId: null,
      });
    },
    [],
  );

  const openCardContextMenu = useCallback(
    (e: ReactMouseEvent<HTMLDivElement>, itemId: string, container: string) => {
      e.preventDefault();
      e.stopPropagation();
      setTierPopover(null);
      const estHeight = 120 + boardTiersLenRef.current * 34;
      const pos = clampPopover(e.clientX, e.clientY, 212, Math.min(420, estHeight));
      setCardCtx({ itemId, container, left: pos.left, top: pos.top });
    },
    [],
  );

  const openTierSettings = (e: ReactMouseEvent<HTMLButtonElement>, tierId: string) => {
    e.stopPropagation();
    setCardCtx(null);
    const rect = e.currentTarget.getBoundingClientRect();
    const pos = clampPopover(rect.left - 252, rect.top, 248, 320);
    setTierPopover({ tierId, left: pos.left, top: pos.top });
  };

  const moveTierRow = (tierId: string, delta: -1 | 1) => {
    updateBoard((prev) => {
      const idx = prev.tiers.findIndex((t) => t.id === tierId);
      const nextIdx = idx + delta;
      if (idx < 0 || nextIdx < 0 || nextIdx >= prev.tiers.length) return prev;
      const copy = prev.tiers.slice();
      const [row] = copy.splice(idx, 1);
      copy.splice(nextIdx, 0, row);
      return { ...prev, tiers: copy };
    });
  };

  const addTierRow = (atIndex?: number) => {
    updateBoard((prev) => {
      if (prev.tiers.length >= 16) return prev;
      const color = TIER_COLOR_PALETTE[prev.tiers.length % TIER_COLOR_PALETTE.length];
      const nextRow = {
        id: makeId("tier"),
        label: String.fromCharCode(65 + Math.min(25, prev.tiers.length)),
        color,
        itemIds: [],
      };
      const copy = prev.tiers.slice();
      const idx = atIndex === undefined ? copy.length : Math.max(0, Math.min(copy.length, atIndex));
      copy.splice(idx, 0, nextRow);
      return { ...prev, tiers: copy };
    });
  };

  const clearTierRow = (tierId: string) => {
    updateBoard((prev) => {
      const row = prev.tiers.find((t) => t.id === tierId);
      if (!row || row.itemIds.length === 0) return prev;
      return {
        ...prev,
        tiers: prev.tiers.map((t) => (t.id === tierId ? { ...t, itemIds: [] } : t)),
        poolIds: [...row.itemIds, ...prev.poolIds],
      };
    });
  };

  const deleteTierRow = (tierId: string) => {
    updateBoard((prev) => {
      if (prev.tiers.length <= 1) return prev;
      const row = prev.tiers.find((t) => t.id === tierId);
      return {
        ...prev,
        tiers: prev.tiers.filter((t) => t.id !== tierId),
        poolIds: row ? [...row.itemIds, ...prev.poolIds] : prev.poolIds,
      };
    });
    setTierPopover(null);
  };

  const handleResetToPool = () => {
    updateBoard((prev) => {
      const returned: string[] = [];
      for (const t of prev.tiers) returned.push(...t.itemIds);
      if (returned.length === 0) return prev;
      return {
        ...prev,
        tiers: prev.tiers.map((t) => ({ ...t, itemIds: [] })),
        poolIds: [...returned, ...prev.poolIds],
      };
    });
    showToast(ru ? "Все карточки возвращены в пул" : "All items moved back to pool");
  };

  const handleClearPool = () => {
    updateBoard((prev) => {
      if (prev.poolIds.length === 0) return prev;
      const nextItems = { ...prev.items };
      for (const id of prev.poolIds) delete nextItems[id];
      return { ...prev, items: nextItems, poolIds: [] };
    });
    setPoolVisibleCount(POOL_PAGE_SIZE);
  };

  const handleCreateNewBoard = () => {
    const num = store.boards.length + 1;
    const next = createEmptyBoard(ru ? `Тир-лист #${num}` : `Tier List #${num}`);
    setStore((prev) => ({
      activeBoardId: next.id,
      boards: [next, ...prev.boards],
    }));
  };

  const handleDeleteCurrentBoard = () => {
    if (store.boards.length <= 1) {
      const fresh = createEmptyBoard(defaultTitle);
      setStore({ activeBoardId: fresh.id, boards: [fresh] });
      return;
    }
    setStore((prev) => {
      const rest = prev.boards.filter((b) => b.id !== prev.activeBoardId);
      return {
        activeBoardId: rest[0].id,
        boards: rest,
      };
    });
  };

  const handleExportPng = async (mode: "png" | "copy") => {
    if (exporting) return;
    setExporting(mode);
    try {
      const blob = await renderTierBoardToPngBlob(board);
      const safeName = (board.title || "vessel-tierlist")
        .trim()
        .replace(/[^\p{L}\p{N}_-]+/gu, "_")
        .slice(0, 48);

      if (mode === "copy") {
        if (navigator.clipboard && typeof ClipboardItem !== "undefined") {
          try {
            await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
            showToast(ru ? "Тир-лист скопирован в буфер обмена!" : "Tier list copied to clipboard!");
            return;
          } catch {
            // Фолбэк на скачивание файла, если WebView ограничил ClipboardItem
          }
        }
        triggerBlobDownload(blob, `${safeName || "vessel-tierlist"}.png`);
        showToast(ru ? "Сохранено как PNG" : "Saved as PNG");
      } else {
        triggerBlobDownload(blob, `${safeName || "vessel-tierlist"}.png`);
        showToast(ru ? "PNG сохранён!" : "PNG downloaded!");
      }
    } catch (err) {
      showToast(
        err instanceof Error
          ? err.message
          : ru
            ? "Не удалось экспортировать PNG"
            : "Failed to export PNG",
        true,
      );
    } finally {
      setExporting(null);
    }
  };

  const renderCard = (itemId: string, container: string) => {
    const item = Object.prototype.hasOwnProperty.call(board.items, itemId)
      ? board.items[itemId]
      : undefined;
    if (!item) return null;
    const isDraggingThis = Boolean(drag?.active && drag.itemId === itemId);
    const isDropBefore = Boolean(
      drag?.active &&
        drag.hoverContainer === container &&
        drag.hoverBeforeId === itemId &&
        drag.itemId !== itemId,
    );
    const isPlaying = Boolean(
      item.track && playingTrackKey && trackKey(item.track) === playingTrackKey,
    );

    return (
      <TierCard
        key={item.id}
        item={item}
        container={container}
        showLabels={board.showLabels}
        isDraggingThis={isDraggingThis}
        isDropBefore={isDropBefore}
        isPlaying={isPlaying}
        ru={ru}
        onStartDrag={startCardDrag}
        onContextMenu={openCardContextMenu}
        onPlayTrack={handlePlayTrack}
        onRemove={removeOrReturnItem}
      />
    );
  };

  const activePopoverTier = tierPopover
    ? board.tiers.find((t) => t.id === tierPopover.tierId) ?? null
    : null;
  const activePopoverTierIdx = activePopoverTier
    ? board.tiers.findIndex((t) => t.id === activePopoverTier.id)
    : -1;
  const activeCtxCard =
    cardCtx && Object.prototype.hasOwnProperty.call(board.items, cardCtx.itemId)
      ? board.items[cardCtx.itemId]
      : null;
  const dragItem =
    drag?.active && Object.prototype.hasOwnProperty.call(board.items, drag.itemId)
      ? board.items[drag.itemId]
      : null;

  const visiblePoolIds = useMemo(
    () => board.poolIds.slice(0, poolVisibleCount),
    [board.poolIds, poolVisibleCount],
  );
  const hiddenPoolCount = Math.max(0, board.poolIds.length - visiblePoolIds.length);
  const totalCardCount = existingIds.size;

  return (
    <div className={styles.wrap}>
      {/* Верхняя панель управления доской */}
      <div className={styles.toolbar}>
        <div className={styles.titleGroup}>
          <span className={styles.crownBadge}>
            <svg
              width="12"
              height="12"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              strokeWidth="2.1"
              strokeLinecap="round"
              strokeLinejoin="round"
            >
              <path d="M3 18h18l-1.5-10-4.5 4-3-6-3 6-4.5-4L3 18z" />
              <path d="M4 21h16" />
            </svg>
            Beta
          </span>
          <input
            type="text"
            className={styles.titleInput}
            value={board.title}
            maxLength={80}
            onChange={(e) => updateBoard((prev) => ({ ...prev, title: e.target.value }))}
            aria-label={ru ? "Название тир-листа" : "Tier list title"}
          />
        </div>

        <div className={styles.toolbarActions}>
          {store.boards.length > 1 && (
            <GlassSelect
              value={board.id}
              ariaLabel={ru ? "Выбрать тир-лист" : "Select tier list"}
              minWidth={150}
              maxWidth={210}
              options={store.boards.map((b) => ({
                value: b.id,
                label: b.title || defaultTitle,
                badge: String(Object.keys(b.items).length),
              }))}
              onChange={(nextId) => setStore((prev) => ({ ...prev, activeBoardId: nextId }))}
            />
          )}

          <button type="button" className={styles.btn} onClick={handleCreateNewBoard}>
            + {ru ? "Новый" : "New"}
          </button>

          <button
            type="button"
            className={`${styles.btn} ${board.showLabels ? styles.btnActive : ""}`}
            onClick={() => updateBoard((prev) => ({ ...prev, showLabels: !prev.showLabels }))}
          >
            {ru ? "Подписи" : "Labels"}
          </button>

          <button type="button" className={styles.btn} onClick={handleResetToPool}>
            {ru ? "Сбросить" : "Reset"}
          </button>

          <button
            type="button"
            className={styles.btn}
            disabled={exporting !== null}
            onClick={() => void handleExportPng("copy")}
          >
            {exporting === "copy"
              ? ru
                ? "Копирую..."
                : "Copying..."
              : ru
                ? "Копировать PNG"
                : "Copy PNG"}
          </button>

          <button
            type="button"
            className={`${styles.btn} ${styles.btnPrimary}`}
            disabled={exporting !== null}
            onClick={() => void handleExportPng("png")}
          >
            {exporting === "png"
              ? ru
                ? "Рендер..."
                : "Rendering..."
              : ru
                ? "Скачать PNG"
                : "Save PNG"}
          </button>

          <button
            type="button"
            className={`${styles.btn} ${styles.btnDanger}`}
            onClick={() => setConfirmAction("delete-board")}
            aria-label={ru ? "Удалить тир-лист" : "Delete tier list"}
          >
            <svg
              width="14"
              height="14"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              strokeWidth="2"
              strokeLinecap="round"
              strokeLinejoin="round"
            >
              <polyline points="3 6 5 6 21 6" />
              <path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6" />
              <path d="M10 11v6" />
              <path d="M14 11v6" />
            </svg>
          </button>
        </div>
      </div>

      {/* Доска тиров */}
      <div className={styles.board}>
        {board.tiers.map((tier, idx) => {
          const isDropHere = Boolean(drag?.active && drag.hoverContainer === tier.id);
          const isEditing = editingTierLabelId === tier.id;
          const textColor = contrastColorForHex(tier.color);
          return (
            <div
              key={tier.id}
              data-tier-drop-container={tier.id}
              className={`${styles.tierRow} ${isDropHere ? styles.tierRowDropActive : ""}`}
            >
              <div
                className={`${styles.tierLabelCell} ${
                  tier.label.length > 4 ? styles.tierLabelLong : ""
                }`}
                style={{ backgroundColor: tier.color, color: textColor }}
                onClick={() => setEditingTierLabelId(tier.id)}
                title={ru ? "Нажмите, чтобы переименовать тир" : "Click to rename tier"}
              >
                {isEditing ? (
                  <input
                    type="text"
                    autoFocus
                    className={styles.tierLabelInput}
                    value={tier.label}
                    maxLength={24}
                    onChange={(e) =>
                      updateBoard((prev) => ({
                        ...prev,
                        tiers: prev.tiers.map((t) =>
                          t.id === tier.id ? { ...t, label: e.target.value } : t,
                        ),
                      }))
                    }
                    onBlur={() => setEditingTierLabelId(null)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" || e.key === "Escape") {
                        setEditingTierLabelId(null);
                      }
                    }}
                  />
                ) : (
                  <span>{tier.label || "?"}</span>
                )}
              </div>

              <div className={styles.tierItemsZone}>
                {tier.itemIds.length === 0 ? (
                  <span className={styles.tierEmptyHint}>
                    {ru ? "Перетащите треки сюда" : "Drag tracks here"}
                  </span>
                ) : (
                  tier.itemIds.map((id) => renderCard(id, tier.id))
                )}
              </div>

              <div className={styles.tierControls}>
                <button
                  type="button"
                  className={styles.iconBtn}
                  onClick={(e) => openTierSettings(e, tier.id)}
                  aria-label={ru ? "Настроить тир" : "Tier settings"}
                >
                  <svg
                    width="16"
                    height="16"
                    viewBox="0 0 24 24"
                    fill="none"
                    stroke="currentColor"
                    strokeWidth="1.9"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                  >
                    <circle cx="12" cy="12" r="3" />
                    <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.6.85 1 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" />
                  </svg>
                </button>
                <div className={styles.tierArrows}>
                  <button
                    type="button"
                    className={styles.iconBtn}
                    disabled={idx === 0}
                    onClick={() => moveTierRow(tier.id, -1)}
                    aria-label={ru ? "Поднять тир выше" : "Move tier up"}
                  >
                    <svg
                      width="14"
                      height="14"
                      viewBox="0 0 24 24"
                      fill="none"
                      stroke="currentColor"
                      strokeWidth="2.2"
                      strokeLinecap="round"
                      strokeLinejoin="round"
                    >
                      <polyline points="18 15 12 9 6 15" />
                    </svg>
                  </button>
                  <button
                    type="button"
                    className={styles.iconBtn}
                    disabled={idx === board.tiers.length - 1}
                    onClick={() => moveTierRow(tier.id, 1)}
                    aria-label={ru ? "Опустить тир ниже" : "Move tier down"}
                  >
                    <svg
                      width="14"
                      height="14"
                      viewBox="0 0 24 24"
                      fill="none"
                      stroke="currentColor"
                      strokeWidth="2.2"
                      strokeLinecap="round"
                      strokeLinejoin="round"
                    >
                      <polyline points="6 9 12 15 18 9" />
                    </svg>
                  </button>
                </div>
              </div>
            </div>
          );
        })}

        {board.tiers.length < 16 && (
          <button
            type="button"
            className={`${styles.btn} ${styles.addTierRowBtn}`}
            onClick={() => addTierRow()}
          >
            + {ru ? "Добавить тир" : "Add tier"}
          </button>
        )}
      </div>

      {/* Пул нераспределённых карточек */}
      <div
        data-tier-drop-container={POOL_CONTAINER}
        className={`${styles.poolSection} ${
          drag?.active && drag.hoverContainer === POOL_CONTAINER ? styles.poolDropActive : ""
        }`}
      >
        <div className={styles.sectionHead}>
          <div className={styles.sectionTitle}>
            <span>{ru ? "Пул карточек" : "Unranked pool"}</span>
            <span className={styles.countPill}>{board.poolIds.length}</span>
            {totalCardCount >= MAX_CARDS_PER_BOARD && (
              <span className={styles.countPill}>
                {totalCardCount}/{MAX_CARDS_PER_BOARD}
              </span>
            )}
          </div>
          {board.poolIds.length > 0 && (
            <button
              type="button"
              className={styles.btn}
              onClick={() => setConfirmAction("clear-pool")}
            >
              {ru ? "Очистить пул" : "Clear pool"}
            </button>
          )}
        </div>

        <div className={styles.poolGrid}>
          {board.poolIds.length === 0 ? (
            <div className={styles.poolEmpty}>
              {ru
                ? "Добавьте треки, альбомы, артистов или картинки ниже — и перетаскивайте их в строки S–D (или правый клик по карточке)."
                : "Add tracks, albums, artists or images below — then drag them into tiers S–D (or right-click any card)."}
            </div>
          ) : (
            visiblePoolIds.map((id) => renderCard(id, POOL_CONTAINER))
          )}
        </div>

        {hiddenPoolCount > 0 && (
          <div className={styles.poolShowMoreWrap}>
            <button
              type="button"
              className={styles.btn}
              onClick={() => setPoolVisibleCount((n) => n + POOL_PAGE_SIZE)}
            >
              {ru
                ? `Показать ещё ${Math.min(POOL_PAGE_SIZE, hiddenPoolCount)} (осталось ${hiddenPoolCount})`
                : `Show ${Math.min(POOL_PAGE_SIZE, hiddenPoolCount)} more (${hiddenPoolCount} left)`}
            </button>
          </div>
        )}
      </div>

      {/* Панель поиска / библиотеки / очереди / загрузки картинок */}
      <TierPoolSources
        existingIds={existingIds}
        onAddCards={handleAddCards}
        onPlayTrack={handlePlayTrack}
      />

      {/* Модальное подтверждение разрушительных действий (M2) */}
      {confirmAction === "delete-board" && (
        <ConfirmModal
          lang={lang}
          title={
            store.boards.length <= 1
              ? ru
                ? "Очистить тир-лист?"
                : "Reset tier list?"
              : ru
                ? "Удалить тир-лист?"
                : "Delete tier list?"
          }
          text={
            store.boards.length <= 1
              ? ru
                ? `Все карточки (${totalCardCount}) и строки тир-листа «${board.title || defaultTitle}» будут удалены без возможности отмены.`
                : `All cards (${totalCardCount}) and tiers in "${board.title || defaultTitle}" will be permanently cleared.`
              : ru
                ? `Тир-лист «${board.title || defaultTitle}» (${totalCardCount} карточ.) будет удалён без возможности отмены.`
                : `Tier list "${board.title || defaultTitle}" (${totalCardCount} cards) will be permanently deleted.`
          }
          confirmText={ru ? "Удалить" : "Delete"}
          onConfirm={() => {
            handleDeleteCurrentBoard();
            setConfirmAction(null);
          }}
          onClose={() => setConfirmAction(null)}
        />
      )}

      {confirmAction === "clear-pool" && (
        <ConfirmModal
          lang={lang}
          title={ru ? "Очистить пул карточек?" : "Clear unranked pool?"}
          text={
            ru
              ? `Будут удалены ${board.poolIds.length} нераспределённых карточек из пула. Карточки в строках S–D останутся.`
              : `${board.poolIds.length} unranked cards will be removed from the pool. Cards placed in tiers will stay.`
          }
          confirmText={ru ? "Очистить" : "Clear"}
          onConfirm={() => {
            handleClearPool();
            setConfirmAction(null);
          }}
          onClose={() => setConfirmAction(null)}
        />
      )}

      {/* Плавающий ghost при перетаскивании */}
      {drag?.active &&
        dragItem &&
        createPortal(
          <div
            ref={dragGhostRef}
            className={styles.dragGhost}
            style={{
              transform: `translate3d(${pointerPosRef.current.x - 45}px, ${pointerPosRef.current.y - 45}px, 0) scale(1.06)`,
            }}
          >
            <div className={styles.cardArtWrap}>
              {tierArtworkSrc(dragItem.artworkUrl) ? (
                <img
                  className={styles.cardArt}
                  src={tierArtworkSrc(dragItem.artworkUrl)!}
                  alt=""
                  draggable={false}
                />
              ) : (
                <span className={styles.cardArtFallback}>
                  {(dragItem.title[0] || "♪").toUpperCase()}
                </span>
              )}
            </div>
          </div>,
          document.body,
        )}

      {/* Портальный поповер настроек строки тира */}
      {tierPopover &&
        activePopoverTier &&
        createPortal(
          <div
            ref={popoverRef}
            className={styles.tierPopover}
            style={{ left: tierPopover.left, top: tierPopover.top }}
          >
            <span className={styles.popoverLabel}>{ru ? "Название тира" : "Tier label"}</span>
            <input
              type="text"
              className={styles.popoverInput}
              value={activePopoverTier.label}
              maxLength={24}
              onChange={(e) =>
                updateBoard((prev) => ({
                  ...prev,
                  tiers: prev.tiers.map((t) =>
                    t.id === activePopoverTier.id ? { ...t, label: e.target.value } : t,
                  ),
                }))
              }
            />

            <span className={styles.popoverLabel}>{ru ? "Цвет плашки" : "Row color"}</span>
            <div className={styles.swatchGrid}>
              {TIER_COLOR_PALETTE.map((hex) => (
                <button
                  key={hex}
                  type="button"
                  className={`${styles.swatchBtn} ${
                    activePopoverTier.color.toLowerCase() === hex.toLowerCase()
                      ? styles.swatchBtnActive
                      : ""
                  }`}
                  style={{ backgroundColor: hex }}
                  onClick={() =>
                    updateBoard((prev) => ({
                      ...prev,
                      tiers: prev.tiers.map((t) =>
                        t.id === activePopoverTier.id ? { ...t, color: hex } : t,
                      ),
                    }))
                  }
                  aria-label={hex}
                />
              ))}
            </div>

            <div className={styles.popoverActions}>
              <button
                type="button"
                className={styles.popoverActionBtn}
                onClick={() => {
                  addTierRow(activePopoverTierIdx);
                  setTierPopover(null);
                }}
              >
                {ru ? "Добавить строку выше" : "Add row above"}
              </button>
              <button
                type="button"
                className={styles.popoverActionBtn}
                onClick={() => {
                  addTierRow(activePopoverTierIdx + 1);
                  setTierPopover(null);
                }}
              >
                {ru ? "Добавить строку ниже" : "Add row below"}
              </button>
              <button
                type="button"
                className={styles.popoverActionBtn}
                onClick={() => {
                  clearTierRow(activePopoverTier.id);
                  setTierPopover(null);
                }}
              >
                {ru ? "Очистить строку в пул" : "Clear row to pool"}
              </button>
              {board.tiers.length > 1 && (
                <button
                  type="button"
                  className={`${styles.popoverActionBtn} ${styles.popoverActionDanger}`}
                  onClick={() => deleteTierRow(activePopoverTier.id)}
                >
                  {ru ? "Удалить строку" : "Delete row"}
                </button>
              )}
            </div>
          </div>,
          document.body,
        )}

      {/* Портальное ПКМ-меню карточки (.mini-ctx-menu) */}
      {cardCtx &&
        activeCtxCard &&
        createPortal(
          <div
            ref={cardCtxRef}
            className="mini-ctx-menu show"
            style={{ left: cardCtx.left, top: cardCtx.top }}
          >
            {activeCtxCard.track && (
              <>
                <button
                  type="button"
                  className="mini-ctx-item"
                  onClick={() => {
                    handlePlayTrack(activeCtxCard.track!);
                    setCardCtx(null);
                  }}
                >
                  <span className="mini-ctx-item-icon">
                    <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor">
                      <polygon points="7 4 20 12 7 20 7 4" />
                    </svg>
                  </span>
                  <span>{ru ? "Слушать трек" : "Play track"}</span>
                </button>
                <div className="mini-ctx-sep" />
              </>
            )}

            {board.tiers.map((t) => (
              <button
                key={t.id}
                type="button"
                className="mini-ctx-item"
                onClick={() => {
                  moveItem(activeCtxCard.id, t.id);
                  setCardCtx(null);
                }}
              >
                <span
                  className="mini-ctx-item-icon"
                  style={{
                    borderRadius: 4,
                    backgroundColor: t.color,
                    color: contrastColorForHex(t.color),
                    fontSize: 10,
                    fontWeight: 800,
                    display: "inline-flex",
                    alignItems: "center",
                    justifyContent: "center",
                  }}
                >
                  {(t.label || "?").slice(0, 2)}
                </span>
                <span>{ru ? `В тир ${t.label || "?"}` : `Move to ${t.label || "?"}`}</span>
              </button>
            ))}

            <div className="mini-ctx-sep" />

            {cardCtx.container !== POOL_CONTAINER && (
              <button
                type="button"
                className="mini-ctx-item"
                onClick={() => {
                  moveItem(activeCtxCard.id, POOL_CONTAINER);
                  setCardCtx(null);
                }}
              >
                <span>{ru ? "Вернуть в пул" : "Return to pool"}</span>
              </button>
            )}

            <button
              type="button"
              className="mini-ctx-item danger"
              onClick={() => {
                removeOrReturnItem(activeCtxCard.id, cardCtx.container, true);
                setCardCtx(null);
              }}
            >
              <span>{ru ? "Удалить из тир-листа" : "Remove from tier list"}</span>
            </button>
          </div>,
          document.body,
        )}
    </div>
  );
}
