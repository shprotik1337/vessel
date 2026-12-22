import { usePlaybackState } from "../../../store";

/** Главная: глазурь стекает с потолка кондитерской. Пока играет музыка, героиня в пачке. */
export function Glaze() {
  const { player } = usePlaybackState();
  return (
    <div className="sk-shop" data-playing={player?.status === "playing" || undefined} aria-hidden="true">
      <i className="sk-glaze" />
      <i className="sk-sticker sk-shop-berry" />
      <i className="sk-sticker sk-shop-flower" />
      <i className="sk-sticker sk-shop-star" />
      <i className="sk-sticker sk-shop-kitty" />
      <i className="sk-neon sk-shop-note" />
    </div>
  );
}
