import { useCallback, useEffect, useRef, useState } from "react";
import { useApp } from "../store";
import {
  useCustomization,
  removeSavedPresetByWorkshopId,
  upsertSavedCustomPreset,
} from "../customization";
import * as api from "../api/commands";
import type { WorkshopItem, WorkshopKind, WorkshopSort } from "../api/commands/workshop";
import { openSettingsTab } from "./customize/customizeNav";
import { WORKSHOP_PENDING_PUBLISH_PRESET_KEY } from "../customization";
import {
  applyWorkshopItem,
  captureLocalSnapshot,
  clearBackupSnapshot,
  formatDownloadsCount,
  loadBackupSnapshot,
  loadLocalInstalledMeta,
  removeWorkshopEqPreset,
  restoreLocalSnapshot,
  saveBackupIfMissing,
  saveLocalInstalledMeta,
  type WorkshopLocalSnapshot,
} from "./workshop/workshopApply";
import { WorkshopMediaPreview } from "./workshop/WorkshopVisuals";
import { loadStoredEqualizer } from "../components/player/equalizerData";
import { WorkshopPublishPanel } from "./workshop/WorkshopPublishPanel";
import { WorkshopDetailModal } from "./workshop/WorkshopDetailModal";
import styles from "./workshop/Workshop.module.css";

type KindFilter = "all" | WorkshopKind | "installed";

const PAGE_SIZE = 24;
const CACHE_TTL_MS = 45_000;

interface WorkshopCacheEntry {
  items: WorkshopItem[];
  hasMore: boolean;
  ts: number;
}

const workshopListCache = new Map<string, WorkshopCacheEntry>();

function cacheKeyOf(kind: KindFilter, sort: WorkshopSort, q: string): string {
  return `${kind}|${sort}|${q.toLowerCase()}`;
}

function sortWorkshopItems(items: WorkshopItem[], sort: WorkshopSort): WorkshopItem[] {
  const copy = [...items];
  if (sort === "newest") {
    copy.sort((a, b) => b.created_at_ms - a.created_at_ms);
  } else {
    copy.sort((a, b) => b.downloads_count - a.downloads_count || b.created_at_ms - a.created_at_ms);
  }
  return copy;
}

function tryDeriveFromFullCache(
  kind: KindFilter,
  sort: WorkshopSort,
  q: string,
): WorkshopCacheEntry | null {
  const now = Date.now();
  const exact = workshopListCache.get(cacheKeyOf(kind, sort, q));
  if (exact && now - exact.ts < CACHE_TTL_MS) {
    return exact;
  }
  if (q) return null;

  for (const baseSort of ["popular", "newest", "downloads"] as const) {
    const full = workshopListCache.get(cacheKeyOf("all", baseSort, ""));
    if (!full || full.hasMore || now - full.ts >= CACHE_TTL_MS) continue;
    const filtered = full.items.filter((it) => {
      if (kind === "all") return true;
      if (kind === "installed") return it.installed;
      return it.kind === kind;
    });
    return {
      items: sortWorkshopItems(filtered, sort),
      hasMore: false,
      ts: full.ts,
    };
  }
  return null;
}

function patchWorkshopCacheItem(
  itemId: string,
  patch: Partial<WorkshopItem>,
  removeOnUninstallFromInstalledTab = true,
): void {
  for (const [key, entry] of workshopListCache.entries()) {
    const isInstalledBucket = key.startsWith("installed|");
    const nextItems = entry.items
      .map((it) => (it.id === itemId ? { ...it, ...patch } : it))
      .filter((it) => !(removeOnUninstallFromInstalledTab && isInstalledBucket && !it.installed));
    workshopListCache.set(key, { ...entry, items: nextItems });
  }
}

function removeWorkshopCacheItem(itemId: string): void {
  for (const [key, entry] of workshopListCache.entries()) {
    workshopListCache.set(key, {
      ...entry,
      items: entry.items.filter((it) => it.id !== itemId),
    });
  }
}

