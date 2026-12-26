import { useEffect, useRef } from "react";
import { subscribeTauriEvent } from "../api/events";
import * as api from "../api/commands";
import {
  getLatestPlaybackProgress,
  useNavigation,
  usePlaybackState,
  useRoom,
  useSession,
  useToastActions,
} from "../store";
import { isRoomGuestLocked } from "../lib/roomPermissions";
import { useQueueDrawer } from "../customization/QueueDrawerContext";
import { HOTKEY_ACTION_IDS, SEEK_STEP_S, actionsFor, type HotkeyActionId } from "./actions";
import { actionForCombo, comboOf, type HotkeySettings } from "./bindings";
import { comboFromEvent, parseCombo } from "./keys";
import { getHotkeyState, setBusyHotkeys, useHotkeyState } from "./store";
import { rememberVolumeBeforeMute, volumeAfterUnmute } from "./volume";

/** Действия, которые повторяются, пока клавиша зажата. */
const REPEATING: ReadonlySet<HotkeyActionId> = new Set(["seek-forward", "seek-back", "volume-up", "volume-down"]);
const SEEK_REPEAT_MS = 140;
/** Пока свежий ответ от ядра не пришёл, следующее нажатие считается от прошлого. */
const PENDING_MS = 900;

/** Окна и меню со своей клавиатурой: там клавиши плеера молчат. */
const OWN_KEYBOARD = "[role='dialog'], [role='menu'], [role='listbox'], [role='slider'], .ov, .mini-ctx-menu, .equalizer-popover";

/** Поверх плеера открыто окно: клавиши молчат, даже если фокус остался на странице под ним. */
const MODAL_WINDOWS = ".settings-modal-backdrop, .ov, .update-modal-backdrop, .wave-tune-backdrop, [aria-modal='true']";

function isTextField(element: Element): boolean {
  if (element instanceof HTMLInputElement) {
    return !["button", "checkbox", "radio", "color", "file", "submit", "reset", "image"].includes(element.type);
  }
  return element instanceof HTMLTextAreaElement || element instanceof HTMLSelectElement || (element as HTMLElement).isContentEditable;
}

/**
 * Клавиша достаётся плееру, если её не ждёт поле ввода, ползунок или окно.
 * Кнопка в фокусе её не забирает: иначе пробел ещё раз нажал бы кнопку, по которой только что кликнули мышью.
 */
function belongsToPlayer(event: KeyboardEvent): boolean {
  if (event.defaultPrevented || event.isComposing) return false;
  // Пока открыт эквалайзер, стрелки и пробел принадлежат ему, даже если фокус остался на body
  if (document.querySelector(".equalizer-popover")) return false;
  if (document.querySelector(MODAL_WINDOWS)) return false;
  const target = event.target instanceof Element ? event.target : null;
  if (!target || target === document.body || target === document.documentElement) return true;
  return !isTextField(target) && !target.closest(OWN_KEYBOARD);
}

function focusSearchField(attempt = 0): void {
  const input = document.querySelector<HTMLInputElement>(".search-pill-input");
  if (input) {
    input.focus();
    input.select();
  } else if (attempt < 20) {
    window.requestAnimationFrame(() => focusSearchField(attempt + 1));
  }
}

function globalBindings(settings: HotkeySettings): api.GlobalHotkeyBinding[] {
  return actionsFor("global").flatMap((action) => {
    const parsed = parseCombo(comboOf(settings, "global", action.id));
    if (!parsed) return [];
    const repeat = REPEATING.has(action.id) && (settings.volumeHold || !action.id.startsWith("volume"));
    return [{ id: action.id, ...parsed, repeat }];
  });
}

