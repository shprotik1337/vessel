import { useSession } from "../../../store";
import { useCustomization } from "../../../customization";
import {
  IconPlayer,
  IconSparkles,
  IconLayoutBottom,
  IconLayoutTop,
  IconWaveStream,
} from "../../../components/Icons";

export function PlayerSection() {
  const { lang } = useSession();
  const {
    config,
    setPlayerPosition,
    setPlayerStyle,
    setFullscreenLayoutMode,
  } = useCustomization();
  const fsMode = config.player?.fullscreenLayoutMode ?? "cover_and_lyrics";

  return (
    <div>
      <div className="sett-page-header">
        <h1 className="sett-page-title">
          {lang === "ru" ? "Плеер" : "Player"}
        </h1>
        <p className="sett-page-sub">
          {lang === "ru"
            ? "Расположение и стиль панели управления плеером."
            : "Placement and visual style of the player bar."}
        </p>
      </div>

      <div className="sett-group-card">
        <div className="sett-row">
          <div className="sett-row-info">
            <div className="sett-row-title">
              {lang === "ru" ? "Положение панели плеера" : "Player Bar Position"}
            </div>
            <div className="sett-row-desc">
              {lang === "ru"
                ? "Выберите сторону экрана, где располагается плеер."
                : "Choose which edge of the window holds the player."}
            </div>
          </div>

          <div className="sett-icon-pills">
            {([
              { id: "bottom", icon: <IconLayoutBottom size={16} />, label: lang === "ru" ? "Снизу" : "Bottom" },
              { id: "top", icon: <IconLayoutTop size={16} />, label: lang === "ru" ? "Сверху" : "Top" },
            ] as const).map((pos) => {
              const isSel = (config.player?.position === "top" ? "top" : "bottom") === pos.id;
              return (
                <button
                  key={pos.id}
                  type="button"
                  onClick={() => setPlayerPosition(pos.id)}
                  title={pos.label}
                  className={`sett-icon-pill-btn ${isSel ? "active" : ""}`}
                >
                  {pos.icon}
                </button>
              );
            })}
          </div>
        </div>

        <div className="sett-row-col">
          <div className="sett-row-info" style={{ marginBottom: 12 }}>
            <div className="sett-row-title">
              {lang === "ru" ? "Стиль отображения" : "Display Style"}
            </div>
            <div className="sett-row-desc">
              {lang === "ru"
                ? "Прикреплённая к краю панель, плавающий островок или заполнение прогрессом."
                : "Docked edge panel, floating island, or progress fill bar."}
            </div>
          </div>

          <div className="sett-pill-switch full">
            <button
              type="button"
              className={`sett-pill-opt ${config.player?.style === "floating" ? "active" : ""}`}
              onClick={() => setPlayerStyle("floating")}
            >
              <IconSparkles size={14} />
              <span>{lang === "ru" ? "Плавающий остров" : "Floating Island"}</span>
            </button>
            <button
              type="button"
              className={`sett-pill-opt ${config.player?.style === "dock" ? "active" : ""}`}
              onClick={() => setPlayerStyle("dock")}
            >
              <IconPlayer size={14} />
              <span>{lang === "ru" ? "Прикреплённый (Док)" : "Docked"}</span>
            </button>
            <button
              type="button"
              className={`sett-pill-opt ${config.player?.style === "progress_fill" || !config.player?.style ? "active" : ""}`}
              onClick={() => setPlayerStyle("progress_fill")}
            >
              <IconWaveStream size={14} />
              <span>{lang === "ru" ? "Заполнение прогрессом" : "Progress Fill"}</span>
            </button>
          </div>
        </div>

        <div className="sett-row-col">
          <div className="sett-row-info" style={{ marginBottom: 12 }}>
            <div className="sett-row-title">
              {lang === "ru" ? "Полноэкранный режим" : "Fullscreen Layout"}
            </div>
            <div className="sett-row-desc">
              {lang === "ru"
                ? "Выберите формат отображения: только обложка, обложка с текстом или только текст."
                : "Choose how fullscreen mode displays cover art and lyrics."}
            </div>
          </div>

          <div className="sett-pill-switch full">
            <button
              type="button"
              className={`sett-pill-opt ${fsMode === "cover_only" ? "active" : ""}`}
              onClick={() => setFullscreenLayoutMode("cover_only")}
            >
              <span>{lang === "ru" ? "Только обложка" : "Cover only"}</span>
            </button>
            <button
              type="button"
              className={`sett-pill-opt ${fsMode === "cover_and_lyrics" ? "active" : ""}`}
              onClick={() => setFullscreenLayoutMode("cover_and_lyrics")}
            >
              <span>{lang === "ru" ? "Обложка и текст" : "Cover & Lyrics"}</span>
            </button>
            <button
              type="button"
              className={`sett-pill-opt ${fsMode === "lyrics_only" ? "active" : ""}`}
              onClick={() => setFullscreenLayoutMode("lyrics_only")}
            >
              <span>{lang === "ru" ? "Только текст" : "Lyrics only"}</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
