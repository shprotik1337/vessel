import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useNavigation, usePlaybackState, useRoom, useSession, useToastActions } from "../store";
import { useCustomizationLayout, useQueueDrawer } from "../customization";
import { Artwork } from "./Artwork";
import { IconSparkle, IconInfinity, IconWaveStream } from "./Icons";
import { formatDuration, filterValidArtists, trackKey } from "../lib/utils";
import { isRoomGuestLocked } from "../lib/roomPermissions";
import type { TrackRef } from "../api/types";
import * as api from "../api/commands";
import { MiniContextMenu, type MiniContextMenuState } from "./MiniContextMenu";
import { CompactDrawerLyrics } from "./queue/CompactDrawerLyrics";
import { useEscapeLayer } from "../lib/escapeStack";
import { clearQueueWithUndo } from "../pages/player/queueUndo";

const QUEUE_ROW_HEIGHT = 60;
const QUEUE_ROW_GAP = 4;
const QUEUE_OVERSCAN = 8;

/** Лёгкая оболочка: пока панель закрыта, не подписывается на Playback/Session/Room/Customization. */
export function QueueDrawer() {
  const { isQueueOpen, toggleQueue } = useQueueDrawer();
  const [isRendered, setIsRendered] = useState(isQueueOpen);
  const [isClosing, setIsClosing] = useState(false);

  useEffect(() => {
    if (isQueueOpen) {
      setIsRendered(true);
      setIsClosing(false);
    } else if (isRendered && !isClosing) {
      setIsClosing(true);
    }
  }, [isQueueOpen, isRendered, isClosing]);

  useEffect(() => {
    if (!isClosing) return;
    const id = window.setTimeout(() => {
      setIsRendered(false);
      setIsClosing(false);
    }, 450);
    return () => window.clearTimeout(id);
  }, [isClosing]);

  const handleFinishedClosing = useCallback(() => {
    setIsRendered(false);
    setIsClosing(false);
  }, []);

  if (!isRendered) return null;

  return (
    <QueueDrawerBody
      isQueueOpen={isQueueOpen}
      isClosing={isClosing}
      toggleQueue={toggleQueue}
      onFinishedClosing={handleFinishedClosing}
    />
  );
}

