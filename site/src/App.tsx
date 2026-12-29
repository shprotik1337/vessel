import { useEffect, useRef, useState, type CSSProperties, type PointerEvent, type RefObject } from "react";
import { COPY, PLATFORM_COLORS, PLATFORM_NAMES, type Copy, type Lang } from "./copy";
import { LOGOS, type PlatformId } from "./logos";
import { REPO_URL, isLinux, useRelease, type BuildId, type Release } from "./releases";
import { PageLight } from "./PageLight";
import { Stage, preload } from "./Stage";
import { THEMES, themeShot, type Theme, type ThemeScreen } from "./themes";
import { TRACKS, randomTrack, trackAt } from "./tracks";

const PLATFORM_ORDER: PlatformId[] = ["youtube_music", "soundcloud", "yandex", "vk", "deezer", "spotify"];

function Logo({ id }: { id: PlatformId }) {
  return (
    <svg className="logo" viewBox={LOGOS[id].vb} fill="currentColor" aria-hidden="true">
      {LOGOS[id].d.map((d) => <path key={d.slice(0, 20)} d={d} />)}
    </svg>
  );
}

function savedLang(): Lang {
  try {
    const saved = localStorage.getItem("vessel-site-lang");
    if (saved === "ru" || saved === "en") return saved;
  } catch { /* хранилище закрыто */ }
  return /^(ru|uk|be|kk)/i.test(navigator.language) ? "ru" : "en";
}

export function App() {
  const [lang, setLang] = useState<Lang>(savedLang);
  const [index, setIndex] = useState(randomTrack);
  const [theme, setTheme] = useState(THEMES[0]);
  const [themeInView, setThemeInView] = useState(false);
  const release = useRelease();
  const t = COPY[lang];
  const track = trackAt(index);

  useEffect(() => {
    document.documentElement.lang = lang;
    document.title = t.title;
  }, [lang, t]);

  const switchLang = () => {
    const next = lang === "ru" ? "en" : "ru";
    setLang(next);
    try { localStorage.setItem("vessel-site-lang", next); } catch { /* хранилище закрыто */ }
  };

  const light = { "--light": track.light[0].join(" "), "--light-deep": track.light[1].join(" "), "--veil": track.veil } as CSSProperties;

  return (
    <div style={light}>
      <PageLight cover={track.cover} />
      <header className="bar">
        <a className="brand" href="#top"><img src="icon.png" alt="" width="32" height="32" />Vessel</a>
        <nav>
          <a href="#app">{t.nav.app}</a>
          <a href="#platforms">{t.nav.platforms}</a>
          <a href="#themes">{t.nav.themes}</a>
        </nav>
        <button type="button" className="lang" onClick={switchLang} aria-label={t.switchLang}>{lang === "ru" ? "EN" : "RU"}</button>
        <a className="bar-get" href="#download">{t.nav.download}</a>
      </header>

      <main id="top">
        <Hero t={t} index={index} setIndex={setIndex} release={release} />

        <PlayerShot t={t} index={index} setIndex={setIndex} />

        <section className="platforms" id="platforms">
          <div className="head">
            <h2>{t.platforms.title}</h2>
            <p>{t.platforms.text}</p>
          </div>
          <ul>
            {PLATFORM_ORDER.map((id) => (
              <li key={id} style={{ "--brand": PLATFORM_COLORS[id] } as CSSProperties}>
                <Logo id={id} />
                <h3>{PLATFORM_NAMES[lang][id]}</h3>
                <p>{t.platforms.items[id]}</p>
              </li>
            ))}
          </ul>
          <p className="local">{t.platforms.local}</p>
        </section>

        <section className="rooms">
          <img className="window" src="shots/room.webp" alt={t.rooms.alt} width="2530" height="1600" loading="lazy" />
          <div className="head">
            <h2>{t.rooms.title}</h2>
            <p>{t.rooms.text}</p>
          </div>
        </section>

        <section className="sound">
          <div className="head">
            <h2>{t.sound.title}</h2>
            <p>{t.sound.text}</p>
          </div>
          <div className="more">
            <h3>{t.more.title}</h3>
            <ul>{t.more.items.map((item) => <li key={item}>{item}</li>)}</ul>
          </div>
          <img src="shots/eq.webp" alt={t.sound.alt} width="876" height="1020" loading="lazy" />
        </section>

        <Themes t={t} theme={theme} setTheme={setTheme} onView={setThemeInView} />

        <Download t={t} release={release} />
      </main>

      <MiniPlayer away={themeInView} t={t} lang={lang} index={index} setIndex={setIndex} />

      <footer>
        <p>{t.footer.note}</p>
        <nav>
          <a href={REPO_URL}>{t.footer.code}</a>
          <a href={`${REPO_URL}/issues`}>{t.footer.issues}</a>
          <a href={`${REPO_URL}/blob/release/LICENSE`}>{t.footer.license}</a>
        </nav>
      </footer>
    </div>
  );
}

