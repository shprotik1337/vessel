import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useApp } from "../../../store";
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
import { IconBackground, IconDisc } from "../../../components/Icons";
import { TextInputModal } from "../../../components/Modal";
import * as api from "../../../api/commands";
import { resolveArtworkUrl } from "../../../lib/utils";
import { applyScaleAndFont } from "../../workshop/workshopApply";
import styles from "./CustomSection.module.css";

const IMAGE_EXTENSIONS = ["png", "jpg", "jpeg", "webp", "gif", "bmp"];

interface CustomSectionProps {
  scale: number;
  selectedFont: string;
  onScale: (val: number) => void;
  onFontSelect: (font: string) => void;
}

interface ContextMenuAnchor {
  x: number;
  y: number;
  kind: "file" | "preset";
  file?: ImageLibraryItem;
  preset?: SavedCustomPreset;
}

function IconPlus() {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.1" strokeLinecap="round">
      <line x1="12" y1="5" x2="12" y2="19" />
      <line x1="5" y1="12" x2="19" y2="12" />
    </svg>
  );
}

function IconCloseX() {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.1" strokeLinecap="round">
      <line x1="6" y1="6" x2="18" y2="18" />
      <line x1="18" y1="6" x2="6" y2="18" />
    </svg>
  );
}

function fileBaseName(pathOrUrl: string | null | undefined, fallback: string): string {
  if (!pathOrUrl) return fallback;
  try {
    const u = new URL(pathOrUrl);
    const f = u.searchParams.get("file");
    if (f) {
      const parts = f.split(/[/\\]/);
      return parts[parts.length - 1] || fallback;
    }
  } catch {}
  const parts = pathOrUrl.split(/[/\\]/);
  return parts[parts.length - 1] || fallback;
}

