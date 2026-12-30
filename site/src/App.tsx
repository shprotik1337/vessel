import { useCallback, useEffect, useRef, useState, type CSSProperties, type PointerEvent, type RefObject } from "react";
import { AccountView } from "./AccountView";
import { fetchEntitlements, fetchUserProfile, loadStoredAuth, resolveMediaUrl, subscribeAuthChange, type AccountEntitlements, type StoredAuth } from "./api";
import { COPY, PLATFORM_COLORS, PLATFORM_NAMES, type Copy, type Lang } from "./copy";
import { LegalView } from "./LegalView";
import { LOGOS, type PlatformId } from "./logos";
import { PageLight } from "./PageLight";
import { IconCrown, IconDiamond } from "./PlanBrand";
import { SlidingTabs } from "./SlidingTabs";
import {
  SUPPORT_TELEGRAM_HANDLE,
  SUPPORT_TELEGRAM_URL,
  type BillingPeriodId,
  type PaidTierId,
} from "./pricing";
import { PricingSection } from "./PricingSection";
import { REPO_URL, isLinux, useRelease, type BuildId, type Release } from "./releases";
import { Stage, preload } from "./Stage";
import { THEMES, themeShot, type Theme, type ThemeScreen } from "./themes";
import { TRACKS, randomTrack, trackAt } from "./tracks";

const PLATFORM_ORDER: PlatformId[] = ["youtube_music", "soundcloud", "yandex", "vk", "deezer", "spotify"];

type SiteRoute =
  | { page: "home"; anchor?: string }
  | { page: "account"; tier: PaidTierId; period: BillingPeriodId }
  | { page: "privacy" }
  | { page: "terms" };

