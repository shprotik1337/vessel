import { useCallback, useEffect, useRef, useState } from "react";
import { Artwork } from "../../components/Artwork";
import { PlatformIcon } from "../../components/PlatformIcon";
import { useSearch } from "../../store";
import { SEARCH_PLATFORMS, useSearchExecution, type SearchCategory } from "../search/index";
import { artistLabel, trackKey } from "../../lib/utils";
import type { Lang } from "../../i18n";
import type { CollectionItem, Playlist, RoomTrackSuggestion, TrackRef } from "../../api/types";
import * as api from "../../api/commands";
import styles from "./RoomSuggestSearch.module.css";

interface RoomSuggestSearchProps {
  lang: Lang;
  isOffline: boolean;
  /** "suggest" для гостя («Предложить»), "control" для создателя/соведущего («В очередь» / «Сейчас»). */
  mode?: "suggest" | "control";
  onSuggestTrack?: (track: TrackRef) => Promise<void>;
  onSuggestCollection?: (tracks: TrackRef[], title: string) => Promise<void>;
  onQueueTrack?: (track: TrackRef) => Promise<void>;
  onPlayNowTrack?: (track: TrackRef) => Promise<void>;
  onQueueCollection?: (tracks: TrackRef[], title: string) => Promise<void>;
  onPlayNowCollection?: (tracks: TrackRef[], title: string) => Promise<void>;
}

const ROOM_SEARCH_TABS: Array<{ id: Exclude<SearchCategory, "artists">; ru: string; en: string }> = [
  { id: "all", ru: "Все", en: "All" },
  { id: "tracks", ru: "Треки", en: "Tracks" },
  { id: "albums", ru: "Альбомы", en: "Albums" },
  { id: "playlists", ru: "Плейлисты", en: "Playlists" },
];

const DROPDOWN_CLOSE_MS = 140;

function SearchRowsSkeleton() {
  return (
    <div className={styles.skelList} aria-busy="true">
      {[0, 1, 2, 3].map((i) => (
        <div key={i} className={styles.skelRow}>
          <div className={`${styles.skelBlock} ${styles.skelArt}`} />
          <div className={styles.skelMeta}>
            <div className={styles.skelBlock} style={{ width: `${60 - i * 7}%`, height: 13 }} />
            <div className={styles.skelBlock} style={{ width: `${38 - i * 4}%`, height: 11 }} />
          </div>
          <div className={`${styles.skelBlock} ${styles.skelBtn}`} />
        </div>
      ))}
    </div>
  );
}

