import { memo, useMemo, useRef, useState, type ChangeEvent } from "react";
import { useLibrary, usePlaybackState, usePlayingTrackKey, useSession, useToastActions } from "../../../store";
import { PlatformIcon } from "../../../components/PlatformIcon";
import { trackKey } from "../../../lib/utils";
import {
  SEARCH_PLATFORMS,
  useSearchExecution,
  type SearchCategory,
} from "../../search/index";
import type { CollectionItem, TrackRef } from "../../../api/types";
import { compressImageFileToDataUrl } from "./storage";
import { GlassSelect } from "./GlassSelect";
import {
  MAX_CARDS_PER_BOARD,
  cardFromCollection,
  cardFromCustomImage,
  cardFromTrack,
  tierArtworkSrc,
  type TierCardItem,
} from "./types";
import styles from "./TierList.module.css";

function TrackThumb({
  url,
  title,
  isPlaying,
  onToggle,
}: {
  url: string | null | undefined;
  title: string;
  isPlaying: boolean;
  onToggle: () => void;
}) {
  const src = tierArtworkSrc(url);
  return (
    <div
      className={`${styles.resultThumbWrap} ${isPlaying ? styles.resultThumbPlaying : ""}`}
      onClick={(e) => {
        e.stopPropagation();
        onToggle();
      }}
    >
      {src ? (
        <img className={styles.resultThumb} src={src} alt="" loading="lazy" decoding="async" />
      ) : (
        <span className={styles.cardArtFallback}>{(title[0] || "♪").toUpperCase()}</span>
      )}
      <div className={styles.resultThumbOverlay}>
        <span className={styles.nativePlayCircle}>
          {isPlaying ? (
            <svg width="10" height="10" viewBox="0 0 24 24" fill="currentColor">
              <rect x="5" y="4" width="4.5" height="16" rx="1.2" />
              <rect x="14.5" y="4" width="4.5" height="16" rx="1.2" />
            </svg>
          ) : (
            <svg width="10" height="10" viewBox="0 0 24 24" fill="currentColor" style={{ marginLeft: 1.5 }}>
              <polygon points="6 4 20 12 6 20 6 4" />
            </svg>
          )}
        </span>
      </div>
    </div>
  );
}

type SourceTab = "search" | "library" | "queue" | "upload";

interface TierPoolSourcesProps {
  existingIds: Set<string>;
  onAddCards: (cards: TierCardItem[]) => void;
  onPlayTrack: (track: TrackRef) => void;
}

