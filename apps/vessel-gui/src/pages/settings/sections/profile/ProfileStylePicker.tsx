import type { CSSProperties } from "react";
import type { Lang } from "../../../../i18n";
import type { ProfileStyle } from "../../../../api/types";
import {
  isValidHexColor,
  PROFILE_ACCENT_SWATCHES,
  PROFILE_EFFECT_OPTIONS,
  PROFILE_FONT_OPTIONS,
  PROFILE_LAYOUT_OPTIONS,
  profileNameClassNames,
  profileStyleCssVars,
  type ProfileLayoutId,
} from "../../../../lib/profileStyle";
import css from "./ProfileEditor.module.css";

interface Props {
  lang: Lang;
  sampleName: string;
  style: ProfileStyle;
  onChangeStyle: (patch: Partial<ProfileStyle>) => void;
}

function LayoutSchematic({ id }: { id: ProfileLayoutId }) {
  if (id === "sidebar") {
    return (
      <div className={`${css.layoutWireframe} ${css.wfSidebarSplit}`}>
        <div className={css.wfLeftCol}>
          <span className={css.wfDot} />
          <span className={css.wfLine} />
        </div>
        <div className={css.wfRightCol}>
          <div className={css.wfRowBlocks}>
            <div className={css.wfBlock} />
            <div className={css.wfBlock} />
            <div className={css.wfBlock} />
          </div>
          <div className={css.wfRowBlocks}>
            <div className={css.wfBlock} />
            <div className={css.wfBlock} />
            <div className={css.wfBlock} />
          </div>
        </div>
      </div>
    );
  }
  if (id === "centered") {
    return (
      <div className={css.layoutWireframe}>
        <div className={css.wfCenteredHead}>
          <span className={css.wfDot} />
          <span className={css.wfLine} style={{ width: "38%" }} />
        </div>
        <div className={css.wfRowBlocks}>
          <div className={css.wfBlock} />
          <div className={css.wfBlock} />
          <div className={css.wfBlock} />
        </div>
      </div>
    );
  }
  if (id === "immersive") {
    return (
      <div className={css.layoutWireframe}>
        <div className={css.wfBannerTall}>
          <span className={css.wfDot} />
          <span className={css.wfLine} style={{ width: "48%" }} />
        </div>
        <div className={css.wfRowBlocks}>
          <div className={css.wfBlock} />
          <div className={css.wfBlock} />
          <div className={css.wfBlock} />
        </div>
      </div>
    );
  }
  return (
    <div className={css.layoutWireframe}>
      <div className={css.wfBannerTop}>
        <span className={css.wfDot} />
        <span className={css.wfLine} />
      </div>
      <div className={css.wfRowBlocks}>
        <div className={css.wfBlock} />
        <div className={css.wfBlock} />
        <div className={css.wfBlock} />
      </div>
    </div>
  );
}

