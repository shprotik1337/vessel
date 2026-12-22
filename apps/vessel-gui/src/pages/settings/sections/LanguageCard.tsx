import { useEffect, useRef, useState } from "react";
import { useSession, useToastActions } from "../../../store";
import * as api from "../../../api/commands";

/** Язык интерфейса — живёт в «О приложении», это не кастомизация. */
export function LanguageCard() {
  const { lang, refresh } = useSession();
  const { showToast } = useToastActions();
  const [langMenuOpen, setLangMenuOpen] = useState(false);
  const langDropdownRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!langMenuOpen) return;
    const handleOutside = (e: MouseEvent) => {
      if (langDropdownRef.current && !langDropdownRef.current.contains(e.target as Node)) {
        setLangMenuOpen(false);
      }
    };
    window.addEventListener("mousedown", handleOutside);
    return () => window.removeEventListener("mousedown", handleOutside);
  }, [langMenuOpen]);

  const handleSetLanguage = async (newLang: string) => {
    setLangMenuOpen(false);
    if (newLang === lang) return;
    try {
      await api.setLanguage(newLang);
      await refresh();
      showToast(newLang === "ru" ? "Язык переключен на русский" : "Language switched to English");
    } catch (e) {
      showToast(String(e), true);
    }
  };


  return (
    <div className="sett-group-card" style={{ marginBottom: 14 }}>
        <div className="sett-row">
          <div className="sett-row-info">
            <div className="sett-row-title">{lang === "ru" ? "Язык" : "Language"}</div>
            <div className="sett-row-desc">
              {lang === "ru" ? "Выберите язык интерфейса" : "Select interface language"}
            </div>
          </div>

          <div className="sett-dropdown-wrap" ref={langDropdownRef}>
            <button
              type="button"
              className="sett-dropdown-trigger"
              onClick={() => setLangMenuOpen((v) => !v)}
            >
              <span>{lang === "ru" ? "Русский" : "English"}</span>
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <polyline points="6 9 12 15 18 9" />
              </svg>
            </button>
            {langMenuOpen && (
              <div className="sett-dropdown-menu">
                <button
                  type="button"
                  className={`sett-dropdown-option ${lang === "ru" ? "active" : ""}`}
                  onClick={() => void handleSetLanguage("ru")}
                >
                  <span>Русский</span>
                  {lang === "ru" && <span>✓</span>}
                </button>
                <button
                  type="button"
                  className={`sett-dropdown-option ${lang === "en" ? "active" : ""}`}
                  onClick={() => void handleSetLanguage("en")}
                >
                  <span>English</span>
                  {lang === "en" && <span>✓</span>}
                </button>
              </div>
            )}
          </div>
        </div>
    </div>
  );
}
