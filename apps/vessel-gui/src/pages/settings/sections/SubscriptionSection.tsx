import { useEffect, useMemo, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import * as api from "../../../api/commands";
import type { PlanInfo } from "../../../api/types";
import { useSession, useToastActions } from "../../../store";
import { useAccountSubscription } from "../../../store/AccountContext";
import styles from "./SubscriptionSection.module.css";

type SelectedTier = "plus" | "elisey_pro";
type CheckoutMode = null | "buy" | "gift";
type BillingPeriod = "1m" | "3m" | "6m" | "1y";
type PaymentMethod = "cryptobot" | "xrocket" | "platega" | "rollypay";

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
      max_showcase_items: 3,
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
      max_showcase_items: 10,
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
      max_showcase_items: 10,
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

const PERIOD_OPTIONS: Array<{ id: BillingPeriod; labelRu: string; labelEn: string; discount?: string }> = [
  { id: "1m", labelRu: "1 мес", labelEn: "1 mo" },
  { id: "3m", labelRu: "3 мес", labelEn: "3 mo", discount: "-8%" },
  { id: "6m", labelRu: "6 мес", labelEn: "6 mo", discount: "-16%" },
  { id: "1y", labelRu: "1 год", labelEn: "1 yr", discount: "-25%" },
];

const PAYMENT_OPTIONS: Array<{ id: PaymentMethod; label: string; kind: "wallet" | "globe" }> = [
  { id: "cryptobot", label: "CryptoBot", kind: "wallet" },
  { id: "xrocket", label: "xrocket", kind: "wallet" },
  { id: "platega", label: "Platega", kind: "wallet" },
  { id: "rollypay", label: "RollyPay", kind: "globe" },
];

function IconDiamond() {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M6 3h12l4 6-10 13L2 9l4-6z" />
      <path d="M2 9h20" />
    </svg>
  );
}

function IconCrown() {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M3 18h18l-1.5-10-4.5 4-3-6-3 6-4.5-4L3 18z" />
      <path d="M4 21h16" />
    </svg>
  );
}

function IconWallet() {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="2" y="6" width="20" height="14" rx="3" />
      <path d="M16 13h4" />
      <path d="M5 6V5a2 2 0 0 1 2-2h10" />
    </svg>
  );
}

function IconGlobe() {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <circle cx="12" cy="12" r="9" />
      <path d="M3 12h18" />
      <path d="M12 3a14 14 0 0 1 0 18" />
      <path d="M12 3a14 14 0 0 0 0 18" />
    </svg>
  );
}

function IconCheck() {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <polyline points="5 12.5 10 17.5 19 7" />
    </svg>
  );
}

function fmtNum(n: number, ru: boolean): string {
  return n.toLocaleString(ru ? "ru-RU" : "en-US");
}

