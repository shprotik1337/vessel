import { useEffect, useMemo, useState } from "react";
import { createPortal } from "react-dom";
import * as api from "../../../api/commands";
import type { AccountEntitlements, PlanInfo } from "../../../api/types";
import { useSession, useToastActions } from "../../../store";
import styles from "./SubscriptionSection.module.css";

type SelectedTier = "plus" | "elisey_pro";

interface PerkItem {
  id: string;
  title: string;
  desc?: string;
  freeLabel?: string;
  soon?: boolean;
}

const FALLBACK_PLANS: Record<"free" | "plus" | "elisey_pro", PlanInfo> = {
  free: {
    code: "free",
    name: "Free",
    active: true,
    sort_order: 0,
    features: {
      paywall_enforced: false,
      max_room_members: 2,
      max_saved_presets: 2,
      max_liked_tracks: 5000,
      max_playlists: 50,
      max_playlist_tracks: 5000,
      max_usernames: 1,
      profile_links_limit: 0,
      custom_discord_rpc: false,
      premium_themes: false,
      cosmetics: {
        badge: null,
        badge_glow: false,
        nick_glow: false,
        custom_profile_theme: false,
        animated_avatar: false,
        animated_banner: false,
        custom_status_emoji: false,
        smokedope_track_review: false,
        fun_perks: false,
        extra: undefined,
      },
    },
  },
  plus: {
    code: "plus",
    name: "Vessel+",
    active: true,
    sort_order: 10,
    features: {
      paywall_enforced: false,
      max_room_members: 10,
      max_saved_presets: 50,
      max_liked_tracks: 10000,
      max_playlists: 100,
      max_playlist_tracks: 10000,
      max_usernames: 3,
      profile_links_limit: 3,
      custom_discord_rpc: true,
      premium_themes: true,
      cosmetics: {
        badge: "plus",
        badge_glow: true,
        nick_glow: true,
        custom_profile_theme: true,
        animated_avatar: true,
        animated_banner: true,
        custom_status_emoji: true,
        smokedope_track_review: false,
        fun_perks: false,
        extra: undefined,
      },
    },
  },
  elisey_pro: {
    code: "elisey_pro",
    name: "Елисей Pro",
    active: true,
    sort_order: 20,
    features: {
      paywall_enforced: false,
      max_room_members: 15,
      max_saved_presets: 50,
      max_liked_tracks: 10000,
      max_playlists: 100,
      max_playlist_tracks: 10000,
      max_usernames: 5,
      profile_links_limit: 5,
      custom_discord_rpc: true,
      premium_themes: true,
      cosmetics: {
        badge: "elisey_pro",
        badge_glow: true,
        nick_glow: true,
        custom_profile_theme: true,
        animated_avatar: true,
        animated_banner: true,
        custom_status_emoji: true,
        smokedope_track_review: true,
        fun_perks: true,
        extra: undefined,
      },
    },
  },
};

function IconDiamond() {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M6 3h12l4 6-10 13L2 9l4-6z" />
      <path d="M2 9h20" />
    </svg>
  );
}

function IconCheck() {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <polyline points="5 12.5 10 17.5 19 7" />
    </svg>
  );
}

function fmtNum(n: number, ru: boolean): string {
  return n.toLocaleString(ru ? "ru-RU" : "en-US");
}

