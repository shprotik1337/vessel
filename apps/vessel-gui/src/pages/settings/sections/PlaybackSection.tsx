import { useEffect, useRef, useState } from "react";
import { useSession, useToastActions } from "../../../store";
import { PlatformIcon } from "../../../components/PlatformIcon";
import { invalidateHomeRecommendationCaches } from "../../../lib/queryClient";
import { PLAYBACK_SETTINGS_CHANGED_EVENT, STORAGE_KEYS } from "../../../lib/storageKeys";
import { UNIFIED_PLATFORMS } from "../types";
import * as api from "../../../api/commands";
import { emitAppEvent } from "../../../lib/appEvents";

export function PlaybackSection() {
  const { lang } = useSession();
  const { showToast } = useToastActions();

  const [autoSimilar, setAutoSimilar] = useState(() => localStorage.getItem(STORAGE_KEYS.AUTO_SIMILAR) !== "false");
  const [autoplayLast, setAutoplayLast] = useState(() => localStorage.getItem(STORAGE_KEYS.AUTOPLAY_LAST) === "true");
  const [audioAgc, setAudioAgc] = useState(() => localStorage.getItem(STORAGE_KEYS.AUDIO_AGC) === "true");
  const [crossfadeEnabled, setCrossfadeEnabled] = useState(() => localStorage.getItem(STORAGE_KEYS.CROSSFADE_ENABLED) === "true");
  const [crossfadeSec, setCrossfadeSec] = useState(() => Number(localStorage.getItem(STORAGE_KEYS.CROSSFADE_SEC) || 5));
  const [autoCache, setAutoCache] = useState(() => localStorage.getItem(STORAGE_KEYS.AUTO_CACHE) !== "false");
  const crossfadeTimerRef = useRef<number | null>(null);

  useEffect(() => {
    const syncFromStorage = () => {
      setAutoSimilar(localStorage.getItem(STORAGE_KEYS.AUTO_SIMILAR) !== "false");
      setAutoplayLast(localStorage.getItem(STORAGE_KEYS.AUTOPLAY_LAST) === "true");
      setAudioAgc(localStorage.getItem(STORAGE_KEYS.AUDIO_AGC) === "true");
      setCrossfadeEnabled(localStorage.getItem(STORAGE_KEYS.CROSSFADE_ENABLED) === "true");
      setCrossfadeSec(Number(localStorage.getItem(STORAGE_KEYS.CROSSFADE_SEC) || 5));
    };
    window.addEventListener(PLAYBACK_SETTINGS_CHANGED_EVENT, syncFromStorage);
    return () => {
      window.removeEventListener(PLAYBACK_SETTINGS_CHANGED_EVENT, syncFromStorage);
      if (crossfadeTimerRef.current !== null) {
        window.clearTimeout(crossfadeTimerRef.current);
        crossfadeTimerRef.current = null;
      }
    };
  }, []);

  const [selectedRecProviders, setSelectedRecProviders] = useState<string[]>(() => UNIFIED_PLATFORMS.map((p) => p.key));
  const [allSelectedRec, setAllSelectedRec] = useState(true);

  useEffect(() => {
    void api.getAutoCache().then((val) => {
      setAutoCache(val);
      localStorage.setItem(STORAGE_KEYS.AUTO_CACHE, String(val));
    }).catch(() => {});
  }, []);

  useEffect(() => {
    let cancelled = false;
    void (async () => {
      try {
        const provVal = await api.getRecommendationProviders().catch(() => "all");
        if (cancelled) return;
        if (provVal === "all" || !provVal) {
          setAllSelectedRec(true);
          setSelectedRecProviders(UNIFIED_PLATFORMS.map((p) => p.key));
        } else {
          const normalizeUnifiedKey = (raw: string): string => {
            switch (raw.trim().toLowerCase()) {
              case "yandex_music":
              case "yandex":
                return "yandex";
              case "you_tube_music":
              case "youtube":
              case "youtube_music":
                return "youtube_music";
              case "sound_cloud":
              case "soundcloud":
                return "soundcloud";
              case "vk":
              case "vk_music":
                return "vk_music";
              default:
                return raw.trim().toLowerCase();
            }
          };
          const list = Array.from(
            new Set(
              provVal
                .split(",")
                .map(normalizeUnifiedKey)
                .filter((k) => UNIFIED_PLATFORMS.some((p) => p.key === k)),
            ),
          );
          setAllSelectedRec(list.length === UNIFIED_PLATFORMS.length);
          setSelectedRecProviders(list);
        }
      } catch {}
    })();
    return () => { cancelled = true; };
  }, []);

  const toggleAutoSimilar = (val: boolean) => {
    setAutoSimilar(val);
    localStorage.setItem(STORAGE_KEYS.AUTO_SIMILAR, String(val));
    window.dispatchEvent(new CustomEvent("vessel:settings-dirty"));
  };

  const toggleAutoplayLast = (val: boolean) => {
    setAutoplayLast(val);
    localStorage.setItem(STORAGE_KEYS.AUTOPLAY_LAST, String(val));
    window.dispatchEvent(new CustomEvent("vessel:settings-dirty"));
  };

  const toggleAudioAgc = (val: boolean) => {
    setAudioAgc(val);
    localStorage.setItem(STORAGE_KEYS.AUDIO_AGC, String(val));
    void api.setAudioAgc(val);
    window.dispatchEvent(new CustomEvent("vessel:settings-dirty"));
    showToast(
      val
        ? (lang === "ru" ? "Нормализация AGC активна" : "AGC normalization active")
        : (lang === "ru" ? "Нормализация отключена" : "Normalization disabled"),
    );
  };

  const toggleCrossfade = (val: boolean) => {
    setCrossfadeEnabled(val);
    localStorage.setItem(STORAGE_KEYS.CROSSFADE_ENABLED, String(val));
    void api.setCrossfade(val ? crossfadeSec * 1000 : 0);
    window.dispatchEvent(new CustomEvent("vessel:settings-dirty"));
    showToast(
      val
        ? (lang === "ru" ? `Кроссфейд включён (${crossfadeSec} сек)` : `Crossfade enabled (${crossfadeSec}s)`)
        : (lang === "ru" ? "Кроссфейд отключён" : "Crossfade disabled"),
    );
  };

  const changeCrossfadeSec = (sec: number) => {
    setCrossfadeSec(sec);
    if (crossfadeTimerRef.current !== null) {
      window.clearTimeout(crossfadeTimerRef.current);
    }
    crossfadeTimerRef.current = window.setTimeout(() => {
      crossfadeTimerRef.current = null;
      localStorage.setItem(STORAGE_KEYS.CROSSFADE_SEC, String(sec));
      if (crossfadeEnabled) {
        void api.setCrossfade(sec * 1000);
      }
      window.dispatchEvent(new CustomEvent("vessel:settings-dirty"));
    }, 150);
  };

  const toggleAutoCache = (val: boolean) => {
    setAutoCache(val);
    localStorage.setItem(STORAGE_KEYS.AUTO_CACHE, String(val));
    void api.setAutoCache(val);
  };

  const handleToggleAllRec = async () => {
    const nextAll = !allSelectedRec;
    setAllSelectedRec(nextAll);
    const nextList = nextAll ? UNIFIED_PLATFORMS.map((p) => p.key) : [UNIFIED_PLATFORMS[0].key];
    setSelectedRecProviders(nextList);
    try {
      const val = nextAll ? "all" : nextList.join(",");
      await Promise.all([api.setRecommendationProviders(val), api.setWaveProviders(val)]);
      invalidateHomeRecommendationCaches();
      emitAppEvent("vessel:providers-changed", val);
      emitAppEvent("vessel:wave-providers-changed", val);
      showToast(lang === "ru" ? "Платформы обновлены" : "Platforms updated");
    } catch (e) {
      showToast(String(e), true);
    }
  };

  const handleToggleRecPlatform = async (key: string) => {
    const allKeys = UNIFIED_PLATFORMS.map((p) => p.key);
    const current = allSelectedRec ? allKeys : [...selectedRecProviders];
    let next: string[];

    if (!current.includes(key)) {
      next = [...current, key];
    } else if (current.length > 1) {
      next = current.filter((k) => k !== key);
    } else {
      showToast(
        lang === "ru" ? "Должна быть выбрана хотя бы одна платформа" : "At least one platform must be selected",
        true,
      );
      return;
    }

    const isAll = next.length === allKeys.length;
    setAllSelectedRec(isAll);
    setSelectedRecProviders(next);
    try {
      const val = isAll ? "all" : next.join(",");
      await Promise.all([api.setRecommendationProviders(val), api.setWaveProviders(val)]);
      invalidateHomeRecommendationCaches();
      emitAppEvent("vessel:providers-changed", val);
      emitAppEvent("vessel:wave-providers-changed", val);
      showToast(lang === "ru" ? "Платформы обновлены" : "Platforms updated");
    } catch (e) {
      showToast(String(e), true);
    }
  };

  return (
    <div>
      <div className="sett-page-header">
        <h1 className="sett-page-title">
          {lang === "ru" ? "Воспроизведение" : "Playback"}
        </h1>
        <p className="sett-page-sub">
          {lang === "ru"
            ? "Поведение очереди, звук и платформы для рекомендаций."
            : "Queue behavior, audio and recommendation platforms."}
        </p>
      </div>

      {/* Group 1: Queue & Playback */}
      <div className="sett-group-card">
        <div className="sett-row">
          <div className="sett-row-info">
            <div className="sett-row-title">
              {lang === "ru" ? "Автовоспроизведение похожих треков" : "Autoplay Similar Tracks"}
            </div>
            <div className="sett-row-desc">
              {lang === "ru"
                ? "Автоматически добавлять похожие песни, когда очередь заканчивается."
                : "Automatically add similar songs when the queue ends."}
            </div>
          </div>
          <label className="sett-switch">
            <input
              type="checkbox"
              checked={autoSimilar}
              onChange={(e) => toggleAutoSimilar(e.target.checked)}
            />
            <span className="sett-slider" />
          </label>
        </div>

        <div className="sett-row">
          <div className="sett-row-info">
            <div className="sett-row-title">
              {lang === "ru" ? "Автовоспроизведение последнего трека" : "Autoplay Last Track"}
            </div>
            <div className="sett-row-desc">
              {lang === "ru"
                ? "Продолжать воспроизведение последней песни сразу после старта программы."
                : "Resume playing the last song right after launching Vessel."}
            </div>
          </div>
          <label className="sett-switch">
            <input
              type="checkbox"
              checked={autoplayLast}
              onChange={(e) => toggleAutoplayLast(e.target.checked)}
            />
            <span className="sett-slider" />
          </label>
        </div>
      </div>

      {/* Group 2: Audio & Cache */}
      <div className="sett-section-label">
        {lang === "ru" ? "Звук и потоковое кэширование" : "Audio & Stream Caching"}
      </div>
      <div className="sett-group-card">
        <div className="sett-row">
          <div className="sett-row-info">
            <div className="sett-row-title">
              {lang === "ru" ? "Нормализация громкости (AGC)" : "Volume Normalization (AGC)"}
            </div>
            <div className="sett-row-desc">
              {lang === "ru"
                ? "Автоматически выравнивать уровень громкости между тихими и громкими треками."
                : "Automatically level volume across quiet and loud tracks."}
            </div>
          </div>
          <label className="sett-switch">
            <input
              type="checkbox"
              checked={audioAgc}
              onChange={(e) => toggleAudioAgc(e.target.checked)}
            />
            <span className="sett-slider" />
          </label>
        </div>

        <div className="sett-row-col">
          <div className="sett-row-top">
            <div className="sett-row-info">
              <div className="sett-row-title">
                {lang === "ru" ? "Плавный переход между треками (Crossfade)" : "Smooth Crossfade"}
              </div>
              <div className="sett-row-desc">
                {lang === "ru"
                  ? "Постепенно затухает текущий трек и плавно нарастает следующий."
                  : "Gradually fade out current track while fading in the next."}
              </div>
            </div>
            <label className="sett-switch">
              <input
                type="checkbox"
                checked={crossfadeEnabled}
                onChange={(e) => toggleCrossfade(e.target.checked)}
              />
              <span className="sett-slider" />
            </label>
          </div>
          {crossfadeEnabled && (
            <div className="sett-sub-slider">
              <span className="sett-sub-slider-label">
                {lang === "ru" ? "Длительность" : "Duration"}
              </span>
              <input
                type="range"
                min="1"
                max="12"
                step="1"
                value={crossfadeSec}
                onChange={(e) => changeCrossfadeSec(Number(e.target.value))}
                className="sett-range-input"
              />
              <span className="sett-sub-slider-val">
                {crossfadeSec} {lang === "ru" ? "сек" : "s"}
              </span>
            </div>
          )}
        </div>

        <div className="sett-row">
          <div className="sett-row-info">
            <div className="sett-row-title">
              {lang === "ru" ? "Кэширование воспроизводимых треков" : "Cache Played Tracks"}
            </div>
            <div className="sett-row-desc">
              {lang === "ru"
                ? "Автоматически сохранять поток на диск во время прослушивания."
                : "Automatically save stream to disk while playing."}
            </div>
          </div>
          <label className="sett-switch">
            <input
              type="checkbox"
              checked={autoCache}
              onChange={(e) => toggleAutoCache(e.target.checked)}
            />
            <span className="sett-slider" />
          </label>
        </div>
      </div>

      {/* Group 3: Platforms */}
      <div className="sett-section-label">
        {lang === "ru" ? "Платформы" : "Platforms"}
      </div>
      <div className="sett-group-card">
        <div className="sett-row">
          <div className="sett-row-info">
            <div className="sett-row-title">
              {lang === "ru" ? "Платформы для рекомендаций и Волны" : "Recommendations & Wave Platforms"}
            </div>
            <div className="sett-row-desc">
              {lang === "ru"
                ? "Источники треков на главной странице и в Моей волне."
                : "Track sources on the Home page and in My Wave."}
            </div>
          </div>
          <div className="sett-platform-circles">
            <button
              type="button"
              onClick={handleToggleAllRec}
              title={lang === "ru" ? "Все платформы" : "All platforms"}
              aria-label={lang === "ru" ? "Все платформы" : "All platforms"}
              aria-pressed={allSelectedRec}
              className={`sett-platform-all-btn ${allSelectedRec ? "active" : ""}`}
            >
              {lang === "ru" ? "Все" : "All"}
            </button>
            {UNIFIED_PLATFORMS.map((p) => {
              const isSel = allSelectedRec || selectedRecProviders.includes(p.key);
              return (
                <button
                  key={p.key}
                  type="button"
                  onClick={() => handleToggleRecPlatform(p.key)}
                  title={p.label}
                  className={`sett-platform-circle ${isSel ? "active" : ""}`}
                >
                  <PlatformIcon
                    kind={p.key}
                    size={17}
                    color={isSel ? p.color : "var(--text3)"}
                    style={{ opacity: isSel ? 1 : 0.45 }}
                  />
                </button>
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
}