function QueueDrawerBody({
  isQueueOpen,
  isClosing,
  toggleQueue,
  onFinishedClosing,
}: {
  isQueueOpen: boolean;
  isClosing: boolean;
  toggleQueue: () => void;
  onFinishedClosing: () => void;
}) {
  const {
    player,
    nowPlaying: currentTrack,
    queue,
    queueIndex,
    smartShuffle,
    cycleShuffleMode,
    smartTrackKeys,
  } = usePlaybackState();
  const { lang, accountState, refresh } = useSession();
  const { activeRoom } = useRoom();
  const { fullscreenOpen } = useNavigation();
  const { showToast } = useToastActions();
  const layout = useCustomizationLayout();
  const myUserId =
    accountState?.kind === "authenticated" ? accountState.user_id : null;
  const guestLocked = isRoomGuestLocked(activeRoom, myUserId);
  const guardGuestLocked = () => {
    if (!guestLocked) return false;
    showToast(
      lang === "ru"
        ? "Управлять очередью может только ведущий комнаты"
        : "Only the room host can control the queue",
      false,
    );
    return true;
  };
  const drawerRef = useRef<HTMLDivElement>(null);
  const scrollContainerRef = useRef<HTMLDivElement>(null);
  const [activeTab, setActiveTab] = useState<"queue" | "lyrics">("queue");
  const [menu, setMenu] = useState<MiniContextMenuState | null>(null);
  const [visibleRange, setVisibleRange] = useState<{ start: number; end: number }>({
    start: 0,
    end: 40,
  });

  const [dragIndex, setDragIndex] = useState<number | null>(null);
  const [dropOverIndex, setDropOverIndex] = useState<number | null>(null);
  const dragStartRef = useRef<{ index: number; startY: number; isDragging: boolean } | null>(null);

  const position = layout.playerPosition === "top" ? "right" : "right";

  // Escape закрывает очередь, только если она верхний слой (открытое контекстное меню закрывается своим Escape)
  useEscapeLayer(isQueueOpen, () => {
    if (menu) setMenu(null);
    else toggleQueue();
  });

  // Виртуализация длинной очереди (> 40 треков) по скроллу контейнера `.queue-drawer-content`
  const updateVisibleRange = useCallback(() => {
    const total = queue.length;
    if (total <= 40) {
      setVisibleRange((prev) => (prev.start === 0 && prev.end === total ? prev : { start: 0, end: total }));
      return;
    }
    const scroller = scrollContainerRef.current;
    const scrollTop = scroller?.scrollTop ?? 0;
    const viewportHeight = scroller?.clientHeight || 600;
    const start = Math.max(0, Math.floor(scrollTop / QUEUE_ROW_HEIGHT) - QUEUE_OVERSCAN);
    const end = Math.min(total, Math.ceil((scrollTop + viewportHeight) / QUEUE_ROW_HEIGHT) + QUEUE_OVERSCAN);
    setVisibleRange((prev) => (prev.start === start && prev.end === end ? prev : { start, end }));
  }, [queue.length]);

  // Панель открывается на играющем треке, а не на начале очереди
  const queueIndexRef = useRef(queueIndex);
  queueIndexRef.current = queueIndex;
  useLayoutEffect(() => {
    const scroller = scrollContainerRef.current;
    if (!isQueueOpen || activeTab !== "queue" || !scroller) return;
    const rowTop = (queueIndexRef.current ?? 0) * QUEUE_ROW_HEIGHT;
    scroller.scrollTop = Math.max(0, rowTop - (scroller.clientHeight - QUEUE_ROW_HEIGHT) / 2);
  }, [activeTab, isQueueOpen]);

  useEffect(() => {
    if (activeTab !== "queue") return;
    updateVisibleRange();
    const scroller = scrollContainerRef.current;
    if (!scroller) return;
    let rafId: number | null = null;
    const onScroll = () => {
      if (rafId !== null) return;
      rafId = window.requestAnimationFrame(() => {
        rafId = null;
        updateVisibleRange();
      });
    };
    scroller.addEventListener("scroll", onScroll, { passive: true });
    window.addEventListener("resize", onScroll, { passive: true });
    const ro = typeof ResizeObserver !== "undefined" ? new ResizeObserver(onScroll) : null;
    ro?.observe(scroller);
    return () => {
      if (rafId !== null) window.cancelAnimationFrame(rafId);
      scroller.removeEventListener("scroll", onScroll);
      window.removeEventListener("resize", onScroll);
      ro?.disconnect();
    };
  }, [updateVisibleRange, activeTab]);

  // Стабильные ключи (учитывая возможные дубликаты треков), чтобы при reorder не пересоздавались <Artwork>.
  const stableKeys = useMemo(() => {
    const counts = new Map<string, number>();
    return queue.map((t) => {
      const base = trackKey(t);
      const occ = counts.get(base) ?? 0;
      counts.set(base, occ + 1);
      return occ === 0 ? base : `${base}#${occ}`;
    });
  }, [queue]);

  const suppressNextClickRef = useRef(false);
  const suppressClickTimerRef = useRef<number | null>(null);
  useEffect(() => {
    return () => {
      if (suppressClickTimerRef.current !== null) {
        window.clearTimeout(suppressClickTimerRef.current);
        suppressClickTimerRef.current = null;
      }
    };
  }, []);
  const pointerMoveRef = useRef<((e: PointerEvent) => void) | null>(null);
  const pointerUpRef = useRef<(() => void) | null>(null);

  useEffect(() => {
    const onGlobalMove = (e: PointerEvent) => {
      if (dragStartRef.current) {
        pointerMoveRef.current?.(e);
      }
    };
    const onGlobalUp = () => {
      if (dragStartRef.current) {
        pointerUpRef.current?.();
      }
    };
    window.addEventListener("pointermove", onGlobalMove);
    window.addEventListener("pointerup", onGlobalUp);
    window.addEventListener("pointercancel", onGlobalUp);
    return () => {
      window.removeEventListener("pointermove", onGlobalMove);
      window.removeEventListener("pointerup", onGlobalUp);
      window.removeEventListener("pointercancel", onGlobalUp);
    };
  }, []);

  const handleAnimationEnd = (e: React.AnimationEvent) => {
    if (e.target === drawerRef.current && isClosing) {
      onFinishedClosing();
    }
  };

  const currentIndex = queueIndex ?? -1;
  const isLive = player?.status === "playing" || player?.status === "buffering";

  const handlePointerDown = (e: React.PointerEvent, absoluteIndex: number) => {
    if (guestLocked || e.button !== 0) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest("button, a, .art, .queue-play-btn, .queue-track-remove-btn, .queue-track-more-btn, .qx, .queue-art-container")) {
      return;
    }
    dragStartRef.current = { index: absoluteIndex, startY: e.clientY, isDragging: false };
  };

  const handlePointerMove = (e: { clientX: number; clientY: number }) => {
    if (!dragStartRef.current) return;
    if (!dragStartRef.current.isDragging) {
      if (Math.abs(e.clientY - dragStartRef.current.startY) > 5) {
        dragStartRef.current.isDragging = true;
        setDragIndex(dragStartRef.current.index);
      }
    }
    if (dragStartRef.current.isDragging) {
      const el = document.elementFromPoint(e.clientX, e.clientY);
      const row = el?.closest("[data-queue-abs-index]");
      if (row) {
        const targetIdx = Number(row.getAttribute("data-queue-abs-index"));
        if (!isNaN(targetIdx) && targetIdx !== dropOverIndex) {
          setDropOverIndex(targetIdx);
        }
      }
    }
  };
  pointerMoveRef.current = handlePointerMove;

  const handlePointerUp = async () => {
    const wasDragging = Boolean(dragStartRef.current?.isDragging);
    if (wasDragging) {
      suppressNextClickRef.current = true;
      if (suppressClickTimerRef.current !== null) {
        window.clearTimeout(suppressClickTimerRef.current);
      }
      suppressClickTimerRef.current = window.setTimeout(() => {
        suppressClickTimerRef.current = null;
        suppressNextClickRef.current = false;
      }, 0);
    }
    if (wasDragging && dragIndex !== null && dropOverIndex !== null && dragIndex !== dropOverIndex) {
      const fromIdx = dragIndex;
      const toIdx = dropOverIndex;
      setDragIndex(null);
      setDropOverIndex(null);
      dragStartRef.current = null;
      try {
        const nextQueue = [...queue];
        const [moved] = nextQueue.splice(fromIdx, 1);
        nextQueue.splice(toIdx, 0, moved);
        await api.reorderQueue(nextQueue);
      } catch (err) {
        showToast(String(err), true);
      }
      return;
    }
    setDragIndex(null);
    setDropOverIndex(null);
    dragStartRef.current = null;
  };
  pointerUpRef.current = () => {
    void handlePointerUp();
  };

  const handlePlayFromQueue = async (index: number) => {
    if (guardGuestLocked()) return;
    try {
      await api.playQueueIndex(index);
    } catch (e) {
      showToast(String(e), true);
    }
  };

  const handleRemove = async (e: React.MouseEvent, index: number) => {
    e.stopPropagation();
    if (guardGuestLocked()) return;
    try {
      await api.removeFromQueue(index);
    } catch (e) {
      showToast(String(e), true);
    }
  };

  const handleClearQueue = async () => {
    if (guardGuestLocked()) return;
    // Очистка с тостом «Вернуть»: снимок очереди восстанавливается в течение ~6 секунд
    await clearQueueWithUndo({
      queue,
      queueIndex,
      wasPlaying: isLive,
      lang,
      refresh,
      showToast,
    });
  };

  const handleContextMenu = (e: React.MouseEvent, track: TrackRef, index: number) => {
    e.preventDefault();
    e.stopPropagation();
    const btn = (e.currentTarget as HTMLElement).closest(".queue-track-more-btn") || (e.target as HTMLElement).closest(".queue-track-more-btn");
    let x = e.clientX;
    let y = e.clientY;
    if (btn) {
      const r = btn.getBoundingClientRect();
      x = r.left - 215;
      y = r.top;
    } else {
      x = e.clientX > 250 ? e.clientX - 215 : e.clientX;
    }
    x = Math.max(16, Math.min(x, window.innerWidth - 235));
    y = Math.max(16, Math.min(y, window.innerHeight - 250));
    setMenu({ track, index, x, y });
  };

  const handlePlayNext = async (track: TrackRef) => {
    setMenu(null);
    if (guardGuestLocked()) return;
    try {
      await api.playNext(track);
      showToast(`${lang === "ru" ? "Будет играть следующим:" : "Play next:"} ${track.title}`);
    } catch (e) {
      showToast(String(e), true);
    }
  };

  const handleRemoveTrack = async (index: number) => {
    setMenu(null);
    if (guardGuestLocked()) return;
    try {
      await api.removeFromQueue(index);
    } catch (e) {
      showToast(String(e), true);
    }
  };

  return (
    <>
      <aside
        ref={drawerRef}
        className={`queue-drawer queue-drawer-${position} ${isClosing ? "is-closing" : ""}`}
        style={fullscreenOpen ? { zIndex: "var(--z-drawer-over-fullscreen)" } : undefined}
        onAnimationEnd={handleAnimationEnd}
        aria-label="Queue & Lyrics"
      >
        {/* Header */}
        <div className="queue-drawer-header">
          <div className="queue-drawer-nav-row">
            <div className="queue-drawer-nav-actions">
              {activeTab === "queue" && (
                <button
                  type="button"
                  className={`ctrl-btn smart-shuffle ${smartShuffle ? "active" : player?.shuffle ? "active" : "muted"}`}
                  style={{ width: 28, height: 28, borderRadius: "50%", display: "inline-flex", alignItems: "center", justifyContent: "center", position: "relative", ...(smartShuffle ? { color: "var(--smart-shuffle)" } : {}) }}
                  onClick={() => {
                    if (guardGuestLocked()) return;
                    void cycleShuffleMode();
                  }}
                  disabled={guestLocked}
                  title={
                    smartShuffle
                      ? (lang === "ru" ? "Умное перемешивание (включено)" : "Smart Shuffle (On)")
                      : player?.shuffle
                      ? (lang === "ru" ? "Перемешивание (нажмите для Умного)" : "Shuffle (Click for Smart)")
                      : (lang === "ru" ? "Перемешать" : "Shuffle")
                  }
                  aria-label="Shuffle"
                >
                  <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                    <polyline points="16 3 21 3 21 8"/><line x1="4" y1="20" x2="21" y2="3"/><polyline points="21 16 21 21 16 21"/><line x1="15" y1="15" x2="21" y2="21"/><line x1="4" y1="4" x2="9" y2="9"/>
                  </svg>
                  {smartShuffle && <span className="smart-sparkle-badge"><IconSparkle size={9} /></span>}
                </button>
              )}
              {activeTab === "queue" && queue.length > 0 && (
                <button
                  type="button"
                  className="queue-drawer-clear-btn"
                  onClick={handleClearQueue}
                  title={lang === "ru" ? "Очистить очередь" : "Clear queue"}
                >
                  {lang === "ru" ? "Очистить" : "Clear"}
                </button>
              )}
            </div>
            <button
              type="button"
              className="queue-drawer-close-btn"
              onClick={toggleQueue}
              aria-label="Close"
              title={lang === "ru" ? "Закрыть (Esc)" : "Close (Esc)"}
            >
              ✕
            </button>
          </div>

          {/* Segmented Switch: Очередь / Текст */}
          <div className="queue-drawer-tabs">
            <span
              className="queue-drawer-tabs-pill"
              style={{
                transform: `translateX(${activeTab === "queue" ? "0%" : "100%"})`,
              }}
            />
            <button
              type="button"
              className={`queue-drawer-tab ${activeTab === "queue" ? "active" : ""}`}
              onClick={() => setActiveTab("queue")}
            >
              <span>{lang === "ru" ? "Очередь" : "Queue"}</span>
              {queue.length > 0 && <span className="queue-drawer-count">{queue.length}</span>}
            </button>
            <button
              type="button"
              className={`queue-drawer-tab ${activeTab === "lyrics" ? "active" : ""}`}
              onClick={() => setActiveTab("lyrics")}
            >
              <span>{lang === "ru" ? "Текст" : "Lyrics"}</span>
            </button>
          </div>
        </div>

        {/* Content body */}
        {activeTab === "lyrics" ? (
          <CompactDrawerLyrics
            track={currentTrack}
            isPlaying={isLive}
            lang={lang}
            guestLocked={guestLocked}
          />
        ) : (
          <div ref={scrollContainerRef} className="queue-drawer-content">
            {queue.length === 0 ? (
              <div className="queue-empty-state">
                <div className="queue-empty-icon">♫</div>
                <div className="queue-empty-text">
                  {lang === "ru"
                    ? "Очередь воспроизведения пуста"
                    : "No tracks in queue"}
                </div>
                <div className="queue-empty-sub">
                  {lang === "ru"
                    ? "Треки из плейлиста или Моей волны появятся здесь"
                    : "Tracks will appear here during playback"}
                </div>
              </div>
            ) : (
              <div
                className="queue-track-list"
                onPointerMove={handlePointerMove}
                onPointerUp={handlePointerUp}
              >
                {(() => {
                  const safeStart = Math.min(visibleRange.start, queue.length);
                  const safeEnd = Math.min(Math.max(visibleRange.end, safeStart), queue.length);
                  // Учитываем gap flex-контейнера (4px) между spacer-элементом и видимыми строками
                  const topSpacer = Math.max(0, safeStart * QUEUE_ROW_HEIGHT - (safeStart > 0 ? QUEUE_ROW_GAP : 0));
                  const bottomSpacer = Math.max(0, (queue.length - safeEnd) * QUEUE_ROW_HEIGHT - (safeEnd < queue.length ? QUEUE_ROW_GAP : 0));
                  return (
                    <>
                      {topSpacer > 0 && (
                        <div aria-hidden="true" style={{ height: `${topSpacer}px`, flexShrink: 0 }} />
                      )}
                      {queue.slice(safeStart, safeEnd).map((track, offset) => {
                        const absoluteIndex = safeStart + offset;
                        const isCurrent = absoluteIndex === currentIndex;
                        const isDragging = dragIndex === absoluteIndex;
                        const isOver = dropOverIndex === absoluteIndex && !isDragging;
                        return (
                          <div
                            key={stableKeys[absoluteIndex]}
                            data-queue-abs-index={absoluteIndex}
                            className={`queue-track-item ${isCurrent ? "current-track" : ""}`}
                            onPointerDown={(e) => handlePointerDown(e, absoluteIndex)}
                            onContextMenu={(e) => handleContextMenu(e, track, absoluteIndex)}
                            onClick={(e) => {
                              const target = e.target as HTMLElement | null;
                              if (target?.closest("button, a, .qx, .queue-track-remove-btn, .queue-track-more-btn, .art")) return;
                              if (suppressNextClickRef.current || dragStartRef.current?.isDragging) {
                                suppressNextClickRef.current = false;
                                return;
                              }
                              if (isCurrent) {
                                if (guardGuestLocked()) return;
                                void api.togglePlayback();
                              } else {
                                void handlePlayFromQueue(absoluteIndex);
                              }
                            }}
                            style={{
                              cursor: dragIndex !== null ? "grabbing" : "pointer",
                              userSelect: "none",
                              opacity: isDragging ? 0.35 : undefined,
                              transform: isDragging ? "scale(1.02)" : undefined,
                              boxShadow: isOver
                                ? "inset 0 2px 0 0 var(--accent)"
                                : isDragging
                                ? "0 8px 24px rgba(0,0,0,0.5)"
                                : undefined,
                              transition: isDragging ? "none" : undefined,
                            }}
                          >
                            <Artwork
                              url={track.artwork_url}
                              alt={track.title}
                              size={48}
                              className="queue-track-art"
                              onPlayClick={async () => {
                                if (isCurrent && isLive) {
                                  if (guardGuestLocked()) return;
                                  try { void api.togglePlayback(); } catch {}
                                } else {
                                  void handlePlayFromQueue(absoluteIndex);
                                }
                              }}
                              isPlaying={isCurrent && isLive}
                            />
                            <div className="queue-track-meta">
                              <div className="queue-track-title" title={track.title}>
                                <span className="queue-track-title-text">{track.title}</span>
                                {(track.origin === "smart_shuffle" || smartTrackKeys.has(trackKey(track))) && (
                                  <span className="queue-origin-icon queue-origin-smart" title={lang === "ru" ? "Умное перемешивание" : "Smart Shuffle"}>
                                    <IconSparkle size={12} />
                                  </span>
                                )}
                                {track.origin === "autoplay" && (
                                  <span className="queue-origin-icon queue-origin-autoplay" title={lang === "ru" ? "Автопохожие треки" : "Autoplay"}>
                                    <IconInfinity size={13} />
                                  </span>
                                )}
                                {track.origin === "my_wave" && (
                                  <span className="queue-origin-icon queue-origin-wave" title={lang === "ru" ? "Моя волна" : "My Wave"}>
                                    <IconWaveStream size={12} />
                                  </span>
                                )}
                              </div>
                              <div className="queue-track-artist">
                                {filterValidArtists(track.artists).join(", ") || "—"}
                              </div>
                            </div>

                            <div className="queue-track-duration">
                              {track.duration_ms ? formatDuration(track.duration_ms) : ""}
                            </div>

                            <button
                              type="button"
                              className="queue-track-more-btn"
                              onClick={(e) => {
                                e.stopPropagation();
                                handleContextMenu(e, track, absoluteIndex);
                              }}
                              title={lang === "ru" ? "Действия" : "Actions"}
                            >
                              <svg width="15" height="15" viewBox="0 0 24 24" fill="currentColor">
                                <circle cx="12" cy="5" r="2" />
                                <circle cx="12" cy="12" r="2" />
                                <circle cx="12" cy="19" r="2" />
                              </svg>
                            </button>

                            <button
                              type="button"
                              className="queue-track-remove-btn"
                              onClick={(e) => handleRemove(e, absoluteIndex)}
                              title={lang === "ru" ? "Удалить из очереди" : "Remove from queue"}
                            >
                              ×
                            </button>
                          </div>
                        );
                      })}
                      {bottomSpacer > 0 && (
                        <div aria-hidden="true" style={{ height: `${bottomSpacer}px`, flexShrink: 0 }} />
                      )}
                    </>
                  );
                })()}
              </div>
            )}
          </div>
        )}
      </aside>

      <MiniContextMenu
        menu={menu}
        onClose={() => setMenu(null)}
        onPlayNext={(t) => void handlePlayNext(t)}
        onRemoveTrack={(idx) => void handleRemoveTrack(idx)}
        lang={lang}
      />
    </>
  );
}