interface TrackProps {
  t: Copy;
  index: number;
  setIndex: (update: (i: number) => number) => void;
}

const step = (by: number) => (i: number) => i + by;
/** Сдвиг трека от центра карусели, кратчайшей стороной. */
const offsetFrom = (i: number, spot: number) => {
  const n = TRACKS.length;
  const half = Math.floor(n / 2);
  return ((((i - spot + half) % n) + n) % n) - half;
};

function Hero({ t, index, setIndex, release }: TrackProps & { release: Release }) {
  const drag = useRef<{ x: number; moved: boolean } | null>(null);

  const move = (by: number) => setIndex(step(by));
  const onPointerMove = (e: PointerEvent) => {
    const d = drag.current;
    if (!d || Math.abs(e.clientX - d.x) < 70) return;
    move(e.clientX < d.x ? 1 : -1);
    d.x = e.clientX;
    d.moved = true;
  };
  const build: BuildId = isLinux ? "appimage" : "setup";

  return (
    <section className="hero">
        <div
          className="arc"
          role="group"
          aria-label={t.hero.covers}
          onPointerDown={(e) => (drag.current = { x: e.clientX, moved: false })}
          onPointerMove={onPointerMove}
          onPointerLeave={() => (drag.current = null)}
          onPointerUp={() => setTimeout(() => (drag.current = null))}
        >
          {TRACKS.map((item, i) => {
            const offset = offsetFrom(i, index);
            // Ушедшая за край обложка появляется с другой стороны заново, а не пролетает через экран
            const lap = (index + offset - i) / TRACKS.length;
            return (
              <button
                key={`${item.title} ${lap}`}
                type="button"
                className="cover"
                data-far={Math.abs(offset)}
                style={{ "--at": offset } as CSSProperties}
                aria-label={`${item.artist}, ${item.title}`}
                aria-pressed={offset === 0}
                onClick={() => !drag.current?.moved && move(offset)}
              >
                <img src={item.cover} alt="" draggable={false} />
              </button>
            );
          })}
        </div>
      <div className="hero-copy">
        <img className="mark" src="logo.webp" alt="Vessel" width="448" height="448" />
        <h1>{t.hero.title[0]}<br />{t.hero.title[1]}</h1>
        <div>
          <p>{t.hero.text}</p>
          <div className="actions">
            <a className="get" href={release.builds[build].url}>{isLinux ? t.get.linux : t.get.windows}</a>
            <a className="quiet" href="#download">{t.get.other}</a>
          </div>
        </div>
      </div>
    </section>
  );
}

/** Сообщает, занял ли раздел середину экрана. */
function useInView(ref: RefObject<HTMLElement>, onView: (inView: boolean) => void) {
  const latest = useRef(onView);
  latest.current = onView;
  useEffect(() => {
    if (!ref.current) return;
    const watch = new IntersectionObserver(([e]) => latest.current(e.isIntersecting), { rootMargin: "-38% 0px -38% 0px" });
    watch.observe(ref.current);
    return () => watch.disconnect();
  }, [ref]);
}

/** Примерка премиальных тем: выбор темы меняет окно. */
interface ThemesProps {
  t: Copy;
  theme: Theme;
  setTheme: (theme: Theme) => void;
  onView: (inView: boolean) => void;
}

function Themes({ t, theme, setTheme, onView }: ThemesProps) {
  const ref = useRef<HTMLElement>(null);
  useInView(ref, (inView) => {
    onView(inView);
    if (inView) preload(THEMES.flatMap((item) => [themeShot(item, "home"), themeShot(item, "player")]));
  });
  const [screen, setScreen] = useState<ThemeScreen>("home");
  return (
    <section className="themes" id="themes" ref={ref}>
      <div className="themes-bar">
        <div className="head">
          <h2>{t.themes.title}</h2>
          <p>{t.themes.text}</p>
        </div>
        <div className="theme-names" role="group" aria-label={t.themes.pick}>
          {THEMES.map((item) => (
            <button key={item.id} type="button" aria-pressed={item === theme} onClick={() => setTheme(item)}>{item.name}</button>
          ))}
        </div>
        <div className="screens" role="group" aria-label={t.themes.screen}>
          {(["home", "player"] as const).map((id) => (
            <button key={id} type="button" aria-pressed={id === screen} onClick={() => setScreen(id)}>{t.themes[id]}</button>
          ))}
        </div>
      </div>
      <Stage src={themeShot(theme, screen)} alt={`${t.themes.alt} ${theme.name}`} />
    </section>
  );
}