/** Слушает горячие клавиши окна и глобальные сочетания и выполняет действия плеера. */
export function Hotkeys() {
  const { player, nowPlaying, playNextTrack, cycleShuffleMode } = usePlaybackState();
  const { lang, accountState } = useSession();
  const { activeRoom } = useRoom();
  const { view, fullscreenOpen, setFullscreenOpen, isSettingsOpen, closeSettings, navigateTo } =
    useNavigation();
  const { showToast } = useToastActions();
  const { toggleQueue } = useQueueDrawer();
  const { settings } = useHotkeyState();

  const myUserId = accountState?.kind === "authenticated" ? accountState.user_id : null;
  const guestLocked = isRoomGuestLocked(activeRoom, myUserId);

  const live = useRef({
    player,
    nowPlaying,
    playNextTrack,
    cycleShuffleMode,
    lang,
    view,
    fullscreenOpen,
    setFullscreenOpen,
    isSettingsOpen,
    closeSettings,
    navigateTo,
    showToast,
    toggleQueue,
    guestLocked,
  });
  live.current = {
    player,
    nowPlaying,
    playNextTrack,
    cycleShuffleMode,
    lang,
    view,
    fullscreenOpen,
    setFullscreenOpen,
    isSettingsOpen,
    closeSettings,
    navigateTo,
    showToast,
    toggleQueue,
    guestLocked,
  };
  const pendingVolume = useRef<{ value: number; at: number } | null>(null);
  const pendingSeek = useRef<{ value: number; at: number } | null>(null);
  const lastSeekAt = useRef(0);
  const runRef = useRef<(id: HotkeyActionId, repeat: boolean) => void>(() => undefined);

  runRef.current = (id, repeat) => {
    const store = live.current;
    const { toggleQueue: toggleDrawer, guestLocked: locked } = store;
    const now = getLatestPlaybackProgress();
    const player = store.player;
    const track = store.nowPlaying;
    const fail = (error: unknown) => store.showToast(String(error), true);
    const settle = (promise: Promise<unknown>) => void promise.catch(fail);

    const changeVolume = (sign: 1 | -1) => {
      if (!player) return;
      const fresh = pendingVolume.current && Date.now() - pendingVolume.current.at < PENDING_MS;
      const from = fresh ? pendingVolume.current!.value : player.volume_percent;
      const value = Math.min(100, Math.max(0, from + sign * getHotkeyState().settings.volumeStep));
      pendingVolume.current = { value, at: Date.now() };
      void api.setVolume(value).catch(fail);
    };

    const seekBy = (sign: 1 | -1) => {
      if (!track || locked) return;
      if (repeat && Date.now() - lastSeekAt.current < SEEK_REPEAT_MS) return;
      lastSeekAt.current = Date.now();
      const duration = now.duration_ms || player?.duration_ms || track.duration_ms || 0;
      const fresh = pendingSeek.current && Date.now() - pendingSeek.current.at < PENDING_MS;
      const from = fresh ? pendingSeek.current!.value : now.position_ms ?? player?.position_ms ?? 0;
      let value = Math.max(0, from + sign * SEEK_STEP_S * 1000);
      if (duration > 0) value = Math.min(value, Math.max(0, duration - 1000));
      pendingSeek.current = { value, at: Date.now() };
      settle(api.seek(value));
    };

    switch (id) {
      case "toggle":
        if (track && !locked) settle(api.togglePlayback());
        return;
      case "next":
        if (track && !locked) void store.playNextTrack().catch(fail);
        return;
      case "previous":
        if (track && !locked) settle(api.previous());
        return;
      case "seek-forward":
        return seekBy(1);
      case "seek-back":
        return seekBy(-1);
      case "volume-up":
        return changeVolume(1);
      case "volume-down":
        return changeVolume(-1);
      case "mute":
        if (!player) return;
        pendingVolume.current = null;
        if (player.volume_percent > 0) {
          rememberVolumeBeforeMute(player.volume_percent);
          settle(api.setVolume(0));
        } else {
          settle(api.setVolume(volumeAfterUnmute()));
        }
        return;
      case "favorite":
        if (!track) return;
        void api
          .toggleFavorite(track)
          .then((liked) => {
            const ru = store.lang === "ru";
            store.showToast(liked ? (ru ? "Добавлено в любимые" : "Added to liked") : ru ? "Убрано из любимых" : "Removed from liked");
          })
          .catch(fail);
        return;
      case "shuffle":
        if (player && !locked) void store.cycleShuffleMode().catch(fail);
        return;
      case "repeat":
        if (!player || locked) return;
        settle(api.setRepeat(player.repeat === "off" ? "all" : player.repeat === "all" ? "one" : "off"));
        return;
      case "search":
        if (store.view === "auth") return;
        store.setFullscreenOpen(false);
        if (store.isSettingsOpen) store.closeSettings();
        if (store.view !== "search") store.navigateTo("search");
        focusSearchField();
        return;
      case "queue":
        if (store.view !== "auth") toggleDrawer();
        return;
      case "fullscreen":
        if (track && store.view !== "auth") store.setFullscreenOpen(!store.fullscreenOpen);
        return;
    }
  };

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const { settings: current, recording } = getHotkeyState();
      if (recording) return;
      const combo = comboFromEvent(event);
      if (!combo) return;
      const id = actionForCombo(current, "app", combo);
      if (!id || !belongsToPlayer(event)) return;
      event.preventDefault();
      if (event.repeat) {
        if (!REPEATING.has(id)) return;
        if (id.startsWith("volume") && !current.volumeHold) return;
      }
      runRef.current(id, event.repeat);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  useEffect(() => {
    return subscribeTauriEvent("global-hotkey", (payload) => {
      const id = HOTKEY_ACTION_IDS.find((known) => known === payload);
      if (id && !getHotkeyState().recording) runRef.current(id, false);
    });
  }, []);

  const globalKey = JSON.stringify(globalBindings(settings));
  useEffect(() => {
    const bindings = JSON.parse(globalKey) as api.GlobalHotkeyBinding[];
    let stale = false;
    void api
      .setGlobalHotkeys(bindings)
      .then((busy) => {
        if (!stale) setBusyHotkeys(HOTKEY_ACTION_IDS.filter((id) => (busy ?? []).includes(id)));
      })
      .catch(() => {
        if (!stale) setBusyHotkeys(bindings.map((binding) => binding.id as HotkeyActionId));
      });
    return () => {
      stale = true;
    };
  }, [globalKey]);

  return null;
}
