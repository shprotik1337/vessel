import { useEffect, useRef, useState } from "react";
import * as api from "../../api/commands";
import type { WorkshopItem, WorkshopKind } from "../../api/commands/workshop";
import {
  useCustomization,
  describePresetContents,
  loadSavedCustomPresets,
  SAVED_PRESETS_EVENT,
  type ImageLibraryItem,
  type SavedCustomPreset,
} from "../../customization";
import {
  EQ_STORAGE_UPDATED_EVENT,
  loadStoredEqualizer,
  type EqCustomPreset,
} from "../../components/player/equalizerData";
import { resolveArtworkUrl } from "../../lib/utils";
import { LAST_SETTINGS_TAB_KEY } from "../settings/types";
import {
  capturePresetPayloadFromConfig,
  compressImageToDataUrl,
  dedupeEqCustomPresets,
} from "./workshopApply";
import { EqResponseSvg } from "./WorkshopVisuals";
import styles from "./Workshop.module.css";

interface WorkshopPublishPanelProps {
  lang: "ru" | "en";
  initialPresetId?: string | null;
  onPublished: (item: WorkshopItem) => void;
  onOpenCustomSettings: () => void;
  showToast: (msg: string, isError?: boolean) => void;
}

const MAX_PREVIEW_BYTES = 340 * 1024;
const MAX_WALLPAPER_BYTES = 1_150 * 1024;
const MAX_SMALL_ASSET_BYTES = 110 * 1024;

function readFileAsDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === "string") resolve(reader.result);
      else reject(new Error("Failed to read image"));
    };
    reader.onerror = () => reject(new Error("Failed to read image"));
    reader.readAsDataURL(file);
  });
}

