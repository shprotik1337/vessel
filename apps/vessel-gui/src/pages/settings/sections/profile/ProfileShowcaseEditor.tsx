import { useEffect, useMemo, useState } from "react";
import { createPortal } from "react-dom";
import type { Lang } from "../../../../i18n";
import type { FollowedArtist, ProfileShowcaseItem } from "../../../../api/types";
import { useLibrary } from "../../../../store";
import * as api from "../../../../api/commands";
import { artistLabel, isPrivateExternalPlaylistUrl, resolveArtworkUrl } from "../../../../lib/utils";
import { PaywallDiamond } from "../../../../components/PaywallLock";
import css from "./ProfileEditor.module.css";

interface Props {
  lang: Lang;
  items: ProfileShowcaseItem[];
  maxItems?: number;
  onLockedClick?: (featureRu: string, featureEn: string) => void;
  onChangeItems: (items: ProfileShowcaseItem[]) => void;
}

export function ProfileShowcaseEditor({
  lang,
  items,
  maxItems = 10,
  onLockedClick,
  onChangeItems,
}: Props) {
  const { library, playlists } = useLibrary();
  const [followedArtists, setFollowedArtists] = useState<FollowedArtist[]>([]);
  const [pickerOpen, setPickerOpen] = useState(false);
  const [tab, setTab] = useState<"track" | "playlist" | "artist">("track");
  const [query, setQuery] = useState("");

  useEffect(() => {
    if (!pickerOpen) return;
    let active = true;
    api
      .getFollowedArtists()
      .then((list) => {
        if (active) setFollowedArtists(list);
      })
      .catch(() => {});
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setPickerOpen(false);
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => {
      active = false;
      window.removeEventListener("keydown", onKey, true);
    };
  }, [pickerOpen]);

  const existingKeys = useMemo(
    () => new Set(items.map((it) => `${it.kind}:${it.id}`)),
    [items],
  );

  const candidates = useMemo<ProfileShowcaseItem[]>(() => {
    const q = query.trim().toLowerCase();
    if (tab === "track") {
      return library
        .filter((tr) => tr.provider !== "local")
        .filter(
          (tr) =>
            !q ||
            tr.title.toLowerCase().includes(q) ||
            artistLabel(tr.artists).toLowerCase().includes(q),
        )
        .slice(0, 60)
        .map((tr) => ({
          kind: "track",
          id: tr.id,
          provider: tr.provider,
          title: tr.title,
          subtitle: artistLabel(tr.artists),
          artwork_url: tr.artwork_url ?? null,
          web_url: tr.web_url ?? null,
        }));
    }
    if (tab === "playlist") {
      return playlists
        .filter((pl) => pl.is_public !== false && !isPrivateExternalPlaylistUrl(pl.source_url))
        .filter((pl) => !q || pl.title.toLowerCase().includes(q))
        .slice(0, 50)
        .map((pl) => ({
          kind: "playlist",
          id: pl.id,
          provider: null,
          title: pl.title,
          subtitle:
            lang === "ru"
              ? `${pl.is_album ? "Альбом" : "Плейлист"} · ${pl.tracks.length} треков`
              : `${pl.is_album ? "Album" : "Playlist"} · ${pl.tracks.length} tracks`,
          artwork_url: pl.cover_url ?? pl.tracks[0]?.artwork_url ?? null,
          web_url:
            pl.source_url && !isPrivateExternalPlaylistUrl(pl.source_url)
              ? pl.source_url
              : null,
        }));
    }
    return followedArtists
      .filter((ar) => !q || ar.name.toLowerCase().includes(q))
      .slice(0, 50)
      .map((ar) => ({
        kind: "artist",
        id: ar.id,
        provider: ar.provider,
        title: ar.name,
        subtitle: lang === "ru" ? "Исполнитель" : "Artist",
        artwork_url: ar.avatar_url ?? null,
        web_url: null,
      }));
  }, [tab, query, library, playlists, followedArtists, lang]);

  const addItem = (item: ProfileShowcaseItem) => {
    if (items.length >= maxItems) return;
    const key = `${item.kind}:${item.id}`;
    if (existingKeys.has(key)) return;
    onChangeItems([...items, item]);
    setPickerOpen(false);
  };

  const removeItem = (idx: number) => {
    onChangeItems(items.filter((_, i) => i !== idx));
  };

  return (
    <div>
      <div className="sett-section-label">
        {lang === "ru" ? "Музыкальная витрина" : "Music Showcase"}
      </div>
      <div className="sett-group-card">
        <div className="sett-row-col">
          <div className="sett-field-head" style={{ marginBottom: 10 }}>
            <div className="sett-row-info">
              <div className="sett-row-title">
                {lang === "ru" ? "Покажи в профиле то, что любишь" : "Pin your favorite music"}
              </div>
              <div className="sett-row-desc">
                {lang === "ru"
                  ? "Закрепи до 10 треков, плейлистов или артистов (до 3 бесплатно · до 10 с Vessel+)."
                  : "Pin up to 10 tracks, playlists or artists (up to 3 free · up to 10 with Vessel+)."}
              </div>
            </div>
            <span className="sett-field-counter">
              {items.length}/{maxItems}
            </span>
          </div>

          <div className={css.showcaseGrid}>
            {items.slice(0, maxItems).map((item, idx) => {
              const art = resolveArtworkUrl(item.artwork_url);
              return (
                <div key={`${item.kind}-${item.id}-${idx}`} className={css.showcaseCard}>
                  {art && <img src={art} alt="" className={css.showcaseCardImg} />}
                  <div className={css.showcaseCardScrim} />
                  <button
                    type="button"
                    className={css.showcaseRemoveBtn}
                    onClick={() => removeItem(idx)}
                    title={lang === "ru" ? "Убрать с витрины" : "Remove"}
                  >
                    ✕
                  </button>
                  <div className={css.showcaseCardMeta}>
                    <div className={css.showcaseCardTitle}>{item.title}</div>
                    {item.subtitle && (
                      <div className={css.showcaseCardSub}>{item.subtitle}</div>
                    )}
                  </div>
                </div>
              );
            })}

            {items.length < maxItems && (
              <button
                type="button"
                className={css.showcaseAddTile}
                onClick={() => {
                  setQuery("");
                  setPickerOpen(true);
                }}
              >
                <span style={{ fontSize: 22, lineHeight: 1 }}>+</span>
                <span>{lang === "ru" ? "Добавить" : "Add item"}</span>
              </button>
            )}

            {maxItems < 10 && (
              <button
                type="button"
                className={`${css.showcaseAddTile} ${css.showcaseLockedTile}`}
                onClick={() =>
                  onLockedClick?.("Витрина до 10 слотов", "Up to 10 showcase slots")
                }
              >
                <PaywallDiamond size={18} className={css.chipLockDiamond} />
                <span>{lang === "ru" ? "До 10 · Vessel+" : "Up to 10 · Vessel+"}</span>
              </button>
            )}
          </div>
        </div>
      </div>

      {pickerOpen &&
        createPortal(
          <div
            className="ov vessel-dialog-ov show"
            onMouseDown={(e) => {
              e.stopPropagation();
              if (e.target === e.currentTarget) setPickerOpen(false);
            }}
          >
            <div
              className="ov-card vessel-dialog-card"
              style={{ width: 440 }}
              onMouseDown={(e) => e.stopPropagation()}
              onClick={(e) => e.stopPropagation()}
            >
              <div className="vessel-dialog-title">
                {lang === "ru" ? "Добавить на витрину" : "Add to Showcase"}
              </div>

              <div className={css.pickerTabs}>
                {(
                  [
                    ["track", lang === "ru" ? "Треки" : "Tracks"],
                    ["playlist", lang === "ru" ? "Плейлисты" : "Playlists"],
                    ["artist", lang === "ru" ? "Артисты" : "Artists"],
                  ] as const
                ).map(([k, label]) => (
                  <button
                    key={k}
                    type="button"
                    className={`${css.chipBtn}${tab === k ? ` ${css.chipBtnActive}` : ""}`}
                    onClick={() => setTab(k)}
                  >
                    {label}
                  </button>
                ))}
              </div>

              <div className="input-row">
                <input
                  type="text"
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  placeholder={lang === "ru" ? "Поиск по медиатеке..." : "Search library..."}
                  autoFocus
                />
              </div>

              <div className={css.pickerList}>
                {candidates.length === 0 ? (
                  <div className="vessel-dialog-desc" style={{ padding: "16px 4px" }}>
                    {lang === "ru" ? "Ничего не найдено в медиатеке" : "Nothing found in your library"}
                  </div>
                ) : (
                  candidates.map((cand) => {
                    const art = resolveArtworkUrl(cand.artwork_url);
                    const already = existingKeys.has(`${cand.kind}:${cand.id}`);
                    return (
                      <button
                        key={`${cand.kind}:${cand.id}`}
                        type="button"
                        className={css.pickerItemBtn}
                        disabled={already}
                        onClick={() => addItem(cand)}
                        style={{ opacity: already ? 0.45 : 1 }}
                      >
                        <div className={css.pickerItemArt}>
                          {art && <img src={art} alt="" />}
                        </div>
                        <div style={{ minWidth: 0, flex: 1 }}>
                          <div className={css.showcaseCardTitle}>{cand.title}</div>
                          {cand.subtitle && (
                            <div className={css.showcaseCardSub}>{cand.subtitle}</div>
                          )}
                        </div>
                        <span style={{ fontSize: 12, color: "var(--text3)" }}>
                          {already ? "✓" : "+"}
                        </span>
                      </button>
                    );
                  })
                )}
              </div>

              <div className="btns" style={{ justifyContent: "flex-end" }}>
                <button
                  type="button"
                  className="btn btn-outline"
                  onClick={() => setPickerOpen(false)}
                >
                  {lang === "ru" ? "Закрыть" : "Close"}
                </button>
              </div>
            </div>
          </div>,
          document.body,
        )}
    </div>
  );
}
