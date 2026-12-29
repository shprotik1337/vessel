/**
 * Единый реестр ключей `localStorage` и `sessionStorage` Vessel (Спринт B6-2).
 * Исключает опечатки, расхождение между облачной синхронизацией и UI-компонентами
 * и накопление мёртвых/дублирующих ключей.
 */
export const STORAGE_KEYS = {
  // Кастомизация и пресеты тем
  CUSTOMIZATION: "vessel_customization_v2",
  CUSTOMIZATION_LEGACY: "vessel_customization_v1",
  USER_PRESETS: "vessel_customization_user_presets_v2",
  SAVED_CUSTOM_PRESETS: "vessel_saved_custom_presets_v1",
  WORKSHOP_INSTALLED: "vessel_workshop_installed_v1",
  WORKSHOP_BACKUP: "vessel_workshop_backup_v1",
  WORKSHOP_PUBLISH_PRESET_ID: "vessel_workshop_publish_preset_id",
  LAST_CUSTOM_PALETTE: "vessel_last_custom_palette",
  CUSTOM_PRESET_LEGACY: "vessel_preset",

  // Типографика, масштаб и интерфейс
  FONT: "vessel_font",
  SCALE: "vessel_scale",
  SCALE_WINDOWED: "vessel_scale_windowed",
  SCALE_FULLSCREEN: "vessel_scale_fullscreen",
  LANG_LEGACY: "vessel_lang",
  SIDEBAR_COLLAPSED: "vessel_sidebar_collapsed",
  SETTINGS_LAST_TAB: "vessel_settings_last_tab",
  LIBRARY_VIEW_MODE: "vessel_library_view_mode",
  HOTKEYS: "vessel_hotkeys_v1",

  // Воспроизведение и звук (синхронизируются с облаком)
  AUTO_SIMILAR: "vessel_auto_similar",
  AUTOPLAY_LAST: "vessel_autoplay_last",
  AUDIO_AGC: "vessel_audio_agc",
  CROSSFADE_ENABLED: "vessel_crossfade_enabled",
  CROSSFADE_SEC: "vessel_crossfade_sec",
  AUTO_CACHE: "vessel_auto_cache",
  EQUALIZER: "vessel_equalizer_state_v1",
  LYRICS_TYPOGRAPHY: "vessel_lyrics_typography",
  LYRICS_OFFSETS: "vessel_lyrics_offsets_v1",

  // Кэш рекомендаций, чартов и волны
  HOME_RECS: "vessel_home_recs_v1",
  HOME_EXPLORE: "vessel_home_explore_v1",
  HOME_MIXES: "vessel_home_mixes_v1",
  WAVE_CACHE: "vessel_wave_cache_v1",
  WAVE_MOOD: "vessel_wave_mood",
  WAVE_LANGUAGE: "vessel_wave_language",
  WAVE_NOVELTY: "vessel_wave_novelty",
  WAVE_STYLE_LEGACY: "vessel_wave_style",
  SMART_SHUFFLE: "vessel_smart_shuffle",
  PLATFORM_CHARTS: "vessel_platform_charts_v4",
  PLATFORM_CHARTS_TS: "vessel_platform_charts_ts_v4",
  CUR_LISTEN_CACHE: "vessel_cur_listen_cache_v2",
  CUR_LISTEN_TS: "vessel_cur_listen_timestamp_v2",

  // Скины
  DIGITAL_RAIN_PILL: "vessel_digital_rain_pill",
  IP_READING_MODE: "vessel_ip_reading_mode",

  // Межэкранные ключи sessionStorage
  WORKSHOP_INITIAL_TAB: "vessel_workshop_initial_tab",
} as const;

export const PLAYBACK_SETTINGS_CHANGED_EVENT = "vessel:playback-settings-changed";

export function notifyPlaybackSettingsChanged(): void {
  if (typeof window !== "undefined") {
    window.dispatchEvent(new Event(PLAYBACK_SETTINGS_CHANGED_EVENT));
  }
}