function parseHashRoute(rawHash: string): SiteRoute {
  const clean = rawHash.replace(/^#\/?/, "");
  const [head, queryStr = ""] = clean.split("?");
  const lower = head.toLowerCase();
  if (lower === "privacy") return { page: "privacy" };
  if (lower === "terms") return { page: "terms" };
  if (lower === "account" || lower === "cabinet") {
    const params = new URLSearchParams(queryStr);
    const tierParam = params.get("tier");
    const periodParam = params.get("period");
    const tier: PaidTierId = tierParam === "elisey_pro" ? "elisey_pro" : "plus";
    const period: BillingPeriodId =
      periodParam === "3m" || periodParam === "6m" || periodParam === "1y" ? periodParam : "1m";
    return { page: "account", tier, period };
  }
  return { page: "home", anchor: head || undefined };
}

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
  const [route, setRoute] = useState<SiteRoute>(() => parseHashRoute(window.location.hash));
  const [auth, setAuth] = useState<StoredAuth | null>(loadStoredAuth);
  const [entitlements, setEntitlements] = useState<AccountEntitlements | null>(null);
  const release = useRelease();
  const t = COPY[lang];
  const track = trackAt(index);

  useEffect(() => {
    const onHashChange = () => setRoute(parseHashRoute(window.location.hash));
    window.addEventListener("hashchange", onHashChange);
    return () => window.removeEventListener("hashchange", onHashChange);
  }, []);

  useEffect(() => {
    if (route.page !== "home") {
      window.scrollTo({ top: 0, behavior: "auto" });
      return;
    }
    if (route.anchor && route.anchor !== "top") {
      const target = document.getElementById(route.anchor);
      if (target) {
        requestAnimationFrame(() => target.scrollIntoView({ behavior: "smooth" }));
      }
    }
  }, [route]);

  useEffect(() => {
    document.documentElement.lang = lang;
    if (route.page === "account") {
      document.title = lang === "ru" ? "Личный кабинет — Vessel" : "Account — Vessel";
    } else if (route.page === "privacy") {
      document.title = lang === "ru" ? "Политика конфиденциальности — Vessel" : "Privacy Policy — Vessel";
    } else if (route.page === "terms") {
      document.title = lang === "ru" ? "Пользовательское соглашение — Vessel" : "Terms of Service — Vessel";
    } else {
      document.title = t.title;
    }
  }, [lang, route.page, t]);

  useEffect(() => {
    return subscribeAuthChange((next) => {
      setAuth((prev) => {
        if (prev?.accessToken === next?.accessToken && prev?.user?.id === next?.user?.id) return prev;
        return next;
      });
      if (!next) setEntitlements(null);
    });
  }, []);

  useEffect(() => {
    if (!auth) {
      setEntitlements(null);
      return;
    }
    let cancelled = false;
    void Promise.all([
      fetchUserProfile().catch(() => null),
      fetchEntitlements().catch(() => null),
    ]).then(([freshProfile, freshEnt]) => {
      if (cancelled) return;
      if (freshProfile) {
        setAuth((prev) => (prev ? { ...prev, user: freshProfile } : prev));
      }
      if (freshEnt) setEntitlements(freshEnt);
    });
    return () => { cancelled = true; };
  }, [auth?.accessToken]);

  const switchLang = () => {
    const next = lang === "ru" ? "en" : "ru";
    setLang(next);
    try { localStorage.setItem("vessel-site-lang", next); } catch { /* хранилище закрыто */ }
  };

  const navigateHome = useCallback(() => {
    window.location.hash = "#top";
    window.scrollTo({ top: 0, behavior: "smooth" });
  }, []);

  const handleSelectPlan = useCallback((tier: PaidTierId, period: BillingPeriodId) => {
    window.location.hash = `#account?tier=${tier}&period=${period}`;
  }, []);

  const handleAuthChange = useCallback((nextAuth: StoredAuth | null, nextEnt: AccountEntitlements | null) => {
    setAuth(nextAuth);
    setEntitlements(nextEnt);
  }, []);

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
          <a href="#pricing">{t.nav.pricing}</a>
        </nav>
        <button type="button" className="lang" onClick={switchLang} aria-label={t.switchLang}>{lang === "ru" ? "EN" : "RU"}</button>
        <a
          className={`bar-account ${auth ? "bar-account-authed" : ""} ${route.page === "account" ? "bar-account-active" : ""}`}
          href="#account"
        >
          {auth ? (
            <>
              {resolveMediaUrl(auth.user.avatar_url) ? (
                <img className="bar-ava" src={resolveMediaUrl(auth.user.avatar_url)} alt="" width="26" height="26" />
              ) : (
                <span className="bar-ava bar-ava-fallback" aria-hidden="true">
                  {((auth.user.display_name?.trim() || auth.user.username)[0] || "V").toUpperCase()}
                </span>
              )}
              <span className="bar-user-name">{auth.user.display_name?.trim() || auth.user.username}</span>
              {entitlements?.is_paid && (
                entitlements.plan_code === "elisey_pro" ? <IconCrown size={14} /> : <IconDiamond size={14} />
              )}
            </>
          ) : t.nav.account}
        </a>
        <a className="bar-get" href="#download">{t.nav.download}</a>
      </header>

      <main id="top">
        {route.page === "account" ? (
          <AccountView
            lang={lang}
            auth={auth}
            entitlements={entitlements}
            initialTier={route.tier}
            initialPeriod={route.period}
            onAuthChange={handleAuthChange}
            onNavigateHome={navigateHome}
          />
        ) : route.page === "privacy" || route.page === "terms" ? (
          <LegalView doc={route.page} lang={lang} onNavigateHome={navigateHome} />
        ) : (
          <>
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

            <PricingSection lang={lang} onSelectPlan={handleSelectPlan} />

            <Download t={t} release={release} />
          </>
        )}
      </main>

      <MiniPlayer away={themeInView || route.page !== "home"} t={t} lang={lang} index={index} setIndex={setIndex} />

      <footer>
        <div className="foot-left">
          <p>{t.footer.note}</p>
          <p className="foot-support">
            {t.footer.support}:{" "}
            <a href={SUPPORT_TELEGRAM_URL} target="_blank" rel="noopener noreferrer">Telegram {SUPPORT_TELEGRAM_HANDLE}</a>
          </p>
        </div>
        <nav className="foot-nav">
          <a href="#pricing">{t.footer.pricing}</a>
          <a href="#account">{t.footer.account}</a>
          <a href="#privacy">{t.footer.privacy}</a>
          <a href="#terms">{t.footer.terms}</a>
          <a href={REPO_URL} target="_blank" rel="noopener noreferrer">{t.footer.code}</a>
          <a href={`${REPO_URL}/issues`} target="_blank" rel="noopener noreferrer">{t.footer.issues}</a>
          <a href={`${REPO_URL}/blob/release/LICENSE`} target="_blank" rel="noopener noreferrer">{t.footer.license}</a>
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
            <a className="get" href={release.builds[build].url} rel="noreferrer">{isLinux ? t.get.linux : t.get.windows}</a>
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
        <SlidingTabs
          ariaLabel={t.themes.screen}
          value={screen}
          onChange={setScreen}
          items={[
            { id: "home", label: t.themes.home },
            { id: "player", label: t.themes.player },
          ]}
        />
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
      <a href={release.builds[id].url} rel="noreferrer">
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
