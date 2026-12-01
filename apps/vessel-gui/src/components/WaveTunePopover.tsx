import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useApp } from "../store";

type WaveNovelty = "familiar" | "balance" | "fresh";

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

export function WaveTuneButton({ compact = false }: { compact?: boolean }) {
  const {
    lang,
    waveLanguage,
    waveNovelty,
    applyWaveTuning,
  } = useApp();

  const [open, setOpen] = useState(false);
  const [closing, setClosing] = useState(false);
  const [coords, setCoords] = useState<{ top: number; left: number }>({ top: 0, left: 0 });
  const [draftNovelty, setDraftNovelty] = useState<WaveNovelty>(waveNovelty);
  const [draftLang, setDraftLang] = useState<string>(waveLanguage);
  const [applying, setApplying] = useState(false);

  const btnRef = useRef<HTMLButtonElement | null>(null);
  const closeTimerRef = useRef<number | null>(null);

  const hasCustomTune = waveNovelty !== "balance" || waveLanguage !== "any";

  const triggerClose = () => {
    if (!open || closing) return;
    setClosing(true);
    if (closeTimerRef.current) window.clearTimeout(closeTimerRef.current);
    closeTimerRef.current = window.setTimeout(() => {
      setClosing(false);
      setOpen(false);
    }, 140);
  };

  const triggerToggle = () => {
    if (open && !closing) {
      triggerClose();
    } else {
      if (closeTimerRef.current) window.clearTimeout(closeTimerRef.current);
      setClosing(false);
      setOpen(true);
    }
  };

  useEffect(() => {
    return () => {
      if (closeTimerRef.current) window.clearTimeout(closeTimerRef.current);
    };
  }, []);

  useEffect(() => {
    if (!open) return;
    setDraftNovelty(waveNovelty);
    setDraftLang(waveLanguage);
  }, [open, waveNovelty, waveLanguage]);

  useEffect(() => {
    if (!open) return;
    const updatePos = () => {
      const rect = btnRef.current?.getBoundingClientRect();
      if (!rect) return;
      const popWidth = 400;
      const left = Math.max(12, Math.min(rect.left, window.innerWidth - popWidth - 16));
      const top = Math.max(16, Math.min(rect.bottom + 10, window.innerHeight - 360));
      setCoords({ top, left });
    };
    updatePos();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") triggerClose();
    };
    window.addEventListener("resize", updatePos);
    window.addEventListener("scroll", updatePos, true);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("resize", updatePos);
      window.removeEventListener("scroll", updatePos, true);
      window.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const handleApply = async () => {
    if (applying) return;
    setApplying(true);
    try {
      await applyWaveTuning({
        styleClusterId: null,
        novelty: draftNovelty,
        language: draftLang,
        autoplay: true,
      });
      triggerClose();
    } finally {
      setApplying(false);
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

      {open &&
        createPortal(
          <>
            <div
              className="wave-tune-backdrop"
              onClick={triggerClose}
              aria-hidden="true"
            />
            <div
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
                      ? "Выберите режим новизны и язык треков"
                      : "Choose freshness balance and track language"}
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
                {lang === "ru" ? "Стиль" : "Style"}
              </div>
              <div className="wave-tune-chips">
                <button type="button" className="wave-tune-chip active">
                  ✓ {lang === "ru" ? "Авто" : "Auto"}
                </button>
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
