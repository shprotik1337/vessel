import { useEffect, useRef, useState } from "react";
import { useNavigation, useSession, useToastActions } from "../../../store";
import { usePaywall } from "../../../lib/usePaywall";
import { PaywallDiamond } from "../../../components/PaywallLock";
import {
  useCustomization,
  buildCursorDataUrl,
  deleteSavedCustomPreset,
  describePresetContents,
  loadSavedCustomPresets,
  persistSavedCustomPresets,
  renameSavedCustomPreset,
  sanitizeConfig,
  SAVED_PRESETS_EVENT,
  upsertSavedCustomPreset,
  WORKSHOP_PENDING_PUBLISH_PRESET_KEY,
  type ImageLibraryItem,
  type SavedCustomPreset,
} from "../../../customization";
import { TextInputModal } from "../../../components/Modal";
import * as api from "../../../api/commands";
import { resolveArtworkUrl } from "../../../lib/utils";
import { applyScaleAndFont } from "../../workshop/workshopApply";
import { THEME_LIBRARY } from "../../../themes/registry";
import { CustomActiveSlotsCard, fileBaseName } from "./custom/CustomActiveSlotsCard";
import { CustomContextMenu, type CustomContextMenuAnchor } from "./custom/CustomContextMenu";
import styles from "./CustomSection.module.css";

const IMAGE_EXTENSIONS = ["png", "jpg", "jpeg", "webp", "gif", "bmp"];

interface CustomSectionProps {
  scale: number;
  selectedFont: string;
  onScale: (val: number) => void;
  onFontSelect: (font: string) => void;
}