export const TierPoolSources = memo(function TierPoolSources({
  existingIds,
  onAddCards,
  onPlayTrack,
}: TierPoolSourcesProps) {
  const { lang, serverOffline } = useSession();
  const { library, playlists } = useLibrary();
  const { nowPlaying, queue } = usePlaybackState();
  const playingTrackKey = usePlayingTrackKey();
  const { showToast } = useToastActions();
  const ru = lang === "ru";

  const [tab, setTab] = useState<SourceTab>("search");
  const [query, setQuery] = useState("");
  const [provider, setProvider] = useState<string>("soundcloud");
  const [category, setCategory] = useState<SearchCategory>("tracks");
  const [selectedPlaylistId, setSelectedPlaylistId] = useState<string>("__liked__");
  const [libraryFilter, setLibraryFilter] = useState("");
  const [libraryVisibleCount, setLibraryVisibleCount] = useState(80);
  const [queueVisibleCount, setQueueVisibleCount] = useState(80);
  const [uploading, setUploading] = useState(false);
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  const search = useSearchExecution(
    tab === "search" ? query : "",
    provider,
    category,
    lang,
    serverOffline,
  );

  const searchTracks: TrackRef[] = useMemo(() => {
    if (category === "tracks") return search.results;
    if (category === "all") return search.allTracks;
    return [];
  }, [category, search.allTracks, search.results]);

  const searchCollections: CollectionItem[] = useMemo(() => {
    if (category === "albums" || category === "artists") return search.collections;
    if (category === "all") return [...search.allAlbums, ...search.allArtists];
    return [];
  }, [category, search.allAlbums, search.allArtists, search.collections]);

  const selectedLibraryTracks: TrackRef[] = useMemo(() => {
    const base =
      selectedPlaylistId === "__liked__"
        ? library
        : (playlists.find((p) => p.id === selectedPlaylistId)?.tracks ?? []);
    const q = libraryFilter.trim().toLowerCase();
    if (!q) return base;
    return base.filter((t) => {
      const title = (t.title || "").toLowerCase();
      const artists = Array.isArray(t.artists) ? t.artists.join(" ").toLowerCase() : "";
      return title.includes(q) || artists.includes(q);
    });
  }, [library, playlists, selectedPlaylistId, libraryFilter]);

  const queueTracks: TrackRef[] = useMemo(() => {
    const out: TrackRef[] = [];
    const seen = new Set<string>();
    const pushIfNew = (t: TrackRef | null | undefined) => {
      if (!t) return;
      const card = cardFromTrack(t);
      if (!seen.has(card.id)) {
        seen.add(card.id);
        out.push(t);
      }
    };
    pushIfNew(nowPlaying);
    for (const t of queue) pushIfNew(t);
    return out;
  }, [nowPlaying, queue]);

  const remainingCapacity = Math.max(0, MAX_CARDS_PER_BOARD - existingIds.size);

  const handleBulkAddTracks = (tracks: TrackRef[]) => {
    if (remainingCapacity <= 0) {
      showToast(
        ru
          ? `Достигнут лимит доски (${MAX_CARDS_PER_BOARD} карточек)`
          : `Board limit reached (${MAX_CARDS_PER_BOARD} cards)`,
        true,
      );
      return;
    }
    const candidates = tracks
      .map(cardFromTrack)
      .filter((c) => !existingIds.has(c.id));
    if (candidates.length === 0) {
      showToast(ru ? "Все эти треки уже в тир-листе" : "All these tracks are already added");
      return;
    }
    const cards = candidates.slice(0, remainingCapacity);
    onAddCards(cards);
    if (candidates.length > cards.length) {
      showToast(
        ru
          ? `Добавлено ${cards.length} (лимит доски — ${MAX_CARDS_PER_BOARD})`
          : `Added ${cards.length} (board limit is ${MAX_CARDS_PER_BOARD})`,
      );
    } else {
      showToast(
        ru ? `Добавлено в пул: ${cards.length}` : `Added to pool: ${cards.length}`,
      );
    }
  };

  const handleUploadFiles = async (e: ChangeEvent<HTMLInputElement>) => {
    const files = Array.from(e.target.files || []);
    e.target.value = "";
    if (files.length === 0) return;

    const validFiles = files
      .filter((f) => /^image\/(png|jpeg|webp|gif)$/i.test(f.type))
      .slice(0, 20);
    if (validFiles.length === 0) {
      showToast(ru ? "Поддерживаются PNG, JPEG, WebP и GIF" : "Only PNG, JPEG, WebP, GIF supported", true);
      return;
    }

    setUploading(true);
    try {
      const added: TierCardItem[] = [];
      for (const file of validFiles) {
        try {
          const dataUrl = await compressImageFileToDataUrl(file);
          added.push(cardFromCustomImage(file.name, dataUrl));
        } catch {
          // пропускаем повреждённый файл
        }
      }
      if (added.length > 0) {
        onAddCards(added);
        showToast(ru ? `Загружено картинок: ${added.length}` : `Images added: ${added.length}`);
      }
    } finally {
      setUploading(false);
    }
  };

  return (
    <div className={styles.pickerSection}>
      <div className={styles.sectionHead}>
        <div className={styles.sectionTitle}>
          {ru ? "Добавить в тир-лист" : "Add to tier list"}
        </div>
        <div className={styles.sourceTabs} role="tablist">
          {(
            [
              ["search", ru ? "Поиск" : "Search"],
              ["library", ru ? "Моя библиотека" : "My Library"],
              ["queue", ru ? "Сейчас / Очередь" : "Now Playing / Queue"],
              ["upload", ru ? "Свои картинки" : "Upload Images"],
            ] as Array<[SourceTab, string]>
          ).map(([id, label]) => (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={tab === id}
              className={`${styles.sourceTab} ${tab === id ? styles.sourceTabActive : ""}`}
              onClick={() => setTab(id)}
            >
              {label}
            </button>
          ))}
        </div>
      </div>

      {tab === "search" && (
        <div className={styles.searchControls}>
          <div className={styles.searchRow}>
            <div className={styles.searchInputWrap}>
              <svg
                className={styles.searchIcon}
                width="15"
                height="15"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                strokeWidth="2"
                strokeLinecap="round"
                strokeLinejoin="round"
              >
                <circle cx="11" cy="11" r="8" />
                <line x1="21" y1="21" x2="16.65" y2="16.65" />
              </svg>
              <input
                type="text"
                className={styles.searchInput}
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder={
                  ru
                    ? "Поиск трека, альбома, артиста или ссылка на трек..."
                    : "Search track, album, artist or paste track URL..."
                }
              />
            </div>

            <div className={styles.sourceTabs}>
              {(
                [
                  ["tracks", ru ? "Треки" : "Tracks"],
                  ["albums", ru ? "Альбомы" : "Albums"],
                  ["artists", ru ? "Артисты" : "Artists"],
                ] as Array<[SearchCategory, string]>
              ).map(([cat, label]) => (
                <button
                  key={cat}
                  type="button"
                  className={`${styles.sourceTab} ${category === cat ? styles.sourceTabActive : ""}`}
                  onClick={() => setCategory(cat)}
                >
                  {label}
                </button>
              ))}
            </div>
          </div>

          <div className={styles.platformRow}>
            {SEARCH_PLATFORMS.map((p) => {
              const active = provider === p.key;
              return (
                <button
                  key={p.key}
                  type="button"
                  className={`${styles.platformBtn} ${active ? styles.platformBtnActive : ""}`}
                  onClick={() => setProvider(p.key)}
                >
                  <PlatformIcon
                    kind={p.key}
                    size={14}
                    color={active ? p.color : undefined}
                  />
                  <span>{p.label}</span>
                </button>
              );
            })}
          </div>

          {serverOffline ? (
            <div className={styles.poolEmpty}>
              {ru
                ? "Нет связи с сервером Vessel — поиск недоступен в офлайн-режиме."
                : "Offline — search is unavailable without server connection."}
            </div>
          ) : !query.trim() ? (
            <div className={styles.poolEmpty}>
              {ru
                ? "Начните вводить название трека, артиста или вставьте ссылку — затем нажмите «+», чтобы закинуть обложку в тир-лист."
                : "Type a track, album or artist name — then click «+» to add it to your tier list."}
            </div>
          ) : search.error && searchTracks.length === 0 && searchCollections.length === 0 ? (
            <div className={styles.poolEmpty}>
              <div>{ru ? "Не удалось выполнить поиск (сервер или площадка временно недоступны)." : "Search failed — please try again."}</div>
              <button
                type="button"
                className={styles.btn}
                style={{ marginTop: 10 }}
                onClick={() => search.retry()}
              >
                {ru ? "Повторить" : "Retry"}
              </button>
            </div>
          ) : search.loading ? (
            <div className={styles.poolEmpty}>
              {ru ? "Ищем музыку..." : "Searching..."}
            </div>
          ) : searchTracks.length === 0 && searchCollections.length === 0 ? (
            <div className={styles.poolEmpty}>
              {search.message || (ru ? "Ничего не найдено" : "No results found")}
            </div>
          ) : (
            <div className={styles.resultsGrid}>
              {searchTracks.slice(0, 24).map((track) => {
                const card = cardFromTrack(track);
                const added = existingIds.has(card.id);
                const isPlaying = Boolean(playingTrackKey && trackKey(track) === playingTrackKey);
                return (
                  <div
                    key={card.id}
                    className={`${styles.resultItem} ${isPlaying ? styles.resultItemNow : ""}`}
                    onClick={() => onPlayTrack(track)}
                    style={{ cursor: "pointer" }}
                  >
                    <TrackThumb
                      url={track.artwork_url}
                      title={track.title}
                      isPlaying={isPlaying}
                      onToggle={() => onPlayTrack(track)}
                    />
                    <div className={styles.resultText}>
                      <div className={styles.resultTitle}>{track.title}</div>
                      <div className={styles.resultSub}>{Array.isArray(track.artists) ? track.artists.join(", ") : ""}</div>
                    </div>
                    <button
                      type="button"
                      className={`${styles.resultAddBtn} ${added ? styles.resultAddBtnAdded : ""}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        if (!added) onAddCards([card]);
                      }}
                      aria-label={added ? (ru ? "Уже добавлен" : "Added") : (ru ? "Добавить" : "Add")}
                    >
                      {added ? (
                        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round">
                          <polyline points="5 12.5 10 17.5 19 7" />
                        </svg>
                      ) : (
                        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.3" strokeLinecap="round">
                          <line x1="12" y1="5" x2="12" y2="19" />
                          <line x1="5" y1="12" x2="19" y2="12" />
                        </svg>
                      )}
                    </button>
                  </div>
                );
              })}

              {searchCollections.slice(0, 24).map((col) => {
                const card = cardFromCollection(col);
                const added = existingIds.has(card.id);
                const art = tierArtworkSrc(col.artwork_url);
                return (
                  <div key={card.id} className={styles.resultItem}>
                    <div className={styles.resultThumbWrap}>
                      {art ? (
                        <img className={styles.resultThumb} src={art} alt="" loading="lazy" />
                      ) : (
                        <span className={styles.cardArtFallback}>♪</span>
                      )}
                    </div>
                    <div className={styles.resultText}>
                      <div className={styles.resultTitle}>{col.title}</div>
                      <div className={styles.resultSub}>{col.subtitle || col.provider}</div>
                    </div>
                    <button
                      type="button"
                      className={`${styles.resultAddBtn} ${added ? styles.resultAddBtnAdded : ""}`}
                      onClick={() => {
                        if (!added) onAddCards([card]);
                      }}
                      aria-label={added ? (ru ? "Уже добавлено" : "Added") : (ru ? "Добавить" : "Add")}
                    >
                      {added ? (
                        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round">
                          <polyline points="5 12.5 10 17.5 19 7" />
                        </svg>
                      ) : (
                        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.3" strokeLinecap="round">
                          <line x1="12" y1="5" x2="12" y2="19" />
                          <line x1="5" y1="12" x2="19" y2="12" />
                        </svg>
                      )}
                    </button>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}

      {tab === "library" && (
        <div className={styles.searchControls}>
          <div className={styles.libraryBar}>
            <GlassSelect
              value={selectedPlaylistId}
              ariaLabel={ru ? "Выбрать плейлист" : "Select playlist"}
              options={[
                {
                  value: "__liked__",
                  label: ru ? "Избранное" : "Favorites",
                  badge: String(library.length),
                },
                ...playlists.map((pl) => ({
                  value: pl.id,
                  label: pl.title,
                  badge: String(pl.tracks.length),
                })),
              ]}
              onChange={(nextVal) => {
                setSelectedPlaylistId(nextVal);
                setLibraryVisibleCount(80);
              }}
            />

            <div className={styles.searchInputWrap}>
              <svg
                className={styles.searchIcon}
                width="14"
                height="14"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                strokeWidth="2"
                strokeLinecap="round"
                strokeLinejoin="round"
              >
                <circle cx="11" cy="11" r="8" />
                <line x1="21" y1="21" x2="16.65" y2="16.65" />
              </svg>
              <input
                type="text"
                className={styles.searchInput}
                value={libraryFilter}
                onChange={(e) => {
                  setLibraryFilter(e.target.value);
                  setLibraryVisibleCount(80);
                }}
                placeholder={ru ? "Фильтр по названию или артисту..." : "Filter by title or artist..."}
              />
            </div>

            <button
              type="button"
              className={styles.btn}
              disabled={selectedLibraryTracks.length === 0 || remainingCapacity <= 0}
              onClick={() => handleBulkAddTracks(selectedLibraryTracks)}
            >
              {ru
                ? `Добавить все (${Math.min(selectedLibraryTracks.length, remainingCapacity)})`
                : `Add all (${Math.min(selectedLibraryTracks.length, remainingCapacity)})`}
            </button>
          </div>

          {selectedLibraryTracks.length === 0 ? (
            <div className={styles.poolEmpty}>
              {libraryFilter.trim()
                ? ru
                  ? "Ничего не найдено по фильтру."
                  : "No matching tracks."
                : ru
                  ? "Здесь пока нет треков."
                  : "No tracks here yet."}
            </div>
          ) : (
            <div
              className={styles.resultsGrid}
              onScroll={(e) => {
                const el = e.currentTarget;
                if (
                  libraryVisibleCount < selectedLibraryTracks.length &&
                  el.scrollTop + el.clientHeight >= el.scrollHeight - 160
                ) {
                  setLibraryVisibleCount((c) => Math.min(selectedLibraryTracks.length, c + 80));
                }
              }}
            >
              {selectedLibraryTracks.slice(0, libraryVisibleCount).map((track) => {
                const card = cardFromTrack(track);
                const added = existingIds.has(card.id);
                const isPlaying = Boolean(playingTrackKey && trackKey(track) === playingTrackKey);
                return (
                  <div
                    key={card.id}
                    className={`${styles.resultItem} ${isPlaying ? styles.resultItemNow : ""}`}
                    onClick={() => onPlayTrack(track)}
                    style={{ cursor: "pointer" }}
                  >
                    <TrackThumb
                      url={track.artwork_url}
                      title={track.title}
                      isPlaying={isPlaying}
                      onToggle={() => onPlayTrack(track)}
                    />
                    <div className={styles.resultText}>
                      <div className={styles.resultTitle}>{track.title}</div>
                      <div className={styles.resultSub}>{Array.isArray(track.artists) ? track.artists.join(", ") : ""}</div>
                    </div>
                    <button
                      type="button"
                      className={`${styles.resultAddBtn} ${added ? styles.resultAddBtnAdded : ""}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        if (!added) onAddCards([card]);
                      }}
                    >
                      {added ? (
                        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round">
                          <polyline points="5 12.5 10 17.5 19 7" />
                        </svg>
                      ) : (
                        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.3" strokeLinecap="round">
                          <line x1="12" y1="5" x2="12" y2="19" />
                          <line x1="5" y1="12" x2="19" y2="12" />
                        </svg>
                      )}
                    </button>
                  </div>
                );
              })}
              {libraryVisibleCount < selectedLibraryTracks.length && (
                <button
                  type="button"
                  className={styles.btn}
                  style={{ gridColumn: "1 / -1" }}
                  onClick={() =>
                    setLibraryVisibleCount((c) => Math.min(selectedLibraryTracks.length, c + 120))
                  }
                >
                  {ru
                    ? `Показать ещё (показано ${libraryVisibleCount} из ${selectedLibraryTracks.length})`
                    : `Show more (${libraryVisibleCount} of ${selectedLibraryTracks.length})`}
                </button>
              )}
            </div>
          )}
        </div>
      )}

      {tab === "queue" && (
        <div className={styles.searchControls}>
          <div className={styles.libraryBar}>
            <span className={styles.uploadHint}>
              {ru
                ? `В очереди сейчас: ${queueTracks.length}`
                : `In current queue: ${queueTracks.length}`}
            </span>
            <button
              type="button"
              className={styles.btn}
              disabled={queueTracks.length === 0 || remainingCapacity <= 0}
              onClick={() => handleBulkAddTracks(queueTracks)}
            >
              {ru
                ? `Добавить всю очередь (${Math.min(queueTracks.length, remainingCapacity)})`
                : `Add entire queue (${Math.min(queueTracks.length, remainingCapacity)})`}
            </button>
          </div>
          {queueTracks.length === 0 ? (
            <div className={styles.poolEmpty}>
              {ru ? "Очередь пуста — включите любой трек в Vessel." : "Queue is empty — play any track in Vessel."}
            </div>
          ) : (
            <div
              className={styles.resultsGrid}
              onScroll={(e) => {
                const el = e.currentTarget;
                if (
                  queueVisibleCount < queueTracks.length &&
                  el.scrollTop + el.clientHeight >= el.scrollHeight - 160
                ) {
                  setQueueVisibleCount((c) => Math.min(queueTracks.length, c + 80));
                }
              }}
            >
              {queueTracks.slice(0, queueVisibleCount).map((track) => {
                const card = cardFromTrack(track);
                const added = existingIds.has(card.id);
                const isPlaying = Boolean(playingTrackKey && trackKey(track) === playingTrackKey);
                return (
                  <div
                    key={card.id}
                    className={`${styles.resultItem} ${isPlaying ? styles.resultItemNow : ""}`}
                    onClick={() => onPlayTrack(track)}
                    style={{ cursor: "pointer" }}
                  >
                    <TrackThumb
                      url={track.artwork_url}
                      title={track.title}
                      isPlaying={isPlaying}
                      onToggle={() => onPlayTrack(track)}
                    />
                    <div className={styles.resultText}>
                      <div className={styles.resultTitle}>{track.title}</div>
                      <div className={styles.resultSub}>{Array.isArray(track.artists) ? track.artists.join(", ") : ""}</div>
                    </div>
                    <button
                      type="button"
                      className={`${styles.resultAddBtn} ${added ? styles.resultAddBtnAdded : ""}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        if (!added) onAddCards([card]);
                      }}
                    >
                      {added ? (
                        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round">
                          <polyline points="5 12.5 10 17.5 19 7" />
                        </svg>
                      ) : (
                        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.3" strokeLinecap="round">
                          <line x1="12" y1="5" x2="12" y2="19" />
                          <line x1="5" y1="12" x2="19" y2="12" />
                        </svg>
                      )}
                    </button>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}

      {tab === "upload" && (
        <div>
          <input
            ref={fileInputRef}
            type="file"
            accept="image/png,image/jpeg,image/webp,image/gif"
            multiple
            style={{ display: "none" }}
            onChange={(e) => void handleUploadFiles(e)}
          />
          <button
            type="button"
            className={styles.uploadDrop}
            style={{ width: "100%", border: "none", fontFamily: "inherit" }}
            disabled={uploading}
            onClick={() => fileInputRef.current?.click()}
          >
            <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
              <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
              <polyline points="17 8 12 3 7 8" />
              <line x1="12" y1="3" x2="12" y2="15" />
            </svg>
            <strong>
              {uploading
                ? ru
                  ? "Сжимаем картинки..."
                  : "Processing images..."
                : ru
                  ? "Выбрать картинки с компьютера"
                  : "Choose images from computer"}
            </strong>
            <span className={styles.uploadHint}>
              {ru
                ? "PNG, JPEG, WebP или GIF до 10 МБ — можно выбрать сразу несколько (сохраняются локально)."
                : "PNG, JPEG, WebP or GIF up to 10 MB — multi-select supported (stored locally)."}
            </span>
          </button>
        </div>
      )}
    </div>
  );
});
