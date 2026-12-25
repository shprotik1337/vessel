import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import * as api from "../api/commands";
import type { UserTasteResponse, WaveStyleOption } from "../api/types";
import { useSession, useWave } from "../store";

type WaveNovelty = "familiar" | "balance" | "fresh";

const VIBE_OPTIONS: Array<{
  id: string;
  ru: string;
  en: string;
}> = [
  { id: "ordinary", ru: "Любой", en: "Any" },
  { id: "chill", ru: "Спокойное", en: "Chill" },
  { id: "sad", ru: "Грустное", en: "Sad" },
  { id: "happy", ru: "Весёлое", en: "Happy" },
  { id: "hype", ru: "Энергичное", en: "Energetic" },
  { id: "night", ru: "Ночное", en: "Night" },
  { id: "niche", ru: "Андеграунд", en: "Underground" },
];

const NOVELTY_OPTIONS: Array<{
  id: WaveNovelty;
  ruTitle: string;
  enTitle: string;
  ruSub: string;
  enSub: string;
}> = [
  {
    id: "familiar",
    ruTitle: "Знакомое",
    enTitle: "Familiar",
    ruSub: "~10% нового",
    enSub: "~10% new",
  },
  {
    id: "balance",
    ruTitle: "Баланс",
    enTitle: "Balance",
    ruSub: "Ваш ритм",
    enSub: "Your flow",
  },
  {
    id: "fresh",
    ruTitle: "Свежее",
    enTitle: "Fresh",
    ruSub: "~70% нового",
    enSub: "~70% new",
  },
];

const WAVE_LANGUAGES: Array<{ id: string; ru: string; en: string }> = [
  { id: "any", ru: "Любые", en: "Any" },
  { id: "ru", ru: "Русское", en: "RU / CIS" },
  { id: "foreign", ru: "Зарубежное", en: "Foreign" },
];

function WaveLangFlag({ id }: { id: string }) {
  if (id === "ru") {
    return (
      <svg
        className="wave-lang-flag"
        width="16"
        height="11"
        viewBox="0 0 18 12"
        aria-hidden="true"
      >
        <clipPath id="wave-flag-ru-clip">
          <rect width="18" height="12" rx="2.5" />
        </clipPath>
        <g clipPath="url(#wave-flag-ru-clip)">
          <rect width="18" height="4" y="0" fill="#ffffff" />
          <rect width="18" height="4" y="4" fill="#0039A6" />
          <rect width="18" height="4" y="8" fill="#D52B1E" />
        </g>
        <rect
          width="17.5"
          height="11.5"
          x="0.25"
          y="0.25"
          rx="2.25"
          fill="none"
          stroke="rgba(128,128,128,0.3)"
          strokeWidth="0.5"
        />
      </svg>
    );
  }
  if (id === "foreign") {
    return (
      <svg
        className="wave-lang-flag"
        width="16"
        height="11"
        viewBox="0 0 18 12"
        aria-hidden="true"
      >
        <clipPath id="wave-flag-us-clip">
          <rect width="18" height="12" rx="2.5" />
        </clipPath>
        <g clipPath="url(#wave-flag-us-clip)">
          <rect width="18" height="12" fill="#B22234" />
          <rect width="18" height="1.7" y="1.7" fill="#ffffff" />
          <rect width="18" height="1.7" y="5.1" fill="#ffffff" />
          <rect width="18" height="1.7" y="8.5" fill="#ffffff" />
          <rect width="8.5" height="6.8" fill="#3C3B6E" />
          <circle cx="2.3" cy="1.8" r="0.55" fill="#ffffff" />
          <circle cx="4.4" cy="1.8" r="0.55" fill="#ffffff" />
          <circle cx="6.5" cy="1.8" r="0.55" fill="#ffffff" />
          <circle cx="3.35" cy="3.4" r="0.55" fill="#ffffff" />
          <circle cx="5.45" cy="3.4" r="0.55" fill="#ffffff" />
          <circle cx="2.3" cy="5.0" r="0.55" fill="#ffffff" />
          <circle cx="4.4" cy="5.0" r="0.55" fill="#ffffff" />
          <circle cx="6.5" cy="5.0" r="0.55" fill="#ffffff" />
        </g>
        <rect
          width="17.5"
          height="11.5"
          x="0.25"
          y="0.25"
          rx="2.25"
          fill="none"
          stroke="rgba(128,128,128,0.3)"
          strokeWidth="0.5"
        />
      </svg>
    );
  }
  return null;
}

