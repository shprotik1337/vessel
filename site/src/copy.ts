import type { PlatformId } from "./logos";

export type Lang = "ru" | "en";

const ru = {
  title: "Vessel: вся музыка в одном плеере",
  nav: { app: "Приложение", platforms: "Площадки", themes: "Темы", pricing: "Тарифы", account: "Кабинет", download: "Скачать" },
  hero: {
    title: ["Хватит держать", "шесть плееров"],
    text: "Вся твоя музыка в одном окне. Даже та, за которую стыдно.",
    prev: "Предыдущий трек",
    next: "Следующий трек",
    covers: "Треки волны",
  },
  get: { windows: "Скачать для Windows", linux: "Скачать для Linux", other: "Другие версии" },
  player: { title: "Обложка красит всё окно", text: "Плеер подстраивается под каждый трек.", alt: "Страница плеера: обложка, управление и очередь" },
  platforms: {
    title: "Шесть площадок, один плеер",
    text: "Ищи везде сразу и собирай плейлисты из чего угодно.",
    items: {
      youtube_music: "Поиск и плейлисты",
      soundcloud: "Лайки и плейлисты",
      yandex: "Коллекции и волна",
      vk: "Лайки и плейлисты",
      deezer: "Поиск и каталог",
      spotify: "Импорт плейлистов",
    } satisfies Record<PlatformId, string>,
    local: "И файлы с диска: MP3, FLAC, AAC, OGG, WAV.",
  },
  rooms: { title: "Слушайте вместе", text: "Скинь друзьям код комнаты, и музыка заиграет у всех сразу.", alt: "Комната: общий трек, участники и очередь" },
  sound: { title: "Звук под твои уши", text: "Готовые пресеты, своя кривая и скорость трека.", alt: "Эквалайзер Vessel с пресетами" },
  more: { title: "А ещё", items: ["Текст песни прямо в плеере", "Скачивание, чтобы слушать без интернета", "Одинаковая громкость у всех треков", "Статус в Discord", "Статистика: сколько раз ты это включал, лучше не смотреть"] },
  themes: { title: "Премиальные темы", text: "Можно и без них, но это же мать твою круть!!!", pick: "Тема", screen: "Экран", home: "Главная", player: "Плеер", alt: "Vessel в теме" },
  download: { title: "Забирай", version: "Версия", setup: "Установщик", portable: "Без установки", mb: "МБ", windows: "Windows 10 и 11", linux: "Linux, x64", appimage: "AppImage", deb: "Debian, Ubuntu", rpm: "Fedora" },
  footer: {
    note: "Названия и знаки площадок принадлежат их владельцам. Vessel с ними не связан.",
    pricing: "Тарифы",
    account: "Личный кабинет",
    privacy: "Политика конфиденциальности",
    terms: "Пользовательское соглашение",
    support: "Поддержка",
    issues: "Сообщить о проблеме",
    code: "Код на GitHub",
    license: "Лицензия",
  },
  switchLang: "Switch to English",
};

export type Copy = typeof ru;

const en: Copy = {
  title: "Vessel: all your music in one player",
  nav: { app: "App", platforms: "Services", themes: "Themes", pricing: "Plans", account: "Account", download: "Download" },
  hero: {
    title: ["Stop juggling", "six players"],
    text: "All your music in one window. Even the stuff you'd never admit to.",
    prev: "Previous track",
    next: "Next track",
    covers: "Wave tracks",
  },
  get: { windows: "Download for Windows", linux: "Download for Linux", other: "Other versions" },
  player: { title: "The cover colours the whole window", text: "The player adapts to every track.", alt: "Player page with cover, controls and queue" },
  platforms: {
    title: "Six services, one player",
    text: "Search everywhere at once and mix playlists from anything.",
    items: {
      youtube_music: "Search and playlists",
      soundcloud: "Likes and playlists",
      yandex: "Collections and wave",
      vk: "Likes and playlists",
      deezer: "Search and catalogue",
      spotify: "Playlist import",
    },
    local: "And files on your disk: MP3, FLAC, AAC, OGG, WAV.",
  },
  rooms: { title: "Listen together", text: "Send friends a room code and everyone hears the same music.", alt: "Room with a shared track, members and queue" },
  sound: { title: "Sound for your ears", text: "Ready presets, your own curve and track speed.", alt: "Vessel equalizer with presets" },
  more: { title: "Also", items: ["Lyrics right in the player", "Downloads for offline listening", "Even volume across tracks", "Discord status", "Stats: how many times you played it, better not look"] },
  themes: { title: "Premium themes", text: "You can live without them, but damn, they are cool!!!", pick: "Theme", screen: "Screen", home: "Home", player: "Player", alt: "Vessel in the theme" },
  download: { title: "Get Vessel", version: "Version", setup: "Installer", portable: "Portable", mb: "MB", windows: "Windows 10 and 11", linux: "Linux, x64", appimage: "AppImage", deb: "Debian, Ubuntu", rpm: "Fedora" },
  footer: {
    note: "Service names and logos belong to their owners. Vessel is not affiliated with them.",
    pricing: "Plans",
    account: "Account",
    privacy: "Privacy Policy",
    terms: "Terms of Service",
    support: "Support",
    issues: "Report a problem",
    code: "Code on GitHub",
    license: "License",
  },
  switchLang: "Переключить на русский",
};

export const COPY: Record<Lang, Copy> = { ru, en };
export const PLATFORM_NAMES: Record<Lang, Record<PlatformId, string>> = {
  ru: { youtube_music: "YouTube Music", soundcloud: "SoundCloud", yandex: "Яндекс Музыка", vk: "VK Музыка", deezer: "Deezer", spotify: "Spotify" },
  en: { youtube_music: "YouTube Music", soundcloud: "SoundCloud", yandex: "Yandex Music", vk: "VK Music", deezer: "Deezer", spotify: "Spotify" },
};
export const PLATFORM_COLORS: Record<PlatformId, string> = {
  youtube_music: "#ff0033", soundcloud: "#ff5500", yandex: "#ffcc00", vk: "#0077ff", deezer: "#a238ff", spotify: "#1db954",
};