export function SubscriptionSection() {
  const { accountState, lang } = useSession();
  const { showToast } = useToastActions();
  const ru = lang === "ru";

  const [entitlements, setEntitlements] = useState<AccountEntitlements | null>(null);
  const [plans, setPlans] = useState<PlanInfo[]>([]);
  const [selectedTier, setSelectedTier] = useState<SelectedTier>("plus");
  const [dialogMode, setDialogMode] = useState<"buy" | "gift" | null>(null);
  const [promoCode, setPromoCode] = useState("");

  useEffect(() => {
    if (accountState?.kind !== "authenticated") {
      setEntitlements(null);
      return;
    }
    let mounted = true;
    void Promise.all([
      api.getAccountEntitlements().catch(() => null),
      api.getAccountPlans().catch(() => null),
    ]).then(([ent, plansResp]) => {
      if (!mounted) return;
      if (ent) {
        setEntitlements(ent);
        if (ent.plan_code === "elisey_pro") setSelectedTier("elisey_pro");
      }
      if (plansResp?.plans?.length) {
        setPlans(plansResp.plans);
      }
    });
    return () => {
      mounted = false;
    };
  }, [accountState]);

  useEffect(() => {
    if (!dialogMode) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setDialogMode(null);
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [dialogMode]);

  const freePlan = useMemo(
    () => plans.find((p) => p.code === "free") ?? FALLBACK_PLANS.free,
    [plans],
  );
  const plusPlan = useMemo(
    () => plans.find((p) => p.code === "plus") ?? FALLBACK_PLANS.plus,
    [plans],
  );
  const eliseyPlan = useMemo(
    () => plans.find((p) => p.code === "elisey_pro") ?? FALLBACK_PLANS.elisey_pro,
    [plans],
  );

  const activePlan = selectedTier === "elisey_pro" ? eliseyPlan : plusPlan;
  const paywallEnforced = Boolean(
    entitlements?.features.paywall_enforced ?? freePlan.features.paywall_enforced,
  );

  const perks: PerkItem[] = useMemo(() => {
    const f = activePlan.features;
    const fr = freePlan.features;
    const isElisey = selectedTier === "elisey_pro";

    const list: PerkItem[] = [];

    if (isElisey) {
      list.push(
        {
          id: "badge_elisey",
          title: ru ? "Бейдж Елисей Pro с усиленным свечением" : "Елисей Pro badge with enhanced glow",
        },
        {
          id: "smokedope_review",
          title: ru ? "Оценка твоих треков от @smokedope" : "Track reviews from @smokedope",
          desc: ru
            ? "Отправляй любимые или свои треки Елисею (@smokedope) прямо из Vessel и получай личную оценку."
            : "Send tracks directly to Elisey (@smokedope) inside Vessel for a personal review.",
          soon: true,
        },
        {
          id: "fun_perks",
          title: ru ? "Фановые перки и поддержка автора" : "Fun supporter perks & author support",
          desc: ru
            ? "Эксклюзивные фан-звуки, пасхалки и прямое участие в развитии Vessel."
            : "Exclusive fun sounds, easter eggs and direct support for Vessel development.",
          soon: true,
        },
      );
    } else {
      list.push({
        id: "badge_plus",
        title: ru ? "Бейдж Vessel+ со свечением" : "Glowing Vessel+ badge",
      });
    }

    list.push(
      {
        id: "profile_style",
        title: ru ? "Стиль профиля и ника: шрифт, цвет, свечение" : "Profile & nickname style: font, color, glow",
        freeLabel: ru ? "Бесплатно: Обычный" : "Free: Standard",
      },
      {
        id: "animated_media",
        title: ru ? "Анимированные аватар и баннер профиля" : "Animated avatar & profile banner",
        freeLabel: ru ? "Бесплатно: Статичные" : "Free: Static",
      },
      {
        id: "premium_themes",
        title: ru ? "Авторские премиум-темы оформления" : "Designer premium themes",
        freeLabel: ru ? "Бесплатно: Примерка 3 мин" : "Free: 3-min try-on",
      },
      {
        id: "discord_rpc",
        title: ru ? "Кастомный Discord RPC (свои обложки и вид)" : "Custom Discord RPC (custom artwork & style)",
        freeLabel: ru ? "Бесплатно: Стандартный" : "Free: Standard",
      },
      {
        id: "profile_links",
        title: ru
          ? `Ссылки на соцсети в профиле (до ${f.profile_links_limit})`
          : `Social links in profile (up to ${f.profile_links_limit})`,
        freeLabel: ru ? "Бесплатно: Нет" : "Free: None",
      },
      {
        id: "rooms",
        title: ru
          ? `Совместные комнаты до ${f.max_room_members} участников`
          : `Listening rooms up to ${f.max_room_members} members`,
        freeLabel: ru ? `Бесплатно: ${fr.max_room_members}` : `Free: ${fr.max_room_members}`,
      },
      {
        id: "presets",
        title: ru
          ? `До ${f.max_saved_presets} сохранённых пресетов оформления`
          : `Up to ${f.max_saved_presets} saved layout presets`,
        freeLabel: ru ? `Бесплатно: ${fr.max_saved_presets}` : `Free: ${fr.max_saved_presets}`,
      },
      {
        id: "usernames",
        title: ru
          ? `До ${f.max_usernames} юзернеймов на аккаунт`
          : `Up to ${f.max_usernames} usernames per account`,
        freeLabel: ru ? `Бесплатно: ${fr.max_usernames}` : `Free: ${fr.max_usernames}`,
        soon: true,
      },
      {
        id: "playlists",
        title: ru
          ? `${f.max_playlists} плейлистов по ${fmtNum(f.max_playlist_tracks, ru)} треков`
          : `${f.max_playlists} playlists with ${fmtNum(f.max_playlist_tracks, ru)} tracks each`,
        freeLabel: ru
          ? `Бесплатно: ${fr.max_playlists} по ${fmtNum(fr.max_playlist_tracks, ru)}`
          : `Free: ${fr.max_playlists} × ${fmtNum(fr.max_playlist_tracks, ru)}`,
      },
      {
        id: "likes",
        title: ru
          ? `${fmtNum(f.max_liked_tracks, ru)} лайков в библиотеке`
          : `${fmtNum(f.max_liked_tracks, ru)} liked tracks`,
        freeLabel: ru
          ? `Бесплатно: ${fmtNum(fr.max_liked_tracks, ru)}`
          : `Free: ${fmtNum(fr.max_liked_tracks, ru)}`,
      },
    );

    return list;
  }, [activePlan, freePlan, selectedTier, ru]);

  const currentPlanLabel = entitlements?.is_paid
    ? entitlements.plan_name
    : ru
      ? "У вас нет активной подписки"
      : "No active subscription";

  const handleApplyPromo = () => {
    const clean = promoCode.trim();
    if (!clean) return;
    showToast(
      ru
        ? "Активация промокодов откроется вместе с запуском платёжной системы"
        : "Promo code redemption will open once billing goes live",
    );
    setPromoCode("");
  };

  return (
    <div className={styles.wrap}>
      <div className="sett-page-header" style={{ marginBottom: 0 }}>
        <div className={styles.headerRow}>
          <div>
            <h1 className="sett-page-title">{ru ? "Подписка" : "Subscription"}</h1>
            <div className={styles.statusLine}>
              <span className={styles.statusText}>{currentPlanLabel}</span>
              {entitlements?.is_paid && (
                <span
                  className={`${styles.tierBadge} ${
                    entitlements.plan_code === "elisey_pro"
                      ? styles.badgeGlowElisey
                      : styles.badgeGlowPlus
                  }`}
                >
                  <IconDiamond />
                  <span>{entitlements.plan_name}</span>
                </span>
              )}
            </div>
          </div>
        </div>
      </div>

      {!paywallEnforced && (
        <div className={styles.betaNotice} role="note">
          <span className={styles.betaDot} aria-hidden="true" />
          <span>
            {ru
              ? "Оплата пока не подключена — базовые функции и темы сейчас доступны без ограничений. Ниже показаны будущие тарифы Vessel."
              : "Payments are not enabled yet — all current features and themes remain unrestricted. Below is a preview of upcoming Vessel plans."}
          </span>
        </div>
      )}

      {/* Переключатель тарифов Vessel+ / Елисей Pro */}
      <div className={styles.tierTabs} role="tablist" aria-label={ru ? "Выбор тарифа" : "Choose plan"}>
        <button
          type="button"
          role="tab"
          aria-selected={selectedTier === "plus"}
          className={`${styles.tierTab} ${selectedTier === "plus" ? styles.tierTabActive : ""}`}
          onClick={() => setSelectedTier("plus")}
        >
          <IconDiamond />
          <span>{plusPlan.name}</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={selectedTier === "elisey_pro"}
          className={`${styles.tierTab} ${selectedTier === "elisey_pro" ? styles.tierTabActive : ""}`}
          onClick={() => setSelectedTier("elisey_pro")}
        >
          <IconDiamond />
          <span>{eliseyPlan.name}</span>
        </button>
      </div>

      {/* Главная карточка тарифа */}
      <div
        className={`${styles.heroCard} ${
          selectedTier === "elisey_pro" ? styles.heroGlowElisey : styles.heroGlowPlus
        }`}
      >
        <div className={styles.heroHead}>
          <span
            className={`${styles.tierBadge} ${
              selectedTier === "elisey_pro" ? styles.badgeGlowElisey : styles.badgeGlowPlus
            }`}
          >
            <IconDiamond />
            <span>{activePlan.name}</span>
          </span>
        </div>

        <p className={styles.tierSubtitle}>
          {selectedTier === "elisey_pro" ? (
            ru ? (
              <>
                Перейдите на <span className={styles.tierHighlight}>Елисей Pro</span>, чтобы поддержать автора,
                открыть фановые перки и отправлять треки на оценку <span className={styles.tierHighlight}>@smokedope</span>
              </>
            ) : (
              <>
                Upgrade to <span className={styles.tierHighlight}>Елисей Pro</span> to support the creator,
                unlock fun perks and send tracks to <span className={styles.tierHighlight}>@smokedope</span> for review
              </>
            )
          ) : ru ? (
            <>
              Перейдите на <span className={styles.tierHighlight}>Vessel+</span>, чтобы получить расширенную
              кастомизацию, авторские темы и увеличенные лимиты
            </>
          ) : (
            <>
              Upgrade to <span className={styles.tierHighlight}>Vessel+</span> for extended customization,
              designer themes and higher limits
            </>
          )}
        </p>

        <div className={styles.actionsStack}>
          <button
            type="button"
            className={styles.primaryBtn}
            onClick={() => setDialogMode("buy")}
          >
            {selectedTier === "elisey_pro"
              ? ru
                ? "Поддержать · Елисей Pro"
                : "Support · Елисей Pro"
              : ru
                ? "Купить"
                : "Subscribe"}
          </button>
          <button
            type="button"
            className={styles.secondaryBtn}
            onClick={() => setDialogMode("gift")}
          >
            {ru ? "Подарить" : "Gift"}
          </button>
        </div>
      </div>

      {/* Список преимуществ */}
      <div className={styles.sectionHeading}>
        {ru ? `Преимущества ${activePlan.name}` : `${activePlan.name} benefits`}
      </div>

      <div className={styles.perksCard}>
        {perks.map((perk) => (
          <div key={perk.id} className={styles.perkRow}>
            <div className={styles.perkLeft}>
              <span className={styles.perkCheck}>
                <IconCheck />
              </span>
              <div className={styles.perkTextWrap}>
                <span className={styles.perkTitle}>{perk.title}</span>
                {perk.desc && <span className={styles.perkDesc}>{perk.desc}</span>}
              </div>
            </div>
            {perk.soon ? (
              <span className={styles.soonPill}>{ru ? "Скоро" : "Soon"}</span>
            ) : perk.freeLabel ? (
              <span className={styles.freePill}>{perk.freeLabel}</span>
            ) : null}
          </div>
        ))}
      </div>

      {/* Обещание: музыка всегда бесплатна */}
      <div className={styles.freeForeverCard}>
        <div className={styles.freeForeverTitle}>
          {ru ? "Музыка в Vessel всегда бесплатна" : "Music in Vessel is always free"}
        </div>
        <div className={styles.freeForeverDesc}>
          {ru
            ? "Прослушивание без аудиорекламы, высокое качество звука, 11-полосный эквалайзер, «Моя волна» и локальный кэш никогда не уходят за подписку."
            : "Ad-free streaming, high audio quality, 11-band equalizer, My Wave and local cache are never paywalled."}
        </div>
      </div>

      {dialogMode &&
        createPortal(
          <div
            className="ov vessel-dialog-ov show"
            role="dialog"
            aria-modal="true"
            onClick={(e) => {
              if (e.target === e.currentTarget) setDialogMode(null);
            }}
          >
            <div className="vessel-dialog-card" style={{ maxWidth: 440 }}>
              <div className="vessel-dialog-head">
                <h3 className="vessel-dialog-title">
                  {dialogMode === "gift"
                    ? ru
                      ? `Подарить ${activePlan.name}`
                      : `Gift ${activePlan.name}`
                    : ru
                      ? `Оформление ${activePlan.name}`
                      : `Get ${activePlan.name}`}
                </h3>
                <button
                  type="button"
                  className="vessel-dialog-close"
                  aria-label={ru ? "Закрыть" : "Close"}
                  onClick={() => setDialogMode(null)}
                >
                  ✕
                </button>
              </div>
              <div className={`vessel-dialog-body ${styles.dialogBody}`}>
                <p className={styles.dialogHint}>
                  {ru
                    ? "Платёжная система сейчас подключается. Пока оплата не запущена, базовые функции и примерка тем открыты бесплатно."
                    : "The payment gateway is currently being integrated. Until launch, core features and theme try-on remain free."}
                </p>
                <div className={styles.promoRow}>
                  <input
                    type="text"
                    className={styles.promoInput}
                    value={promoCode}
                    onChange={(e) => setPromoCode(e.target.value)}
                    placeholder={ru ? "Промокод или подарочный ключ" : "Promo or gift code"}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") handleApplyPromo();
                    }}
                  />
                  <button
                    type="button"
                    className="sett-btn-secondary"
                    onClick={handleApplyPromo}
                    disabled={!promoCode.trim()}
                  >
                    {ru ? "Применить" : "Redeem"}
                  </button>
                </div>
              </div>
              <div className="vessel-dialog-actions">
                <button
                  type="button"
                  className="sett-btn-primary"
                  onClick={() => setDialogMode(null)}
                >
                  {ru ? "Понятно" : "Got it"}
                </button>
              </div>
            </div>
          </div>,
          document.body,
        )}
    </div>
  );
}