export function WorkshopPublishPanel({
  lang,
  initialPresetId,
  onPublished,
  onOpenCustomSettings,
  showToast,
}: WorkshopPublishPanelProps) {
  const ru = lang === "ru";
  const { config, imageLibrary } = useCustomization();

  const [savedPresets, setSavedPresets] = useState<SavedCustomPreset[]>(() =>
    loadSavedCustomPresets(),
  );
  const [eqPresets, setEqPresets] = useState<EqCustomPreset[]>(() =>
    dedupeEqCustomPresets(loadStoredEqualizer().customPresets),
  );
  const [kind, setKind] = useState<WorkshopKind>("preset");

  const [selectedPresetId, setSelectedPresetId] = useState<string | null>(() => {
    if (initialPresetId && savedPresets.some((p) => p.id === initialPresetId)) {
      return initialPresetId;
    }
    return savedPresets[0]?.id ?? null;
  });
  const [selectedEqId, setSelectedEqId] = useState<string | null>(() => eqPresets[0]?.id ?? null);
  const [selectedFileId, setSelectedFileId] = useState<string | null>(() => imageLibrary[0]?.id ?? null);

  // Необязательная обложка для эквалайзера (либо из imageLibrary, либо загруженная с ПК)
  const [eqCoverLibId, setEqCoverLibId] = useState<string | null>(null);
  const [eqCoverUploadDataUrl, setEqCoverUploadDataUrl] = useState<string | null>(null);
  const [eqCoverPickerOpen, setEqCoverPickerOpen] = useState(false);
  const eqCoverInputRef = useRef<HTMLInputElement | null>(null);

  const [title, setTitle] = useState<string>(() => {
    const initial =
      (initialPresetId && savedPresets.find((p) => p.id === initialPresetId)) ||
      savedPresets[0];
    return initial?.name ?? "";
  });
  const [description, setDescription] = useState("");
  const [tagsText, setTagsText] = useState("");
  const [busy, setBusy] = useState(false);

  // Живая синхронизация сохранённых пресетов и эквалайзеров
  useEffect(() => {
    const syncPresets = () => {
      const next = loadSavedCustomPresets();
      setSavedPresets(next);
      setSelectedPresetId((prev) =>
        prev && next.some((p) => p.id === prev) ? prev : (next[0]?.id ?? null),
      );
    };
    const syncEq = () => {
      const next = dedupeEqCustomPresets(loadStoredEqualizer().customPresets);
      setEqPresets(next);
      setSelectedEqId((prev) =>
        prev && next.some((p) => p.id === prev) ? prev : (next[0]?.id ?? null),
      );
    };
    syncPresets();
    syncEq();
    window.addEventListener(SAVED_PRESETS_EVENT, syncPresets);
    window.addEventListener(EQ_STORAGE_UPDATED_EVENT, syncEq);
    window.addEventListener("storage", syncEq);
    return () => {
      window.removeEventListener(SAVED_PRESETS_EVENT, syncPresets);
      window.removeEventListener(EQ_STORAGE_UPDATED_EVENT, syncEq);
      window.removeEventListener("storage", syncEq);
    };
  }, []);

  useEffect(() => {
    setSelectedFileId((prev) =>
      prev && imageLibrary.some((f) => f.id === prev) ? prev : (imageLibrary[0]?.id ?? null),
    );
  }, [imageLibrary]);

  const selectedPreset = savedPresets.find((p) => p.id === selectedPresetId) ?? null;
  const selectedEq = eqPresets.find((p) => p.id === selectedEqId) ?? null;
  const selectedFile: ImageLibraryItem | null = imageLibrary.find((f) => f.id === selectedFileId) ?? null;
  const selectedEqCoverLib: ImageLibraryItem | null =
    imageLibrary.find((f) => f.id === eqCoverLibId) ?? null;
  const eqCoverPreviewSrc =
    eqCoverUploadDataUrl ||
    (selectedEqCoverLib ? resolveArtworkUrl(selectedEqCoverLib.url) || selectedEqCoverLib.url : null);

  useEffect(() => {
    if (kind === "preset" && selectedPreset) {
      setTitle(selectedPreset.name);
    } else if (kind === "equalizer" && selectedEq) {
      setTitle(selectedEq.name);
    } else if (kind === "wallpaper" && selectedFile) {
      setTitle(selectedFile.name.replace(/\.[a-z0-9]{2,5}$/i, ""));
    }
  }, [kind, selectedPresetId, selectedEqId, selectedFileId]);

  const readAndCompressLocalAsset = async (
    url: string | null | undefined,
    maxBytes: number,
    maxDim: number,
  ): Promise<string | null> => {
    if (!url) return null;
    const raw = await api.workshopReadWallpaperDataUrl(url);
    if (!raw) return null;
    return compressImageToDataUrl(raw, maxBytes, maxDim);
  };

  const handleEqCoverUpload = async (file: File | null | undefined) => {
    if (!file) return;
    try {
      const raw = await readFileAsDataUrl(file);
      const compressed = await compressImageToDataUrl(raw, MAX_PREVIEW_BYTES, 1280);
      setEqCoverUploadDataUrl(compressed);
      setEqCoverLibId(null);
      setEqCoverPickerOpen(false);
    } catch (err) {
      showToast(
        ru ? `Не удалось загрузить обложку: ${String(err)}` : `Failed to load cover: ${String(err)}`,
        true,
      );
    }
  };

  const canPublish =
    !busy &&
    title.trim().length >= 2 &&
    ((kind === "preset" && Boolean(selectedPreset)) ||
      (kind === "equalizer" && Boolean(selectedEq)) ||
      (kind === "wallpaper" && Boolean(selectedFile)));

  const handlePublish = async () => {
    const cleanTitle = title.trim();
    if (cleanTitle.length < 2) {
      showToast(ru ? "Введите название (минимум 2 символа)" : "Enter a title (at least 2 chars)", true);
      return;
    }

    setBusy(true);
    try {
      const tags = tagsText
        .split(/[\s,]+/)
        .map((t) => t.trim().replace(/^#+/, ""))
        .filter(Boolean)
        .slice(0, 8);

      let payload: Record<string, unknown>;
      let finalWallpaper: string | null = null;
      const previewDataUrls: string[] = [];
      const extraMedia: Record<string, string> = {};

      if (kind === "preset") {
        if (!selectedPreset) {
          showToast(ru ? "Сначала выберите сохранённый пресет" : "Select a saved preset first", true);
          setBusy(false);
          return;
        }
        const src = selectedPreset.config;
        payload = capturePresetPayloadFromConfig(
          src,
          selectedPreset.scale,
          selectedPreset.font,
          false,
        );

        if (src.theme.wallpaperData) {
          finalWallpaper = await readAndCompressLocalAsset(
            src.theme.wallpaperData,
            MAX_WALLPAPER_BYTES,
            2560,
          );
          if (finalWallpaper) {
            const preview = await compressImageToDataUrl(finalWallpaper, MAX_PREVIEW_BYTES, 1280).catch(() => null);
            if (preview) previewDataUrls.push(preview);
          }
        }
        if (src.theme.customTrackArt) {
          const artData = await readAndCompressLocalAsset(
            src.theme.customTrackArt,
            MAX_PREVIEW_BYTES,
            1024,
          ).catch(() => null);
          if (artData) {
            extraMedia.custom_art = artData;
            if (previewDataUrls.length < 3) {
              const p = await compressImageToDataUrl(artData, MAX_PREVIEW_BYTES, 1280).catch(() => null);
              if (p) previewDataUrls.push(p);
            }
          }
        }
        if (src.theme.customCursorSourceUrl || src.theme.customCursor) {
          const curSource = src.theme.customCursorSourceUrl || src.theme.customCursor;
          const curData = await readAndCompressLocalAsset(
            curSource,
            MAX_SMALL_ASSET_BYTES,
            128,
          ).catch(() => null);
          if (curData) extraMedia.cursor = curData;
        }
        if (src.theme.customThumb) {
          const thumbData = await readAndCompressLocalAsset(
            src.theme.customThumb,
            MAX_SMALL_ASSET_BYTES,
            128,
          ).catch(() => null);
          if (thumbData) extraMedia.thumb = thumbData;
        }
      } else if (kind === "equalizer") {
        if (!selectedEq) {
          showToast(ru ? "Выберите пресет эквалайзера" : "Select an equalizer preset", true);
          setBusy(false);
          return;
        }
        const eqState = loadStoredEqualizer();
        payload = {
          bands: selectedEq.bands.map((b) => Math.round(b.gainDb * 10) / 10),
          band_points: selectedEq.bands.map((b) => ({
            frequency: Math.round(b.frequency * 10) / 10,
            gainDb: Math.round(b.gainDb * 10) / 10,
            q: Math.round(b.q * 100) / 100,
          })),
          preamp: eqState.preampDb,
        };
        if (eqCoverUploadDataUrl) {
          previewDataUrls.push(eqCoverUploadDataUrl);
        } else if (selectedEqCoverLib) {
          const cover = await readAndCompressLocalAsset(
            selectedEqCoverLib.url,
            MAX_PREVIEW_BYTES,
            1280,
          ).catch(() => null);
          if (cover) previewDataUrls.push(cover);
        }
      } else {
        if (!selectedFile) {
          showToast(ru ? "Выберите файл фона" : "Select a wallpaper file", true);
          setBusy(false);
          return;
        }
        finalWallpaper = await readAndCompressLocalAsset(
          selectedFile.url,
          MAX_WALLPAPER_BYTES,
          2560,
        );
        if (!finalWallpaper) {
          showToast(ru ? "Не удалось прочитать выбранный файл фона" : "Failed to read wallpaper file", true);
          setBusy(false);
          return;
        }
        payload = {
          wallpaperBlur: config.theme.wallpaperBlur ?? 0,
          wallpaperDim: config.theme.wallpaperDim ?? 45,
        };
      }

      const created = await api.workshopPublish({
        kind,
        title: cleanTitle,
        description: description.trim(),
        tags,
        payload,
        preview_data_urls: previewDataUrls,
        wallpaper_data_url: finalWallpaper,
        extra_media_data_urls: extraMedia,
      });
      onPublished(created);
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className={styles.publishPanel}>
      <div className={styles.publishSectionLabel}>
        {ru ? "Какой пресет" : "Which preset"}
      </div>

      <div className={styles.publishCard}>
        <div className={styles.publishCardHead}>
          {(
            [
              { id: "preset", label: ru ? "Пресеты" : "Presets" },
              { id: "equalizer", label: ru ? "Эквалайзер" : "Equalizer" },
              { id: "wallpaper", label: ru ? "Фоны" : "Wallpapers" },
            ] as const
          ).map((tab) => (
            <button
              key={tab.id}
              type="button"
              className={`${styles.pill} ${kind === tab.id ? styles.pillActive : ""}`}
              onClick={() => setKind(tab.id)}
            >
              {tab.label}
            </button>
          ))}
        </div>

        <div className={styles.publishList}>
          <div key={kind} className={styles.publishListAnim}>
          {kind === "preset" && (
            savedPresets.length === 0 ? (
              <div className={styles.publishEmpty}>
                <span>
                  {ru
                    ? "У вас пока нет сохранённых пресетов. Сначала создайте пресет в «Настройки → Кастом»."
                    : "You don't have saved presets yet. Save one in Settings → Custom first."}
                </span>
                <button
                  type="button"
                  className={styles.btnSecondary}
                  onClick={() => {
                    try {
                      localStorage.setItem(LAST_SETTINGS_TAB_KEY, "custom");
                    } catch {}
                    onOpenCustomSettings();
                  }}
                >
                  {ru ? "Открыть Настройки → Кастом" : "Open Settings → Custom"}
                </button>
              </div>
            ) : (
              savedPresets.map((preset) => {
                const thumb = resolveArtworkUrl(
                  preset.previewUrl || preset.config.theme.wallpaperData || preset.config.theme.customTrackArt,
                );
                const active = selectedPresetId === preset.id;
                return (
                  <button
                    key={preset.id}
                    type="button"
                    className={`${styles.publishRow} ${active ? styles.publishRowActive : ""}`}
                    onClick={() => setSelectedPresetId(preset.id)}
                  >
                    <div className={styles.publishRowInfo}>
                      <span className={styles.publishRowTitle}>{preset.name}</span>
                      <span className={styles.publishRowSub}>{describePresetContents(preset, lang)}</span>
                    </div>
                    <div className={styles.publishRowThumb}>
                      {thumb ? (
                        <img src={thumb} alt="" />
                      ) : (
                        <div
                          style={{
                            width: "100%",
                            height: "100%",
                            background: `linear-gradient(135deg, ${preset.config.theme.appBgColor}, ${preset.config.theme.accentColor})`,
                          }}
                        />
                      )}
                    </div>
                  </button>
                );
              })
            )
          )}

          {kind === "equalizer" && (
            eqPresets.length === 0 ? (
              <div className={styles.publishEmpty}>
                <span>
                  {ru
                    ? "Нет сохранённых пресетов эквалайзера. Сохраните свой пресет в окне эквалайзера в плеере."
                    : "No saved equalizer presets yet. Save one in the player equalizer popover."}
                </span>
              </div>
            ) : (
              eqPresets.map((eq) => {
                const active = selectedEqId === eq.id;
                return (
                  <button
                    key={eq.id}
                    type="button"
                    className={`${styles.publishRow} ${active ? styles.publishRowActive : ""}`}
                    onClick={() => setSelectedEqId(eq.id)}
                  >
                    <div className={styles.publishRowInfo}>
                      <span className={styles.publishRowTitle}>{eq.name}</span>
                      <span className={styles.publishRowSub}>
                        {ru ? "11 полос эквалайзера" : "11-band equalizer"}
                      </span>
                    </div>
                    <div className={styles.publishRowThumb}>
                      <EqResponseSvg bands={eq.bands} compact />
                    </div>
                  </button>
                );
              })
            )
          )}

          {kind === "wallpaper" && (
            imageLibrary.length === 0 ? (
              <div className={styles.publishEmpty}>
                <span>
                  {ru
                    ? "Нет загруженных файлов. Добавьте изображение в «Настройки → Кастом → Ваши файлы»."
                    : "No uploaded files yet. Add an image in Settings → Custom → Your Files."}
                </span>
                <button
                  type="button"
                  className={styles.btnSecondary}
                  onClick={() => {
                    try {
                      localStorage.setItem(LAST_SETTINGS_TAB_KEY, "custom");
                    } catch {}
                    onOpenCustomSettings();
                  }}
                >
                  {ru ? "Открыть Настройки → Кастом" : "Open Settings → Custom"}
                </button>
              </div>
            ) : (
              imageLibrary.map((file) => {
                const resolved = resolveArtworkUrl(file.url) || file.url;
                const active = selectedFileId === file.id;
                return (
                  <button
                    key={file.id}
                    type="button"
                    className={`${styles.publishRow} ${active ? styles.publishRowActive : ""}`}
                    onClick={() => setSelectedFileId(file.id)}
                  >
                    <div className={styles.publishRowInfo}>
                      <span className={styles.publishRowTitle}>{file.name}</span>
                      <span className={styles.publishRowSub}>
                        {file.kind === "gif" ? "GIF" : (ru ? "Картинка" : "Image")}
                      </span>
                    </div>
                    <div className={styles.publishRowThumb}>
                      <img src={resolved} alt="" />
                    </div>
                  </button>
                );
              })
            )
          )}
          </div>
        </div>
      </div>

      <div className={styles.publishSectionLabel}>
        {ru ? "Как его увидят" : "How others will see it"}
      </div>

      <div className={styles.publishCard}>
        <label className={styles.field}>
          <span className={styles.fieldLabel}>{ru ? "Название" : "Title"}</span>
          <input
            type="text"
            className={styles.input}
            value={title}
            maxLength={64}
            placeholder={ru ? "Название пресета" : "Preset title"}
            onChange={(e) => setTitle(e.target.value)}
          />
        </label>

        <label className={styles.field}>
          <span className={styles.fieldLabel}>{ru ? "Описание" : "Description"}</span>
          <textarea
            className={styles.textarea}
            value={description}
            maxLength={400}
            placeholder={ru ? "Краткое описание" : "Short description"}
            onChange={(e) => setDescription(e.target.value)}
          />
        </label>

        <label className={styles.field}>
          <span className={styles.fieldLabel}>{ru ? "Теги" : "Tags"}</span>
          <input
            type="text"
            className={styles.input}
            value={tagsText}
            placeholder={ru ? "Введите тег" : "Enter tags"}
            onChange={(e) => setTagsText(e.target.value)}
          />
        </label>

        <div
          className={`${styles.eqCoverCollapse} ${kind === "equalizer" ? styles.eqCoverCollapseOpen : ""}`}
          aria-hidden={kind !== "equalizer"}
        >
          <div className={styles.eqCoverCollapseInner}>
            <div className={styles.eqCoverSection}>
              <span className={styles.fieldLabel}>
                {ru ? "Обложка (необязательно)" : "Cover image (optional)"}
              </span>
              <div className={styles.eqCoverRow}>
                {eqCoverPreviewSrc && (
                  <div className={styles.eqCoverPreview}>
                    <img src={eqCoverPreviewSrc} alt="" />
                  </div>
                )}
                <input
                  ref={eqCoverInputRef}
                  type="file"
                  accept="image/png,image/jpeg,image/webp,image/gif"
                  style={{ display: "none" }}
                  onChange={(e) => {
                    const f = e.target.files?.[0];
                    e.target.value = "";
                    void handleEqCoverUpload(f);
                  }}
                />
                <button
                  type="button"
                  tabIndex={kind === "equalizer" ? 0 : -1}
                  className={styles.btnSecondary}
                  onClick={() => eqCoverInputRef.current?.click()}
                >
                  {ru ? "Загрузить файл" : "Upload file"}
                </button>
                {imageLibrary.length > 0 && (
                  <button
                    type="button"
                    tabIndex={kind === "equalizer" ? 0 : -1}
                    className={styles.btnSecondary}
                    onClick={() => setEqCoverPickerOpen((v) => !v)}
                  >
                    {ru ? "Из ваших файлов" : "From your files"}
                  </button>
                )}
                {eqCoverPreviewSrc && (
                  <button
                    type="button"
                    tabIndex={kind === "equalizer" ? 0 : -1}
                    className={styles.btnSecondary}
                    onClick={() => {
                      setEqCoverLibId(null);
                      setEqCoverUploadDataUrl(null);
                    }}
                  >
                    {ru ? "Убрать обложку" : "Remove cover"}
                  </button>
                )}
              </div>

              {imageLibrary.length > 0 && (
                <div
                  className={`${styles.eqLibCollapse} ${eqCoverPickerOpen && kind === "equalizer" ? styles.eqLibCollapseOpen : ""}`}
                  aria-hidden={!eqCoverPickerOpen || kind !== "equalizer"}
                >
                  <div className={styles.eqLibCollapseInner}>
                    <div className={styles.eqCoverLibraryGrid}>
                      {imageLibrary.map((file) => {
                        const resolved = resolveArtworkUrl(file.url) || file.url;
                        const active = eqCoverLibId === file.id && !eqCoverUploadDataUrl;
                        return (
                          <button
                            key={file.id}
                            type="button"
                            tabIndex={eqCoverPickerOpen && kind === "equalizer" ? 0 : -1}
                            className={`${styles.eqCoverLibBtn} ${active ? styles.eqCoverLibBtnActive : ""}`}
                            title={file.name}
                            onClick={() => {
                              setEqCoverLibId(file.id);
                              setEqCoverUploadDataUrl(null);
                              setEqCoverPickerOpen(false);
                            }}
                          >
                            <img src={resolved} alt={file.name} />
                          </button>
                        );
                      })}
                    </div>
                  </div>
                </div>
              )}
            </div>
          </div>
        </div>
      </div>

      <button
        type="button"
        className={styles.publishSubmitBtn}
        disabled={!canPublish}
        onClick={() => void handlePublish()}
      >
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
          <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
          <polyline points="17 8 12 3 7 8" />
          <line x1="12" y1="3" x2="12" y2="15" />
        </svg>
        <span>{busy ? (ru ? "Публикация..." : "Publishing...") : (ru ? "Опубликовать" : "Publish")}</span>
      </button>
    </section>
  );
}
