import { useEffect, useMemo, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import * as api from "../../../api/commands";
import type { PlanInfo } from "../../../api/types";
import { openExternal } from "../../../services/updater";
import { useSession, useToastActions } from "../../../store";
import { useAccountSubscription } from "../../../store/AccountContext";
import { LegalDocModal } from "../../../components/LegalDocModal";
import type { LegalDocKind } from "../../../data/legalDocs";
import styles from "./SubscriptionSection.module.css";

type SelectedTier = "plus" | "elisey_pro";
type CheckoutMode = null | "buy" | "gift";
type BillingPeriod = "1m" | "3m" | "6m" | "1y";
type PaymentMethod = "sbp" | "crypto";

interface PendingOrderState {
  orderId: string;
  paymentUrl: string;
  amountRub: number;
  isGift: boolean;
}

interface PerkItem {
  id: string;
  title: string;
  desc?: string;
  freeLabel?: string;
  soon?: boolean;
  beta?: boolean;
}

const CATALOG_PRICES_RUB: Record<SelectedTier, Record<BillingPeriod, number>> = {
  plus: { "1m": 150, "3m": 414, "6m": 756, "1y": 1350 },
  elisey_pro: { "1m": 500, "3m": 1380, "6m": 2520, "1y": 4500 },
};

const RECEIPT_EMAIL_STORAGE_KEY = "vessel:receipt_email";

function isValidEmail(raw: string): boolean {
  const s = raw.trim();
  if (s.length < 5 || s.length > 254 || /\s/.test(s)) return false;
  const parts = s.split("@");
  if (parts.length !== 2) return false;
  const [local, domain] = parts;
  if (!local || !domain || !domain.includes(".")) return false;
  const tld = domain.split(".").pop() ?? "";
  return tld.length >= 2 && !domain.startsWith(".") && !domain.endsWith(".");
}

function isAllowedPaymentRedirectUrl(raw?: string | null): boolean {
  if (!raw) return false;
  try {
    const u = new URL(raw.trim());
    if (u.protocol !== "https:" || u.username || u.password) return false;
    const host = u.hostname.toLowerCase();
    return (
      host === "platega.io" ||
      host.endsWith(".platega.io") ||
      host === "platega.com" ||
      host.endsWith(".platega.com")
    );
  } catch {
    return false;
  }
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

  const [selectedTier, setSelectedTier] = useState<SelectedTier>(() => {
    try {
      const pref = sessionStorage.getItem("vessel:preferred_sub_tier");
      if (pref === "elisey_pro" || pref === "plus") {
        sessionStorage.removeItem("vessel:preferred_sub_tier");
        return pref;
      }
    } catch {
      // ignore storage errors
    }
    return "plus";
  });
  const [checkoutMode, setCheckoutMode] = useState<CheckoutMode>(null);
  const [lastCheckoutMode, setLastCheckoutMode] = useState<"buy" | "gift">("buy");
  const [period, setPeriod] = useState<BillingPeriod>("1m");
  const [paymentMethod, setPaymentMethod] = useState<PaymentMethod>("sbp");
  const [receiptEmail, setReceiptEmail] = useState<string>(() => {
    try {
      return localStorage.getItem(RECEIPT_EMAIL_STORAGE_KEY) ?? "";
    } catch {
      return "";
    }
  });
  const [checkoutBusy, setCheckoutBusy] = useState(false);
  const [checkoutError, setCheckoutError] = useState<string | null>(null);
  const [pendingOrder, setPendingOrder] = useState<PendingOrderState | null>(null);

  const openCheckout = (mode: "buy" | "gift") => {
    setLastCheckoutMode(mode);
    setCheckoutMode(mode);
    setCheckoutError(null);
  };
  const [giftUsername, setGiftUsername] = useState("");
  const [showPromo, setShowPromo] = useState(false);
  const [promoCode, setPromoCode] = useState("");
  const [legalDoc, setLegalDoc] = useState<LegalDocKind | null>(null);

  const billingStatusQuery = useQuery({
    queryKey: ["billing-status"],
    enabled: !serverOffline,
    staleTime: 2 * 60_000,
    gcTime: 10 * 60_000,
    queryFn: () => api.billingGetStatus().catch(() => null),
  });
  const plategaEnabled = billingStatusQuery.data ? billingStatusQuery.data.platega_enabled : true;

  // Поллинг статуса созданного заказа Platega каждые 3 сек + при возврате фокуса окна
  useEffect(() => {
    if (!pendingOrder) return;
    let active = true;
    const startedAt = Date.now();

    const pollOnce = async () => {
      if (!active) return;
      if (Date.now() - startedAt > 15 * 60_000) {
        setPendingOrder(null);
        return;
      }
      try {
        const res = await api.billingGetOrderStatus(pendingOrder.orderId);
        if (!active) return;
        const st = res.status.toLowerCase();
        if (st === "confirmed") {
          setPendingOrder(null);
          setCheckoutMode(null);
          setCheckoutError(null);
          void refreshEntitlements();
          showToast(
            res.is_gift
              ? ru
                ? "Оплата прошла! Подарочная подписка активирована получателю."
                : "Payment confirmed! Gift subscription activated."
              : ru
                ? "Оплата прошла! Подписка активирована."
                : "Payment confirmed! Subscription activated.",
          );
        } else if (st === "canceled" || st === "failed" || st === "expired") {
          setPendingOrder(null);
          setCheckoutError(
            ru
              ? "Платёж не был завершён или истёк. Попробуйте создать счёт снова."
              : "Payment was not completed or expired. Please try again.",
          );
        }
      } catch {
        // transient network hiccup — retry on next tick
      }
    };

    const timer = window.setInterval(() => void pollOnce(), 3_000);
    const onFocus = () => void pollOnce();
    window.addEventListener("focus", onFocus);
    return () => {
      active = false;
      window.clearInterval(timer);
      window.removeEventListener("focus", onFocus);
    };
  }, [pendingOrder, refreshEntitlements, ru, showToast]);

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
          id: "tierlist",
          title: ru ? "Музыкальный Тир-лист треков, альбомов и артистов" : "Musical Tier List for tracks, albums & artists",
          desc: ru
            ? "Собирай тир-листы из поиска или своей медиатеки, слушай треки в один клик и сохраняй PNG."
            : "Build tier lists from search or your library, play tracks in one click and export PNG.",
          beta: true,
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

  const selectedPriceRub = CATALOG_PRICES_RUB[selectedTier][period];

  const handleCheckoutSubmit = async () => {
    if (checkoutBusy) return;
    setCheckoutError(null);

    if (accountState?.kind !== "authenticated") {
      setCheckoutError(
        ru ? "Войдите в аккаунт Vessel, чтобы оформить подписку." : "Sign in to your Vessel account first.",
      );
      return;
    }
    if (serverOffline || !plategaEnabled) {
      setCheckoutError(
        ru
          ? "Онлайн-оплата временно недоступна — проверьте подключение к серверу."
          : "Online checkout is temporarily unavailable.",
      );
      return;
    }

    const cleanEmail = receiptEmail.trim();
    if (!isValidEmail(cleanEmail)) {
      setCheckoutError(
        ru
          ? "Укажите корректный E-mail — он обязателен для чека об оплате."
          : "Enter a valid e-mail address for the payment receipt.",
      );
      return;
    }

    const cleanGift = lastCheckoutMode === "gift" ? giftUsername.trim().replace(/^@+/, "") : "";
    if (lastCheckoutMode === "gift" && !cleanGift) {
      setCheckoutError(
        ru
          ? "Укажите @username получателя подарка в Vessel."
          : "Enter the recipient's Vessel @username.",
      );
      return;
    }

    try {
      localStorage.setItem(RECEIPT_EMAIL_STORAGE_KEY, cleanEmail);
    } catch {
      // ignore storage failure
    }

    setCheckoutBusy(true);
    try {
      const res = await api.billingCreateCheckout({
        plan_code: selectedTier,
        period,
        payment_method: paymentMethod,
        email: cleanEmail,
        gift_username: cleanGift || null,
      });
      if (!isAllowedPaymentRedirectUrl(res.payment_url)) {
        throw new Error(
          ru ? "Платёжный шлюз вернул некорректную ссылку." : "Invalid payment URL returned.",
        );
      }
      setPendingOrder({
        orderId: res.order_id,
        paymentUrl: res.payment_url,
        amountRub: res.amount_rub,
        isGift: lastCheckoutMode === "gift",
      });
      await openExternal(res.payment_url);
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : String(err ?? "");
      setCheckoutError(
        msg ||
          (ru
            ? "Не удалось создать платёж — попробуйте через минуту."
            : "Failed to create payment — please try again."),
      );
    } finally {
      setCheckoutBusy(false);
    }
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
              className={`${styles.collapseGrid} ${styles.giftCollapseWrap} ${
                lastCheckoutMode === "gift"
                  ? `${styles.collapseGridOpen} ${styles.giftCollapseWrapOpen}`
                  : ""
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
                      ? "Укажите @username друга в Vessel — подписка придёт ему сразу после оплаты"
                      : "Enter a friend's Vessel @username — the subscription activates right after payment"}
                  </div>
                  <input
                    type="text"
                    className={styles.inlineInput}
                    value={giftUsername}
                    onChange={(e) => {
                      setGiftUsername(e.target.value);
                      if (checkoutError) setCheckoutError(null);
                    }}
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
                  const price = CATALOG_PRICES_RUB[selectedTier][opt.id];
                  return (
                    <button
                      key={opt.id}
                      type="button"
                      className={`${styles.choicePill} ${active ? styles.choicePillActive : ""}`}
                      onClick={() => setPeriod(opt.id)}
                      tabIndex={checkoutMode !== null ? 0 : -1}
                    >
                      <span className={styles.choicePillTop}>
                        <span>{ru ? opt.labelRu : opt.labelEn}</span>
                        {opt.discount && <span className={styles.discountTag}>{opt.discount}</span>}
                      </span>
                      <span className={styles.choicePillPrice}>{fmtNum(price, ru)} ₽</span>
                    </button>
                  );
                })}
              </div>
            </div>

            <div className={styles.checkoutGroup}>
              <div className={styles.checkoutGroupTitle}>{ru ? "Способ оплаты" : "Payment method"}</div>
              <div className={styles.methodRow}>
                <button
                  type="button"
                  className={`${styles.methodCard} ${paymentMethod === "sbp" ? styles.methodCardActive : ""}`}
                  onClick={() => setPaymentMethod("sbp")}
                  tabIndex={checkoutMode !== null ? 0 : -1}
                >
                  <span className={styles.methodTitle}>{ru ? "СБП (НСПК)" : "SBP (QR / Bank)"}</span>
                  <span className={styles.methodSub}>
                    {ru ? "QR-код или ссылка в банке" : "QR code or bank app"}
                  </span>
                </button>
                <button
                  type="button"
                  className={`${styles.methodCard} ${paymentMethod === "crypto" ? styles.methodCardActive : ""}`}
                  onClick={() => setPaymentMethod("crypto")}
                  tabIndex={checkoutMode !== null ? 0 : -1}
                >
                  <span className={styles.methodTitle}>{ru ? "Криптовалюта" : "Cryptocurrency"}</span>
                  <span className={styles.methodSub}>
                    {ru ? "USDT, TON, BTC и другие" : "USDT, TON, BTC and more"}
                  </span>
                </button>
              </div>
            </div>

            <div className={styles.checkoutGroup}>
              <div className={styles.checkoutGroupTitle}>{ru ? "E-mail для чека *" : "Receipt e-mail *"}</div>
              <div className={styles.checkoutGroupSub}>
                {ru ? "На эту почту придёт чек об оплате" : "Your payment receipt will be sent here"}
              </div>
              <input
                type="email"
                className={styles.inlineInput}
                value={receiptEmail}
                onChange={(e) => {
                  setReceiptEmail(e.target.value);
                  if (checkoutError) setCheckoutError(null);
                }}
                placeholder="you@example.com"
                tabIndex={checkoutMode !== null ? 0 : -1}
              />
            </div>

            {pendingOrder && (
              <div className={styles.pendingBox}>
                <div className={styles.pendingTitle}>
                  {ru ? "Ожидаем подтверждение оплаты…" : "Waiting for payment confirmation…"}
                </div>
                <div className={styles.pendingDesc}>
                  {ru
                    ? "Страница оплаты Platega открылась в браузере. Как только платёж пройдёт, подписка активируется в приложении автоматически."
                    : "The Platega checkout page opened in your browser. Your subscription will activate automatically as soon as payment completes."}
                </div>
                <div className={styles.pendingActions}>
                  <button
                    type="button"
                    className={styles.pendingActionBtn}
                    onClick={() => {
                      if (isAllowedPaymentRedirectUrl(pendingOrder.paymentUrl)) {
                        void openExternal(pendingOrder.paymentUrl);
                      }
                    }}
                  >
                    {ru ? "Открыть оплату снова" : "Reopen checkout"}
                  </button>
                  <button
                    type="button"
                    className={styles.pendingCancelBtn}
                    onClick={() => setPendingOrder(null)}
                  >
                    {ru ? "Скрыть" : "Dismiss"}
                  </button>
                </div>
              </div>
            )}

            {checkoutError && <div className={styles.checkoutError}>{checkoutError}</div>}

            <div className={styles.termsBar}>
              {ru ? (
                <>
                  Оплачивая, вы принимаете{" "}
                  <button
                    type="button"
                    className={styles.termsLink}
                    onClick={() => setLegalDoc("terms")}
                    tabIndex={checkoutMode !== null ? 0 : -1}
                  >
                    условия подписки и соглашение
                  </button>{" "}
                  и{" "}
                  <button
                    type="button"
                    className={styles.termsLink}
                    onClick={() => setLegalDoc("privacy")}
                    tabIndex={checkoutMode !== null ? 0 : -1}
                  >
                    политику конфиденциальности
                  </button>
                  . Платёжный шлюз может взимать комиссию — итоговая сумма видна перед подтверждением.
                </>
              ) : (
                <>
                  By paying, you accept the{" "}
                  <button
                    type="button"
                    className={styles.termsLink}
                    onClick={() => setLegalDoc("terms")}
                    tabIndex={checkoutMode !== null ? 0 : -1}
                  >
                    subscription terms &amp; agreement
                  </button>{" "}
                  and{" "}
                  <button
                    type="button"
                    className={styles.termsLink}
                    onClick={() => setLegalDoc("privacy")}
                    tabIndex={checkoutMode !== null ? 0 : -1}
                  >
                    privacy policy
                  </button>
                  . Gateway processing fees are shown before confirmation.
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
                onClick={() => void handleCheckoutSubmit()}
                disabled={checkoutBusy}
                tabIndex={checkoutMode !== null ? 0 : -1}
              >
                <span className={styles.primaryBtnLabel}>
                  {checkoutBusy
                    ? ru
                      ? "Создание счёта…"
                      : "Creating checkout…"
                    : lastCheckoutMode === "gift"
                      ? ru
                        ? `Подарить за ${fmtNum(selectedPriceRub, ru)} ₽`
                        : `Gift for ${fmtNum(selectedPriceRub, ru)} ₽`
                      : ru
                        ? `Оплатить ${fmtNum(selectedPriceRub, ru)} ₽`
                        : `Pay ${fmtNum(selectedPriceRub, ru)} ₽`}
                </span>
              </button>
              <button
                type="button"
                className={styles.secondaryBtn}
                onClick={() => {
                  setCheckoutMode(null);
                  setCheckoutError(null);
                }}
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
              {perk.beta ? (
                <span className={styles.betaPill}>Beta</span>
              ) : perk.soon ? (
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

      <LegalDocModal doc={legalDoc} lang={lang} onClose={() => setLegalDoc(null)} />
    </div>
  );
}