export function RoomSuggestSearch({
  lang,
  isOffline,
  mode = "suggest",
  onSuggestTrack,
  onSuggestCollection,
  onQueueTrack,
  onPlayNowTrack,
  onQueueCollection,
  onPlayNowCollection,
}: RoomSuggestSearchProps) {
  const ru = lang === "ru";
  const isControl = mode === "control";
  const { searchProvider } = useSearch();

  const [query, setQuery] = useState("");
  const [provider, setProvider] = useState<string>(() =>
    SEARCH_PLATFORMS.some((p) => p.key === searchProvider) ? searchProvider : "soundcloud",
  );
  const [category, setCategory] = useState<Exclude<SearchCategory, "artists">>("all");

  // Плавное открытие/закрытие выпадающего списка платформ (delayed unmount)
  const [dropdownMounted, setDropdownMounted] = useState(false);
  const [dropdownClosing, setDropdownClosing] = useState(false);
  const dropdownTimerRef = useRef<number | null>(null);
  const dropdownRef = useRef<HTMLDivElement | null>(null);

  const openDropdown = useCallback(() => {
    if (dropdownTimerRef.current) {
      window.clearTimeout(dropdownTimerRef.current);
      dropdownTimerRef.current = null;
    }
    setDropdownClosing(false);
    setDropdownMounted(true);
  }, []);

  const closeDropdown = useCallback(() => {
    if (!dropdownMounted || dropdownClosing) return;
    setDropdownClosing(true);
    dropdownTimerRef.current = window.setTimeout(() => {
      setDropdownMounted(false);
      setDropdownClosing(false);
      dropdownTimerRef.current = null;
    }, DROPDOWN_CLOSE_MS);
  }, [dropdownMounted, dropdownClosing]);

  const toggleDropdown = useCallback(() => {
    if (dropdownMounted && !dropdownClosing) {
      closeDropdown();
    } else {
      openDropdown();
    }
  }, [dropdownMounted, dropdownClosing, closeDropdown, openDropdown]);

  useEffect(() => {
    return () => {
      if (dropdownTimerRef.current) window.clearTimeout(dropdownTimerRef.current);
    };
  }, []);

  const [busyKeys, setBusyKeys] = useState<Record<string, boolean>>({});
  const [sentKeys, setSentKeys] = useState<Record<string, boolean>>({});

  // Предпросмотр альбома/плейлиста прямо внутри блока
  const [previewCollection, setPreviewCollection] = useState<{
    item: CollectionItem;
    playlist: Playlist | null;
    loading: boolean;
  } | null>(null);
  const previewReqIdRef = useRef(0);

  useEffect(() => {
    if (!dropdownMounted) return;
    const onDown = (e: MouseEvent) => {
      if (dropdownRef.current && !dropdownRef.current.contains(e.target as Node)) {
        closeDropdown();
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") closeDropdown();
    };
    window.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
    };
  }, [dropdownMounted, closeDropdown]);

  // Сбрасываем предпросмотр альбома при изменении запроса или платформы
  useEffect(() => {
    previewReqIdRef.current += 1;
    setPreviewCollection(null);
  }, [query, provider]);

  const {
    results,
    collections,
    allTracks,
    allAlbums,
    allPlaylists,
    loading,
    message,
    error,
  } = useSearchExecution(query, provider, category, lang, isOffline);

  const currentPlatform =
    SEARCH_PLATFORMS.find((p) => p.key === provider) ?? SEARCH_PLATFORMS[0];

  const runTrackAction = async (tr: TrackRef, action: "suggest" | "queue" | "play") => {
    const key = `${action}:${trackKey(tr)}`;
    if (busyKeys[key]) return;
    setBusyKeys((prev) => ({ ...prev, [key]: true }));
    try {
      if (action === "suggest") {
        await onSuggestTrack?.(tr);
      } else if (action === "queue") {
        await onQueueTrack?.(tr);
      } else {
        await onPlayNowTrack?.(tr);
      }
      setSentKeys((prev) => ({ ...prev, [key]: true }));
    } finally {
      setBusyKeys((prev) => ({ ...prev, [key]: false }));
    }
  };

  const runCollectionItemAction = async (
    item: CollectionItem,
    action: "suggest" | "queue" | "play",
  ) => {
    const key = `${action}:col:${item.web_url}`;
    if (busyKeys[key]) return;
    setBusyKeys((prev) => ({ ...prev, [key]: true }));
    try {
      const pl = await api.previewPlaylistUrl(item.web_url);
      const cleanTracks = (pl.tracks || [])
        .filter((tr) => tr.provider !== "local" && !(tr.web_url?.startsWith("file://") ?? false))
        .slice(0, 50);
      if (cleanTracks.length === 0) return;
      const title = item.title || pl.title;
      if (action === "suggest") {
        await onSuggestCollection?.(cleanTracks, title);
      } else if (action === "queue") {
        await onQueueCollection?.(cleanTracks, title);
      } else {
        await onPlayNowCollection?.(cleanTracks, title);
      }
      setSentKeys((prev) => ({ ...prev, [key]: true }));
    } finally {
      setBusyKeys((prev) => ({ ...prev, [key]: false }));
    }
  };

  const runLoadedPlaylistAction = async (
    pl: Playlist,
    fallbackTitle: string,
    action: "suggest" | "queue" | "play",
  ) => {
    const key = `${action}:col:${pl.source_url || pl.id}`;
    if (busyKeys[key]) return;
    const cleanTracks = (pl.tracks || [])
      .filter((tr) => tr.provider !== "local" && !(tr.web_url?.startsWith("file://") ?? false))
      .slice(0, 50);
    if (cleanTracks.length === 0) return;
    setBusyKeys((prev) => ({ ...prev, [key]: true }));
    try {
      const title = pl.title || fallbackTitle;
      if (action === "suggest") {
        await onSuggestCollection?.(cleanTracks, title);
      } else if (action === "queue") {
        await onQueueCollection?.(cleanTracks, title);
      } else {
        await onPlayNowCollection?.(cleanTracks, title);
      }
      setSentKeys((prev) => ({ ...prev, [key]: true }));
    } finally {
      setBusyKeys((prev) => ({ ...prev, [key]: false }));
    }
  };

  const handleOpenPreview = async (item: CollectionItem) => {
    const reqId = ++previewReqIdRef.current;
    setPreviewCollection({ item, playlist: null, loading: true });
    try {
      const pl = await api.previewPlaylistUrl(item.web_url);
      if (previewReqIdRef.current !== reqId) return;
      setPreviewCollection({ item, playlist: pl, loading: false });
    } catch {
      if (previewReqIdRef.current !== reqId) return;
      setPreviewCollection(null);
    }
  };

  const hasQuery = Boolean(query.trim());

  const shownTracks =
    category === "all"
      ? allTracks.filter((tr) => tr.provider !== "local").slice(0, 12)
      : category === "tracks"
        ? results.filter((tr) => tr.provider !== "local").slice(0, 24)
        : [];
  const shownAlbums =
    category === "all"
      ? allAlbums.slice(0, 6)
      : category === "albums"
        ? collections.slice(0, 16)
        : [];
  const shownPlaylists =
    category === "all"
      ? allPlaylists.slice(0, 4)
      : category === "playlists"
        ? collections.slice(0, 16)
        : [];

  const hasAnyResults =
    shownAlbums.length > 0 || shownPlaylists.length > 0 || shownTracks.length > 0;

  const renderTrackButtons = (tr: TrackRef) => {
    if (isControl) {
      const qKey = `queue:${trackKey(tr)}`;
      const pKey = `play:${trackKey(tr)}`;
      const isQueued = Boolean(sentKeys[qKey]);
      return (
        <div className={styles.rowActions}>
          <button
            type="button"
            className="comm-mini-btn accept"
            disabled={Boolean(busyKeys[qKey])}
            onClick={() => void runTrackAction(tr, "queue")}
          >
            {isQueued ? (ru ? "В очереди ✓" : "Queued ✓") : ru ? "В очередь" : "Queue"}
          </button>
          <button
            type="button"
            className="comm-mini-btn"
            disabled={Boolean(busyKeys[pKey])}
            onClick={() => void runTrackAction(tr, "play")}
          >
            {ru ? "Сейчас" : "Play now"}
          </button>
        </div>
      );
    }
    const sKey = `suggest:${trackKey(tr)}`;
    const isSent = Boolean(sentKeys[sKey]);
    return (
      <button
        type="button"
        className="comm-mini-btn accept"
        disabled={Boolean(busyKeys[sKey])}
        onClick={() => void runTrackAction(tr, "suggest")}
      >
        {isSent ? (ru ? "Предложено ✓" : "Sent ✓") : ru ? "Предложить" : "Suggest"}
      </button>
    );
  };

  const renderCollectionRow = (item: CollectionItem, idx: number) => {
    const countLabel =
      typeof item.track_count === "number" && item.track_count > 0
        ? ru
          ? `${item.track_count} треков`
          : `${item.track_count} tracks`
        : item.kind === "album"
          ? ru
            ? "Альбом"
            : "Album"
          : ru
            ? "Плейлист"
            : "Playlist";

    const qKey = `queue:col:${item.web_url}`;
    const pKey = `play:col:${item.web_url}`;
    const sKey = `suggest:col:${item.web_url}`;

    return (
      <div
        key={item.web_url || `${item.provider}:${item.id}`}
        className={`${styles.collectionRow} ${styles.itemEnter}`}
        style={idx < 8 ? { animationDelay: `${idx * 14}ms` } : undefined}
      >
        <Artwork url={item.artwork_url} alt={item.title} size={46} className="room-sugg-art" />
        <div className={styles.collectionMeta}>
          <div className={styles.collectionTitle} title={item.title}>
            {item.title}
          </div>
          <div className={styles.collectionSub}>
            {[item.subtitle, countLabel].filter(Boolean).join(" · ")}
          </div>
        </div>
        <div className={styles.rowActions}>
          <button
            type="button"
            className="comm-mini-btn"
            onClick={() => void handleOpenPreview(item)}
          >
            {ru ? "Треки" : "Tracks"}
          </button>
          {isControl ? (
            <>
              <button
                type="button"
                className="comm-mini-btn accept"
                disabled={Boolean(busyKeys[qKey])}
                onClick={() => void runCollectionItemAction(item, "queue")}
              >
                {busyKeys[qKey]
                  ? ru
                    ? "Загрузка..."
                    : "Loading..."
                  : sentKeys[qKey]
                    ? ru
                      ? "В очереди ✓"
                      : "Queued ✓"
                    : ru
                      ? "В очередь"
                      : "Queue"}
              </button>
              <button
                type="button"
                className="comm-mini-btn"
                disabled={Boolean(busyKeys[pKey])}
                onClick={() => void runCollectionItemAction(item, "play")}
              >
                {busyKeys[pKey] ? "…" : ru ? "Сейчас" : "Play now"}
              </button>
            </>
          ) : (
            <button
              type="button"
              className="comm-mini-btn accept"
              disabled={Boolean(busyKeys[sKey])}
              onClick={() => void runCollectionItemAction(item, "suggest")}
            >
              {busyKeys[sKey]
                ? ru
                  ? "Загрузка..."
                  : "Loading..."
                : sentKeys[sKey]
                  ? ru
                    ? "Предложено ✓"
                    : "Sent ✓"
                  : item.kind === "album"
                    ? ru
                      ? "Предложить альбом"
                      : "Suggest album"
                    : ru
                      ? "Предложить"
                      : "Suggest"}
            </button>
          )}
        </div>
      </div>
    );
  };

  const showCats = hasQuery && !previewCollection;
  const showBody = hasQuery || Boolean(previewCollection);

  return (
    <div className={styles.wrap}>
      {/* Строка поиска + выбор платформы */}
      <div className={styles.barRow}>
        <div className={styles.inputWrap}>
          <span className={styles.searchIcon}>
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
              <circle cx="11" cy="11" r="8" />
              <line x1="21" y1="21" x2="16.65" y2="16.65" />
            </svg>
          </span>
          <input
            type="text"
            className={styles.input}
            placeholder={
              ru
                ? "Найти трек, альбом или плейлист..."
                : "Search track, album or playlist..."
            }
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            autoComplete="off"
            spellCheck={false}
          />
          {query && (
            <button
              type="button"
              className={styles.clearBtn}
              onClick={() => setQuery("")}
              aria-label="Clear"
            >
              ✕
            </button>
          )}
        </div>

        <div className={styles.platformWrap} ref={dropdownRef}>
          <button
            type="button"
            className={styles.platformBtn}
            onClick={toggleDropdown}
            aria-expanded={dropdownMounted && !dropdownClosing}
            title={ru ? "Выбрать платформу поиска" : "Choose search platform"}
          >
            <PlatformIcon
              kind={currentPlatform.key}
              size={15}
              color={currentPlatform.color}
            />
            <span>{currentPlatform.label}</span>
            <svg
              className={`${styles.chevron} ${dropdownMounted && !dropdownClosing ? styles.chevronOpen : ""}`}
              width="12"
              height="12"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              strokeWidth="2.4"
              strokeLinecap="round"
              strokeLinejoin="round"
            >
              <polyline points="6 9 12 15 18 9" />
            </svg>
          </button>

          {dropdownMounted && (
            <div
              className={`${styles.platformDropdown} ${dropdownClosing ? styles.platformDropdownClosing : ""}`}
              role="menu"
            >
              {SEARCH_PLATFORMS.map((p) => (
                <button
                  key={p.key}
                  type="button"
                  role="menuitem"
                  className={`${styles.platformOpt} ${p.key === provider ? styles.platformOptActive : ""}`}
                  onClick={() => {
                    setProvider(p.key);
                    closeDropdown();
                  }}
                >
                  <PlatformIcon kind={p.key} size={16} color={p.color} />
                  <span>{p.label}</span>
                </button>
              ))}
            </div>
          )}
        </div>
      </div>

      {/* Вкладки категорий с плавным раскрытием 0fr ↔ 1fr */}
      <div className={`${styles.collapseWrap} ${showCats ? styles.collapseOpen : ""}`}>
        <div className={styles.collapseInner}>
          <div className={styles.catRow}>
            {ROOM_SEARCH_TABS.map((tab) => (
              <button
                key={tab.id}
                type="button"
                className={`${styles.catPill} ${category === tab.id ? styles.catPillActive : ""}`}
                onClick={() => setCategory(tab.id)}
              >
                {ru ? tab.ru : tab.en}
              </button>
            ))}
          </div>
        </div>
      </div>

      {/* Тело результатов / предпросмотра альбома с плавным раскрытием 0fr ↔ 1fr */}
      <div className={`${styles.collapseWrap} ${showBody ? styles.collapseOpen : ""}`}>
        <div className={styles.collapseInner}>
          {previewCollection ? (
            <div key={`preview:${previewCollection.item.web_url}`} className={`${styles.results} ${styles.panelEnter}`}>
              <div className={styles.previewHeader}>
                <div className={styles.previewInfo}>
                  <button
                    type="button"
                    className="comm-mini-btn"
                    onClick={() => setPreviewCollection(null)}
                  >
                    {ru ? "← Назад" : "← Back"}
                  </button>
                  <Artwork
                    url={previewCollection.playlist?.cover_url || previewCollection.item.artwork_url}
                    alt={previewCollection.item.title}
                    size={40}
                    className="room-sugg-art"
                  />
                  <div className={styles.collectionMeta}>
                    <div className={styles.collectionTitle}>{previewCollection.item.title}</div>
                    <div className={styles.collectionSub}>
                      {previewCollection.loading
                        ? ru
                          ? "Загружаем треки..."
                          : "Loading tracks..."
                        : ru
                          ? `${previewCollection.playlist?.tracks.length ?? 0} треков`
                          : `${previewCollection.playlist?.tracks.length ?? 0} tracks`}
                    </div>
                  </div>
                </div>
                {previewCollection.playlist && previewCollection.playlist.tracks.length > 0 && (
                  <div className={styles.rowActions}>
                    {isControl ? (
                      <>
                        <button
                          type="button"
                          className="comm-mini-btn accept"
                          disabled={Boolean(
                            busyKeys[`queue:col:${previewCollection.playlist.source_url || previewCollection.playlist.id}`],
                          )}
                          onClick={() =>
                            void runLoadedPlaylistAction(
                              previewCollection.playlist!,
                              previewCollection.item.title,
                              "queue",
                            )
                          }
                        >
                          {sentKeys[`queue:col:${previewCollection.playlist.source_url || previewCollection.playlist.id}`]
                            ? ru
                              ? "В очереди ✓"
                              : "Queued ✓"
                            : ru
                              ? "Весь в очередь"
                              : "Queue all"}
                        </button>
                        <button
                          type="button"
                          className="comm-mini-btn"
                          disabled={Boolean(
                            busyKeys[`play:col:${previewCollection.playlist.source_url || previewCollection.playlist.id}`],
                          )}
                          onClick={() =>
                            void runLoadedPlaylistAction(
                              previewCollection.playlist!,
                              previewCollection.item.title,
                              "play",
                            )
                          }
                        >
                          {ru ? "Включить сейчас" : "Play now"}
                        </button>
                      </>
                    ) : (
                      <button
                        type="button"
                        className="comm-mini-btn accept"
                        disabled={Boolean(
                          busyKeys[`suggest:col:${previewCollection.playlist.source_url || previewCollection.playlist.id}`],
                        )}
                        onClick={() =>
                          void runLoadedPlaylistAction(
                            previewCollection.playlist!,
                            previewCollection.item.title,
                            "suggest",
                          )
                        }
                      >
                        {sentKeys[`suggest:col:${previewCollection.playlist.source_url || previewCollection.playlist.id}`]
                          ? ru
                            ? "Предложено ✓"
                            : "Sent ✓"
                          : ru
                            ? "Предложить весь альбом"
                            : "Suggest entire album"}
                      </button>
                    )}
                  </div>
                )}
              </div>

              {previewCollection.loading ? (
                <SearchRowsSkeleton />
              ) : (
                previewCollection.playlist?.tracks
                  .filter((tr) => tr.provider !== "local")
                  .map((tr, idx) => (
                    <div
                      key={trackKey(tr)}
                      className={`room-sugg-row ${styles.itemEnter}`}
                      style={idx < 8 ? { animationDelay: `${idx * 14}ms` } : undefined}
                    >
                      <Artwork url={tr.artwork_url} alt={tr.title} size={38} className="room-sugg-art" />
                      <div className="room-sugg-meta">
                        <div className="room-sugg-title">{tr.title}</div>
                        <div className="room-sugg-artist">{artistLabel(tr.artists)}</div>
                      </div>
                      {renderTrackButtons(tr)}
                    </div>
                  ))
              )}
            </div>
          ) : hasQuery ? (
            <div className={`${styles.results} ${loading && hasAnyResults ? styles.resultsFetching : ""}`}>
              {loading && !hasAnyResults ? (
                <SearchRowsSkeleton />
              ) : error && !hasAnyResults ? (
                <div className={styles.emptyHint}>{error}</div>
              ) : !loading && !hasAnyResults ? (
                <div className={styles.emptyHint}>
                  {message || (ru ? "Ничего не найдено" : "Nothing found")}
                </div>
              ) : (
                <div key={`${category}:${provider}`} className={styles.panelEnter}>
                  {shownAlbums.length > 0 && (
                    <div className={styles.group}>
                      {category === "all" && (
                        <div className={styles.groupLabel}>{ru ? "Альбомы" : "Albums"}</div>
                      )}
                      {shownAlbums.map((item, idx) => renderCollectionRow(item, idx))}
                    </div>
                  )}

                  {shownPlaylists.length > 0 && (
                    <div className={styles.group}>
                      {category === "all" && (
                        <div className={styles.groupLabel}>{ru ? "Плейлисты" : "Playlists"}</div>
                      )}
                      {shownPlaylists.map((item, idx) => renderCollectionRow(item, idx))}
                    </div>
                  )}

                  {shownTracks.length > 0 && (
                    <div className={styles.group}>
                      {category === "all" && (
                        <div className={styles.groupLabel}>{ru ? "Треки" : "Tracks"}</div>
                      )}
                      {shownTracks.map((tr, idx) => (
                        <div
                          key={trackKey(tr)}
                          className={`room-sugg-row ${styles.itemEnter}`}
                          style={idx < 8 ? { animationDelay: `${idx * 14}ms` } : undefined}
                        >
                          <Artwork url={tr.artwork_url} alt={tr.title} size={40} className="room-sugg-art" />
                          <div className="room-sugg-meta">
                            <div className="room-sugg-title">{tr.title}</div>
                            <div className="room-sugg-artist">{artistLabel(tr.artists)}</div>
                          </div>
                          {renderTrackButtons(tr)}
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              )}
            </div>
          ) : null}
        </div>
      </div>
    </div>
  );
}

/** Строка предложенного трека или альбома (единая для хоста и гостя, с плавным раскрытием треклиста) */
export function RoomSuggestionRow({
  suggestion,
  lang,
  artSize = 42,
  actions,
}: {
  suggestion: RoomTrackSuggestion;
  lang: Lang;
  artSize?: number;
  actions: React.ReactNode;
}) {
  const ru = lang === "ru";
  const [expanded, setExpanded] = useState(false);
  // Свёрнутый альбом треки не рисует; после первого раскрытия они остаются ради плавного сворачивания
  const wasExpandedRef = useRef(false);
  if (expanded) wasExpandedRef.current = true;
  const collectionTracks = suggestion.tracks ?? [];
  const isCollection = Boolean(suggestion.collection_title || collectionTracks.length > 1);
  const displayTitle = suggestion.collection_title || suggestion.track.title;
  const trackCount = collectionTracks.length || 1;
  const authorName = suggestion.suggested_by.display_name || suggestion.suggested_by.username;

  return (
    <div className={styles.suggCardWrap}>
      <div className="room-sugg-row">
        <Artwork
          url={suggestion.track.artwork_url}
          alt={displayTitle}
          size={artSize}
          className="room-sugg-art"
        />
        <div className="room-sugg-meta">
          <div className={styles.suggTitleLine}>
            <div className="room-sugg-title" title={displayTitle}>
              {displayTitle}
            </div>
            {isCollection && (
              <span className={styles.suggBadge}>
                {ru ? `Альбом · ${trackCount}` : `Album · ${trackCount}`}
              </span>
            )}
          </div>
          <div className="room-sugg-artist">
            {artistLabel(suggestion.track.artists)} · {ru ? "от" : "by"} {authorName}
          </div>
          {isCollection && collectionTracks.length > 1 && (
            <button
              type="button"
              className={styles.suggExpandBtn}
              onClick={() => setExpanded((v) => !v)}
            >
              {expanded
                ? ru
                  ? "Скрыть треки ▴"
                  : "Hide tracks ▴"
                : ru
                  ? `Показать треки (${collectionTracks.length}) ▾`
                  : `Show tracks (${collectionTracks.length}) ▾`}
            </button>
          )}
        </div>
        {actions}
      </div>

      {collectionTracks.length > 0 && (
        <div className={`${styles.collapseWrap} ${expanded ? styles.collapseOpen : ""}`}>
          <div className={styles.collapseInner}>
            <div className={styles.suggTrackList}>
              {wasExpandedRef.current && collectionTracks.map((tr, idx) => (
                <div key={`${tr.provider}:${tr.id}:${idx}`} className={styles.suggTrackMini}>
                  <span className={styles.suggTrackNum}>{idx + 1}.</span>
                  <span className={styles.suggTrackName}>
                    {tr.title} — {artistLabel(tr.artists)}
                  </span>
                </div>
              ))}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
