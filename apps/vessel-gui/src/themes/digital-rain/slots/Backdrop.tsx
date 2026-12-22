import { useLayoutEffect } from "react";
import { useNavigation, usePlaybackState } from "../../../store";
import { RainCanvas } from "../components/RainCanvas";
import { usePill } from "../pill";

/** Кадр каждого раздела. Главной и исполнителю хватает дождя: там свои фотографии. */
const SHOTS: Record<string, string> = {
  search: "screens",
  library: "city",
  playlists: "city",
  playlist: "corridor",
  favorites: "corridor",
  downloads: "corridor",
  local: "bullets",
  recent: "corridor",
  queue: "operator",
  player: "operator",
  wave: "operator",
  community: "sentinels",
  room: "sentinels",
  "user-profile": "sentinels",
  auth: "city",
};

/** Фон окна: кадр раздела, поверх него дождь. Пока играет музыка, код идёт быстрее. */
export function Backdrop() {
  const { player } = usePlaybackState();
  const { view, fullscreenOpen } = useNavigation();
  const shot = fullscreenOpen ? "corridor" : SHOTS[view];
  const pill = usePill();
  const playing = player?.status === "playing";

  useLayoutEffect(() => {
    const root = document.documentElement;
    if (pill) root.setAttribute("data-dr-pill", pill);
    return () => root.removeAttribute("data-dr-pill");
  }, [pill]);

  const base = pill === "red" ? 1.15 : pill === "blue" ? 0.6 : 0.9;
  return (
    <div className="dr-backdrop" aria-hidden="true">
      {shot && <i key={shot} className="dr-shot" data-shot={shot} />}
      <RainCanvas
        className="dr-rain"
        cell={14}
        density={pill === "red" ? 1.5 : pill === "blue" ? 0.6 : 1}
        speed={playing ? base : base * 0.5}
      />
    </div>
  );
}
