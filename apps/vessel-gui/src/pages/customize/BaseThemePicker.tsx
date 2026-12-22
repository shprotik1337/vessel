import { useSession } from "../../store";
import { useCustomization } from "../../customization";

/** Базовый режим: Системная / Светлая / Тёмная. */
export function BaseThemePicker() {
  const { lang } = useSession();
  const { savedTheme, setThemeMode } = useCustomization();
  const currentThemeMode = savedTheme.skin ? null : (savedTheme.themeMode ?? "dark");

  const themeCards: Array<{ id: "system" | "light" | "dark"; label: string }> = [
    { id: "system", label: lang === "ru" ? "Системная" : "System" },
    { id: "light", label: lang === "ru" ? "Светлая" : "Light" },
    { id: "dark", label: lang === "ru" ? "Тёмная" : "Dark" },
  ];

  return (
    <div className="sett-group-card">
        <div className="sett-row-col">
          <div className="sett-row-info" style={{ marginBottom: 14 }}>
            <div className="sett-row-title">{lang === "ru" ? "Базовая тема" : "Base Theme"}</div>
            <div className="sett-row-desc">
              {lang === "ru" ? "Выберите светлый, тёмный или системный режим." : "Choose light, dark or system mode."}
            </div>
          </div>

          <div className="sett-theme-grid">
            {themeCards.map((card) => {
              const isSelected = currentThemeMode === card.id;
              return (
                <button
                  key={card.id}
                  type="button"
                  className={`sett-theme-card-btn ${isSelected ? "active" : ""}`}
                  onClick={() => setThemeMode(card.id)}
                >
                  <div className={`sett-theme-preview sett-theme-preview-${card.id}`}>
                    {card.id === "system" ? (
                      <>
                        <div className="sett-preview-half sett-preview-light">
                          <div className="sett-preview-sidebar">
                            <div className="sett-preview-dots">
                              <span className="dot-r" />
                              <span className="dot-y" />
                              <span className="dot-g" />
                            </div>
                            <span className="sett-preview-bar w70" />
                            <span className="sett-preview-bar w50" />
                            <span className="sett-preview-pill" />
                          </div>
                          <div className="sett-preview-main">
                            <span className="sett-preview-bar w80" />
                            <div className="sett-preview-blocks">
                              <span className="sett-preview-block" />
                              <span className="sett-preview-block" />
                              <span className="sett-preview-block" />
                              <span className="sett-preview-block" />
                            </div>
                          </div>
                        </div>
                        <div className="sett-preview-half sett-preview-dark">
                          <div className="sett-preview-sidebar">
                            <div className="sett-preview-dots">
                              <span className="dot-r" />
                              <span className="dot-y" />
                              <span className="dot-g" />
                            </div>
                            <span className="sett-preview-bar w70" />
                            <span className="sett-preview-bar w50" />
                            <span className="sett-preview-pill" />
                          </div>
                          <div className="sett-preview-main">
                            <span className="sett-preview-bar w80" />
                            <div className="sett-preview-blocks">
                              <span className="sett-preview-block" />
                              <span className="sett-preview-block" />
                              <span className="sett-preview-block" />
                              <span className="sett-preview-block" />
                            </div>
                          </div>
                        </div>
                      </>
                    ) : (
                      <div className={`sett-preview-full sett-preview-${card.id}`}>
                        <div className="sett-preview-sidebar">
                          <div className="sett-preview-dots">
                            <span className="dot-r" />
                            <span className="dot-y" />
                            <span className="dot-g" />
                          </div>
                          <span className="sett-preview-bar w70" />
                          <span className="sett-preview-bar w50" />
                          <span className="sett-preview-pill" />
                        </div>
                        <div className="sett-preview-main">
                          <span className="sett-preview-bar w60" />
                          <div className="sett-preview-blocks">
                            <span className="sett-preview-block" />
                            <span className="sett-preview-block" />
                            <span className="sett-preview-block" />
                            <span className="sett-preview-block" />
                          </div>
                        </div>
                      </div>
                    )}

                    {isSelected && (
                      <span className="sett-theme-check" aria-hidden="true">
                        ✓
                      </span>
                    )}
                  </div>
                  <span className="sett-theme-label">{card.label}</span>
                </button>
              );
            })}
          </div>
        </div>
    </div>
  );
}
