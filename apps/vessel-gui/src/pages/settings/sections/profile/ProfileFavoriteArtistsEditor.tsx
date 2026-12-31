import { useEffect, useMemo, useState } from "react";
import { createPortal } from "react-dom";
import type { Lang } from "../../../../i18n";
import type { CollectionItem, FollowedArtist, ProfileShowcaseItem } from "../../../../api/types";
import * as api from "../../../../api/commands";
import { resolveArtworkUrl } from "../../../../lib/utils";
import { PaywallDiamond } from "../../../../components/PaywallLock";
import { PlatformIcon } from "../../../../components/PlatformIcon";
import css from "./ProfileEditor.module.css";

interface Props {
  lang: Lang;
  items: ProfileShowcaseItem[];
  maxItems?: number;
  onLockedClick?: (featureRu: string, featureEn: string) => void;
  onChangeItems: (items: ProfileShowcaseItem[]) => void;
}

const ARTIST_SEARCH_PLATFORMS: readonly { id: string; label: string; color: string }[] = [
  { id: "soundcloud", label: "SoundCloud", color: "#FF5500" },
  { id: "youtube_music", label: "YouTube Music", color: "#FF0000" },
  { id: "deezer", label: "Deezer", color: "#A238FF" },
  { id: "yandex", label: "Яндекс", color: "#FFCC00" },
  { id: "vk_music", label: "VK Музыка", color: "#0077FF" },
];