export function ProfileStylePicker({ lang, sampleName, style, onChangeStyle }: Props) {
  const hasAccent = isValidHexColor(style.accent_color);
  const styleVars = profileStyleCssVars(style);
  const displaySample = sampleName.trim() || "Vessel";

  return (
    <div style={styleVars}>
      <div className="sett-section-label">
        {lang === "ru" ? "Оформление профиля" : "Profile Appearance"}
      </div>
      <div className="sett-group-card">
        {/* Accent Color */}
        <div className="sett-row-col">
          <div className="sett-row-info" style={{ marginBottom: 10 }}>
            <div className="sett-row-title">
              {lang === "ru" ? "Цвет акцента" : "Accent Color"}
            </div>
            <div className="sett-row-desc">
              {lang === "ru"
                ? "Окрашивает ник (в профиле и слушателях), кнопки, ссылки и тонировку карточек."
                : "Colors your nickname (in profile and listeners), buttons, links and card tint."}
            </div>
          </div>
          <div className={css.swatchRow}>
            <button
              type="button"
              className={`${css.swatchBtn} ${css.swatchResetBtn}${!hasAccent ? ` ${css.swatchBtnActive}` : ""}`}
              onClick={() => onChangeStyle({ accent_color: null })}
              title={lang === "ru" ? "Системный акцент" : "Default theme accent"}
            >
              ∅
            </button>
            {PROFILE_ACCENT_SWATCHES.map((sw) => {
              const active = style.accent_color?.toLowerCase() === sw.hex;
              return (
                <button
                  key={sw.hex}
                  type="button"
                  className={`${css.swatchBtn}${active ? ` ${css.swatchBtnActive}` : ""}`}
                  style={{ "--swatch-color": sw.hex } as CSSProperties}
                  onClick={() => onChangeStyle({ accent_color: sw.hex })}
                  title={lang === "ru" ? sw.labelRu : sw.labelEn}
                >
                  {active ? "✓" : null}
                </button>
              );
            })}
            <label
              className={`${css.swatchBtn} ${css.swatchResetBtn}${
                hasAccent &&
                !PROFILE_ACCENT_SWATCHES.some(
                  (s) => s.hex === style.accent_color?.toLowerCase(),
                )
                  ? ` ${css.swatchBtnActive}`
                  : ""
              }`}
              style={
                hasAccent
                  ? ({ "--swatch-color": style.accent_color } as CSSProperties)
                  : undefined
              }
              title={lang === "ru" ? "Выбрать свой цвет HEX" : "Pick custom color"}
            >
              <span>#</span>
              <input
                type="color"
                className={css.swatchCustomInput}
                value={hasAccent ? style.accent_color! : "#a855f7"}
                onChange={(e) => onChangeStyle({ accent_color: e.target.value.toLowerCase() })}
              />
            </label>
          </div>
        </div>

        {/* Profile Full-Page Layout */}
        <div className="sett-row-col">
          <div className="sett-row-info" style={{ marginBottom: 10 }}>
            <div className="sett-row-title">
              {lang === "ru" ? "Вид профиля" : "Profile Layout"}
            </div>
            <div className="sett-row-desc">
              {lang === "ru"
                ? "Меняет композицию всей страницы профиля."
                : "Changes the layout of the entire profile page."}
            </div>
          </div>
          <div className={css.layoutGrid}>
            {PROFILE_LAYOUT_OPTIONS.map((opt) => {
              const active = style.layout === opt.id;
              return (
                <button
                  key={opt.id}
                  type="button"
                  className={`${css.layoutTile}${active ? ` ${css.layoutTileActive}` : ""}`}
                  onClick={() => onChangeStyle({ layout: opt.id })}
                  title={lang === "ru" ? opt.descRu : opt.descEn}
                >
                  <LayoutSchematic id={opt.id} />
                  <span className={css.layoutTileLabel}>
                    {lang === "ru" ? opt.labelRu : opt.labelEn}
                  </span>
                </button>
              );
            })}
          </div>
        </div>

        {/* Nickname Font */}
        <div className="sett-row-col">
          <div className="sett-row-info" style={{ marginBottom: 10 }}>
            <div className="sett-row-title">
              {lang === "ru" ? "Шрифт ника" : "Nickname Font"}
            </div>
          </div>
          <div className={css.styleGrid}>
            {PROFILE_FONT_OPTIONS.map((opt) => {
              const active = style.name_font === opt.id;
              return (
                <button
                  key={opt.id}
                  type="button"
                  className={`${css.styleTile}${active ? ` ${css.styleTileActive}` : ""}`}
                  onClick={() => onChangeStyle({ name_font: opt.id })}
                >
                  <span
                    className={`${css.styleTileSample} ${profileNameClassNames(
                      opt.id,
                      "none",
                      hasAccent,
                    )}`}
                  >
                    {displaySample}
                  </span>
                  <span className={css.styleTileCaption}>
                    {lang === "ru" ? opt.labelRu : opt.labelEn}
                  </span>
                </button>
              );
            })}
          </div>
        </div>

        {/* Nickname Effect */}
        <div className="sett-row-col">
          <div className="sett-row-info" style={{ marginBottom: 10 }}>
            <div className="sett-row-title">
              {lang === "ru" ? "Эффект ника" : "Nickname Effect"}
            </div>
          </div>
          <div className={css.styleGrid}>
            {PROFILE_EFFECT_OPTIONS.map((opt) => {
              const active = style.name_effect === opt.id;
              return (
                <button
                  key={opt.id}
                  type="button"
                  className={`${css.styleTile}${active ? ` ${css.styleTileActive}` : ""}`}
                  onClick={() => onChangeStyle({ name_effect: opt.id })}
                >
                  <span
                    className={`${css.styleTileSample} ${profileNameClassNames(
                      style.name_font,
                      opt.id,
                      hasAccent,
                    )}`}
                  >
                    {displaySample}
                  </span>
                  <span className={css.styleTileCaption}>
                    {lang === "ru" ? opt.labelRu : opt.labelEn}
                  </span>
                </button>
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
}
