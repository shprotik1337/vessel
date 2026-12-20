import { useState } from "react";
import { useApp } from "../store";
import { useCustomization, resolveEffectiveTrackArt } from "../customization";
import { isFavorite } from "../lib/utils";
import { isRoomGuestLocked } from "../lib/roomPermissions";
import type { TrackRef } from "../api/types";
import * as api from "../api/commands";
import { MiniContextMenu, type MiniContextMenuState } from "../components/MiniContextMenu";
import { usePlaybackControls } from "../components/player/usePlaybackControls";
import {
  usePlayerVolume,
  useQueueReorder,
  PlayerNowPlayingCard,
  PlayerQueueCard,
} from "./player";
import { clearQueueWithUndo } from "./player/queueUndo";

export function PlayerPage() {
  const {
    state,
    refresh,
    showToast,
    navigateTo,
    lang,
    fullscreenOpen,
    setFullscreenOpen,
    smartShuffle,
    cycleShuffleMode,
    playNextTrack,
    activeRoom,
  } = useApp();
  const { config } = useCustomization();
  const track = state?.now_playing;
  const player = state?.player;
  const myUserId = state?.account_state.kind === "authenticated" ? state.account_state.user_id : null;
  const guestLocked = isRoomGuestLocked(activeRoom, myUserId);
  const queue = state?.queue || [];
  const currentIndex = state?.queue_index ?? -1;
  const fav = track && state ? isFavorite(state.library, track) : false;
  const playing = player?.status === "playing" || player?.status === "buffering";

  // Volume & Mute
  const {
    muted,
    volBarRef,
    onVolPointerDown,
    handleMute,
  } = usePlayerVolume({
    volumePercent: player?.volume_percent ?? 100,
    refresh,
  });

  // Queue Drag & Drop Reorder
  const {
    dragIndex,
    dropOverIndex,
    handleQueuePointerDown,
    handleQueuePointerMove,
    handleQueuePointerUp,
  } = useQueueReorder({
    queue,
    refresh,
    showToast,
  });

  // Unified Playback Action Handlers
  const {
    handleToggle,
    handlePrev,
    handleNext,
    handleRepeat,
    handleFav,
    handleCycleShuffle,
  } = usePlaybackControls({
    track,
    player,
    guestLocked,
    refresh,
    showToast,
    playNextTrack,
    cycleShuffleMode,
  });

  // Очистка с тостом «Вернуть»: снимок очереди восстанавливается в течение ~6 секунд
  const handleClearQueue = () =>
    clearQueueWithUndo({
      queue,
      queueIndex: state?.queue_index,
      wasPlaying: playing,
      lang,
      refresh,
      showToast,
    });

  const handlePlayFromQueue = (index: number) => {
    if (queue.length === 0) return;
    void api.playQueueIndex(index).then(refresh).catch((e) => showToast(String(e), true));
  };

  // Context Menu State & Actions
  const [menu, setMenu] = useState<MiniContextMenuState | null>(null);

  const handleContextMenu = (e: React.MouseEvent, targetTrack: TrackRef, index: number) => {
    e.preventDefault();
    e.stopPropagation();
    const x = Math.min(e.clientX, window.innerWidth - 220);
    const y = Math.min(e.clientY, window.innerHeight - 260);
    setMenu({ track: targetTrack, index, x: Math.max(10, x), y: Math.max(10, y) });
  };

  const handlePlayNext = async (targetTrack: TrackRef) => {
    setMenu(null);
    try {
      await api.playNext(targetTrack);
      await refresh();
      showToast(`${lang === "ru" ? "Будет играть следующим:" : "Play next:"} ${targetTrack.title}`);
    } catch (e) {
      showToast(String(e), true);
    }
  };

  const handleRemoveTrack = async (index: number) => {
    setMenu(null);
    try {
      await api.removeFromQueue(index);
      await refresh();
    } catch (e) {
      showToast(String(e), true);
    }
  };

  return (
    <div className="view page-player-view" style={{ width: "100%", paddingBottom: 40, boxSizing: "border-box" }}>
      {/* Top Card: Now Playing Player */}
      <PlayerNowPlayingCard
        track={track}
        player={player}
        playing={playing}
        fav={fav}
        muted={muted}
        smartShuffle={smartShuffle}
        queuePosition={state?.queue_index ?? null}
        fullscreenOpen={fullscreenOpen}
        guestLocked={guestLocked}
        lang={lang}
        customTrackArt={(() => {
          const eff = resolveEffectiveTrackArt(track?.artwork_url, config.theme?.customTrackArt, config.theme?.customTrackArtMode);
          return eff === track?.artwork_url ? null : eff;
        })()}
        volBarRef={volBarRef}
        refresh={refresh}
        showToast={showToast}
        onVolPointerDown={onVolPointerDown}
        onToggle={handleToggle}
        onPrev={handlePrev}
        onNext={handleNext}
        onRepeat={handleRepeat}
        onFav={handleFav}
        onMute={handleMute}
        onCycleShuffle={handleCycleShuffle}
        onToggleFullscreen={() => setFullscreenOpen(!fullscreenOpen)}
        onNavigateArtist={(artist, provider) => navigateTo("artist", { artist, provider })}
      />

      {/* Bottom Card: Playback Queue */}
      <PlayerQueueCard
        queue={queue}
        currentIndex={currentIndex}
        playing={playing}
        dragIndex={dragIndex}
        dropOverIndex={dropOverIndex}
        trackRowActiveStyle={config.theme?.trackRowActiveStyle}
        lang={lang}
        readOnly={guestLocked}
        onClearQueue={handleClearQueue}
        onPlayTrack={handlePlayFromQueue}
        onTogglePlayCurrent={() => void handleToggle()}
        onPointerDownRow={handleQueuePointerDown}
        onPointerMoveContainer={handleQueuePointerMove}
        onPointerUpContainer={handleQueuePointerUp}
        onContextMenuRow={handleContextMenu}
      />

      {/* Context Menu Portal */}
      <MiniContextMenu
        menu={menu}
        onClose={() => setMenu(null)}
        onPlayNext={handlePlayNext}
        onRemoveTrack={handleRemoveTrack}
        lang={lang}
      />
    </div>
  );
}
