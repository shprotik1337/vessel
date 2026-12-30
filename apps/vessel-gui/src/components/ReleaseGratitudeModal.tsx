import { useCallback, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useSession } from "../store";
import styles from "./ReleaseGratitudeModal.module.css";

interface ReleaseGratitudeModalProps {
  planCode?: string | null;
  onClose: () => void;
}

function IconDiamond() {
  return (
    <svg
      width="16"
      height="16"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.9"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d="M6 3h12l4 6-10 13L2 9l4-6z" />
      <path d="M2 9h20" />
    </svg>
  );
}

function IconCheck() {
  return (
    <svg
      width="14"
      height="14"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="2.3"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <polyline points="5 12.5 10 17.5 19 7" />
    </svg>
  );
}

function IconChevronDown() {
  return (
    <svg
      width="14"
      height="14"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="2.1"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <polyline points="6 9 12 15 18 9" />
    </svg>
  );
}

export function ReleaseGratitudeModal({ planCode, onClose }: ReleaseGratitudeModalProps) {
  const { lang } = useSession();
  const ru = lang === "ru";
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const reachedBottomRef = useRef(false);
  const [reachedBottom, setReachedBottom] = useState(false);

  const updateScrollState = useCallback(() => {
    const el = scrollRef.current;
    if (!el || el.clientHeight < 60 || el.scrollHeight < 60) return;
    const maxScroll = el.scrollHeight - el.clientHeight;
    if (maxScroll <= 12) {
      reachedBottomRef.current = true;
      setReachedBottom(true);
      return;
    }
    if (el.scrollTop + el.clientHeight >= el.scrollHeight - 16) {
      reachedBottomRef.current = true;
      setReachedBottom(true);
    } else if (!reachedBottomRef.current) {
      setReachedBottom(false);
    }
  }, []);

  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    const raf = window.requestAnimationFrame(updateScrollState);
    const settleTimer = window.setTimeout(updateScrollState, 180);
    let ro: ResizeObserver | null = null;
    if (typeof ResizeObserver !== "undefined") {
      ro = new ResizeObserver(updateScrollState);
      ro.observe(el);
    }
    return () => {
      window.cancelAnimationFrame(raf);
      window.clearTimeout(settleTimer);
      ro?.disconnect();
    };
  }, [updateScrollState]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, []);

  const isEliseyPro = planCode === "elisey_pro";

  const perks = ru
    ? [
        "Авторские премиум-темы оформления",
        "Стиль профиля и ника, анимированные аватар и баннер, витрина до 10 треков и ссылки на соцсети",
        "Кастомный Discord RPC со своими обложками и оформлением",
        "Совместные комнаты до 10 человек и расширенные лимиты библиотеки",
      ]
    : [
        "Designer premium themes",
        "Profile & nickname styles, animated avatar & banner, up to 10 showcase slots and social links",
        "Custom Discord RPC with custom artwork and appearance",
        "Listening rooms up to 10 members and expanded library limits",
      ];

  const ctaLabel = !reachedBottom
    ? ru
      ? "Пролистайте письмо до конца"
      : "Scroll to the end to continue"
    : isEliseyPro
      ? ru
        ? "Спасибо и продолжить"
        : "Thanks & continue"
      : ru
        ? "Забрать Vessel+ и продолжить"
        : "Claim Vessel+ & continue";

  return createPortal(
    <div
      className={styles.backdrop}
      role="dialog"
      aria-modal="true"
      aria-labelledby="release-gratitude-title"
    >
      <div className={styles.card}>
        <div className={styles.topGlow} aria-hidden="true" />

        <div className={styles.header}>
          <h2 id="release-gratitude-title" className={styles.title}>
            {ru ? "Vessel выходит из беты" : "Vessel leaves Beta"}
          </h2>
          <p className={styles.subtitle}>
            {ru
              ? "Спасибо, что были с нами с самого начала"
              : "Thank you for being with us from the very beginning"}
          </p>
        </div>

        <div className={styles.bodyWrap}>
          <div
            ref={scrollRef}
            className={styles.body}
            onScroll={updateScrollState}
          >
            <p className={styles.paragraph}>
              {ru ? "Привет!" : "Hey there!"}
            </p>

            <p className={styles.paragraph}>
              {ru ? (
                <>
                  Этот момент наконец настал — <strong className={styles.strong}>Vessel</strong>{" "}
                  завершает этап бета-тестирования и выходит в полноценный релиз.
                </>
              ) : (
                <>
                  The moment is finally here — <strong className={styles.strong}>Vessel</strong> is
                  leaving beta and entering its official release.
                </>
              )}
            </p>

            <p className={styles.paragraph}>
              {ru
                ? "Когда проект только начинался, это была просто идея сделать удобный, быстрый и честный музыкальный плеер без лишнего шума, рекламы между треками и ограничений на саму музыку. За время беты приложение прошло огромный путь: появились стабильный звук со всех платформ, «Моя волна», совместные комнаты, профили, кастомизация, Мастерская и десятки обновлений, которые делались буквально по вашим сообщениям."
                : "When this project started, it was simply an idea to build a fast, clean, honest music player with no audio ads and no paywalls on listening. Throughout the beta, Vessel grew massively: smooth playback across platforms, My Wave, listening rooms, custom profiles, Workshop, and dozens of updates shaped directly by your feedback."}
            </p>

            <p className={styles.paragraph}>
              {ru
                ? "Всё это получилось только благодаря вам — тем, кто пользовался Vessel ещё в бете, терпел баги, присылал скрины, предлагал идеи и просто включал здесь музыку каждый день. Для небольшого проекта такая поддержка значит невероятно много."
                : "None of this would have happened without you — everyone who tested Vessel in beta, put up with rough edges, shared bug reports, suggested ideas, and simply listened to music here every day. For an indie project, that support means everything."}
            </p>

            <div className={styles.giftCard}>
              <div className={styles.giftHead}>
                <span className={styles.giftIcon}>
                  <IconDiamond />
                </span>
                <div className={styles.giftHeadText}>
                  <div className={styles.giftTitle}>
                    {ru ? (
                      <>
                        Подарок участникам беты:{" "}
                        <span className={styles.shimmerPlus}>Vessel+</span> на 1 месяц
                      </>
                    ) : (
                      <>
                        Beta tester gift: 1 month of{" "}
                        <span className={styles.shimmerPlus}>Vessel+</span>
                      </>
                    )}
                  </div>
                  <div className={styles.giftSub}>
                    {ru
                      ? "Полностью бесплатно — уже активировано на вашем аккаунте"
                      : "Completely free — already activated on your account"}
                  </div>
                </div>
              </div>

              <ul className={styles.perkList}>
                {perks.map((item) => (
                  <li key={item} className={styles.perkItem}>
                    <span className={styles.perkCheck}>
                      <IconCheck />
                    </span>
                    <span>{item}</span>
                  </li>
                ))}
              </ul>
            </div>

            <p className={styles.paragraph}>
              {ru ? (
                <>
                  И главное правило Vessel остаётся неизменным:{" "}
                  <strong className={styles.strong}>
                    сама музыка, эквалайзер, «Моя волна» и локальный кэш всегда будут бесплатными и
                    без аудиорекламы
                  </strong>
                  . Подписка — это лишь косметика и способ поддержать развитие проекта.
                </>
              ) : (
                <>
                  And Vessel&apos;s core promise never changes:{" "}
                  <strong className={styles.strong}>
                    music playback, the equalizer, My Wave, and local cache will always stay free
                    with zero audio ads
                  </strong>
                  . Subscriptions are purely cosmetic and a way to support development.
                </>
              )}
            </p>

            <p className={styles.paragraph}>
              {ru
                ? "Спасибо, что прошли этот путь вместе с нами. Впереди — ещё больше крутых обновлений, мобильная версия и новые фичи."
                : "Thank you for walking this road with us. Ahead are even bigger updates, the mobile app, and plenty of new features."}
            </p>

            <div className={styles.signature}>
              <div>{ru ? "Приятного прослушивания!" : "Enjoy your music!"}</div>
              <div className={styles.signatureTeam}>
                {ru ? "Команда Vessel" : "The Vessel Team"}
              </div>
            </div>
          </div>

          <div
            className={`${styles.bottomFade} ${reachedBottom ? styles.bottomFadeHidden : ""}`}
            aria-hidden="true"
          />
        </div>

        <div className={styles.footer}>
          {!reachedBottom && (
            <div className={styles.scrollHint} aria-live="polite">
              <span className={styles.scrollHintChevron}>
                <IconChevronDown />
              </span>
              <span>
                {ru
                  ? "Дочитайте до конца, чтобы открыть кнопку"
                  : "Read to the end to unlock the button"}
              </span>
            </div>
          )}

          <button
            type="button"
            className={`${styles.ctaBtn} ${reachedBottom ? styles.ctaBtnReady : ""}`}
            disabled={!reachedBottom}
            onClick={onClose}
          >
            {ctaLabel}
          </button>
        </div>
      </div>
    </div>,
    document.body,
  );
}