export function CustomSection({
  scale,
  selectedFont,
  onScale,
  onFontSelect,
}: CustomSectionProps) {
  const { lang } = useSession();
  const { showToast } = useToastActions();
  const paywall = usePaywall();
  const { navigateTo, closeSettings } = useNavigation();
  const ru = lang === "ru";
  const {
    config,
    savedConfig,
    savedTheme,
    updateThemeDirectly,
    setWallpaperData,
    setCustomTrackArt,
    replaceConfig,
    setThemeSkin,
    imageLibrary,
    addToImageLibrary,
    removeFromImageLibrary,
  } = useCustomization();

  const [savedPresets, setSavedPresets] = useState<SavedCustomPreset[]>(() => loadSavedCustomPresets());
  const [activePresetId, setActivePresetId] = useState<string | null>(null);
  const [urlModalOpen, setUrlModalOpen] = useState(false);
  const [savePresetModalOpen, setSavePresetModalOpen] = useState(false);
  const [renamePresetTarget, setRenamePresetTarget] = useState<SavedCustomPreset | null>(null);
  const [ctxMenu, setCtxMenu] = useState<CustomContextMenuAnchor | null>(null);
  const importInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const sync = () => setSavedPresets(loadSavedCustomPresets());
    window.addEventListener(SAVED_PRESETS_EVENT, sync);
    return () => window.removeEventListener(SAVED_PRESETS_EVENT, sync);
  }, []);

  const activeSkinName = savedTheme.skin
    ? (THEME_LIBRARY.find((theme) => theme.id === savedTheme.skin)?.name ?? savedTheme.skin)
    : null;
  // Тема перекрывает фон, обложку и курсор: сохраняем, но не обещаем, что это уже видно.
  const toastSaved = (message: string) =>
    showToast(
      activeSkinName
        ? ru
          ? `Сохранено. Появится после отключения темы «${activeSkinName}»`
          : `Saved. It will show after the theme "${activeSkinName}" is turned off`
        : message,
    );

  const applyAsCursor = async (url: string) => {
    try {
      const resolved = resolveArtworkUrl(url) || url;
      const cursorDataUrl = await buildCursorDataUrl(resolved);
      updateThemeDirectly({ customCursor: cursorDataUrl, customCursorSourceUrl: url });
      toastSaved(ru ? "Курсор установлен" : "Custom cursor set");
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const pickFileAndRegister = async (
    assignTo?: "wallpaper" | "artwork" | "cursor",
  ) => {
    try {
      const filePath = await api.pickFile(IMAGE_EXTENSIONS);
      if (!filePath) return;
      const savedUrl = await api.saveCustomWallpaper(filePath);
      const name = fileBaseName(filePath, "image");
      const kind = /\.gif$/i.test(name) ? ("gif" as const) : ("image" as const);
      addToImageLibrary({ url: savedUrl, name, kind });

      if (assignTo === "wallpaper") {
        updateThemeDirectly({ wallpaperData: savedUrl });
        toastSaved(ru ? "Фон установлен" : "Wallpaper set");
      } else if (assignTo === "artwork") {
        setCustomTrackArt(savedUrl);
        toastSaved(ru ? "Обложка трека установлена" : "Track artwork set");
      } else if (assignTo === "cursor") {
        await applyAsCursor(savedUrl);
      } else {
        showToast(ru ? "Файл добавлен в библиотеку" : "File added to library");
      }
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleImportByUrl = async (rawUrl: string) => {
    setUrlModalOpen(false);
    try {
      const saved = await api.saveCustomWallpaperFromUrl(rawUrl);
      addToImageLibrary({ url: saved.url, name: saved.name, kind: saved.kind });
      showToast(ru ? "Файл загружен в «Ваши файлы»" : "File downloaded to Your Files");
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleSaveCurrentPreset = (name: string) => {
    setSavePresetModalOpen(false);
    const cleanName = name.trim().slice(0, 64);
    if (!cleanName) return;

    const cloned = JSON.parse(JSON.stringify(savedConfig)) as typeof savedConfig;
    cloned.theme.skin = null;
    delete cloned.imageLibrary;

    const now = Date.now();
    const preset: SavedCustomPreset = {
      id: `preset_${now}_${Math.random().toString(36).slice(2, 7)}`,
      name: cleanName,
      createdAt: now,
      updatedAt: now,
      source: "local",
      previewUrl: cloned.theme.wallpaperData || cloned.theme.customTrackArt || null,
      config: sanitizeConfig(cloned),
      scale,
      font: selectedFont,
    };
    const next = upsertSavedCustomPreset(preset);
    setSavedPresets(next);
    setActivePresetId(preset.id);
    showToast(ru ? `Пресет «${cleanName}» сохранён` : `Preset "${cleanName}" saved`);
  };

  const handleApplySavedPreset = (preset: SavedCustomPreset) => {
    const merged = sanitizeConfig({
      ...preset.config,
      theme: {
        ...preset.config.theme,
        skin: null,
      },
      imageLibrary: config.imageLibrary,
    });
    // Снимок текущего оформления — чтобы применение в один клик можно было отменить.
    const prevConfig = sanitizeConfig(JSON.parse(JSON.stringify(savedConfig)));
    const prevScale = scale;
    const prevFont = selectedFont;
    const prevActiveId = activePresetId;
    replaceConfig(merged, true);
    onScale(preset.scale);
    onFontSelect(preset.font);
    applyScaleAndFont(preset.scale, preset.font, true);
    setActivePresetId(preset.id);
    showToast(
      ru ? `Пресет «${preset.name}» применён` : `Preset "${preset.name}" applied`,
      false,
      6000,
      {
        label: ru ? "Отменить" : "Undo",
        onClick: () => {
          replaceConfig(prevConfig, true);
          onScale(prevScale);
          onFontSelect(prevFont);
          applyScaleAndFont(prevScale, prevFont, true);
          setActivePresetId(prevActiveId);
        },
      },
    );
  };

  const handleDeleteSavedPreset = (target: SavedCustomPreset) => {
    const index = loadSavedCustomPresets().findIndex((p) => p.id === target.id);
    const wasActive = activePresetId === target.id;
    setSavedPresets(deleteSavedCustomPreset(target.id));
    if (wasActive) setActivePresetId(null);
    showToast(ru ? `Пресет «${target.name}» удалён` : `Preset "${target.name}" deleted`, false, 6000, {
      label: ru ? "Отменить" : "Undo",
      onClick: () => {
        const current = loadSavedCustomPresets().filter((p) => p.id !== target.id);
        const at = index < 0 ? 0 : Math.min(index, current.length);
        const next = [...current.slice(0, at), target, ...current.slice(at)];
        persistSavedCustomPresets(next);
        setSavedPresets(next);
        if (wasActive) setActivePresetId(target.id);
      },
    });
  };

  const handleExportPreset = (preset: SavedCustomPreset) => {
    const blob = new Blob(
      [
        JSON.stringify(
          {
            vesselPresetVersion: 1,
            name: preset.name,
            config: preset.config,
            scale: preset.scale,
            font: preset.font,
          },
          null,
          2,
        ),
      ],
      { type: "application/json" },
    );
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `${preset.name.replace(/[^a-zA-Z0-9а-яА-Я_-]+/g, "_") || "vessel_preset"}.json`;
    a.click();
    URL.revokeObjectURL(url);
  };

  const handleImportPresetFile = async (files: FileList | null) => {
    const file = files?.[0];
    if (!file) return;
    try {
      const text = await file.text();
      const parsed = JSON.parse(text);
      if (!parsed || typeof parsed !== "object" || !parsed.config) {
        throw new Error(ru ? "Некорректный файл пресета" : "Invalid preset JSON");
      }
      const now = Date.now();
      const name =
        typeof parsed.name === "string" && parsed.name.trim()
          ? parsed.name.trim().slice(0, 64)
          : file.name.replace(/\.json$/i, "").slice(0, 64) || "Imported preset";
      const safeCfg = sanitizeConfig(parsed.config);
      safeCfg.theme.skin = null;
      const preset: SavedCustomPreset = {
        id: `preset_${now}_${Math.random().toString(36).slice(2, 7)}`,
        name,
        createdAt: now,
        updatedAt: now,
        source: "local",
        previewUrl: safeCfg.theme.wallpaperData || safeCfg.theme.customTrackArt || null,
        config: safeCfg,
        scale: typeof parsed.scale === "number" && Number.isFinite(parsed.scale) ? parsed.scale : 100,
        font: typeof parsed.font === "string" && parsed.font.trim() ? parsed.font.trim() : "Inter",
      };
      setSavedPresets(upsertSavedCustomPreset(preset));
      showToast(ru ? `Импортирован пресет «${name}»` : `Imported "${name}"`);
    } catch (err) {
      showToast(String(err), true);
    } finally {
      if (importInputRef.current) importInputRef.current.value = "";
    }
  };

  const openPublishForPreset = (preset: SavedCustomPreset) => {
    try {
      sessionStorage.setItem(WORKSHOP_PENDING_PUBLISH_PRESET_KEY, preset.id);
    } catch {}
    closeSettings();
    navigateTo("workshop");
  };

  const getFileUsageBadge = (item: ImageLibraryItem): string | null => {
    const roles: string[] = [];
    if (savedTheme.wallpaperData === item.url) roles.push(ru ? "Фон" : "Wallpaper");
    if (savedTheme.customTrackArt === item.url) roles.push(ru ? "Обложка" : "Artwork");
    if (savedTheme.customCursorSourceUrl === item.url) roles.push(ru ? "Курсор" : "Cursor");
    if (roles.length === 0) return null;
    return `${ru ? "Стоит" : "Active"}: ${roles.join(", ")}`;
  };

  return (
    <div className={styles.wrap}>
      <div className="sett-page-header" style={{ marginBottom: 0 }}>
        <h1 className="sett-page-title">{ru ? "Кастом" : "Custom"}</h1>
        <p className="sett-page-sub">
          {ru
            ? "Фон, обложка трека, курсор, ваши файлы и сохранённые пресеты."
            : "Wallpaper, track artwork, cursor, your files and saved presets."}
        </p>
      </div>

      {activeSkinName && (
        <div className="sett-group-card" role="note">
          <div className="sett-row">
            <div className="sett-row-info">
              <div className="sett-row-title">
                {ru ? `Включена тема «${activeSkinName}»` : `Theme "${activeSkinName}" is on`}
              </div>
              <div className="sett-row-desc">
                {ru
                  ? "Фон, обложка и курсор из этого раздела видны только без неё."
                  : "Wallpaper, artwork and cursor from this section only show without it."}
              </div>
            </div>
            <button type="button" className="sett-btn-secondary" onClick={() => setThemeSkin(null)}>
              {ru ? "Отключить" : "Disable"}
            </button>
          </div>
        </div>
      )}

      <CustomActiveSlotsCard
        ru={ru}
        savedTheme={savedTheme}
        onPickSlot={(slot) => void pickFileAndRegister(slot)}
        onUpdateTheme={updateThemeDirectly}
        onClearWallpaper={() => {
          setWallpaperData(null);
          showToast(ru ? "Фон сброшен" : "Wallpaper cleared");
        }}
        onClearArtwork={() => {
          setCustomTrackArt(null);
          showToast(ru ? "Обложка сброшена" : "Track artwork reset");
        }}
        onClearCursor={() => {
          updateThemeDirectly({ customCursor: null, customCursorSourceUrl: null });
          showToast(ru ? "Курсор сброшен" : "Cursor reset");
        }}
      />

      {/* Ваши файлы */}
      <section>
        <div className={styles.sectionHead}>
          <span className={styles.sectionTitle}>{ru ? "Ваши файлы" : "Your Files"}</span>
          <div className={styles.headActions}>
            <button type="button" className={styles.headBtn} onClick={() => void pickFileAndRegister()}>
              <span>↑</span>
              <span>{ru ? "Файл" : "File"}</span>
            </button>
            <button type="button" className={styles.headBtn} onClick={() => setUrlModalOpen(true)}>
              <span>🔗</span>
              <span>{ru ? "Ссылка" : "Link"}</span>
            </button>
          </div>
        </div>

        {imageLibrary.length === 0 ? (
          <div className={styles.emptyCard}>
            {ru
              ? "Загрузите картинки или GIF — их можно быстро ставить на фон, обложку или курсор."
              : "Upload images or GIFs to quickly assign them as wallpaper, artwork or cursor."}
          </div>
        ) : (
          <div className={styles.grid3}>
            {imageLibrary.map((item) => {
              const resolved = resolveArtworkUrl(item.url) || item.url;
              const usage = getFileUsageBadge(item);
              const kindLabel = item.kind === "gif" ? "GIF" : (ru ? "Картинка" : "Image");
              return (
                <div
                  key={item.id}
                  className={`${styles.mediaCard} ${usage ? styles.mediaCardActive : ""}`}
                  onClick={(e) => setCtxMenu({ x: e.clientX, y: e.clientY, kind: "file", file: item })}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    setCtxMenu({ x: e.clientX, y: e.clientY, kind: "file", file: item });
                  }}
                >
                  <div className={styles.mediaThumbWrap}>
                    <img src={resolved} alt={item.name} className={styles.mediaThumb} loading="lazy" />
                  </div>
                  <div className={styles.mediaName} title={item.name}>{item.name}</div>
                  <div className={`${styles.mediaStatus} ${usage ? styles.mediaStatusActive : ""}`}>
                    {usage ?? kindLabel}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>

      {/* Пресеты */}
      <section>
        <div className={styles.sectionHead}>
          <span className={styles.sectionTitle}>
            {ru ? "Пресеты" : "Presets"}
            {paywall.enforced ? ` (${savedPresets.length}/${paywall.maxSavedPresets})` : ""}
          </span>
          <div className={styles.headActions}>
            <button
              type="button"
              className={styles.headBtn}
              onClick={() => {
                if (savedPresets.length >= paywall.maxSavedPresets) {
                  paywall.openPaywall(
                    `Больше ${paywall.maxSavedPresets} сохранённых пресетов`,
                    `More than ${paywall.maxSavedPresets} saved presets`,
                  );
                  return;
                }
                setSavePresetModalOpen(true);
              }}
            >
              {savedPresets.length >= paywall.maxSavedPresets ? (
                <PaywallDiamond size={12} />
              ) : (
                <span>+</span>
              )}
              <span>{ru ? "Сохранить" : "Save"}</span>
            </button>
            <button type="button" className={styles.headBtn} onClick={() => importInputRef.current?.click()}>
              <span>↓</span>
              <span>{ru ? "Импорт" : "Import"}</span>
            </button>
            <input
              ref={importInputRef}
              type="file"
              accept=".json,application/json"
              style={{ display: "none" }}
              onChange={(e) => void handleImportPresetFile(e.target.files)}
            />
          </div>
        </div>

        {savedPresets.length === 0 ? (
          <div className={styles.emptyCard}>
            {ru
              ? "Нажмите «+ Сохранить», чтобы сохранить текущее оформление (цвета, фон, обложку, курсор, сайдбар и плеер), или скачайте пресеты в Мастерской."
              : "Click '+ Save' to store your current setup (colors, wallpaper, artwork, cursor, sidebar & player), or install presets from Workshop."}
          </div>
        ) : (
          <div className={styles.grid3}>
            {savedPresets.map((preset) => {
              const previewUrl = resolveArtworkUrl(
                preset.previewUrl || preset.config.theme.wallpaperData || preset.config.theme.customTrackArt,
              );
              const isActive = activePresetId === preset.id;
              return (
                <div
                  key={preset.id}
                  className={`${styles.mediaCard} ${isActive ? styles.mediaCardActive : ""}`}
                  onClick={() => handleApplySavedPreset(preset)}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    setCtxMenu({ x: e.clientX, y: e.clientY, kind: "preset", preset });
                  }}
                >
                  <div className={styles.mediaThumbWrap}>
                    {previewUrl ? (
                      <img src={previewUrl} alt={preset.name} className={styles.mediaThumb} loading="lazy" />
                    ) : (
                      <div
                        className={styles.presetPaletteBg}
                        style={{
                          background: `linear-gradient(135deg, ${preset.config.theme.appBgColor}, ${preset.config.theme.cardBgColor})`,
                        }}
                      >
                        <span className={styles.presetSwatch} style={{ background: preset.config.theme.appBgColor }} />
                        <span className={styles.presetSwatch} style={{ background: preset.config.theme.accentColor }} />
                        <span className={styles.presetSwatch} style={{ background: preset.config.theme.textColor }} />
                      </div>
                    )}
                    <button
                      type="button"
                      className={styles.cardMoreBtn}
                      aria-label="Actions"
                      onClick={(e) => {
                        e.stopPropagation();
                        setCtxMenu({ x: e.clientX, y: e.clientY, kind: "preset", preset });
                      }}
                    >
                      ⋯
                    </button>
                  </div>
                  <div className={styles.mediaName} title={preset.name}>{preset.name}</div>
                  <div className={styles.mediaStatus}>{describePresetContents(preset, lang)}</div>
                </div>
              );
            })}
          </div>
        )}
      </section>

      <CustomContextMenu
        ru={ru}
        anchor={ctxMenu}
        onClose={() => setCtxMenu(null)}
        onSetWallpaper={(url) => {
          updateThemeDirectly({ wallpaperData: url });
          toastSaved(ru ? "Поставлено на фон" : "Set as wallpaper");
        }}
        onSetArtwork={(url) => {
          setCustomTrackArt(url);
          toastSaved(ru ? "Поставлено как обложка" : "Set as Track Artwork");
        }}
        onSetCursor={(url) => void applyAsCursor(url)}
        onRemoveFile={(target) => {
          if (savedTheme.wallpaperData === target.url) setWallpaperData(null);
          if (savedTheme.customTrackArt === target.url) setCustomTrackArt(null);
          if (savedTheme.customCursorSourceUrl === target.url) {
            updateThemeDirectly({ customCursor: null, customCursorSourceUrl: null });
          }
          if (savedTheme.customThumb === target.url) {
            updateThemeDirectly({ customThumb: null });
          }
          removeFromImageLibrary(target.id);
          showToast(ru ? "Файл удалён из списка" : "File removed");
        }}
        onApplyPreset={handleApplySavedPreset}
        onPublishPreset={openPublishForPreset}
        onRenamePreset={setRenamePresetTarget}
        onExportPreset={handleExportPreset}
        onDeletePreset={handleDeleteSavedPreset}
      />

      {urlModalOpen && (
        <TextInputModal
          lang={lang}
          title={ru ? "Добавить файл по ссылке" : "Add file from URL"}
          placeholder="https://example.com/image.webp"
          confirmText={ru ? "Загрузить" : "Download"}
          onSubmit={(val) => void handleImportByUrl(val)}
          onClose={() => setUrlModalOpen(false)}
        />
      )}

      {savePresetModalOpen && (
        <TextInputModal
          lang={lang}
          title={ru ? "Сохранить пресет" : "Save Preset"}
          placeholder={ru ? "Например: Зима или Ночной неон" : "e.g. Winter or Midnight Neon"}
          confirmText={ru ? "Сохранить" : "Save"}
          onSubmit={handleSaveCurrentPreset}
          onClose={() => setSavePresetModalOpen(false)}
        />
      )}

      {renamePresetTarget && (
        <TextInputModal
          lang={lang}
          title={ru ? "Переименовать пресет" : "Rename Preset"}
          initial={renamePresetTarget.name}
          placeholder={ru ? "Название пресета" : "Preset name"}
          confirmText={ru ? "Сохранить" : "Save"}
          onSubmit={(val) => {
            setSavedPresets(renameSavedCustomPreset(renamePresetTarget.id, val));
            setRenamePresetTarget(null);
          }}
          onClose={() => setRenamePresetTarget(null)}
        />
      )}
    </div>
  );
}
