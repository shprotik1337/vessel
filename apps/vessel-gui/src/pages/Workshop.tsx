import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  keepPreviousData,
  useInfiniteQuery,
  useQueryClient,
  type InfiniteData,
} from "@tanstack/react-query";
import { useEntryState, useNavigation, useSession, useToastActions } from "../store";
import { queryKeys } from "../lib/queryClient";
import { STORAGE_KEYS } from "../lib/storageKeys";
import { onAppEvent } from "../lib/appEvents";
import {
  useCustomization,
  removeSavedPresetByWorkshopId,
  upsertSavedCustomPreset,
  type CustomizationConfig,
} from "../customization";
import { notifySettingsDirty } from "../customization/useCustomizationSync";
import * as api from "../api/commands";
import type { WorkshopItem, WorkshopKind, WorkshopListResponse, WorkshopSort } from "../api/commands/workshop";
import { LoadError } from "../components/LoadError";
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

type WorkshopInfiniteData = InfiniteData<WorkshopListResponse, number>;

export function Workshop() {
  const { accountState, lang } = useSession();
  const { showToast } = useToastActions();
  const { navigateTo } = useNavigation();
  const queryClient = useQueryClient();
  const { savedConfig, replaceConfig } = useCustomization();
  const ru = lang === "ru";
  const isAuth = accountState?.kind === "authenticated";

  const [kindFilter, setKindFilter] = useEntryState<KindFilter>("kind", "all");
  const [sort, setSort] = useEntryState<WorkshopSort>("sort", "popular");
  const [searchInput, setSearchInput] = useState("");
  const [debouncedQuery, setDebouncedQuery] = useState("");
  const [busyItemIds, setBusyItemIds] = useState<Set<string>>(() => new Set());
  const addBusyItem = useCallback((id: string) => {
    setBusyItemIds((prev) => {
      if (prev.has(id)) return prev;
      const next = new Set(prev);
      next.add(id);
      return next;
    });
  }, []);
  const removeBusyItem = useCallback((id: string) => {
    setBusyItemIds((prev) => {
      if (!prev.has(id)) return prev;
      const next = new Set(prev);
      next.delete(id);
      return next;
    });
  }, []);

  const [publishOpen, setPublishOpen] = useState(false);
  const [publishMounted, setPublishMounted] = useState(false);
  const [publishExpanded, setPublishExpanded] = useState(false);
  const [publishInitialPresetId, setPublishInitialPresetId] = useState<string | null>(null);
  const [detailItem, setDetailItem] = useState<WorkshopItem | null>(null);

  const [previewItem, setPreviewItem] = useState<WorkshopItem | null>(null);
  const previewItemRef = useRef<WorkshopItem | null>(null);
  previewItemRef.current = previewItem;
  const lastPreviewItemRef = useRef<WorkshopItem | null>(null);
  if (previewItem) lastPreviewItemRef.current = previewItem;
  const shownPreviewItem = previewItem ?? lastPreviewItemRef.current;

  const previewBackupRef = useRef<WorkshopLocalSnapshot | null>(null);
  const mountedRef = useRef(true);
  const accountGenRef = useRef(0);
  const previewReqIdRef = useRef(0);
  // Превью отменено во время загрузки → его finally не снимет busy; освобождаем явно.
  const previewBusyIdRef = useRef<string | null>(null);
  const savedConfigRef = useRef(savedConfig);
  savedConfigRef.current = savedConfig;
  const replaceConfigRef = useRef(replaceConfig);
  replaceConfigRef.current = replaceConfig;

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
    const clearStalePreview = () => {
      previewReqIdRef.current += 1;
      previewBackupRef.current = null;
      const busyId = previewBusyIdRef.current;
      previewBusyIdRef.current = null;
      if (mountedRef.current) {
        setPreviewItem(null);
        if (busyId) removeBusyItem(busyId);
      }
    };
    const clearOnAccountChange = () => {
      accountGenRef.current += 1;
      clearStalePreview();
      try {
        localStorage.removeItem(STORAGE_KEYS.WORKSHOP_BACKUP);
        localStorage.removeItem(STORAGE_KEYS.WORKSHOP_INSTALLED);
      } catch {}
      if (mountedRef.current) setDetailItem(null);
    };
    const offCloud = onAppEvent("vessel:cloud-settings-synced", clearStalePreview);
    const offAcct = onAppEvent("vessel:account-changed", clearOnAccountChange);
    return () => {
      offCloud();
      offAcct();
    };
  }, [removeBusyItem]);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      previewReqIdRef.current += 1;
      if (previewBackupRef.current) {
        restoreLocalSnapshot(previewBackupRef.current, replaceConfigRef.current, false);
        previewBackupRef.current = null;
      }
    };
  }, []);

  const workshopQuery = useInfiniteQuery({
    queryKey: queryKeys.workshopList({
      kind: kindFilter,
      sort,
      q: debouncedQuery,
      isAuth,
    }),
    initialPageParam: 0,
    staleTime: CACHE_TTL_MS,
    placeholderData: keepPreviousData,
    queryFn: ({ pageParam }) =>
      api.workshopList({
        kind: kindFilter === "all" || kindFilter === "installed" ? "all" : kindFilter,
        sort,
        q: debouncedQuery || undefined,
        installed: kindFilter === "installed",
        limit: PAGE_SIZE,
        offset: pageParam,
      }),
    getNextPageParam: (lastPage, allPages) => {
      if (!lastPage.has_more) return undefined;
      return allPages.reduce((sum, page) => sum + page.items.length, 0);
    },
  });

  useEffect(() => {
    // Без данных сбой показывает сама страница; тост — только для догрузки.
    if (workshopQuery.isError && workshopQuery.error && workshopQuery.data) {
      showToast(String(workshopQuery.error), true);
    }
  }, [workshopQuery.isError, workshopQuery.error, workshopQuery.data, showToast]);

  const items = useMemo(
    () => workshopQuery.data?.pages.flatMap((page) => page.items) ?? [],
    [workshopQuery.data],
  );
  const hasMore = Boolean(workshopQuery.hasNextPage);
  const hasLoadedOnce = workshopQuery.data !== undefined;
  const isFetching = workshopQuery.isFetching && !workshopQuery.isFetchingNextPage;
  const loadingMore = workshopQuery.isFetchingNextPage;

  const patchWorkshopCaches = useCallback(
    (itemId: string, patch: Partial<WorkshopItem>, removeOnUninstall = true) => {
      queryClient.setQueriesData<WorkshopInfiniteData>(
        { queryKey: queryKeys.workshopAll() },
        (old) => {
          if (!old) return old;
          return {
            ...old,
            pages: old.pages.map((page) => ({
              ...page,
              items: page.items.map((it) => (it.id === itemId ? { ...it, ...patch } : it)),
            })),
          };
        },
      );
      if (removeOnUninstall && patch.installed === false) {
        queryClient.setQueriesData<WorkshopInfiniteData>(
          { queryKey: ["workshop", "installed"] },
          (old) => {
            if (!old) return old;
            return {
              ...old,
              pages: old.pages.map((page) => ({
                ...page,
                items: page.items.filter((it) => it.id !== itemId),
              })),
            };
          },
        );
      }
    },
    [queryClient],
  );

  const removeFromWorkshopCaches = useCallback(
    (itemId: string) => {
      queryClient.setQueriesData<WorkshopInfiniteData>(
        { queryKey: queryKeys.workshopAll() },
        (old) => {
          if (!old) return old;
          return {
            ...old,
            pages: old.pages.map((page) => ({
              ...page,
              items: page.items.filter((it) => it.id !== itemId),
            })),
          };
        },
      );
    },
    [queryClient],
  );

  const cancelPreview = useCallback(() => {
    previewReqIdRef.current += 1;
    if (previewBackupRef.current) {
      restoreLocalSnapshot(previewBackupRef.current, replaceConfig, false);
      previewBackupRef.current = null;
    }
    const busyId = previewBusyIdRef.current;
    previewBusyIdRef.current = null;
    if (busyId) removeBusyItem(busyId);
    setPreviewItem(null);
  }, [removeBusyItem, replaceConfig]);

  const handlePreview = async (item: WorkshopItem) => {
    const prevPreviewBusyId = previewBusyIdRef.current;
    const reqId = ++previewReqIdRef.current;
    previewBusyIdRef.current = item.id;
    if (prevPreviewBusyId && prevPreviewBusyId !== item.id) {
      removeBusyItem(prevPreviewBusyId);
    }
    addBusyItem(item.id);
    const wasFirstPreview = !previewBackupRef.current;
    try {
      const liveSaved = savedConfigRef.current;
      const baseConfig = previewBackupRef.current ? previewBackupRef.current.config : liveSaved;
      if (wasFirstPreview) {
        previewBackupRef.current = captureLocalSnapshot(liveSaved);
      } else if (previewBackupRef.current) {
        // При переключении на другое превью сбрасываем EQ предыдущей примерки к исходному снапшоту
        restoreLocalSnapshot(previewBackupRef.current, replaceConfigRef.current, false);
      }
      await applyWorkshopItem(item, baseConfig, replaceConfigRef.current, {
        preview: true,
        isCancelled: () => !mountedRef.current || previewReqIdRef.current !== reqId,
      });
      if (!mountedRef.current || previewReqIdRef.current !== reqId) {
        return;
      }
      setPreviewItem(item);
    } catch (err) {
      if (previewReqIdRef.current === reqId) {
        previewBackupRef.current = null;
        if (mountedRef.current) {
          setPreviewItem(null);
          showToast(String(err), true);
        }
      }
    } finally {
      if (mountedRef.current && previewReqIdRef.current === reqId) {
        if (previewBusyIdRef.current === item.id) previewBusyIdRef.current = null;
        removeBusyItem(item.id);
      }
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
    const startAccountGen = accountGenRef.current;
    const prevPreviewBusyId = previewBusyIdRef.current;
    previewReqIdRef.current += 1;
    previewBusyIdRef.current = null;
    if (prevPreviewBusyId && prevPreviewBusyId !== item.id) {
      removeBusyItem(prevPreviewBusyId);
    }
    addBusyItem(item.id);
    try {
      const liveSaved = savedConfigRef.current;
      const hadPreviewBackup = Boolean(previewBackupRef.current);
      const baseConfig = previewBackupRef.current ? previewBackupRef.current.config : liveSaved;
      const preInstallSnapshot = previewBackupRef.current ?? captureLocalSnapshot(baseConfig);
      const alreadyInstalled = Boolean(item.installed);

      // Сначала подтверждаем установку на сервере, чтобы при 503/403/404 не скачивать ассеты и не мутировать локальный конфиг.
      const res = await api.workshopInstall(item.id);
      if (accountGenRef.current !== startAccountGen) {
        return;
      }
      if (!mountedRef.current) {
        if (!alreadyInstalled) {
          void api.workshopUninstall(item.id).catch(() => {});
        }
        return;
      }

      let mutated = false;
      let meta;
      try {
        saveBackupIfMissing(baseConfig);
        meta = await applyWorkshopItem(item, baseConfig, replaceConfigRef.current, {
          preview: false,
          isCancelled: () => !mountedRef.current || accountGenRef.current !== startAccountGen,
          onBeforeMutate: () => {
            mutated = true;
          },
        });
      } catch (localErr) {
        if (accountGenRef.current !== startAccountGen) {
          return;
        }
        // Откатываем локальное состояние (с persist только если мутация уже началась),
        // сбрасываем баннер примерки и компенсируем серверный счётчик.
        if (mountedRef.current) {
          if (mutated) {
            restoreLocalSnapshot(preInstallSnapshot, replaceConfigRef.current, true);
          } else if (hadPreviewBackup && previewBackupRef.current) {
            restoreLocalSnapshot(previewBackupRef.current, replaceConfigRef.current, false);
          }
          previewBackupRef.current = null;
          setPreviewItem(null);
        }
        if (Object.keys(loadLocalInstalledMeta()).length === 0) {
          clearBackupSnapshot();
        }
        if (!alreadyInstalled) {
          void api.workshopUninstall(item.id).catch(() => {});
        }
        throw localErr;
      }
      if (accountGenRef.current !== startAccountGen) {
        return;
      }
      if (!mountedRef.current) {
        // `applyWorkshopItem` уже отменил запись при unmount; не перетираем возможные более поздние правки.
        if (Object.keys(loadLocalInstalledMeta()).length === 0) {
          clearBackupSnapshot();
        }
        if (!alreadyInstalled) {
          void api.workshopUninstall(item.id).catch(() => {});
        }
        return;
      }

      const localMap = loadLocalInstalledMeta();
      const existingPrevSnapshot = alreadyInstalled ? localMap[item.id]?.previousSnapshot : undefined;
      meta.previousSnapshot = existingPrevSnapshot ?? preInstallSnapshot;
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
      if (mountedRef.current) {
        setPreviewItem(null);
      }

      patchWorkshopCaches(item.id, {
        installed: res.installed,
        downloads_count: res.downloads_count,
      });
      void queryClient.invalidateQueries({ queryKey: ["workshop", "installed"] });

      if (mountedRef.current) {
        setDetailItem((prev) =>
          prev && prev.id === item.id
            ? { ...prev, installed: res.installed, downloads_count: res.downloads_count }
            : prev,
        );
        showToast(ru ? `Установлено: ${item.title}` : `Installed: ${item.title}`);
      }
    } catch (err) {
      if (mountedRef.current && accountGenRef.current === startAccountGen) {
        showToast(String(err), true);
      }
    } finally {
      if (mountedRef.current) {
        removeBusyItem(item.id);
      }
    }
  };

  const cleanupLocalItemState = async (
    item: WorkshopItem,
    restoredBaseConfig?: CustomizationConfig,
    isStale?: () => boolean,
    opts?: { deferVisualRollback?: boolean },
  ): Promise<WorkshopLocalSnapshot | null> => {
    const localMap = loadLocalInstalledMeta();
    const meta = localMap[item.id];
    delete localMap[item.id];
    saveLocalInstalledMeta(localMap);

    let liveConfig = restoredBaseConfig ?? savedConfigRef.current;
    if (previewBackupRef.current && meta) {
      const prevPreviewBusyId = previewBusyIdRef.current;
      previewReqIdRef.current += 1;
      previewBusyIdRef.current = null;
      if (prevPreviewBusyId && prevPreviewBusyId !== item.id && mountedRef.current) {
        removeBusyItem(prevPreviewBusyId);
      }
      liveConfig = restoreLocalSnapshot(previewBackupRef.current, replaceConfigRef.current, false);
      previewBackupRef.current = null;
      if (mountedRef.current) setPreviewItem(null);
    }

    if (meta?.eqPresetId) {
      removeWorkshopEqPreset(meta.eqPresetId, meta.previousSnapshot?.equalizer);
    }
    if (item.kind === "preset") {
      removeSavedPresetByWorkshopId(item.id);
    }

    let restorableBackup: WorkshopLocalSnapshot | null = null;
    if (item.kind === "preset" || item.kind === "wallpaper") {
      const rollbackTarget = meta?.previousSnapshot ?? loadBackupSnapshot();
      if (opts?.deferVisualRollback) {
        // Снимок «до первой установки» больше не восстанавливается молча при удалении:
        // он откатил бы ручные правки, сделанные после установки. Текущий вид остаётся,
        // а вернуть прежний можно из тоста.
        restorableBackup = rollbackTarget;
      } else {
        // 1. Сначала откатываем активный конфиг и фиксируем его в Rust, чтобы `referenced_names` освободил медиафайлы!
        const liveTheme = liveConfig.theme;
        const appliedTheme = meta?.appliedConfig?.theme;
        const currentMatchesItem =
          !appliedTheme
            ? false
            : item.kind === "wallpaper"
              ? liveTheme.wallpaperData === appliedTheme.wallpaperData && Boolean(appliedTheme.wallpaperData)
              : liveTheme.accentColor === appliedTheme.accentColor &&
                liveTheme.appBgColor === appliedTheme.appBgColor &&
                liveTheme.cardBgColor === appliedTheme.cardBgColor &&
                liveTheme.wallpaperData === appliedTheme.wallpaperData &&
                liveTheme.customTrackArt === appliedTheme.customTrackArt;
        if (currentMatchesItem && rollbackTarget) {
          const sanitizedRollback = restoreLocalSnapshot(
            rollbackTarget,
            replaceConfigRef.current,
            true,
            { skipSaveCustomizationIpc: true },
          );
          liveConfig = sanitizedRollback;
          await api.saveCustomization(sanitizedRollback).catch(() => {});
          if (isStale?.()) return null;
          notifySettingsDirty();
        }
      }
    }
    if (isStale?.()) return null;
    const savedBackupBeforeClear = loadBackupSnapshot();
    if (Object.keys(localMap).length === 0) {
      // Больше ничего не установлено — снимок в хранилище не нужен; при deferVisualRollback
      // он живёт только в замыкании действия тоста.
      clearBackupSnapshot();
    }

    // 2. Теперь удаляем с диска все неиспользуемые медиа этой работы (обои + extra_media),
    // не трогая файлы, которые всё ещё используются в текущем конфиге или откате.
    const candidateMediaIds = new Set<string>();
    if (meta?.wallpaperMediaId) candidateMediaIds.add(meta.wallpaperMediaId);
    for (const extraId of meta?.extraMediaIds ?? []) {
      candidateMediaIds.add(extraId);
    }
    const remainingUsedMedia = new Set<string>();
    const collectConfigMediaIds = (cfg: CustomizationConfig | null | undefined) => {
      if (!cfg) return;
      const serialized = JSON.stringify(cfg);
      for (const candidate of candidateMediaIds) {
        if (candidate && serialized.includes(candidate)) {
          remainingUsedMedia.add(candidate);
        }
      }
    };
    collectConfigMediaIds(liveConfig);
    for (const entry of Object.values(localMap)) {
      if (entry.wallpaperMediaId) remainingUsedMedia.add(entry.wallpaperMediaId);
      for (const extraId of entry.extraMediaIds ?? []) {
        remainingUsedMedia.add(extraId);
      }
      collectConfigMediaIds(entry.previousSnapshot?.config);
    }
    collectConfigMediaIds(savedBackupBeforeClear?.config);
    collectConfigMediaIds(restorableBackup?.config);
    for (const mediaId of candidateMediaIds) {
      if (!remainingUsedMedia.has(mediaId)) {
        void api.workshopRemoveLocalWallpaper(mediaId).catch(() => {});
      }
    }
    return restorableBackup;
  };

  const handleUninstall = async (item: WorkshopItem) => {
    if (!isAuth) return;
    const startAccountGen = accountGenRef.current;
    addBusyItem(item.id);
    try {
      const res = await api.workshopUninstall(item.id);
      if (accountGenRef.current !== startAccountGen) {
        return;
      }

      // Отменяем активную примерку только после успешного серверного uninstall,
      // чтобы сетевой/серверный сбой не сбрасывал текущую примерку пользователя.
      let restoredBaseConfig: CustomizationConfig | undefined;
      if (previewBackupRef.current) {
        const prevPreviewBusyId = previewBusyIdRef.current;
        previewReqIdRef.current += 1;
        previewBusyIdRef.current = null;
        if (prevPreviewBusyId && prevPreviewBusyId !== item.id && mountedRef.current) {
          removeBusyItem(prevPreviewBusyId);
        }
        restoredBaseConfig = restoreLocalSnapshot(previewBackupRef.current, replaceConfigRef.current, false);
        previewBackupRef.current = null;
        if (mountedRef.current) setPreviewItem(null);
      } else if (previewBusyIdRef.current) {
        const prevPreviewBusyId = previewBusyIdRef.current;
        previewReqIdRef.current += 1;
        previewBusyIdRef.current = null;
        if (prevPreviewBusyId !== item.id && mountedRef.current) {
          removeBusyItem(prevPreviewBusyId);
        }
      }

      const restorableBackup = await cleanupLocalItemState(
        item,
        restoredBaseConfig,
        () => accountGenRef.current !== startAccountGen,
        { deferVisualRollback: true },
      );
      if (accountGenRef.current !== startAccountGen) {
        return;
      }

      patchWorkshopCaches(item.id, {
        installed: res.installed,
        downloads_count: res.downloads_count,
      });

      if (mountedRef.current) {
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
              if (accountGenRef.current !== startAccountGen) return;
              // Пользовательские пресеты эквалайзера, сохранённые после
              // установки, не теряем — откатываем только вид и звук.
              const current = loadStoredEqualizer();
              restoreLocalSnapshot(
                { ...snapshot, equalizer: { ...snapshot.equalizer, customPresets: current.customPresets } },
                replaceConfigRef.current,
                true,
              );
              clearBackupSnapshot();
              notifySettingsDirty();
            },
          });
        } else {
          showToast(removedMsg);
        }
      }
    } catch (err) {
      if (mountedRef.current && accountGenRef.current === startAccountGen) {
        showToast(String(err), true);
      }
    } finally {
      if (mountedRef.current) {
        removeBusyItem(item.id);
      }
    }
  };

  const handleDelete = async (item: WorkshopItem) => {
    const startAccountGen = accountGenRef.current;
    addBusyItem(item.id);
    try {
      await api.workshopDelete(item.id);
      if (accountGenRef.current !== startAccountGen) {
        return;
      }
      let restoredBaseConfig: CustomizationConfig | undefined;
      if (
        previewBusyIdRef.current === item.id ||
        (previewItemRef.current?.id === item.id && previewBackupRef.current)
      ) {
        previewReqIdRef.current += 1;
        if (previewBusyIdRef.current === item.id) {
          previewBusyIdRef.current = null;
        }
        if (previewBackupRef.current) {
          restoredBaseConfig = restoreLocalSnapshot(previewBackupRef.current, replaceConfigRef.current, false);
          previewBackupRef.current = null;
        }
        if (mountedRef.current) setPreviewItem(null);
      }
      await cleanupLocalItemState(
        item,
        restoredBaseConfig,
        () => accountGenRef.current !== startAccountGen,
      );
      if (accountGenRef.current !== startAccountGen) {
        return;
      }
      removeFromWorkshopCaches(item.id);
      if (mountedRef.current) {
        setDetailItem((prev) => (prev?.id === item.id ? null : prev));
        showToast(ru ? "Публикация удалена" : "Item deleted");
      }
    } catch (err) {
      if (mountedRef.current && accountGenRef.current === startAccountGen) {
        showToast(String(err), true);
      }
    } finally {
      if (mountedRef.current) {
        removeBusyItem(item.id);
      }
    }
  };

  const handleReport = async (item: WorkshopItem, reason: string) => {
    const startAccountGen = accountGenRef.current;
    addBusyItem(item.id);
    try {
      await api.workshopReport(item.id, reason);
      if (mountedRef.current && accountGenRef.current === startAccountGen) {
        showToast(ru ? "Жалоба отправлена" : "Report submitted");
      }
    } catch (err) {
      if (mountedRef.current && accountGenRef.current === startAccountGen) {
        showToast(String(err), true);
      }
    } finally {
      if (mountedRef.current) {
        removeBusyItem(item.id);
      }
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
        <h1 className={`view-title ${styles.title}`}>{ru ? "Мастерская" : "Workshop"}</h1>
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
              className={`ws-search ${styles.searchInput}`}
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

          <button type="button" className={`ws-btn ${styles.publishBtn}`} onClick={handleTogglePublish}>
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
                void queryClient.invalidateQueries({ queryKey: queryKeys.workshopAll() });
                setPublishOpen(false);
                setPublishInitialPresetId(null);
                showToast(ru ? `Опубликовано: ${created.title}` : `Published: ${created.title}`);
              }}
              showToast={showToast}
            />
          )}
        </div>
      </div>

      <section className={`ws-panel ${styles.filterCard}`}>
        <div className={styles.filterGroup}>
          <span className={styles.filterLabel}>{ru ? "Показать" : "Show"}</span>
          <div className={styles.pillRow}>
            {kindOptions.map((opt) => (
              <button
                key={opt.id}
                type="button"
                className={`ws-pill ${styles.pill} ${kindFilter === opt.id ? `active ${styles.pillActive}` : ""}`}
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
                    className={`ws-pill ${styles.pill} ${sort === opt.id ? `active ${styles.pillActive}` : ""}`}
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
            <div className={`ws-panel ${styles.previewBar}`}>
              <div className={styles.previewBarInfo}>
                <span className={styles.previewDot} />
                <span>
                  {ru ? `Примерка: ${shownPreviewItem.title}` : `Previewing: ${shownPreviewItem.title}`}
                </span>
              </div>
              <div className={styles.previewBarActions}>
                <button
                  type="button"
                  className={`ws-btn ${styles.btnSecondary}`}
                  disabled={busyItemIds.size > 0}
                  onClick={cancelPreview}
                >
                  {ru ? "Отмена" : "Cancel"}
                </button>
                <button
                  type="button"
                  className={`ws-btn ws-primary ${styles.btnPrimary}`}
                  disabled={busyItemIds.has(shownPreviewItem.id)}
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
            <div className={`ws-heading ${styles.emptyTitle}`}>
              {ru ? "Загружаем Мастерскую..." : "Loading Workshop..."}
            </div>
          </div>
        ) : items.length === 0 && workshopQuery.isError ? (
          <LoadError lang={lang} onRetry={() => void workshopQuery.refetch()} />
        ) : items.length === 0 ? (
          <div className={styles.emptyState}>
            <div className={`ws-heading ${styles.emptyTitle}`}>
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
              <button type="button" className={`ws-btn ws-primary ${styles.btnPrimary}`} onClick={handleTogglePublish} style={{ marginTop: 6 }}>
                + {ru ? "Опубликовать работу" : "Publish item"}
              </button>
            )}
          </div>
        ) : (
          <>
            <div className={`${styles.grid} ${isFetching ? styles.gridFetching : ""}`}>
              {items.map((item, idx) => {
                const isBusy = busyItemIds.has(item.id);
                return (
                  <article
                    key={item.id}
                    className={`${styles.card} ${styles.cardEnter}`}
                    style={{ animationDelay: `${Math.min(idx, 8) * 18}ms` }}
                  >
                    <div className={`ws-media ${styles.mediaBox}`} onClick={() => setDetailItem(item)}>
                      <WorkshopMediaPreview item={item} showKindBadge={kindFilter === "all"} lang={lang} />
                    </div>

                    <div className={`ws-meta ${styles.meta}`} onClick={() => setDetailItem(item)}>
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
                            className={`ws-btn ws-done ${styles.btnInstalled}`}
                            disabled={isBusy}
                            onClick={() => void handleInstall(item)}
                            title={ru ? "Применить повторно" : "Re-apply"}
                          >
                            {ru ? "Установлено" : "Installed"}
                          </button>
                          <button
                            type="button"
                            className={`ws-btn ${styles.btnSecondary}`}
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
                            className={`ws-btn ${styles.btnSecondary}`}
                            disabled={isBusy}
                            onClick={() => void handlePreview(item)}
                          >
                            {ru ? "Примерить" : "Preview"}
                          </button>
                          <button
                            type="button"
                            className={`ws-btn ws-primary ${styles.btnPrimary}`}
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
                  className={`ws-btn ${styles.btnSecondary}`}
                  disabled={loadingMore}
                  onClick={() => void workshopQuery.fetchNextPage()}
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
          busy={busyItemIds.has(detailItem.id)}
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