function resolveStyleLabel(
  styleId: string | null,
  styles: WaveStyleOption[],
  tasteData: UserTasteResponse | null,
  lang: "ru" | "en",
): string {
  if (!styleId) return lang === "ru" ? "Авто" : "Auto";
  const foundStyle = styles.find((s) => s.style_id === styleId);
  if (foundStyle) return lang === "ru" ? foundStyle.title_ru : foundStyle.title_en;
  if (tasteData) {
    if (styleId.startsWith("macro:")) {
      const macroId = styleId.slice("macro:".length);
      const group = tasteData.genres.find((g) => g.macro_genre === macroId);
      if (group) return lang === "ru" ? group.title_ru : group.title_en;
    } else if (styleId.startsWith("genre:")) {
      const genreId = styleId.slice("genre:".length);
      for (const g of tasteData.genres) {
        const sub = g.subgenres.find((s) => s.genre_id === genreId);
        if (sub) return lang === "ru" ? sub.title_ru : sub.title_en;
      }
    }
  }
  const raw = styleId.includes(":") ? styleId.split(":")[1] : styleId;
  return raw.replace(/_/g, " ");
}

export function WaveTuneButton({ compact = false }: { compact?: boolean }) {
  const { lang } = useSession();
  const {
    waveMood,
    waveLanguage,
    waveStyleClusterId,
    waveNovelty,
    applyWaveTuning,
  } = useWave();

  const [open, setOpen] = useState(false);
  const [closing, setClosing] = useState(false);
  const [coords, setCoords] = useState<{ top: number; left: number } | null>(null);
  const [draftMood, setDraftMood] = useState<string>(waveMood || "ordinary");
  const [draftStyleId, setDraftStyleId] = useState<string | null>(waveStyleClusterId);
  const [draftNovelty, setDraftNovelty] = useState<WaveNovelty>(waveNovelty);
  const [draftLang, setDraftLang] = useState<string>(waveLanguage);
  const [genresExpanded, setGenresExpanded] = useState(false);
  const [tasteData, setTasteData] = useState<UserTasteResponse | null>(null);
  const [tasteLoading, setTasteLoading] = useState(false);
  const [applying, setApplying] = useState(false);

  const btnRef = useRef<HTMLButtonElement | null>(null);
  const popoverRef = useRef<HTMLDivElement | null>(null);
  const closeTimerRef = useRef<number | null>(null);
  const openRef = useRef(open);
  openRef.current = open;
  const closingRef = useRef(closing);
  closingRef.current = closing;
  const openSessionRef = useRef(0);
  const mountedRef = useRef(true);
  const tasteLoadedRef = useRef(false);

  const hasCustomTune =
    (waveMood && waveMood !== "ordinary") ||
    waveStyleClusterId !== null ||
    waveNovelty !== "balance" ||
    waveLanguage !== "any";

  const loadTaste = useCallback(async () => {
    setTasteLoading(true);
    try {
      const resp = await api.getUserTaste();
      if (mountedRef.current) {
        setTasteData(resp);
        tasteLoadedRef.current = true;
      }
    } catch {
      // ignore — fallback to Auto only
    } finally {
      if (mountedRef.current) {
        setTasteLoading(false);
      }
    }
  }, []);

  useEffect(() => {
    const invalidate = () => {
      tasteLoadedRef.current = false;
      if (openRef.current) {
        void loadTaste();
      }
    };
    window.addEventListener("vessel:taste-changed", invalidate);
    window.addEventListener("vessel:account-changed", invalidate);
    return () => {
      window.removeEventListener("vessel:taste-changed", invalidate);
      window.removeEventListener("vessel:account-changed", invalidate);
    };
  }, [loadTaste]);

  const triggerClose = () => {
    if (!openRef.current || closingRef.current) return;
    openSessionRef.current += 1;
    closingRef.current = true;
    setClosing(true);
    if (closeTimerRef.current) window.clearTimeout(closeTimerRef.current);
    closeTimerRef.current = window.setTimeout(() => {
      closeTimerRef.current = null;
      closingRef.current = false;
      openRef.current = false;
      setClosing(false);
      setOpen(false);
    }, 140);
  };
  const triggerCloseRef = useRef(triggerClose);
  triggerCloseRef.current = triggerClose;

  const triggerToggle = () => {
    if (openRef.current && !closingRef.current) {
      triggerClose();
    } else {
      if (closeTimerRef.current) {
        window.clearTimeout(closeTimerRef.current);
        closeTimerRef.current = null;
      }
      openSessionRef.current += 1;
      closingRef.current = false;
      openRef.current = true;
      setApplying(false);
      setClosing(false);
      setGenresExpanded(false);
      setOpen(true);
    }
  };

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      openSessionRef.current += 1;
      if (closeTimerRef.current) {
        window.clearTimeout(closeTimerRef.current);
        closeTimerRef.current = null;
      }
    };
  }, []);

  useEffect(() => {
    if (!open) return;
    setDraftMood(waveMood || "ordinary");
    setDraftStyleId(waveStyleClusterId);
    setDraftNovelty(waveNovelty);
    setDraftLang(waveLanguage);
    if (!tasteLoadedRef.current) {
      void loadTaste();
    }
  }, [open, waveMood, waveStyleClusterId, waveNovelty, waveLanguage, loadTaste]);

  const updatePos = useCallback(() => {
    const rect = btnRef.current?.getBoundingClientRect();
    if (!rect) return;
    const popWidth = popoverRef.current?.offsetWidth || 400;
    const popHeight = popoverRef.current?.offsetHeight || 420;
    const left = Math.max(12, Math.min(rect.left, window.innerWidth - popWidth - 16));
    const top = Math.max(40, Math.min(rect.bottom + 10, window.innerHeight - popHeight - 16));
    setCoords((prev) => (prev && prev.top === top && prev.left === left ? prev : { top, left }));
  }, []);

  useLayoutEffect(() => {
    if (!open) {
      setCoords(null);
      return;
    }
    updatePos();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        triggerCloseRef.current();
      }
    };
    window.addEventListener("resize", updatePos);
    window.addEventListener("scroll", updatePos, true);
    window.addEventListener("keydown", onKey, true);
    return () => {
      window.removeEventListener("resize", updatePos);
      window.removeEventListener("scroll", updatePos, true);
      window.removeEventListener("keydown", onKey, true);
    };
  }, [open, updatePos]);

  const hasCoords = coords !== null;
  useLayoutEffect(() => {
    if (!open || !hasCoords) return;
    updatePos();
    const t = window.setTimeout(updatePos, 260);
    return () => window.clearTimeout(t);
  }, [open, hasCoords, genresExpanded, tasteData, updatePos]);

  const availableStyles = useMemo(() => {
    const base = tasteData?.wave_styles ?? [];
    if (!draftStyleId || base.some((s) => s.style_id === draftStyleId)) {
      return base;
    }
    const labelRu = resolveStyleLabel(draftStyleId, base, tasteData, "ru");
    const labelEn = resolveStyleLabel(draftStyleId, base, tasteData, "en");
    return [
      {
        style_id: draftStyleId,
        is_subgenre: !draftStyleId.startsWith("macro:"),
        title_ru: labelRu,
        title_en: labelEn,
        percentage: 0,
      },
      ...base,
    ];
  }, [tasteData, draftStyleId]);

  const activeStyleLabel = useMemo(
    () => resolveStyleLabel(draftStyleId, availableStyles, tasteData, lang),
    [draftStyleId, availableStyles, tasteData, lang],
  );

  const handleApply = async () => {
    if (applying) return;
    const reqSession = openSessionRef.current;
    setApplying(true);
    try {
      await applyWaveTuning({
        mood: draftMood,
        styleClusterId: draftStyleId,
        novelty: draftNovelty,
        language: draftLang,
        autoplay: true,
      });
      if (mountedRef.current && openSessionRef.current === reqSession) {
        triggerClose();
      }
    } catch {
      // Errors are handled inside applyWaveTuning
    } finally {
      if (mountedRef.current && openSessionRef.current === reqSession) {
        setApplying(false);
      }
    }
  };

  return (
    <>
      <button
        ref={btnRef}
        type="button"
        className={`${compact ? "btn-wave-icon" : "wave-tune-btn"}${hasCustomTune ? " active" : ""}`}
        onClick={triggerToggle}
        title={lang === "ru" ? "Настроить волну" : "Tune My Wave"}
        aria-label={lang === "ru" ? "Настроить волну" : "Tune My Wave"}
      >
        <svg
          width={compact ? 14 : 18}
          height={compact ? 14 : 18}
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          strokeWidth="2"
          strokeLinecap="round"
          strokeLinejoin="round"
        >
          <line x1="4" y1="21" x2="4" y2="14" />
          <line x1="4" y1="10" x2="4" y2="3" />
          <line x1="12" y1="21" x2="12" y2="12" />
          <line x1="12" y1="8" x2="12" y2="3" />
          <line x1="20" y1="21" x2="20" y2="16" />
          <line x1="20" y1="12" x2="20" y2="3" />
          <line x1="1" y1="14" x2="7" y2="14" />
          <line x1="9" y1="8" x2="15" y2="8" />
          <line x1="17" y1="16" x2="23" y2="16" />
        </svg>
      </button>

      {open && coords !== null &&
        createPortal(
          <>
            <div
              className="wave-tune-backdrop"
              onClick={triggerClose}
              aria-hidden="true"
            />
            <div
              ref={popoverRef}
              className={`wave-tune-popover${closing ? " closing" : ""}`}
              style={{ top: coords.top, left: coords.left }}
              onClick={(e) => e.stopPropagation()}
              role="dialog"
              aria-modal="true"
            >
              <div className="wave-tune-header">
                <div>
                  <div className="wave-tune-title">
                    {lang === "ru" ? "Настроить волну" : "Tune My Wave"}
                  </div>
                  <div className="wave-tune-subtitle">
                    {lang === "ru"
                      ? "Выберите вайб, жанр и баланс новизны"
                      : "Choose vibe, genre, and discovery balance"}
                  </div>
                </div>
                <button
                  type="button"
                  className="wave-tune-close"
                  onClick={triggerClose}
                  aria-label={lang === "ru" ? "Закрыть" : "Close"}
                >
                  ✕
                </button>
              </div>

              <div className="wave-tune-section-title">
                {lang === "ru" ? "Вайб" : "Vibe"}
              </div>
              <div className="wave-tune-chips">
                {VIBE_OPTIONS.map((v) => {
                  const active = draftMood === v.id;
                  return (
                    <button
                      key={v.id}
                      type="button"
                      className={`wave-tune-chip${active ? " active" : ""}`}
                      onClick={() => setDraftMood(v.id)}
                    >
                      {lang === "ru" ? v.ru : v.en}
                    </button>
                  );
                })}
              </div>

              <div className="wave-tune-genre-box">
                <button
                  type="button"
                  className={`wave-tune-genre-trigger${genresExpanded ? " open" : ""}${draftStyleId ? " has-value" : ""}`}
                  onClick={() => setGenresExpanded((prev) => !prev)}
                  aria-expanded={genresExpanded}
                >
                  <span className="wave-tune-genre-trigger-left">
                    <span className="wave-tune-genre-label">
                      {lang === "ru" ? "Жанр" : "Genre"}
                    </span>
                    <span
                      className={`wave-tune-genre-value${draftStyleId ? " active" : ""}`}
                    >
                      {activeStyleLabel}
                    </span>
                  </span>
                  <span className="wave-tune-genre-trigger-right">
                    {draftStyleId && (
                      <span
                        role="button"
                        tabIndex={0}
                        className="wave-tune-genre-clear"
                        title={lang === "ru" ? "Сбросить жанр" : "Reset genre"}
                        aria-label={lang === "ru" ? "Сбросить жанр" : "Reset genre"}
                        onClick={(e) => {
                          e.stopPropagation();
                          setDraftStyleId(null);
                        }}
                        onKeyDown={(e) => {
                          if (e.key === "Enter" || e.key === " ") {
                            e.preventDefault();
                            e.stopPropagation();
                            setDraftStyleId(null);
                          }
                        }}
                      >
                        ✕
                      </span>
                    )}
                    <span className="wave-tune-genre-chevron" aria-hidden="true">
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
                    </span>
                  </span>
                </button>

                <div
                  className={`wave-tune-genre-drawer${genresExpanded ? " open" : ""}`}
                  aria-hidden={!genresExpanded}
                >
                  <div className="wave-tune-genre-drawer-inner">
                    <div className="wave-tune-genre-panel">
                      <div className="wave-tune-chips">
                        <button
                          type="button"
                          className={`wave-tune-chip${draftStyleId === null ? " active" : ""}`}
                          tabIndex={genresExpanded ? 0 : -1}
                          onClick={() => setDraftStyleId(null)}
                        >
                          {draftStyleId === null ? "✓ " : ""}
                          {lang === "ru" ? "Авто" : "Auto"}
                        </button>
                        {availableStyles.map((style) => {
                          const active = draftStyleId === style.style_id;
                          return (
                            <button
                              key={style.style_id}
                              type="button"
                              className={`wave-tune-chip${active ? " active" : ""}`}
                              tabIndex={genresExpanded ? 0 : -1}
                              onClick={() =>
                                setDraftStyleId(active ? null : style.style_id)
                              }
                            >
                              {lang === "ru" ? style.title_ru : style.title_en}
                            </button>
                          );
                        })}
                      </div>
                      {tasteLoading && availableStyles.length === 0 && (
                        <div className="wave-tune-genre-hint">
                          {lang === "ru"
                            ? "Загружаем ваши жанры…"
                            : "Loading your genres…"}
                        </div>
                      )}
                      {!tasteLoading && availableStyles.length === 0 && (
                        <div className="wave-tune-genre-hint">
                          {lang === "ru"
                            ? "Слушайте больше треков — ваши любимые жанры появятся здесь автоматически."
                            : "Listen to more tracks — your favorite genres will appear here automatically."}
                        </div>
                      )}
                    </div>
                  </div>
                </div>
              </div>

              <div className="wave-tune-section-title" style={{ marginTop: 16 }}>
                {lang === "ru" ? "Новизна" : "Discovery"}
              </div>
              <div className="wave-tune-novelty-row">
                {NOVELTY_OPTIONS.map((n) => {
                  const active = draftNovelty === n.id;
                  return (
                    <button
                      key={n.id}
                      type="button"
                      className={`wave-tune-novelty-btn${active ? " active" : ""}`}
                      onClick={() => setDraftNovelty(n.id)}
                    >
                      <span className="wave-tune-novelty-title">
                        {lang === "ru" ? n.ruTitle : n.enTitle}
                      </span>
                      <span className="wave-tune-novelty-sub">
                        {lang === "ru" ? n.ruSub : n.enSub}
                      </span>
                    </button>
                  );
                })}
              </div>

              <div className="wave-tune-section-title" style={{ marginTop: 16 }}>
                {lang === "ru" ? "Язык" : "Language"}
              </div>
              <div className="wave-tune-lang-row">
                {WAVE_LANGUAGES.map((l) => (
                  <button
                    key={l.id}
                    type="button"
                    className={`wave-tune-chip wave-tune-lang-chip${draftLang === l.id ? " active" : ""}`}
                    onClick={() => setDraftLang(l.id)}
                  >
                    <WaveLangFlag id={l.id} />
                    <span>{lang === "ru" ? l.ru : l.en}</span>
                  </button>
                ))}
              </div>

              <div className="wave-tune-actions">
                <button
                  type="button"
                  className="wave-tune-action-cancel"
                  onClick={triggerClose}
                >
                  {lang === "ru" ? "Отмена" : "Cancel"}
                </button>
                <button
                  type="button"
                  className="wave-tune-action-apply"
                  onClick={() => void handleApply()}
                  disabled={applying}
                >
                  {applying
                    ? lang === "ru"
                      ? "Запуск…"
                      : "Starting…"
                    : lang === "ru"
                      ? "▶ Слушать"
                      : "▶ Listen"}
                </button>
              </div>
            </div>
          </>,
          document.body,
        )}
    </>
  );
}
