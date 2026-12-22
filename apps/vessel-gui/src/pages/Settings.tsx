import { useEffect, useMemo, useRef, useState } from "react";
import { useSession, useToastActions } from "../store";
import { useCustomization } from "../customization";
import { ConfirmModal, PathModal } from "../components/Modal";
import { getHotkeyState, resetHotkeys } from "../hotkeys/store";
import * as api from "../api/commands";
import { applyUserFont } from "../lib/utils";
import { STORAGE_KEYS } from "../lib/storageKeys";
import { vesselQueryClient } from "../lib/queryClient";
import { flatEqBands, saveStoredEqualizer, type EqualizerStoredState } from "../components/player/equalizerData";
import { syncEqualizer } from "../components/player/equalizerSync";
import { notifySettingsDirty } from "../customization/useCustomizationSync";

import {
  LAST_SETTINGS_TAB_KEY,
  SETTINGS_NAV_ITEMS,
  type SettingsTab,
  type ConfirmTarget,
  type DirTarget,
} from "./settings/types";
import { SettingsNav } from "./settings/components/SettingsNav";
import {
  UsersSection,
  TasteSection,
  StatsSection,
  PlaybackSection,
  HotkeysSection,
  AppearanceSection,
  StorageSection,
  PlayerSection,
  TabsSection,
  CustomSection,
  ServicesSection,
  DiscordSection,
  AboutSection,
} from "./settings/sections";