export function ProfileFavoriteArtistsEditor({
  lang,
  items,
  maxItems = 5,
  onLockedClick,
  onChangeItems,
}: Props) {
  const ru = lang === "ru";
  const [followedArtists, setFollowedArtists] = useState<FollowedArtist[]>([]);
  const [pickerOpen, setPickerOpen] = useState(false);
  const [tab, setTab] = useState<"followed" | "search">("followed");
  const [query, setQuery] = useState("");
  const [provider, setProvider] = useState<string>("soundcloud");
  const [searching, setSearching] = useState(false);
  const [searchResults, setSearchResults] = useState<CollectionItem[]>([]);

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

  // Дебаунс-поиск артистов по выбранной платформе
  useEffect(() => {
    if (!pickerOpen || tab !== "search") return;
    const trimmed = query.trim();
    if (trimmed.length < 2) {
      setSearchResults([]);
      setSearching(false);
      return;
    }
    let cancelled = false;
    setSearching(true);
    const timer = window.setTimeout(() => {
      api
        .searchCollections(trimmed, "artists", provider)
        .then((res) => {
          if (!cancelled) {
            setSearchResults(res.filter((c) => c.kind === "artist").slice(0, 30));
          }
        })
        .catch(() => {
          if (!cancelled) setSearchResults([]);
        })
        .finally(() => {
          if (!cancelled) setSearching(false);
        });
    }, 320);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [pickerOpen, tab, query, provider]);

  const existingIds = useMemo(
    () => new Set(items.map((it) => `${it.provider || ""}:${it.id}`)),
    [items],
  );

  const candidates = useMemo<ProfileShowcaseItem[]>(() => {
    if (tab === "search") {
      return searchResults.map((col) => ({
        kind: "artist",
        id: col.id,
        provider: col.provider,
        title: col.title,
        subtitle: ru ? "Исполнитель" : "Artist",
        artwork_url: col.artwork_url ?? null,
        web_url: col.web_url ?? null,
      }));
    }
    const q = query.trim().toLowerCase();
    return followedArtists
      .filter((ar) => !q || ar.name.toLowerCase().includes(q))
      .slice(0, 50)
      .map((ar) => ({
        kind: "artist",
        id: ar.id,
        provider: ar.provider,
        title: ar.name,
        subtitle: ru ? "Исполнитель" : "Artist",
        artwork_url: ar.avatar_url ?? null,
        web_url: null,
      }));
  }, [tab, query, followedArtists, searchResults, ru]);

  const addArtist = (artist: ProfileShowcaseItem) => {
    if (items.length >= maxItems) return;
    const key = `${artist.provider || ""}:${artist.id}`;
    if (existingIds.has(key)) return;
    onChangeItems([...items, artist]);
  };

  const removeAt = (idx: number) => {
    onChangeItems(items.filter((_, i) => i !== idx));
  };

  const canUpgrade = maxItems < 5;

  return (
    <>
      <div
        className="sett-section-label"
        style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}
      >
        <span>
          {ru ? "Любимые артисты" : "Favorite Artists"} ({items.length}/{maxItems})
        </span>
        {canUpgrade && onLockedClick && (
          <button
            type="button"
            className="pw-inline-pill"
            onClick={() => onLockedClick("До 5 любимых артистов", "Up to 5 favorite artists")}
          >
            <PaywallDiamond size={12} />
            <span>{ru ? "До 5 с Vessel+" : "Up to 5 with Vessel+"}</span>
          </button>
        )}
      </div>

      <div className="sett-group-card">
        <div className="sett-row-col">
          <div className="sett-row-info" style={{ marginBottom: 10 }}>
            <div className="sett-row-desc">
              {ru
                ? `Отдельный блок любимых исполнителей в профиле (до ${maxItems}).`
                : `Dedicated favorite artists section on your profile (up to ${maxItems}).`}
            </div>
          </div>

          <div className={css.favArtistsGrid}>
            {items.map((it, idx) => {
              const art = resolveArtworkUrl(it.artwork_url);
              return (
                <div key={`${it.provider || ""}:${it.id}:${idx}`} className={css.favArtistCard}>
                  <button
                    type="button"
                    className={css.showcaseRemoveBtn}
                    onClick={() => removeAt(idx)}
                    title={ru ? "Убрать" : "Remove"}
                  >
                    ✕
                  </button>
                  <div className={css.favArtistAvatar}>
                    {art ? (
                      <img src={art} alt="" />
                    ) : (
                      <span>{(it.title[0] || "♪").toUpperCase()}</span>
                    )}
                  </div>
                  <div className={css.favArtistName} title={it.title}>
                    {it.title}
                  </div>
                </div>
              );
            })}

            {items.length < maxItems ? (
              <button
                type="button"
                className={css.favArtistAddTile}
                onClick={() => {
                  setQuery("");
                  setPickerOpen(true);
                }}
              >
                <span className={css.favArtistAddCircle}>+</span>
                <span>{ru ? "Добавить" : "Add"}</span>
              </button>
            ) : canUpgrade && onLockedClick ? (
              <button
                type="button"
                className={`${css.favArtistAddTile} ${css.favArtistLockedTile}`}
                onClick={() => onLockedClick("До 5 любимых артистов", "Up to 5 favorite artists")}
                title={ru ? "Открыть до 5 артистов с Vessel+" : "Unlock up to 5 artists with Vessel+"}
              >
                <span className={css.favArtistAddCircle}>
                  <PaywallDiamond size={14} />
                </span>
                <span>{ru ? "До 5" : "Up to 5"}</span>
              </button>
            ) : null}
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
              style={{ width: 470, maxWidth: "92vw" }}
              onMouseDown={(e) => e.stopPropagation()}
            >
              <div className="vessel-dialog-title">
                {ru ? "Выбрать любимого артиста" : "Pick a favorite artist"}
              </div>

              <div className={css.bgModeRow}>
                <button
                  type="button"
                  className={`${css.chipBtn}${tab === "followed" ? ` ${css.chipBtnActive}` : ""}`}
                  onClick={() => setTab("followed")}
                >
                  {ru ? "Отслеживаемые" : "Followed"}
                </button>
                <button
                  type="button"
                  className={`${css.chipBtn}${tab === "search" ? ` ${css.chipBtnActive}` : ""}`}
                  onClick={() => setTab("search")}
                >
                  {ru ? "Поиск по платформам" : "Search platforms"}
                </button>
              </div>

              {tab === "search" && (
                <div className={css.artistPlatformRow}>
                  {ARTIST_SEARCH_PLATFORMS.map((p) => {
                    const active = provider === p.id;
                    return (
                      <button
                        key={p.id}
                        type="button"
                        className={`${css.artistPlatformBtn}${active ? ` ${css.artistPlatformBtnActive}` : ""}`}
                        onClick={() => setProvider(p.id)}
                      >
                        <PlatformIcon
                          kind={p.id}
                          size={14}
                          color={active ? p.color : undefined}
                        />
                        <span>{p.label}</span>
                      </button>
                    );
                  })}
                </div>
              )}

              <input
                type="text"
                className="sett-input"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder={
                  tab === "search"
                    ? ru
                      ? "Введите имя артиста..."
                      : "Enter artist name..."
                    : ru
                      ? "Фильтр по отслеживаемым..."
                      : "Filter followed artists..."
                }
                autoFocus
              />

              <div className={css.pickerList}>
                {tab === "search" && searching ? (
                  <div className={css.pickerEmpty}>
                    {ru ? "Поиск артистов..." : "Searching artists..."}
                  </div>
                ) : candidates.length === 0 ? (
                  <div className={css.pickerEmpty}>
                    {tab === "search" && query.trim().length < 2
                      ? ru
                        ? "Введите имя артиста для поиска"
                        : "Enter an artist name to search"
                      : ru
                        ? "Ничего не найдено"
                        : "Nothing found"}
                  </div>
                ) : (
                  candidates.map((cand) => {
                    const key = `${cand.provider || ""}:${cand.id}`;
                    const added = existingIds.has(key);
                    const art = resolveArtworkUrl(cand.artwork_url);
                    return (
                      <button
                        key={key}
                        type="button"
                        className={css.pickerItemBtn}
                        disabled={added || items.length >= maxItems}
                        onClick={() => {
                          addArtist(cand);
                          if (items.length + 1 >= maxItems) {
                            setPickerOpen(false);
                          }
                        }}
                      >
                        <div className={`${css.pickerItemArt} ${css.pickerThumbRound}`}>
                          {art ? <img src={art} alt="" /> : <span>♪</span>}
                        </div>
                        <div className={css.pickerInfo}>
                          <div className={css.pickerTitle}>{cand.title}</div>
                          {cand.provider && (
                            <div className={css.pickerSub}>{cand.provider.replace("_", " ")}</div>
                          )}
                        </div>
                        <span className={css.pickerStatus}>
                          {added ? "✓" : "+"}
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
                  {ru ? "Готово" : "Done"}
                </button>
              </div>
            </div>
          </div>,
          document.body,
        )}
    </>
  );
}
