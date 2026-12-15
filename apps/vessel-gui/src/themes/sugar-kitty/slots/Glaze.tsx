import { useApp } from "../../../store";

/** Главная: глазурь стекает с потолка кондитерской. Пока играет музыка, героиня в пачке. */
export function Glaze() {
  const { state } = useApp();
  return (
    <div className="sk-shop" data-playing={state?.player.status === "playing" || undefined} aria-hidden="true">
      <i className="sk-glaze" />
      <i className="sk-sticker sk-shop-berry" />
      <i className="sk-sticker sk-shop-flower" />
      <i className="sk-sticker sk-shop-star" />
      <i className="sk-sticker sk-shop-kitty" />
      <i className="sk-neon sk-shop-note" />
    </div>
  );
}
