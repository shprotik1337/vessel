import type { Playlist, RoomSummary, TrackRef } from "../api/types";

/** Страница-список: плейлист, альбом или одна из системных подборок. */
export interface EditionInfo {
  kind: "playlist" | "album" | "favorites" | "downloads" | "local" | "recent" | "mix";
  /** Постоянный идентификатор: из него скин может вывести свой номер. */
  id: string;
  title: string;
  tracks: TrackRef[];
  description?: string;
  /** Даты есть только у сохранённых списков. */
  createdAtMs?: number;
  updatedAtMs?: number;
}

/**
 * Места на экранах, куда скин может вставить собственный блок, и данные,
 * которые экран туда передаёт. Экраны не знают, какая тема включена: без скина
 * слот ничего не рисует.
 */
export interface ThemeSlotProps {
  /** Всё окно: живой фон под экранами и полноэкранным плеером. */
  "app.backdrop": object;
  /** Имя страницы: скин может набрать его по-своему, иначе остаётся обычный текст. */
  title: { text: string };
  /** Главная: шапка над блоками. */
  "home.masthead": object;
  /** Главная: рубрика над названием рекомендованного трека. */
  "home.recommendation": { track: TrackRef; index: number; tracks: TrackRef[] };
  /** Чарты: шапка раздела. */
  "charts.masthead": { updatedAtMs: number };
  /** Чарты: подпись к позиции. */
  "charts.entry": { rank: number; rankDelta?: number | null; playCount: number };
  /** Поиск: шапка над строкой. */
  "search.masthead": { query: string };
  /** Поиск: сколько найдено в разделе; null, если раздел не запрашивали. */
  "search.count": { count: number | null };
  /** Поиск без запроса: место под рекомендациями. */
  "search.recent": { onSearch: (query: string) => void };
  /** Медиатека: сводка рядом с заголовком. */
  "library.summary": {
    favorites: TrackRef[];
    playlists: Playlist[];
    albums: Playlist[];
    artistCount: number;
  };
  /** Медиатека: рубрика над названием плейлиста или альбома. */
  "library.entry": { playlist: Playlist };
  /** Медиатека, список: правые колонки строки. */
  "library.record": { playlist: Playlist };
  /** Страница списка: начало блока с названием. */
  "edition.head": EditionInfo;
  /** Страница исполнителя: начало блока с именем. */
  "artist.head": { artist: string };
  /** Плееры: идёт ли звук и место записи в очереди, с нуля. */
  "player.signal": { playing: boolean; position: number | null };
  /** Полный экран: шапка текста. line — текущая строка с единицы, total — 0, если текст без времени. */
  "lyrics.head": { line: number; total: number };
  /** Эквалайзер: шапка окна. profile — имя пресета, calibration — его номер в списке, 0 — нет. */
  "equalizer.head": { enabled: boolean; flat: boolean; profile: string | null; calibration: number };
  /** Эквалайзер: органы управления под шапкой. */
  "equalizer.panel": {
    lang: string;
    enabled: boolean;
    onToggle: () => void;
    speed: number;
    speedText: string;
    onSpeed: (rate: number) => void;
    gainDb: number;
    gainText: string;
    onGain: (db: number) => void;
  };
  /** Комната: афиша над списком участников. */
  "room.bill": { room: RoomSummary };
  /** Сообщество: корешок билета на карточке комнаты. */
  "room.ticket": { room: RoomSummary };
  /** Эквалайзер: подписи диапазонов над графиком. */
  "equalizer.scale": object;
}

export type ThemeSlotName = keyof ThemeSlotProps;
