import { useEffect, useState } from "react";

/**
 * Окно приложения. Новый снимок ложится сверху, только когда полностью готов, и проявляется.
 * Прежние снимки остаются под ним до конца, поэтому при частых нажатиях ничего не мигает.
 */
export function Stage({ src, alt }: { src: string; alt: string }) {
  const [layers, setLayers] = useState([{ id: 0, src }]);

  useEffect(() => {
    let live = true;
    const image = new Image();
    image.src = src;
    image.decode().catch(() => {}).then(() => {
      if (!live) return;
      setLayers((all) => (all[all.length - 1].src === src ? all : [...all, { id: all[all.length - 1].id + 1, src }]));
    });
    return () => {
      live = false;
    };
  }, [src]);

  const settle = (id: number) => setLayers((all) => all.filter((l) => l.id >= id));
  return (
    <div className="stage">
      {layers.map((layer, i) => (
        <img
          key={layer.id}
          className="window"
          data-over={i > 0}
          src={layer.src}
          alt={i === layers.length - 1 ? alt : ""}
          width="1920"
          height="1200"
          loading={layer.id === 0 ? "lazy" : undefined}
          onAnimationEnd={() => settle(layer.id)}
        />
      ))}
    </div>
  );
}

/** Заранее загружает картинки, чтобы первое нажатие было таким же плавным, как десятое. */
export function preload(urls: string[]) {
  for (const url of urls) new Image().src = url;
}