export function CustomSection({
  scale,
  selectedFont,
  onScale,
  onFontSelect,
}: CustomSectionProps) {
  const { lang, showToast, navigateTo, closeSettings } = useApp();
  const ru = lang === "ru";
  const {
    config,
    savedConfig,
    savedTheme,
    updateThemeDirectly,
    setWallpaperData,
    setCustomTrackArt,
    replaceConfig,
    imageLibrary,
    addToImageLibrary,
    removeFromImageLibrary,
  } = useCustomization();

  const [savedPresets, setSavedPresets] = useState<SavedCustomPreset[]>(() => loadSavedCustomPresets());
  const [activePresetId, setActivePresetId] = useState<string | null>(null);
  const [urlModalOpen, setUrlModalOpen] = useState(false);
  const [savePresetModalOpen, setSavePresetModalOpen] = useState(false);
  const [renamePresetTarget, setRenamePresetTarget] = useState<SavedCustomPreset | null>(null);
  const [ctxMenu, setCtxMenu] = useState<ContextMenuAnchor | null>(null);
  const [ctxPos, setCtxPos] = useState<{ left: number; top: number }>({ left: 0, top: 0 });
  const ctxMenuRef = useRef<HTMLDivElement>(null);
  const importInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const sync = () => setSavedPresets(loadSavedCustomPresets());
    window.addEventListener(SAVED_PRESETS_EVENT, sync);
    return () => window.removeEventListener(SAVED_PRESETS_EVENT, sync);
  }, []);

  useLayoutEffect(() => {
    if (!ctxMenu || !ctxMenuRef.current) return;
    const rect = ctxMenuRef.current.getBoundingClientRect();
    const pad = 12;
    const left = Math.max(pad, Math.min(ctxMenu.x, window.innerWidth - rect.width - pad));
    const top =
      ctxMenu.y + rect.height + pad > window.innerHeight
        ? Math.max(pad, ctxMenu.y - rect.height)
        : Math.max(pad, ctxMenu.y);
    setCtxPos({ left, top });
  }, [ctxMenu]);

  useEffect(() => {
    if (!ctxMenu) return;
    const close = () => setCtxMenu(null);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        close();
      }
    };
    const onMouseDown = (e: MouseEvent) => {
      if (ctxMenuRef.current && !ctxMenuRef.current.contains(e.target as Node)) {
        close();
      }
    };
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("mousedown", onMouseDown, true);
    window.addEventListener("resize", close);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("mousedown", onMouseDown, true);
      window.removeEventListener("resize", close);
    };
  }, [ctxMenu]);

  const applyAsCursor = async (url: string) => {
    try {
      const resolved = resolveArtworkUrl(url) || url;
      const cursorDataUrl = await buildCursorDataUrl(resolved);
      updateThemeDirectly({ customCursor: cursorDataUrl, customCursorSourceUrl: url });
      showToast(ru ? "Курсор установлен" : "Custom cursor set");
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const applyAsThumb = (url: string) => {
    updateThemeDirectly({ customThumb: url });
    showToast(ru ? "Ползунок установлен" : "Custom slider thumb set");
  };

  const pickFileAndRegister = async (
    assignTo?: "wallpaper" | "artwork" | "cursor" | "thumb",
  ) => {
    try {
      const filePath = await api.pickFile(IMAGE_EXTENSIONS);
      if (!filePath) return;
      const savedUrl = await api.saveCustomWallpaper(filePath);
      const name = fileBaseName(filePath, "image");
      const kind = /\.gif$/i.test(name) ? ("gif" as const) : ("image" as const);
      addToImageLibrary({ url: savedUrl, name, kind });

      if (assignTo === "wallpaper") {
        updateThemeDirectly({ skin: null, wallpaperData: savedUrl });
        showToast(ru ? "Фон установлен" : "Wallpaper set");
      } else if (assignTo === "artwork") {
        setCustomTrackArt(savedUrl);
        showToast(ru ? "Обложка трека установлена" : "Track artwork set");
      } else if (assignTo === "cursor") {
        await applyAsCursor(savedUrl);
      } else if (assignTo === "thumb") {
        applyAsThumb(savedUrl);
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
    if (savedTheme.customThumb === item.url) roles.push(ru ? "Ползунок" : "Slider");
    if (roles.length === 0) return null;
    return `${ru ? "Стоит" : "Active"}: ${roles.join(", ")}`;
  };

  const wallpaperUrl = resolveArtworkUrl(savedTheme.wallpaperData);
  const customArtUrl = resolveArtworkUrl(savedTheme.customTrackArt);
  const cursorPreviewUrl = resolveArtworkUrl(savedTheme.customCursorSourceUrl) || savedTheme.customCursor || undefined;
  const thumbPreviewUrl = resolveArtworkUrl(savedTheme.customThumb);
  const artMode = savedTheme.customTrackArtMode === "missing_only" ? "missing_only" : "always";

  return (
    <div className={styles.wrap}>
      <div className="sett-page-header" style={{ marginBottom: 0 }}>
        <h1 className="sett-page-title">{ru ? "Кастом" : "Custom"}</h1>
        <p className="sett-page-sub">
          {ru
            ? "Фон, обложка трека, курсор, ползунок, ваши файлы и сохранённые пресеты."
            : "Wallpaper, track artwork, cursor, slider thumb, your files and saved presets."}
        </p>
      </div>

      {/* Активные слоты */}
      <div className={styles.slotsCard}>
        {/* Фон + Размытие / Затемнение */}
        <div className={styles.slotRow}>
          <div
            className={styles.slotThumb}
            onClick={() => void pickFileAndRegister("wallpaper")}
            title={ru ? "Выбрать фон" : "Choose wallpaper"}
          >
            {wallpaperUrl ? <img src={wallpaperUrl} alt="" /> : <IconBackground size={20} />}
          </div>
          <div className={styles.slotBody}>
            {wallpaperUrl ? (
              <div className={styles.inlineSliders}>
                <div className={styles.inlineSlider}>
                  <div className={styles.inlineSliderFill} style={{ width: `${(savedTheme.wallpaperBlur / 40) * 100}%` }} />
                  <span className={styles.inlineSliderLabel}>{ru ? "Размытие" : "Blur"}</span>
                  <span className={styles.inlineSliderVal}>{savedTheme.wallpaperBlur}px</span>
                  <input
                    type="range"
                    min={0}
                    max={40}
                    value={savedTheme.wallpaperBlur}
                    className={styles.inlineRange}
                    onChange={(e) => updateThemeDirectly({ wallpaperBlur: Number(e.target.value) })}
                  />
                </div>
                <div className={styles.inlineSlider}>
                  <div className={styles.inlineSliderFill} style={{ width: `${(savedTheme.wallpaperDim / 90) * 100}%` }} />
                  <span className={styles.inlineSliderLabel}>{ru ? "Затемнение" : "Dim"}</span>
                  <span className={styles.inlineSliderVal}>{savedTheme.wallpaperDim}%</span>
                  <input
                    type="range"
                    min={0}
                    max={90}
                    value={savedTheme.wallpaperDim}
                    className={styles.inlineRange}
                    onChange={(e) => updateThemeDirectly({ wallpaperDim: Number(e.target.value) })}
                  />
                </div>
              </div>
            ) : (
              <>
                <div className={styles.slotTitle}>{ru ? "Фон приложения" : "App Wallpaper"}</div>
                <div className={styles.slotSub}>
                  {ru ? "Картинка или GIF на задний план" : "Image or GIF background"}
                </div>
              </>
            )}
          </div>
          <button
            type="button"
            className={styles.slotActionBtn}
            onClick={() => {
              if (wallpaperUrl) {
                setWallpaperData(null);
                showToast(ru ? "Фон сброшен" : "Wallpaper cleared");
              } else {
                void pickFileAndRegister("wallpaper");
              }
            }}
            title={wallpaperUrl ? (ru ? "Убрать фон" : "Clear wallpaper") : (ru ? "Выбрать файл" : "Choose file")}
          >
            {wallpaperUrl ? <IconCloseX /> : <IconPlus />}
          </button>
        </div>

        {/* Обложка трека + Режим */}
        <div className={styles.slotRow} style={{ alignItems: customArtUrl ? "flex-start" : "center" }}>
          <div
            className={styles.slotThumb}
            onClick={() => void pickFileAndRegister("artwork")}
            title={ru ? "Выбрать обложку" : "Choose artwork"}
          >
            {customArtUrl ? <img src={customArtUrl} alt="" /> : <IconDisc size={20} />}
          </div>
          <div className={styles.slotBody}>
            <div className={styles.slotTitle}>{ru ? "Обложка" : "Track Artwork"}</div>
            <div className={styles.slotSub}>
              {customArtUrl
                ? fileBaseName(savedTheme.customTrackArt, ru ? "Пользовательская обложка" : "Custom artwork")
                : (ru ? "Заменить обложку трека в плеере" : "Replace track artwork in player")}
            </div>
            {customArtUrl && (
              <div className={styles.modeBlock}>
                <div className={styles.slotSub}>
                  {ru ? "Ставить на все треки или только без обложки" : "Apply to all tracks or missing artwork only"}
                </div>
                <div className={styles.modePills}>
                  <button
                    type="button"
                    className={`${styles.modePill} ${artMode === "always" ? styles.modePillActive : ""}`}
                    onClick={() => updateThemeDirectly({ customTrackArtMode: "always" })}
                  >
                    {ru ? "Всегда" : "Always"}
                  </button>
                  <button
                    type="button"
                    className={`${styles.modePill} ${artMode === "missing_only" ? styles.modePillActive : ""}`}
                    onClick={() => updateThemeDirectly({ customTrackArtMode: "missing_only" })}
                  >
                    {ru ? "Если нет обложки" : "If missing"}
                  </button>
                </div>
              </div>
            )}
          </div>
          <button
            type="button"
            className={styles.slotActionBtn}
            onClick={() => {
              if (customArtUrl) {
                setCustomTrackArt(null);
                showToast(ru ? "Обложка сброшена" : "Track artwork reset");
              } else {
                void pickFileAndRegister("artwork");
              }
            }}
            title={customArtUrl ? (ru ? "Убрать обложку" : "Clear artwork") : (ru ? "Выбрать файл" : "Choose file")}
          >
            {customArtUrl ? <IconCloseX /> : <IconPlus />}
          </button>
        </div>

        {/* Курсор */}
        <div className={styles.slotRow}>
          <div
            className={`${styles.slotThumb} ${styles.slotThumbContain}`}
            onClick={() => void pickFileAndRegister("cursor")}
            title={ru ? "Выбрать курсор" : "Choose cursor"}
          >
            {cursorPreviewUrl ? (
              <img src={cursorPreviewUrl} alt="" />
            ) : (
              <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <path d="M5 3l14 9-7 1.5L9 20 5 3z" />
              </svg>
            )}
          </div>
          <div className={styles.slotBody}>
            <div className={styles.slotTitle}>{ru ? "Курсор" : "Cursor"}</div>
            <div className={styles.slotSub}>
              {savedTheme.customCursor
                ? fileBaseName(savedTheme.customCursorSourceUrl, ru ? "Кастомный курсор активен" : "Custom cursor active")
                : (ru ? "Вместо указателя мыши" : "Replaces mouse pointer")}
            </div>
          </div>
          <button
            type="button"
            className={styles.slotActionBtn}
            onClick={() => {
              if (savedTheme.customCursor) {
                updateThemeDirectly({ customCursor: null, customCursorSourceUrl: null });
                showToast(ru ? "Курсор сброшен" : "Cursor reset");
              } else {
                void pickFileAndRegister("cursor");
              }
            }}
            title={savedTheme.customCursor ? (ru ? "Сбросить курсор" : "Reset cursor") : (ru ? "Выбрать файл" : "Choose file")}
          >
            {savedTheme.customCursor ? <IconCloseX /> : <IconPlus />}
          </button>
        </div>

        {/* Ползунок */}
        <div className={styles.slotRow}>
          <div
            className={`${styles.slotThumb} ${styles.slotThumbContain}`}
            onClick={() => void pickFileAndRegister("thumb")}
            title={ru ? "Выбрать ползунок" : "Choose slider thumb"}
          >
            {thumbPreviewUrl ? (
              <img src={thumbPreviewUrl} alt="" />
            ) : (
              <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <line x1="4" y1="8" x2="20" y2="8" />
                <circle cx="14" cy="8" r="2.5" />
                <line x1="4" y1="16" x2="20" y2="16" />
                <circle cx="9" cy="16" r="2.5" />
              </svg>
            )}
          </div>
          <div className={styles.slotBody}>
            <div className={styles.slotTitle}>{ru ? "Ползунок" : "Slider Thumb"}</div>
            <div className={styles.slotSub}>
              {thumbPreviewUrl
                ? fileBaseName(savedTheme.customThumb, ru ? "Кастомный ползунок активен" : "Custom slider active")
                : (ru ? "На бегунке ползунков" : "Shown on progress and volume sliders")}
            </div>
          </div>
          <button
            type="button"
            className={styles.slotActionBtn}
            onClick={() => {
              if (thumbPreviewUrl) {
                updateThemeDirectly({ customThumb: null });
                showToast(ru ? "Ползунок сброшен" : "Slider thumb reset");
              } else {
                void pickFileAndRegister("thumb");
              }
            }}
            title={thumbPreviewUrl ? (ru ? "Сбросить ползунок" : "Reset slider thumb") : (ru ? "Выбрать файл" : "Choose file")}
          >
            {thumbPreviewUrl ? <IconCloseX /> : <IconPlus />}
          </button>
        </div>
      </div>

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
              ? "Загрузите картинки или GIF — их можно быстро ставить на фон, обложку, курсор или ползунок."
              : "Upload images or GIFs to quickly assign them as wallpaper, artwork, cursor or slider thumb."}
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

      {/* Пресеты (свои + скачанные из Мастерской) */}
      <section>
        <div className={styles.sectionHead}>
          <span className={styles.sectionTitle}>{ru ? "Пресеты" : "Presets"}</span>
          <div className={styles.headActions}>
            <button type="button" className={styles.headBtn} onClick={() => setSavePresetModalOpen(true)}>
              <span>+</span>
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

      {/* Портальное стеклянное контекстное меню для файлов и пресетов (div.mini-ctx-item как в MiniContextMenu) */}
      {ctxMenu &&
        createPortal(
          <div
            ref={ctxMenuRef}
            className="mini-ctx-menu show"
            style={{
              left: ctxPos.left,
              top: ctxPos.top,
              width: "auto",
              minWidth: 224,
              zIndex: 99999,
            }}
          >
            {ctxMenu.kind === "file" && ctxMenu.file && (
              <>
                <div
                  role="menuitem"
                  tabIndex={0}
                  className="mini-ctx-item"
                  style={{ whiteSpace: "nowrap" }}
                  onClick={() => {
                    updateThemeDirectly({ skin: null, wallpaperData: ctxMenu.file!.url });
                    setCtxMenu(null);
                    showToast(ru ? "Поставлено на фон" : "Set as wallpaper");
                  }}
                >
                  <span>{ru ? "Поставить как Фон" : "Set as Wallpaper"}</span>
                </div>
                <div
                  role="menuitem"
                  tabIndex={0}
                  className="mini-ctx-item"
                  style={{ whiteSpace: "nowrap" }}
                  onClick={() => {
                    setCustomTrackArt(ctxMenu.file!.url);
                    setCtxMenu(null);
                    showToast(ru ? "Поставлено как обложка" : "Set as Track Artwork");
                  }}
                >
                  <span>{ru ? "Поставить как Обложку" : "Set as Artwork"}</span>
                </div>
                <div
                  role="menuitem"
                  tabIndex={0}
                  className="mini-ctx-item"
                  style={{ whiteSpace: "nowrap" }}
                  onClick={() => {
                    const url = ctxMenu.file!.url;
                    setCtxMenu(null);
                    void applyAsCursor(url);
                  }}
                >
                  <span>{ru ? "Поставить как Курсор" : "Set as Cursor"}</span>
                </div>
                <div
                  role="menuitem"
                  tabIndex={0}
                  className="mini-ctx-item"
                  style={{ whiteSpace: "nowrap" }}
                  onClick={() => {
                    const url = ctxMenu.file!.url;
                    setCtxMenu(null);
                    applyAsThumb(url);
                  }}
                >
                  <span>{ru ? "Поставить на Ползунок" : "Set as Slider Thumb"}</span>
                </div>
                <div className="mini-ctx-sep" />
                <div
                  role="menuitem"
                  tabIndex={0}
                  className="mini-ctx-item danger"
                  style={{ whiteSpace: "nowrap" }}
                  onClick={() => {
                    const target = ctxMenu.file!;
                    if (savedTheme.wallpaperData === target.url) setWallpaperData(null);
                    if (savedTheme.customTrackArt === target.url) setCustomTrackArt(null);
                    if (savedTheme.customCursorSourceUrl === target.url) {
                      updateThemeDirectly({ customCursor: null, customCursorSourceUrl: null });
                    }
                    if (savedTheme.customThumb === target.url) {
                      updateThemeDirectly({ customThumb: null });
                    }
                    removeFromImageLibrary(target.id);
                    setCtxMenu(null);
                    showToast(ru ? "Файл удалён из списка" : "File removed");
                  }}
                >
                  <span>{ru ? "Удалить файл" : "Remove file"}</span>
                </div>
              </>
            )}

            {ctxMenu.kind === "preset" && ctxMenu.preset && (
              <>
                <div
                  role="menuitem"
                  tabIndex={0}
                  className="mini-ctx-item"
                  style={{ whiteSpace: "nowrap" }}
                  onClick={() => {
                    handleApplySavedPreset(ctxMenu.preset!);
                    setCtxMenu(null);
                  }}
                >
                  <span>{ru ? "Применить" : "Apply"}</span>
                </div>
                <div
                  role="menuitem"
                  tabIndex={0}
                  className="mini-ctx-item"
                  style={{ whiteSpace: "nowrap" }}
                  onClick={() => {
                    const target = ctxMenu.preset!;
                    setCtxMenu(null);
                    openPublishForPreset(target);
                  }}
                >
                  <span>{ru ? "Опубликовать в Мастерскую" : "Publish to Workshop"}</span>
                </div>
                <div
                  role="menuitem"
                  tabIndex={0}
                  className="mini-ctx-item"
                  style={{ whiteSpace: "nowrap" }}
                  onClick={() => {
                    setRenamePresetTarget(ctxMenu.preset!);
                    setCtxMenu(null);
                  }}
                >
                  <span>{ru ? "Переименовать" : "Rename"}</span>
                </div>
                <div
                  role="menuitem"
                  tabIndex={0}
                  className="mini-ctx-item"
                  style={{ whiteSpace: "nowrap" }}
                  onClick={() => {
                    handleExportPreset(ctxMenu.preset!);
                    setCtxMenu(null);
                  }}
                >
                  <span>{ru ? "Экспорт JSON" : "Export JSON"}</span>
                </div>
                <div className="mini-ctx-sep" />
                <div
                  role="menuitem"
                  tabIndex={0}
                  className="mini-ctx-item danger"
                  style={{ whiteSpace: "nowrap" }}
                  onClick={() => {
                    const target = ctxMenu.preset!;
                    setCtxMenu(null);
                    handleDeleteSavedPreset(target);
                  }}
                >
                  <span>{ru ? "Удалить пресет" : "Delete preset"}</span>
                </div>
              </>
            )}
          </div>,
          document.body,
        )}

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