export function Workshop() {
  const { state, lang, showToast, navigateTo } = useApp();
  const { savedConfig, replaceConfig } = useCustomization();
  const ru = lang === "ru";
  const isAuth = state?.account_state?.kind === "authenticated";

  const [kindFilter, setKindFilter] = useState<KindFilter>("all");
  const [sort, setSort] = useState<WorkshopSort>("popular");
  const [searchInput, setSearchInput] = useState("");
  const [debouncedQuery, setDebouncedQuery] = useState("");

  const [items, setItems] = useState<WorkshopItem[]>(() => {
    const cached = tryDeriveFromFullCache("all", "popular", "");
    return cached ? cached.items : [];
  });
  const [hasMore, setHasMore] = useState(() => {
    const cached = tryDeriveFromFullCache("all", "popular", "");
    return cached ? cached.hasMore : false;
  });
  const [hasLoadedOnce, setHasLoadedOnce] = useState(() =>
    Boolean(tryDeriveFromFullCache("all", "popular", "")),
  );
  const [isFetching, setIsFetching] = useState(false);
  const [loadingMore, setLoadingMore] = useState(false);
  const [busyItemId, setBusyItemId] = useState<string | null>(null);

  const [publishOpen, setPublishOpen] = useState(false);
  const [publishMounted, setPublishMounted] = useState(false);
  const [publishExpanded, setPublishExpanded] = useState(false);
  const [publishInitialPresetId, setPublishInitialPresetId] = useState<string | null>(null);
  const [detailItem, setDetailItem] = useState<WorkshopItem | null>(null);

  const [previewItem, setPreviewItem] = useState<WorkshopItem | null>(null);
  const lastPreviewItemRef = useRef<WorkshopItem | null>(null);
  if (previewItem) lastPreviewItemRef.current = previewItem;
  const shownPreviewItem = previewItem ?? lastPreviewItemRef.current;

  const previewBackupRef = useRef<WorkshopLocalSnapshot | null>(null);
  const replaceConfigRef = useRef(replaceConfig);
  replaceConfigRef.current = replaceConfig;
  const requestSeqRef = useRef(0);
  const prevAuthRef = useRef(isAuth);

  // Плавное открытие/закрытие панели публикации с отложенным размонтированием
  useEffect(() => {
    if (publishOpen) {
      setPublishMounted(true);
      let raf2 = 0;
      const raf1 = requestAnimationFrame(() => {
        raf2 = requestAnimationFrame(() => {
          setPublishExpanded(true);
        });
      });
      return () => {
        cancelAnimationFrame(raf1);
        if (raf2) cancelAnimationFrame(raf2);
      };
    }
    setPublishExpanded(false);
    const timer = setTimeout(() => {
      setPublishMounted(false);
    }, 300);
    return () => clearTimeout(timer);
  }, [publishOpen]);

  useEffect(() => {
    if (prevAuthRef.current !== isAuth) {
      prevAuthRef.current = isAuth;
      workshopListCache.clear();
    }
  }, [isAuth]);

  useEffect(() => {
    try {
      const pendingPresetId = sessionStorage.getItem(WORKSHOP_PENDING_PUBLISH_PRESET_KEY);
      if (pendingPresetId) {
        sessionStorage.removeItem(WORKSHOP_PENDING_PUBLISH_PRESET_KEY);
        setKindFilter("all");
        setPublishInitialPresetId(pendingPresetId);
        setPublishOpen(true);
      }
    } catch {}
  }, []);

  useEffect(() => {
    const timer = setTimeout(() => {
      setDebouncedQuery(searchInput.trim());
    }, 260);
    return () => clearTimeout(timer);
  }, [searchInput]);

  useEffect(() => {
    return () => {
      if (previewBackupRef.current) {
        restoreLocalSnapshot(previewBackupRef.current, replaceConfigRef.current, false);
        previewBackupRef.current = null;
      }
    };
  }, []);

  const fetchItems = useCallback(
    async (offset: number, append: boolean, forceNetwork = false) => {
      if (!append && !forceNetwork) {
        const cached = tryDeriveFromFullCache(kindFilter, sort, debouncedQuery);
        if (cached) {
          requestSeqRef.current += 1;
          setItems(cached.items);
          setHasMore(cached.hasMore);
          setHasLoadedOnce(true);
          setIsFetching(false);
          return;
        }
      }

      const seq = ++requestSeqRef.current;
      if (append) setLoadingMore(true);
      else setIsFetching(true);

      try {
        const resp = await api.workshopList({
          kind: kindFilter === "all" || kindFilter === "installed" ? "all" : kindFilter,
          sort,
          q: debouncedQuery || undefined,
          installed: kindFilter === "installed",
          limit: PAGE_SIZE,
          offset,
        });
        if (seq !== requestSeqRef.current) return;

        setItems((prev) => {
          const next = append ? [...prev, ...resp.items] : resp.items;
          workshopListCache.set(cacheKeyOf(kindFilter, sort, debouncedQuery), {
            items: next,
            hasMore: resp.has_more,
            ts: Date.now(),
          });
          return next;
        });
        setHasMore(resp.has_more);
        setHasLoadedOnce(true);
      } catch (err) {
        if (seq !== requestSeqRef.current) return;
        showToast(String(err), true);
      } finally {
        if (seq === requestSeqRef.current) {
          if (append) setLoadingMore(false);
          else setIsFetching(false);
        }
      }
    },
    [kindFilter, sort, debouncedQuery, showToast],
  );

  useEffect(() => {
    void fetchItems(0, false);
  }, [fetchItems]);

  const cancelPreview = useCallback(() => {
    if (previewBackupRef.current) {
      restoreLocalSnapshot(previewBackupRef.current, replaceConfig, false);
      previewBackupRef.current = null;
    }
    setPreviewItem(null);
  }, [replaceConfig]);

  const handlePreview = async (item: WorkshopItem) => {
    setBusyItemId(item.id);
    try {
      const baseConfig = previewBackupRef.current ? previewBackupRef.current.config : savedConfig;
      if (!previewBackupRef.current) {
        previewBackupRef.current = captureLocalSnapshot(savedConfig);
      }
      await applyWorkshopItem(item, baseConfig, replaceConfig, { preview: true });
      setPreviewItem(item);
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setBusyItemId(null);
    }
  };

  const handleInstall = async (item: WorkshopItem) => {
    if (!isAuth) {
      showToast(
        ru ? "Войдите в аккаунт Vessel, чтобы устанавливать работы из Мастерской" : "Sign in to Vessel to install Workshop items",
        true,
      );
      return;
    }
    setBusyItemId(item.id);
    try {
      const baseConfig = previewBackupRef.current ? previewBackupRef.current.config : savedConfig;
      saveBackupIfMissing(baseConfig);

      const meta = await applyWorkshopItem(item, baseConfig, replaceConfig, { preview: false });
      const res = await api.workshopInstall(item.id);

      const localMap = loadLocalInstalledMeta();
      localMap[item.id] = meta;
      saveLocalInstalledMeta(localMap);

      if (item.kind === "preset" && meta.appliedConfig) {
        const now = Date.now();
        upsertSavedCustomPreset({
          id: `ws_preset_${item.id}`,
          name: item.title,
          createdAt: now,
          updatedAt: now,
          source: "workshop",
          workshopItemId: item.id,
          authorUsername: item.author_username,
          previewUrl:
            meta.appliedConfig.theme.wallpaperData ||
            meta.appliedConfig.theme.customTrackArt ||
            null,
          config: meta.appliedConfig,
          scale: meta.appliedScale ?? 100,
          font: meta.appliedFont ?? "Inter",
        });
      }

      previewBackupRef.current = null;
      setPreviewItem(null);

      patchWorkshopCacheItem(item.id, {
        installed: res.installed,
        downloads_count: res.downloads_count,
      });
      // Инвалидируем отдельный кэш вкладки "installed", если он был заполнен не из полного списка
      for (const key of Array.from(workshopListCache.keys())) {
        if (key.startsWith("installed|")) workshopListCache.delete(key);
      }

      setItems((prev) =>
        prev.map((it) =>
          it.id === item.id
            ? { ...it, installed: res.installed, downloads_count: res.downloads_count }
            : it,
        ),
      );
      setDetailItem((prev) =>
        prev && prev.id === item.id
          ? { ...prev, installed: res.installed, downloads_count: res.downloads_count }
          : prev,
      );
      showToast(ru ? `Установлено: ${item.title}` : `Installed: ${item.title}`);
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setBusyItemId(null);
    }
  };

  const handleUninstall = async (item: WorkshopItem) => {
    if (!isAuth) return;
    setBusyItemId(item.id);
    try {
      const res = await api.workshopUninstall(item.id);
      const localMap = loadLocalInstalledMeta();
      const meta = localMap[item.id];
      delete localMap[item.id];
      saveLocalInstalledMeta(localMap);

      if (meta?.eqPresetId) {
        removeWorkshopEqPreset(meta.eqPresetId);
      }
      if (item.kind === "preset") {
        removeSavedPresetByWorkshopId(item.id);
      }
      if (meta?.wallpaperMediaId) {
        const stillUsed = Object.values(localMap).some(
          (entry) => entry.wallpaperMediaId === meta.wallpaperMediaId,
        );
        if (!stillUsed) {
          void api.workshopRemoveLocalWallpaper(meta.wallpaperMediaId).catch(() => {});
        }
      }

      // Снимок «до первой установки» больше не восстанавливается молча: он
      // откатил бы все ручные правки, сделанные после установки. Текущий вид
      // остаётся, а вернуть прежний можно из тоста.
      let restorableBackup: WorkshopLocalSnapshot | null = null;
      if (item.kind === "preset" || item.kind === "wallpaper") {
        restorableBackup = loadBackupSnapshot();
      }
      if (Object.keys(localMap).length === 0) {
        // Больше ничего не установлено — снимок в хранилище не нужен; он живёт
        // только в замыкании действия тоста.
        clearBackupSnapshot();
      }

      patchWorkshopCacheItem(item.id, {
        installed: res.installed,
        downloads_count: res.downloads_count,
      });

      setItems((prev) => {
        const updated = prev.map((it) =>
          it.id === item.id
            ? { ...it, installed: res.installed, downloads_count: res.downloads_count }
            : it,
        );
        return kindFilter === "installed" ? updated.filter((it) => it.installed) : updated;
      });
      setDetailItem((prev) =>
        prev && prev.id === item.id
          ? { ...prev, installed: res.installed, downloads_count: res.downloads_count }
          : prev,
      );
      const removedMsg = ru ? `Работа «${item.title}» убрана` : `"${item.title}" removed`;
      if (restorableBackup) {
        const snapshot = restorableBackup;
        showToast(removedMsg, false, 6000, {
          label: ru ? "Вернуть прежний вид" : "Restore previous look",
          onClick: () => {
            // Пользовательские пресеты эквалайзера, сохранённые после
            // установки, не теряем — откатываем только вид и звук.
            const current = loadStoredEqualizer();
            restoreLocalSnapshot(
              { ...snapshot, equalizer: { ...snapshot.equalizer, customPresets: current.customPresets } },
              replaceConfigRef.current,
              true,
            );
            clearBackupSnapshot();
          },
        });
      } else {
        showToast(removedMsg);
      }
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setBusyItemId(null);
    }
  };

  const handleDelete = async (item: WorkshopItem) => {
    setBusyItemId(item.id);
    try {
      await api.workshopDelete(item.id);
      removeWorkshopCacheItem(item.id);
      setItems((prev) => prev.filter((it) => it.id !== item.id));
      setDetailItem(null);
      showToast(ru ? "Публикация удалена" : "Item deleted");
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setBusyItemId(null);
    }
  };

  const handleReport = async (item: WorkshopItem, reason: string) => {
    setBusyItemId(item.id);
    try {
      await api.workshopReport(item.id, reason);
      showToast(ru ? "Жалоба отправлена" : "Report submitted");
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setBusyItemId(null);
    }
  };

  const handleTogglePublish = () => {
    if (publishOpen) {
      setPublishOpen(false);
      setPublishInitialPresetId(null);
      return;
    }
    if (!isAuth) {
      showToast(
        ru ? "Войдите в аккаунт Vessel, чтобы публиковать работы в Мастерской" : "Sign in to Vessel to publish to Workshop",
        true,
      );
      return;
    }
    setPublishInitialPresetId(null);
    setPublishOpen(true);
  };

  const kindOptions: Array<{ id: KindFilter; label: string }> = [
    { id: "all", label: ru ? "Все" : "All" },
    { id: "preset", label: ru ? "Пресеты" : "Presets" },
    { id: "wallpaper", label: ru ? "Фоны" : "Wallpapers" },
    { id: "equalizer", label: ru ? "Эквалайзер" : "Equalizer" },
    ...(isAuth ? [{ id: "installed" as const, label: ru ? "Установленные" : "Installed" }] : []),
  ];

  const sortOptions: Array<{ id: WorkshopSort; label: string }> = [
    { id: "popular", label: ru ? "Популярные" : "Popular" },
    { id: "newest", label: ru ? "Новые" : "Newest" },
    { id: "downloads", label: ru ? "Скачиваемые" : "Most Downloaded" },
  ];

  const showInitialLoading = !hasLoadedOnce && isFetching && items.length === 0;

  return (
    <div className={`view workshop-page ${styles.page}`}>
      <header className={styles.header}>
        <h1 className={styles.title}>{ru ? "Мастерская" : "Workshop"}</h1>
        <div className={styles.topBar}>
          <div className={styles.searchWrap}>
            <span className={styles.searchIcon}>
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.1" strokeLinecap="round" strokeLinejoin="round">
                <circle cx="11" cy="11" r="7.5" />
                <line x1="16.8" y1="16.8" x2="21.5" y2="21.5" />
              </svg>
            </span>
            <input
              type="text"
              className={styles.searchInput}
              value={searchInput}
              placeholder={ru ? "Название, автор или #тег" : "Title, author or #tag"}
              onChange={(e) => {
                setSearchInput(e.target.value);
              }}
            />
            {searchInput && (
              <button
                type="button"
                className={styles.searchClear}
                onClick={() => setSearchInput("")}
                aria-label="Clear search"
              >
                <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round">
                  <line x1="6" y1="6" x2="18" y2="18" />
                  <line x1="18" y1="6" x2="6" y2="18" />
                </svg>
              </button>
            )}
          </div>

          <button type="button" className={styles.publishBtn} onClick={handleTogglePublish}>
            <span className={`${styles.publishBtnIcon} ${publishOpen ? styles.publishBtnIconOpen : ""}`}>
              <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round">
                <line x1="12" y1="5" x2="12" y2="19" />
                <line x1="5" y1="12" x2="19" y2="12" />
              </svg>
            </span>
            <span>{publishOpen ? (ru ? "Отмена" : "Cancel") : (ru ? "Опубликовать" : "Publish")}</span>
          </button>
        </div>
      </header>

      <div
        className={`${styles.publishCollapse} ${publishExpanded ? styles.publishCollapseOpen : ""}`}
        aria-hidden={!publishOpen}
      >
        <div className={styles.publishCollapseInner}>
          {publishMounted && (
            <WorkshopPublishPanel
              lang={lang}
              initialPresetId={publishInitialPresetId}
              onOpenCustomSettings={() => openSettingsTab(navigateTo, "custom")}
              onPublished={(created) => {
                workshopListCache.clear();
                setItems((prev) => {
                  if (kindFilter === "all" || kindFilter === created.kind) {
                    return [created, ...prev.filter((it) => it.id !== created.id)];
                  }
                  return prev;
                });
                setPublishOpen(false);
                setPublishInitialPresetId(null);
                showToast(ru ? `Опубликовано: ${created.title}` : `Published: ${created.title}`);
              }}
              showToast={showToast}
            />
          )}
        </div>
      </div>

      <section className={styles.filterCard}>
        <div className={styles.filterGroup}>
          <span className={styles.filterLabel}>{ru ? "Показать" : "Show"}</span>
          <div className={styles.pillRow}>
            {kindOptions.map((opt) => (
              <button
                key={opt.id}
                type="button"
                className={`${styles.pill} ${kindFilter === opt.id ? styles.pillActive : ""}`}
                onClick={() => setKindFilter(opt.id)}
              >
                {opt.label}
              </button>
            ))}
          </div>
        </div>

        <div
          className={`${styles.sortCollapse} ${styles.sortCollapseOpen}`}
        >
          <div className={styles.sortCollapseInner}>
            <div className={styles.filterGroup}>
              <span className={styles.filterLabel}>{ru ? "Сначала" : "Sort by"}</span>
              <div className={styles.pillRow}>
                {sortOptions.map((opt) => (
                  <button
                    key={opt.id}
                    type="button"
                    className={`${styles.pill} ${sort === opt.id ? styles.pillActive : ""}`}
                    onClick={() => setSort(opt.id)}
                  >
                    {opt.label}
                  </button>
                ))}
              </div>
            </div>
          </div>
        </div>
      </section>

      <div
        className={`${styles.previewCollapse} ${previewItem ? styles.previewCollapseOpen : ""}`}
        aria-hidden={!previewItem}
      >
        <div className={styles.previewCollapseInner}>
          {shownPreviewItem && (
            <div className={styles.previewBar}>
              <div className={styles.previewBarInfo}>
                <span className={styles.previewDot} />
                <span>
                  {ru ? `Примерка: ${shownPreviewItem.title}` : `Previewing: ${shownPreviewItem.title}`}
                </span>
              </div>
              <div className={styles.previewBarActions}>
                <button type="button" className={styles.btnSecondary} onClick={cancelPreview}>
                  {ru ? "Отмена" : "Cancel"}
                </button>
                <button
                  type="button"
                  className={styles.btnPrimary}
                  disabled={busyItemId === shownPreviewItem.id}
                  onClick={() => void handleInstall(shownPreviewItem)}
                >
                  {ru ? "Установить" : "Install"}
                </button>
              </div>
            </div>
          )}
        </div>
      </div>

      <div key={`${kindFilter}:${sort}`} className={styles.stageEnter}>
        {showInitialLoading ? (
          <div className={styles.emptyState}>
            <div className={styles.emptyTitle}>
              {ru ? "Загружаем Мастерскую..." : "Loading Workshop..."}
            </div>
          </div>
        ) : items.length === 0 ? (
          <div className={styles.emptyState}>
            <div className={styles.emptyTitle}>
              {debouncedQuery
                ? (ru ? "Ничего не найдено" : "Nothing found")
                : (ru ? "Пока здесь пусто" : "Nothing here yet")}
            </div>
            <p className={styles.emptyDesc}>
              {debouncedQuery
                ? (ru ? "Попробуйте другой запрос, имя автора или #тег." : "Try a different query, author or #tag.")
                : (ru ? "Станьте первым — поделитесь своим пресетом, фоном или настройкой эквалайзера!" : "Be the first to share your preset, wallpaper or equalizer!")}
            </p>
            {!debouncedQuery && !publishOpen && (
              <button type="button" className={styles.btnPrimary} onClick={handleTogglePublish} style={{ marginTop: 6 }}>
                + {ru ? "Опубликовать работу" : "Publish item"}
              </button>
            )}
          </div>
        ) : (
          <>
            <div className={`${styles.grid} ${isFetching ? styles.gridFetching : ""}`}>
              {items.map((item, idx) => {
                const isBusy = busyItemId === item.id;
                return (
                  <article
                    key={item.id}
                    className={`${styles.card} ${styles.cardEnter}`}
                    style={{ animationDelay: `${Math.min(idx, 8) * 18}ms` }}
                  >
                    <div className={styles.mediaBox} onClick={() => setDetailItem(item)}>
                      <WorkshopMediaPreview item={item} showKindBadge={kindFilter === "all"} lang={lang} />
                    </div>

                    <div className={styles.meta} onClick={() => setDetailItem(item)}>
                      <div className={styles.cardTitle} title={item.title}>{item.title}</div>
                      <div className={styles.cardSub}>
                        @{item.author_username}, {formatDownloadsCount(item.downloads_count, lang)}
                      </div>
                    </div>

                    <div className={styles.actions}>
                      {item.installed ? (
                        <>
                          <button
                            type="button"
                            className={styles.btnInstalled}
                            disabled={isBusy}
                            onClick={() => void handleInstall(item)}
                            title={ru ? "Применить повторно" : "Re-apply"}
                          >
                            {ru ? "Установлено" : "Installed"}
                          </button>
                          <button
                            type="button"
                            className={styles.btnSecondary}
                            disabled={isBusy}
                            onClick={() => void handleUninstall(item)}
                          >
                            {ru ? "Убрать" : "Remove"}
                          </button>
                        </>
                      ) : (
                        <>
                          <button
                            type="button"
                            className={styles.btnSecondary}
                            disabled={isBusy}
                            onClick={() => void handlePreview(item)}
                          >
                            {ru ? "Примерить" : "Preview"}
                          </button>
                          <button
                            type="button"
                            className={styles.btnPrimary}
                            disabled={isBusy}
                            onClick={() => void handleInstall(item)}
                          >
                            {ru ? "Установить" : "Install"}
                          </button>
                        </>
                      )}
                    </div>
                  </article>
                );
              })}
            </div>

            {hasMore && (
              <div className={styles.loadMoreWrap}>
                <button
                  type="button"
                  className={styles.btnSecondary}
                  disabled={loadingMore}
                  onClick={() => void fetchItems(items.length, true, true)}
                >
                  {loadingMore ? (ru ? "Загрузка..." : "Loading...") : (ru ? "Показать ещё" : "Load more")}
                </button>
              </div>
            )}
          </>
        )}
      </div>

      {detailItem && (
        <WorkshopDetailModal
          item={detailItem}
          lang={lang}
          busy={busyItemId === detailItem.id}
          onClose={() => setDetailItem(null)}
          onPreview={(it) => void handlePreview(it)}
          onInstall={(it) => void handleInstall(it)}
          onUninstall={(it) => void handleUninstall(it)}
          onDelete={(it) => void handleDelete(it)}
          onReport={(it, reason) => void handleReport(it, reason)}
          onTagClick={(tag) => setSearchInput(`#${tag}`)}
        />
      )}
    </div>
  );
}