export function Settings({ onClose }: { onClose?: () => void } = {}) {
  const { accountState, lang } = useSession();
  const { showToast } = useToastActions();
  const { resetToDefaults } = useCustomization();

  const [isClosing, setIsClosing] = useState(false);
  const [activeTab, setActiveTab] = useState<SettingsTab>(() => {
    try {
      const saved = localStorage.getItem(LAST_SETTINGS_TAB_KEY);
      if (
        saved &&
        (saved === "account" || SETTINGS_NAV_ITEMS.some((item) => item.id === saved))
      ) {
        return saved as SettingsTab;
      }
    } catch {}
    return "playback";
  });

  useEffect(() => {
    try {
      localStorage.setItem(LAST_SETTINGS_TAB_KEY, activeTab);
    } catch {}
  }, [activeTab]);
  const [searchQuery, setSearchQuery] = useState("");
  const [profilePreview, setProfilePreview] = useState<{
    displayName: string;
    username: string;
    avatarUrl: string;
  } | null>(null);

  const [scale, setScale] = useState(() => {
    const saved = localStorage.getItem(STORAGE_KEYS.SCALE) || localStorage.getItem(STORAGE_KEYS.SCALE_WINDOWED);
    return saved ? Number(saved) : 100;
  });
  const [selectedFont, setSelectedFont] = useState(() => localStorage.getItem(STORAGE_KEYS.FONT) || "Inter");

  const [downloadDir, setDownloadDir] = useState("");
  const [cacheDir, setCacheDir] = useState("");

  const [confirm, setConfirm] = useState<ConfirmTarget>(null);
  const [dirModal, setDirModal] = useState<DirTarget>(null);

  const isClosingRef = useRef(false);
  const closeTimerRef = useRef<number | null>(null);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  const triggerClose = () => {
    if (isClosingRef.current) return;
    isClosingRef.current = true;
    setIsClosing(true);
    closeTimerRef.current = window.setTimeout(() => {
      closeTimerRef.current = null;
      onCloseRef.current?.();
    }, 180);
  };

  useEffect(() => {
    return () => {
      if (closeTimerRef.current !== null) {
        window.clearTimeout(closeTimerRef.current);
        closeTimerRef.current = null;
      }
    };
  }, []);

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !getHotkeyState().recording) {
        if (document.querySelector(".ov.vessel-dialog-ov.show, .mini-ctx-menu")) return;
        triggerClose();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, []);

  useEffect(() => {
    void (async () => {
      try {
        const [dDir, cDir] = await Promise.all([
          api.getDownloadDir().catch(() => ""),
          api.getCacheDir().catch(() => ""),
        ]);
        setDownloadDir(dDir);
        setCacheDir(cDir);
      } catch (e) {
        console.error("Failed to load directories:", e);
      }
    })();
  }, []);

  // Load user profile preview for sidebar dock on modal open
  useEffect(() => {
    if (accountState?.kind !== "authenticated") {
      setProfilePreview(null);
      return;
    }
    let mounted = true;
    void api
      .authGetProfile()
      .then((p) => {
        if (!mounted) return;
        setProfilePreview({
          displayName: p.display_name || p.username,
          username: p.username,
          avatarUrl: p.avatar_url || "",
        });
      })
      .catch(() => {});
    return () => {
      mounted = false;
    };
  }, [accountState]);

  // When searching, auto-select first matching tab if current tab isn't in filtered results
  const matchingTabIds = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    if (!q) return null;
    return SETTINGS_NAV_ITEMS.filter(
      (item) =>
        item.labelRu.toLowerCase().includes(q) ||
        item.labelEn.toLowerCase().includes(q) ||
        item.keywords.some((kw) => kw.includes(q)),
    ).map((i) => i.id);
  }, [searchQuery]);

  useEffect(() => {
    if (!matchingTabIds || matchingTabIds.length === 0) return;
    if (!matchingTabIds.includes(activeTab)) {
      setActiveTab(matchingTabIds[0]);
    }
  }, [matchingTabIds, activeTab]);

  const handleScale = (val: number) => {
    setScale(val);
    localStorage.setItem(STORAGE_KEYS.SCALE, String(val));
    localStorage.removeItem(STORAGE_KEYS.SCALE_FULLSCREEN);
    localStorage.removeItem(STORAGE_KEYS.SCALE_WINDOWED);
    void api.windowSetZoom(val / 100).catch(() => {});
    document.documentElement.style.removeProperty("zoom");
    document.documentElement.style.fontSize = "";
  };

  const handleFontSelect = (font: string) => {
    setSelectedFont(font);
    localStorage.setItem(STORAGE_KEYS.FONT, font);
    applyUserFont(font);
    notifySettingsDirty();
  };

  const changeDownloadDir = async (value: string) => {
    const next = value.trim();
    try {
      await api.setDownloadDir(next || null);
      setDownloadDir(next);
      setDirModal(null);
      showToast(next ? `Папка загрузок: ${next}` : "Сброшено по умолчанию");
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const changeCacheDir = async (value: string) => {
    const next = value.trim();
    try {
      await api.setCacheDir(next || null);
      setCacheDir(next);
      setDirModal(null);
      showToast(next ? `Папка кэша: ${next}` : "Сброшено по умолчанию");
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const handleConfirmAction = async () => {
    const clearFrontendResetState = (purgeAllData: boolean) => {
      resetToDefaults({ clearUserPresets: true });
      resetHotkeys();
      try {
        const defaultEq: EqualizerStoredState = {
          enabled: false,
          bands: flatEqBands(),
          customPresets: [],
          preampDb: 0,
          speedMode: "default",
          playbackRate: 1.0,
        };
        saveStoredEqualizer(defaultEq);
        syncEqualizer(defaultEq.enabled, defaultEq.bands);
        void api.setAudioPreamp(defaultEq.preampDb).catch(() => {});
        void api.setPlaybackSpeed(defaultEq.playbackRate).catch(() => {});
      } catch {}
      try {
        localStorage.setItem(STORAGE_KEYS.AUTO_CACHE, "true");
        localStorage.removeItem(STORAGE_KEYS.SCALE);
        localStorage.removeItem(STORAGE_KEYS.SCALE_FULLSCREEN);
        localStorage.removeItem(STORAGE_KEYS.SCALE_WINDOWED);
        localStorage.removeItem(STORAGE_KEYS.FONT);
        localStorage.removeItem(STORAGE_KEYS.SAVED_CUSTOM_PRESETS);
        localStorage.removeItem(STORAGE_KEYS.CROSSFADE_ENABLED);
        localStorage.removeItem(STORAGE_KEYS.CROSSFADE_SEC);
        localStorage.removeItem(STORAGE_KEYS.AUDIO_AGC);
        localStorage.removeItem(STORAGE_KEYS.AUTO_SIMILAR);
        localStorage.removeItem(STORAGE_KEYS.AUTOPLAY_LAST);
        if (purgeAllData) {
          localStorage.removeItem(STORAGE_KEYS.WORKSHOP_INSTALLED);
          localStorage.removeItem(STORAGE_KEYS.WORKSHOP_BACKUP);
          localStorage.removeItem(STORAGE_KEYS.WAVE_CACHE);
          localStorage.removeItem(STORAGE_KEYS.HOME_RECS);
          localStorage.removeItem(STORAGE_KEYS.HOME_EXPLORE);
        }
      } catch {}
      if (purgeAllData) {
        vesselQueryClient.clear();
      }
      setScale(100);
      void api.windowSetZoom(1.0).catch(() => {});
      document.documentElement.style.removeProperty("zoom");
      document.documentElement.style.fontSize = "";
      document.documentElement.style.setProperty("--ui-scale", "1");
      setSelectedFont("Inter");
      applyUserFont("Inter");
      notifySettingsDirty();
    };

    try {
      if (confirm === "settings") {
        await api.resetSettings();
        clearFrontendResetState(false);
        showToast(lang === "ru" ? "Настройки и интерфейс сброшены к значениям по умолчанию" : "Settings reset to defaults");
      } else {
        await api.resetData();
        clearFrontendResetState(true);
        showToast(lang === "ru" ? "Все данные и настройки очищены" : "All data and settings purged");
      }
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setConfirm(null);
    }
  };

  return (
    <div
      className={`settings-modal-backdrop ${isClosing ? "closing" : ""}`}
      onClick={(e) => {
        if (e.target === e.currentTarget) {
          triggerClose();
        }
      }}
    >
      <div className={`settings-modal-window ${isClosing ? "closing" : ""}`} role="dialog" aria-modal="true">
        {/* LEFT SIDEBAR NAVIGATION */}
        <SettingsNav
          activeTab={activeTab}
          setActiveTab={setActiveTab}
          searchQuery={searchQuery}
          setSearchQuery={setSearchQuery}
          profilePreview={profilePreview}
          onClose={onClose}
        />

        {/* RIGHT CONTENT AREA */}
        <div className="sett-main-pane">
          <button
            type="button"
            className="settings-modal-close sett-floating-close"
            onClick={triggerClose}
            aria-label={lang === "ru" ? "Закрыть" : "Close"}
          >
            ✕
          </button>

          <div className="sett-modal-body">
            <div key={activeTab} className="sett-tab-page">
              {activeTab === "playback" && <PlaybackSection />}
              {activeTab === "hotkeys" && <HotkeysSection />}
              {activeTab === "appearance" && (
                <AppearanceSection
                  scale={scale}
                  onScale={handleScale}
                  selectedFont={selectedFont}
                  onFontSelect={handleFontSelect}
                />
              )}
              {activeTab === "player" && <PlayerSection />}
              {activeTab === "tabs" && <TabsSection />}
              {activeTab === "custom" && (
                <CustomSection
                  scale={scale}
                  selectedFont={selectedFont}
                  onScale={handleScale}
                  onFontSelect={handleFontSelect}
                />
              )}
              {activeTab.startsWith("service_") && <ServicesSection activeTab={activeTab} />}
              {activeTab === "discord" && <DiscordSection />}
              {activeTab === "storage" && (
                <StorageSection
                  downloadDir={downloadDir}
                  cacheDir={cacheDir}
                  onOpenDirModal={setDirModal}
                />
              )}
              {activeTab === "about" && <AboutSection onResetApp={setConfirm} />}
              {activeTab === "account" && (
                <UsersSection
                  onClose={onClose}
                  onProfileLoadedOrSaved={setProfilePreview}
                />
              )}
              {activeTab === "account_taste" && <TasteSection />}
              {activeTab === "account_stats" && <StatsSection onClose={onClose} />}
            </div>
          </div>
        </div>
      </div>

      {/* MODALS */}
      {confirm && (
        <ConfirmModal
          lang={lang}
          title={lang === "ru" ? "Подтверждение" : "Confirmation"}
          text={
            confirm === "settings"
              ? (lang === "ru" ? "Сбросить настройки к значениям по умолчанию?" : "Reset settings to defaults?")
              : (lang === "ru" ? "Стереть все сохранённые данные приложения?" : "Purge all saved application data?")
          }
          confirmText={lang === "ru" ? "Подтвердить" : "Confirm"}
          onConfirm={handleConfirmAction}
          onClose={() => setConfirm(null)}
        />
      )}

      {dirModal && (
        <PathModal
          lang={lang}
          title={
            dirModal === "download"
              ? (lang === "ru" ? "Папка загрузок" : "Downloads Directory")
              : (lang === "ru" ? "Папка кэша" : "Cache Directory")
          }
          initial={dirModal === "download" ? downloadDir : cacheDir}
          browseMode="folder"
          confirmText={lang === "ru" ? "Сохранить" : "Save"}
          onSubmit={(val: string) => {
            if (dirModal === "download") void changeDownloadDir(val);
            else void changeCacheDir(val);
          }}
          onClose={() => setDirModal(null)}
        />
      )}
    </div>
  );
}