export function SubscriptionSection() {
  const { accountState, serverOffline, lang } = useSession();
  const { entitlements, loading: entitlementsLoading, refreshEntitlements } = useAccountSubscription();
  const { showToast } = useToastActions();
  const ru = lang === "ru";
  const lastFocusRefreshRef = useRef(0);

  // Мягкое обновление статуса при открытии вкладки «Подписка» и возврате из браузера после оплаты (throttle 15с)
  useEffect(() => {
    const triggerRefresh = () => {
      const now = Date.now();
      if (now - lastFocusRefreshRef.current < 15_000) return;
      lastFocusRefreshRef.current = now;
      void refreshEntitlements();
    };
    triggerRefresh();
    const onFocus = () => triggerRefresh();
    const onVis = () => {
      if (document.visibilityState === "visible") triggerRefresh();
    };
    window.addEventListener("focus", onFocus);
    document.addEventListener("visibilitychange", onVis);
    return () => {
      window.removeEventListener("focus", onFocus);
      document.removeEventListener("visibilitychange", onVis);
    };
  }, [refreshEntitlements]);

  const [selectedTier, setSelectedTier] = useState<SelectedTier>("plus");
  const [checkoutMode, setCheckoutMode] = useState<CheckoutMode>(null);
  const [lastCheckoutMode, setLastCheckoutMode] = useState<"buy" | "gift">("buy");
  const [period, setPeriod] = useState<BillingPeriod>("1m");

  const openCheckout = (mode: "buy" | "gift") => {
    setLastCheckoutMode(mode);
    setCheckoutMode(mode);
  };
  const [paymentMethod, setPaymentMethod] = useState<PaymentMethod>("platega");
  const [giftUsername, setGiftUsername] = useState("");
  const [showPromo, setShowPromo] = useState(false);
  const [promoCode, setPromoCode] = useState("");

  const plansQuery = useQuery<PlanInfo[]>({
    queryKey: ["account-plans"],
    enabled: accountState?.kind === "authenticated" && !serverOffline,
    staleTime: 5 * 60_000,
    gcTime: 15 * 60_000,
    queryFn: async () => {
      const resp = await api.getAccountPlans().catch(() => null);
      return resp?.plans?.length ? resp.plans : [];
    },
  });
  const plans = plansQuery.data ?? [];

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
  const isElisey = selectedTier === "elisey_pro";

  const perks: PerkItem[] = useMemo(() => {
    const f = activePlan.features;
    const fr = freePlan.features;
    const list: PerkItem[] = [];

    if (isElisey) {
      list.push(
        {
          id: "badge_elisey",
          title: ru ? "Бейдж Елисей Pro с короной и переливом" : "Елисей Pro crown badge with shimmer",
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
        id: "profile_showcase",
        title: ru
          ? `Музыкальная витрина в профиле (до ${f.max_showcase_items} слотов)`
          : `Profile music showcase (up to ${f.max_showcase_items} slots)`,
        freeLabel: ru ? `Бесплатно: ${fr.max_showcase_items}` : `Free: ${fr.max_showcase_items}`,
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
  }, [activePlan, freePlan, isElisey, ru]);

  const handleCheckoutSubmit = () => {
    const providerLabel = PAYMENT_OPTIONS.find((p) => p.id === paymentMethod)?.label ?? paymentMethod;
    showToast(
      ru
        ? `Оплата через ${providerLabel} скоро откроется — сейчас подключаем платёжные шлюзы`
        : `${providerLabel} checkout is coming soon — payment gateways are being connected`,
    );
  };

  const handleApplyPromo = () => {
    const clean = promoCode.trim();
    if (!clean) return;
    showToast(
      ru
        ? "Активация промокодов откроется вместе с запуском оплаты"
        : "Promo code redemption will open once billing goes live",
    );
    setPromoCode("");
  };

  return (
    <div className={styles.wrap}>
      <div className="sett-page-header" style={{ marginBottom: 0 }}>
        <h1 className="sett-page-title">{ru ? "Подписка" : "Subscription"}</h1>
        {entitlements?.is_paid ? (
          <div className={styles.activeSubLine}>
            <span>{ru ? "Активный тариф:" : "Active plan:"}</span>
            <span
              className={
                entitlements.plan_code === "elisey_pro"
                  ? styles.shimmerElisey
                  : styles.shimmerPlus
              }
            >
              {entitlements.plan_name}
            </span>
          </div>
        ) : !entitlementsLoading ? (
          <div className={styles.statusText}>
            {ru ? "У вас нет активной подписки" : "No active subscription"}
          </div>
        ) : (
          <div className={styles.statusText} aria-hidden="true">
            &nbsp;
          </div>
        )}
      </div>

      {/* Переключатель тарифов Vessel+ (алмаз) / Елисей Pro (корона) со скользящим индикатором */}
      <div className={styles.tierTabs} role="tablist" aria-label={ru ? "Выбор тарифа" : "Choose plan"}>
        <span
          className={`${styles.tierThumb} ${isElisey ? styles.tierThumbRight : ""}`}
          aria-hidden="true"
        />
        <button
          type="button"
          role="tab"
          aria-selected={selectedTier === "plus"}
          className={`${styles.tierTab} ${selectedTier === "plus" ? styles.tierTabActive : ""}`}
          onClick={() => setSelectedTier("plus")}
        >
          <IconDiamond />
          <span className={selectedTier === "plus" ? styles.shimmerPlus : undefined}>
            {plusPlan.name}
          </span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={selectedTier === "elisey_pro"}
          className={`${styles.tierTab} ${selectedTier === "elisey_pro" ? styles.tierTabActive : ""}`}
          onClick={() => setSelectedTier("elisey_pro")}
        >
          <IconCrown />
          <span className={selectedTier === "elisey_pro" ? styles.shimmerElisey : undefined}>
            {eliseyPlan.name}
          </span>
        </button>
      </div>

      {/* Верхняя карточка с переливающимся названием тарифа */}
      <div className={styles.heroCard}>
        <p key={selectedTier} className={`${styles.tierSubtitle} ${styles.tierFadeIn}`}>
          {isElisey ? (
            ru ? (
              <>
                Перейдите на <span className={styles.shimmerElisey}>Елисей Pro</span>, чтобы поддержать автора,
                открыть фановые перки и отправлять треки на оценку{" "}
                <span className={styles.shimmerElisey}>@smokedope</span>
              </>
            ) : (
              <>
                Upgrade to <span className={styles.shimmerElisey}>Елисей Pro</span> to support the creator,
                unlock fun perks and send tracks to{" "}
                <span className={styles.shimmerElisey}>@smokedope</span>
              </>
            )
          ) : ru ? (
            <>
              Перейдите на <span className={styles.shimmerPlus}>Vessel+</span>, чтобы получить расширенные
              возможности
            </>
          ) : (
            <>
              Upgrade to <span className={styles.shimmerPlus}>Vessel+</span> to unlock extended features
            </>
          )}
        </p>

        <div
          className={`${styles.collapseGrid} ${styles.heroActionsWrap} ${
            checkoutMode === null ? `${styles.collapseGridOpen} ${styles.heroActionsWrapOpen}` : ""
          }`}
          aria-hidden={checkoutMode !== null}
        >
          <div className={styles.collapseInner}>
            <div className={styles.actionsStack}>
              <button
                type="button"
                className={`${styles.primaryBtn} ${isElisey ? styles.primaryBtnElisey : ""}`}
                onClick={() => openCheckout("buy")}
                tabIndex={checkoutMode === null ? 0 : -1}
              >
                <span className={styles.primaryBtnLabel}>{ru ? "Купить" : "Buy"}</span>
              </button>
              <button
                type="button"
                className={styles.secondaryBtn}
                onClick={() => openCheckout("gift")}
                tabIndex={checkoutMode === null ? 0 : -1}
              >
                {ru ? "Подарить" : "Gift"}
              </button>
            </div>
          </div>
        </div>
      </div>

      {/* Встроенная (inline) панель оформления с плавным раскрытием */}
      <div
        className={`${styles.collapseGrid} ${styles.checkoutOuter} ${
          checkoutMode !== null ? `${styles.collapseGridOpen} ${styles.checkoutOuterOpen}` : ""
        }`}
        aria-hidden={checkoutMode === null}
      >
        <div className={styles.collapseInner}>
          <div className={styles.checkoutCard}>
            <div
              className={`${styles.collapseGrid} ${
                lastCheckoutMode === "gift" ? styles.collapseGridOpen : ""
              }`}
              aria-hidden={lastCheckoutMode !== "gift"}
            >
              <div className={styles.collapseInner}>
                <div className={styles.checkoutGroup}>
                  <div className={styles.checkoutGroupTitle}>
                    {ru ? "Получатель подарка" : "Gift recipient"}
                  </div>
                  <div className={styles.checkoutGroupSub}>
                    {ru
                      ? "Укажите @username друга или оставьте пустым для подарочной ссылки"
                      : "Enter a friend's @username or leave blank for a gift link"}
                  </div>
                  <input
                    type="text"
                    className={styles.inlineInput}
                    value={giftUsername}
                    onChange={(e) => setGiftUsername(e.target.value)}
                    placeholder="@username"
                    tabIndex={checkoutMode === "gift" ? 0 : -1}
                  />
                </div>
              </div>
            </div>

            <div className={styles.checkoutGroup}>
              <div className={styles.checkoutGroupTitle}>{ru ? "Период" : "Period"}</div>
              <div className={styles.checkoutGroupSub}>
                {ru ? "На сколько оформить подписку" : "Choose subscription duration"}
              </div>
              <div className={styles.pillRow}>
                {PERIOD_OPTIONS.map((opt) => {
                  const active = period === opt.id;
                  return (
                    <button
                      key={opt.id}
                      type="button"
                      className={`${styles.choicePill} ${active ? styles.choicePillActive : ""}`}
                      onClick={() => setPeriod(opt.id)}
                      tabIndex={checkoutMode !== null ? 0 : -1}
                    >
                      <span>{ru ? opt.labelRu : opt.labelEn}</span>
                      {opt.discount && <span className={styles.discountTag}>{opt.discount}</span>}
                    </button>
                  );
                })}
              </div>
            </div>

            <div className={styles.checkoutGroup}>
              <div className={styles.checkoutGroupTitle}>
                {ru ? "Способ оплаты" : "Payment method"}
              </div>
              <div className={styles.checkoutGroupSub}>
                {ru ? "Выберите удобный способ оплаты" : "Choose a convenient payment method"}
              </div>
              <div className={styles.pillRow}>
                {PAYMENT_OPTIONS.map((opt) => {
                  const active = paymentMethod === opt.id;
                  return (
                    <button
                      key={opt.id}
                      type="button"
                      className={`${styles.choicePill} ${active ? styles.choicePillActive : ""}`}
                      onClick={() => setPaymentMethod(opt.id)}
                      tabIndex={checkoutMode !== null ? 0 : -1}
                    >
                      {opt.kind === "globe" ? <IconGlobe /> : <IconWallet />}
                      <span>{opt.label}</span>
                    </button>
                  );
                })}
              </div>
            </div>

            <div className={styles.termsBar}>
              {ru ? (
                <>
                  Оплачивая, вы принимаете <span className={styles.termsStrong}>условия подписки</span> и{" "}
                  <span className={styles.termsStrong}>соглашение</span>
                </>
              ) : (
                <>
                  By paying, you accept the <span className={styles.termsStrong}>subscription terms</span> and{" "}
                  <span className={styles.termsStrong}>agreement</span>
                </>
              )}
            </div>

            {!showPromo ? (
              <button
                type="button"
                className={styles.promoToggle}
                onClick={() => setShowPromo(true)}
                tabIndex={checkoutMode !== null ? 0 : -1}
              >
                {ru ? "Есть промокод или подарочный ключ?" : "Have a promo or gift code?"}
              </button>
            ) : (
              <div className={styles.inlineInputRow}>
                <input
                  type="text"
                  className={styles.inlineInput}
                  value={promoCode}
                  onChange={(e) => setPromoCode(e.target.value)}
                  placeholder={ru ? "Введите промокод или ключ" : "Enter promo or gift code"}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") handleApplyPromo();
                  }}
                  tabIndex={checkoutMode !== null ? 0 : -1}
                />
                <button
                  type="button"
                  className={styles.inlineInputBtn}
                  disabled={!promoCode.trim()}
                  onClick={handleApplyPromo}
                  tabIndex={checkoutMode !== null ? 0 : -1}
                >
                  {ru ? "Применить" : "Redeem"}
                </button>
              </div>
            )}

            <div className={styles.actionsStack}>
              <button
                type="button"
                className={`${styles.primaryBtn} ${isElisey ? styles.primaryBtnElisey : ""}`}
                onClick={handleCheckoutSubmit}
                tabIndex={checkoutMode !== null ? 0 : -1}
              >
                <span className={styles.primaryBtnLabel}>
                  {lastCheckoutMode === "gift" ? (ru ? "Подарить" : "Send gift") : (ru ? "Купить" : "Buy")}
                </span>
              </button>
              <button
                type="button"
                className={styles.secondaryBtn}
                onClick={() => setCheckoutMode(null)}
                tabIndex={checkoutMode !== null ? 0 : -1}
              >
                {ru ? "Отмена" : "Cancel"}
              </button>
            </div>
          </div>
        </div>
      </div>

      {/* Список преимуществ — без разделительных полосок, плавная смена тарифа */}
      <div key={`perks-${selectedTier}`} className={styles.tierPerksGroup}>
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
      </div>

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
    </div>
  );
}