/** Снимок плеера, который меняется вместе с выбранной обложкой. */
function PlayerShot({ t, index, setIndex }: TrackProps) {
  useEffect(() => {
    const timer = setTimeout(() => preload(TRACKS.map((item) => item.shot)), 1500);
    return () => clearTimeout(timer);
  }, []);
  return (
    <section className="player" id="app">
      <div className="head">
        <h2>{t.player.title}</h2>
        <p>{t.player.text}</p>
      </div>
      <Stage src={trackAt(index).shot} alt={t.player.alt} />
      <div className="picks" role="group" aria-label={t.hero.covers}>
        {TRACKS.map((item, i) => (
          <button key={item.title} type="button" aria-label={`${item.artist}, ${item.title}`} aria-pressed={offsetFrom(i, index) === 0} onClick={() => setIndex(step(offsetFrom(i, index)))}>
            <img src={item.cover} alt="" width="56" height="56" />
          </button>
        ))}
      </div>
    </section>
  );
}

/** Нижняя панель как в приложении. Вместо времени трека её заполняет прокрутка страницы. */
function MiniPlayer({ t, lang, index, setIndex, away }: TrackProps & { lang: Lang; away: boolean }) {
  const ref = useRef<HTMLDivElement>(null);
  const track = trackAt(index);
  useEffect(() => {
    let raf = 0;
    const paint = () => {
      raf = 0;
      const room = document.documentElement.scrollHeight - window.innerHeight;
      ref.current?.style.setProperty("--read", String(room > 0 ? Math.min(1, window.scrollY / room) : 0));
    };
    const queue = () => {
      raf ||= requestAnimationFrame(paint);
    };
    paint();
    window.addEventListener("scroll", queue, { passive: true });
    window.addEventListener("resize", queue);
    return () => {
      cancelAnimationFrame(raf);
      window.removeEventListener("scroll", queue);
      window.removeEventListener("resize", queue);
    };
  }, []);
  return (
    <div className="mini" ref={ref} data-away={away}>
      <img key={track.cover} src={track.cover} alt="" width="40" height="40" />
      <div aria-live="polite" key={track.title}>
        <strong>{track.title}</strong>
        <span>{track.artist}</span>
      </div>
      <span className="mini-from" title={PLATFORM_NAMES[lang][track.platform]}><Logo id={track.platform} /><i className="sr">{PLATFORM_NAMES[lang][track.platform]}</i></span>
      <button type="button" onClick={() => setIndex(step(-1))} aria-label={t.hero.prev}><Arrow back /></button>
      <button type="button" onClick={() => setIndex(step(1))} aria-label={t.hero.next}><Arrow /></button>
    </div>
  );
}

/** Значки «назад» и «вперёд» из нижней панели плеера. */
function Arrow({ back = false }: { back?: boolean }) {
  return (
    <svg viewBox="0 0 24 24" width="20" height="20" fill="currentColor" aria-hidden="true" style={back ? { transform: "scaleX(-1)" } : undefined}>
      <path d="M5 5.6v12.8c0 .8.9 1.3 1.6.8l9.4-6.4c.6-.4.6-1.2 0-1.6L6.600 4.800C5.900 4.300 5 4.800 5 5.600Z" />
      <rect x="17" y="4.600" width="2.600" height="14.800" rx="1" />
    </svg>
  );
}

function Download({ t, release }: { t: Copy; release: Release }) {
  const d = t.download;
  const file = (id: BuildId, name: string) => (
    <li key={id}>
      <a href={release.builds[id].url}>
        <span>{name}</span>
        {release.builds[id].sizeMb && <small>{release.builds[id].sizeMb} {d.mb}</small>}
      </a>
    </li>
  );
  return (
    <section className="download" id="download">
      <div className="head">
        <img className="mark" src="logo.webp" alt="" width="448" height="448" loading="lazy" />
        <h2>{d.title}</h2>
        {release.version && <p>{d.version} {release.version}</p>}
      </div>
      <div>
        <h3>{d.windows}</h3>
        <ul>{file("setup", d.setup)}{file("portable", d.portable)}</ul>
      </div>
      <div>
        <h3>{d.linux}</h3>
        <ul>{file("appimage", d.appimage)}{file("deb", d.deb)}{file("rpm", d.rpm)}</ul>
      </div>
    </section>
  );
}
