import type { Lang } from "../../../../i18n";
import type { ProfileLink } from "../../../../api/types";
import {
  normalizeLinkUrlInput,
  PROFILE_LINK_PRESETS,
  type ProfileLinkKind,
} from "../../../../lib/profileStyle";
import { ProfileLinkIcon } from "./ProfileLinkIcon";
import { PaywallDiamond } from "../../../../components/PaywallLock";
import css from "./ProfileEditor.module.css";

interface Props {
  lang: Lang;
  links: ProfileLink[];
  maxLinks?: number;
  locked?: boolean;
  onLockedClick?: (featureRu: string, featureEn: string) => void;
  onChangeLinks: (links: ProfileLink[]) => void;
}

export function ProfileLinksEditor({
  lang,
  links,
  maxLinks = 5,
  locked = false,
  onLockedClick,
  onChangeLinks,
}: Props) {
  const canAdd = !locked && links.length < maxLinks;

  const addPreset = (kind: ProfileLinkKind) => {
    if (locked || links.length >= maxLinks) {
      onLockedClick?.("Ссылки на соцсети в профиле", "Social links in profile");
      return;
    }
    const preset = PROFILE_LINK_PRESETS.find((p) => p.kind === kind);
    onChangeLinks([
      ...links,
      {
        kind,
        label: kind === "custom" ? (lang === "ru" ? "Сайт" : "Website") : preset?.label || kind,
        url: preset?.prefix || "https://",
      },
    ]);
  };

  const updateLink = (idx: number, patch: Partial<ProfileLink>) => {
    onChangeLinks(links.map((item, i) => (i === idx ? { ...item, ...patch } : item)));
  };

  const removeLink = (idx: number) => {
    onChangeLinks(links.filter((_, i) => i !== idx));
  };

  return (
    <div className="sett-row-col">
      <div className="sett-field-head" style={{ marginBottom: 8 }}>
        <label className="sett-row-title">
          {lang === "ru" ? "Ссылки в профиле" : "Profile Links"}
        </label>
        <span className="sett-field-counter">
          {links.length}/{maxLinks}
        </span>
      </div>

      <div className={css.linkPresetsRow}>
        {PROFILE_LINK_PRESETS.map((preset) => (
          <button
            key={preset.kind}
            type="button"
            className={`${css.chipBtn}${!canAdd ? ` ${css.chipBtnLocked}` : ""}`}
            onClick={() => addPreset(preset.kind)}
            style={{ display: "inline-flex", alignItems: "center", gap: 6 }}
          >
            {!canAdd ? (
              <PaywallDiamond size={11} className={css.chipLockDiamond} />
            ) : (
              <ProfileLinkIcon kind={preset.kind} size={13} />
            )}
            <span>
              + {preset.kind === "custom" ? (lang === "ru" ? "Своя ссылка" : "Custom") : preset.label}
            </span>
          </button>
        ))}
      </div>

      {links.length > 0 && (
        <div className={css.linkList}>
          {links.map((lnk, idx) => {
            const preset = PROFILE_LINK_PRESETS.find((p) => p.kind === lnk.kind);
            return (
              <div key={`${lnk.kind}-${idx}`} className={css.linkItemRow}>
                <span className={css.linkKindBadge}>
                  {preset?.label || lnk.kind}
                </span>
                <input
                  type="text"
                  maxLength={36}
                  className="sett-input"
                  style={{ width: 130, flex: "0 0 auto" }}
                  value={lnk.label}
                  onChange={(e) => updateLink(idx, { label: e.target.value.slice(0, 36) })}
                  placeholder={lang === "ru" ? "Подпись" : "Label"}
                />
                <input
                  type="text"
                  maxLength={300}
                  className="sett-input"
                  value={lnk.url}
                  onChange={(e) => updateLink(idx, { url: e.target.value })}
                  onBlur={(e) => {
                    const normalized = normalizeLinkUrlInput(
                      lnk.kind as ProfileLinkKind,
                      e.target.value,
                    );
                    if (normalized && normalized !== lnk.url) {
                      updateLink(idx, { url: normalized });
                    }
                  }}
                  placeholder={preset?.placeholder || "https://..."}
                />
                <button
                  type="button"
                  className="sett-icon-btn"
                  onClick={() => removeLink(idx)}
                  title={lang === "ru" ? "Удалить ссылку" : "Remove link"}
                >
                  ✕
                </button>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
