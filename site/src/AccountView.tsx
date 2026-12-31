import { useCallback, useEffect, useState, type CSSProperties, type FormEvent } from "react";
import type { Lang } from "./copy";
import {
  ApiHttpError,
  createBillingCheckout,
  fetchBillingOrderStatus,
  fetchCaptcha,
  fetchEntitlements,
  fetchUserProfile,
  loadSavedEmail,
  loadStoredAuth,
  loginUser,
  logoutUser,
  registerUser,
  resolveMediaUrl,
  saveReceiptEmail,
  updateDisplayName,
  type AccountEntitlements,
  type CaptchaChallenge,
  type ProfileStyleData,
  type StoredAuth,
  type UserInfo,
} from "./api";
import { TierWordmark } from "./PlanBrand";
import { SlidingTabs } from "./SlidingTabs";
import {
  BILLING_PERIODS,
  PAID_TIERS,
  SUPPORT_TELEGRAM_HANDLE,
  SUPPORT_TELEGRAM_URL,
  formatRub,
  pricePerMonthRub,
  type BillingPeriodId,
  type PaidTierId,
  type PaymentMethodId,
} from "./pricing";

interface AccountViewProps {
  lang: Lang;
  auth: StoredAuth | null;
  entitlements: AccountEntitlements | null;
  initialTier: PaidTierId;
  initialPeriod: BillingPeriodId;
  onAuthChange: (next: StoredAuth | null, entitlements: AccountEntitlements | null) => void;
  onNavigateHome: () => void;
}

const EMAIL_RE = /^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/;
const VALID_FONTS = new Set(["default", "display", "mono", "serif", "handwritten", "pixel", "rounded"]);
const VALID_EFFECTS = new Set(["none", "shimmer", "glow", "gradient", "outline", "shadow3d"]);

function isValidUsername(raw: string): boolean {
  if (raw.length < 3 || raw.length > 32) return false;
  if (raw.startsWith(".") || raw.endsWith(".") || raw.includes("..")) return false;
  return /^[A-Za-z0-9_.-]+$/.test(raw);
}

function safeCaptchaImageUrl(val?: string | null): string | undefined {
  if (!val) return undefined;
  return /^data:image\/png;base64,[A-Za-z0-9+/=]+$/.test(val) ? val : undefined;
}

function isValidHexColor(v?: string | null): v is string {
  return typeof v === "string" && /^#[0-9a-fA-F]{6}$/.test(v.trim());
}

function clamp(v: unknown, min: number, max: number, fallback: number): number {
  if (typeof v !== "number" || !Number.isFinite(v)) return fallback;
  return Math.min(max, Math.max(min, v));
}

function profileNameClasses(style?: ProfileStyleData | null, enabled = false): string {
  if (!enabled || !style) return "prof-styled-name prof-font-default prof-fx-none";
  const font = style.name_font && VALID_FONTS.has(style.name_font) ? style.name_font : "default";
  const fx = style.name_effect && VALID_EFFECTS.has(style.name_effect) ? style.name_effect : "none";
  const cls = ["prof-styled-name", `prof-font-${font}`, `prof-fx-${fx}`];
  if (isValidHexColor(style.accent_color)) cls.push("prof-has-accent");
  return cls.join(" ");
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

function readPaymentReturnFromHash(): { payment: "success" | "failed"; orderId: string } | null {
  if (typeof window === "undefined") return null;
  const hash = window.location.hash || "";
  const qIdx = hash.indexOf("?");
  if (qIdx < 0) return null;
  const params = new URLSearchParams(hash.slice(qIdx + 1));
  const payment = params.get("payment");
  const orderId = params.get("order");
  if ((payment !== "success" && payment !== "failed") || !orderId || !/^[0-9a-f-]{36}$/i.test(orderId)) {
    return null;
  }
  return { payment, orderId };
}

function formatDate(ms: number | null | undefined, lang: Lang): string | null {
  if (!ms || ms <= 0) return null;
  try {
    return new Intl.DateTimeFormat(lang === "ru" ? "ru-RU" : "en-US", {
      day: "numeric",
      month: "long",
      year: "numeric",
    }).format(new Date(ms));
  } catch {
    return null;
  }
}

export function AccountView({
  lang,
  auth,
  entitlements,
  initialTier,
  initialPeriod,
  onAuthChange,
  onNavigateHome,
}: AccountViewProps) {
  const ru = lang === "ru";

  // Auth form state
  const [authMode, setAuthMode] = useState<"login" | "register">("login");
  const [nickname, setNickname] = useState("");
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [captcha, setCaptcha] = useState<CaptchaChallenge | null>(null);
  const [captchaClicks, setCaptchaClicks] = useState<number[]>([]);
  const [authBusy, setAuthBusy] = useState(false);
  const [authStatus, setAuthStatus] = useState<string | null>(null);
  const [authError, setAuthError] = useState<string | null>(null);

  // Dashboard / checkout state
  const [profile, setProfile] = useState<UserInfo | null>(auth?.user ?? null);
  const [refreshing, setRefreshing] = useState(false);
  const [tier, setTier] = useState<PaidTierId>(initialTier);
  const [period, setPeriod] = useState<BillingPeriodId>(initialPeriod);
  const [buyMode, setBuyMode] = useState<"self" | "gift">("self");
  const [giftUsername, setGiftUsername] = useState("");
  const [paymentMethod, setPaymentMethod] = useState<PaymentMethodId>("sbp");
  const [email, setEmail] = useState(loadSavedEmail);
  const [checkoutBusy, setCheckoutBusy] = useState(false);
  const [checkoutNotice, setCheckoutNotice] = useState<{ kind: "info" | "error"; text: string } | null>(null);
  const [pendingReturn, setPendingReturn] = useState<{ payment: "success" | "failed"; orderId: string } | null>(
    () => readPaymentReturnFromHash(),
  );
  const authUserId = auth?.user?.id ?? null;

  useEffect(() => {
    setTier(initialTier);
  }, [initialTier]);

  useEffect(() => {
    setPeriod(initialPeriod);
  }, [initialPeriod]);

  useEffect(() => {
    setProfile(auth?.user ?? null);
  }, [auth]);

  // Подхватываем возврат с платёжной страницы, если хэш обновился уже при смонтированном AccountView
  useEffect(() => {
    const syncHash = () => {
      const parsed = readPaymentReturnFromHash();
      if (parsed) setPendingReturn(parsed);
    };
    window.addEventListener("hashchange", syncHash);
    return () => window.removeEventListener("hashchange", syncHash);
  }, []);

  // Обработка возврата с платёжной страницы Platega (?payment=success|failed&order=<uuid>).
  // Зависит только от `authUserId` и `pendingReturn`, чтобы фоновый fetchUserProfile() в App.tsx не прерывал поллинг.
  useEffect(() => {
    if (!authUserId || !pendingReturn) return;
    const { payment, orderId } = pendingReturn;

    if (window.location.hash.includes("?")) {
      window.history.replaceState(null, "", "#account");
    }

    if (payment === "failed") {
      setPendingReturn(null);
      setCheckoutNotice({
        kind: "error",
        text: ru
          ? "Оплата была отменена или не завершена. Деньги не списаны — можно попробовать ещё раз."
          : "Payment was cancelled or did not complete. You can try again.",
      });
      return;
    }

    let cancelled = false;
    setCheckoutNotice({
      kind: "info",
      text: ru ? "Проверяем подтверждение оплаты..." : "Verifying your payment...",
    });

    const pollOrder = async () => {
      for (let attempt = 0; attempt < 10 && !cancelled; attempt++) {
        try {
          const st = await fetchBillingOrderStatus(orderId);
          if (cancelled) return;
          if (st.status === "confirmed") {
            const currentAuth = loadStoredAuth();
            const [freshProfile, freshEnt] = await Promise.all([
              fetchUserProfile().catch(() => currentAuth?.user ?? null),
              fetchEntitlements().catch(() => null),
            ]);
            if (cancelled) return;
            const latestAuth = loadStoredAuth();
            if (latestAuth && freshProfile) {
              const updated: StoredAuth = { ...latestAuth, user: freshProfile };
              setProfile(freshProfile);
              onAuthChange(updated, freshEnt);
            }
            setPendingReturn(null);
            setCheckoutNotice({
              kind: "info",
              text: st.is_gift
                ? (ru ? "Оплата прошла! Подарочная подписка уже активирована получателю." : "Payment confirmed! Gift subscription is now active.")
                : (ru ? "Оплата прошла! Подписка активирована и уже синхронизируется с приложением Vessel." : "Payment confirmed! Your subscription is active and syncing to Vessel."),
            });
            return;
          }
          if (st.status === "canceled" || st.status === "expired" || st.status === "failed") {
            setPendingReturn(null);
            setCheckoutNotice({
              kind: "error",
              text: ru
                ? "Оплата не подтверждена (заказ отменён или истёк)."
                : "Payment was not confirmed (order canceled or expired).",
            });
            return;
          }
        } catch {
          // игнорируем кратковременную сетевую ошибку между попытками
        }
        await new Promise((r) => window.setTimeout(r, 2500));
      }
      if (!cancelled) {
        setPendingReturn(null);
        setCheckoutNotice({
          kind: "info",
          text: ru
            ? `Платёж обрабатывается банком — подписка появится автоматически в течение минуты. При вопросах: ${SUPPORT_TELEGRAM_HANDLE}.`
            : `Payment is still being confirmed by the bank — your subscription will appear automatically shortly. Support: ${SUPPORT_TELEGRAM_HANDLE}.`,
        });
      }
    };

    void pollOrder();
    return () => {
      cancelled = true;
    };
  }, [authUserId, pendingReturn, onAuthChange, ru]);

  const loadCaptcha = useCallback(async () => {
    setAuthError(null);
    setCaptchaClicks([]);
    setAuthStatus(ru ? "Подключаем защищённую сессию браузера..." : "Establishing secure browser session...");
    try {
      const ch = await fetchCaptcha();
      setCaptcha(ch);
      setAuthStatus(null);
    } catch (err) {
      setAuthStatus(null);
      setAuthError(err instanceof Error ? err.message : (ru ? "Не удалось загрузить капчу" : "Failed to load captcha"));
    }
  }, [ru]);

  useEffect(() => {
    if (!auth && authMode === "register") {
      void loadCaptcha();
    } else if (authMode === "login") {
      setCaptcha(null);
      setCaptchaClicks([]);
    }
  }, [auth, authMode, loadCaptcha]);

  const refreshAccount = useCallback(async () => {
    if (!auth) return;
    setRefreshing(true);
    try {
      const [freshProfile, freshEnt] = await Promise.all([
        fetchUserProfile().catch(() => null),
        fetchEntitlements().catch(() => null),
      ]);
      const currentAuth = loadStoredAuth();
      if (!currentAuth) {
        setProfile(null);
        onAuthChange(null, null);
        return;
      }
      const nextProfile = freshProfile ?? currentAuth.user;
      const updated: StoredAuth = { ...currentAuth, user: nextProfile };
      setProfile(nextProfile);
      onAuthChange(updated, freshEnt);
    } finally {
      setRefreshing(false);
    }
  }, [auth, onAuthChange]);

  const toggleCaptchaItem = (id: number) => {
    setCaptchaClicks((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  const handleAuthSubmit = async (e: FormEvent) => {
    e.preventDefault();
    const cleanUser = username.trim().replace(/^@+/, "");
    const cleanNick = nickname.trim();
    if (!cleanUser || !password) return;
    if (authMode === "register" && !cleanNick) {
      setAuthError(ru ? "Укажите никнейм" : "Enter a nickname");
      return;
    }
    setAuthError(null);
    setAuthBusy(true);
    setAuthStatus(ru ? "Проверяем устройство и выполняем вход..." : "Verifying browser and signing in...");
    try {
      let nextAuth: StoredAuth;
      if (authMode === "login") {
        nextAuth = await loginUser(
          cleanUser,
          password,
          captcha ? { id: captcha.id, clicks: captchaClicks } : undefined,
        );
      } else {
        if (!captcha) throw new Error(ru ? "Сначала загрузите капчу" : "Load captcha first");
        nextAuth = await registerUser(cleanUser, password, captcha.id, captchaClicks);
        if (cleanNick) {
          const withNick = await updateDisplayName(cleanNick).catch(() => null);
          if (withNick) nextAuth = { ...nextAuth, user: withNick };
        }
      }
      const [freshProfile, freshEnt] = await Promise.all([
        fetchUserProfile().catch(() => nextAuth.user),
        fetchEntitlements().catch(() => null),
      ]);
      const merged: StoredAuth = { ...nextAuth, user: freshProfile };
      setProfile(freshProfile);
      setNickname("");
      setPassword("");
      setCaptcha(null);
      setCaptchaClicks([]);
      onAuthChange(merged, freshEnt);
    } catch (err) {
      const msg = err instanceof Error ? err.message : (ru ? "Ошибка авторизации" : "Sign-in error");
      setAuthError(msg);
      if (captcha !== null || /капч|captcha|символ/i.test(msg)) {
        await loadCaptcha();
      }
    } finally {
      setAuthBusy(false);
      setAuthStatus(null);
    }
  };

  const handleLogout = async () => {
    await logoutUser();
    setProfile(null);
    setEmail("");
    setGiftUsername("");
    setNickname("");
    setUsername("");
    setPassword("");
    setPendingReturn(null);
    setCheckoutNotice(null);
    onAuthChange(null, null);
  };

  const selectedTier = PAID_TIERS[tier];
  const selectedPeriod = BILLING_PERIODS.find((p) => p.id === period) ?? BILLING_PERIODS[0];
  const totalRub = selectedTier.pricesRub[period];
  const perMonthRub = pricePerMonthRub(tier, period);

  const handleCheckout = async (e: FormEvent) => {
    e.preventDefault();
    if (checkoutBusy) return;
    const cleanEmail = email.trim();
    if (!EMAIL_RE.test(cleanEmail) || cleanEmail.length > 254) {
      setCheckoutNotice({
        kind: "error",
        text: ru
          ? "Укажите корректный E-mail — он обязателен для отправки чека об оплате."
          : "Enter a valid email address — it is required to deliver your payment receipt.",
      });
      return;
    }
    let cleanRecipient: string | null = null;
    if (buyMode === "gift") {
      cleanRecipient = giftUsername.trim().replace(/^@+/, "");
      if (!isValidUsername(cleanRecipient)) {
        setCheckoutNotice({
          kind: "error",
          text: ru
            ? "Логин получателя: 3–32 символа (латиница, цифры, _ - .)."
            : "Recipient username: 3–32 characters (letters, digits, _ - .).",
        });
        return;
      }
      if (profile?.username && cleanRecipient.toLowerCase() === profile.username.toLowerCase()) {
        setCheckoutNotice({
          kind: "error",
          text: ru
            ? "Нельзя подарить подписку самому себе — переключите режим на «Себе»."
            : "You cannot gift a subscription to yourself — switch to «For me».",
        });
        return;
      }
    }
    saveReceiptEmail(cleanEmail);
    setCheckoutNotice(null);
    setCheckoutBusy(true);
    try {
      const res = await createBillingCheckout({
        plan_code: tier,
        period,
        payment_method: paymentMethod,
        email: cleanEmail,
        gift_username: cleanRecipient,
      });
      if (!isAllowedPaymentRedirectUrl(res.payment_url)) {
        throw new Error(ru ? "Некорректная ссылка на оплату от платёжного шлюза." : "Invalid payment URL returned.");
      }
      window.location.assign(res.payment_url);
    } catch (err) {
      if (err instanceof ApiHttpError && err.status === 503) {
        setCheckoutNotice({
          kind: "info",
          text: ru
            ? `Заказ подготовлен (${selectedTier.name} · ${selectedPeriod.labelRu} · ${formatRub(totalRub, lang)} · ${paymentMethod === "sbp" ? "СБП" : "Криптовалюта"}, чек на ${cleanEmail}). Платёжный шлюз проходит финальное согласование — онлайн-оплата откроется сразу после активации кассы. По вопросам: ${SUPPORT_TELEGRAM_HANDLE}.`
            : `Order ready (${selectedTier.name} · ${selectedPeriod.labelEn} · ${formatRub(totalRub, lang)} · ${paymentMethod === "sbp" ? "SBP" : "Crypto"}, receipt to ${cleanEmail}). Payment gateway is completing bank approval — live checkout will open immediately after activation. Support: ${SUPPORT_TELEGRAM_HANDLE}.`,
        });
      } else {
        setCheckoutNotice({
          kind: "error",
          text: err instanceof Error ? err.message : (ru ? "Не удалось создать платёж" : "Failed to create payment"),
        });
      }
    } finally {
      setCheckoutBusy(false);
    }
  };

  const avatarUrl = resolveMediaUrl(profile?.avatar_url);
  const bannerUrl = resolveMediaUrl(profile?.banner_url);
  const displayName = profile?.display_name?.trim() || profile?.username || "";
  const initialLetter = (displayName[0] || "V").toUpperCase();
  const expiryText = formatDate(entitlements?.current_period_end_ms, lang);
  const isPaid = Boolean(entitlements?.is_paid);
  const paidTierId: PaidTierId = entitlements?.plan_code === "elisey_pro" ? "elisey_pro" : "plus";
  const pStyle = profile?.profile_style;

  const profileStripVars: CSSProperties = {};
  if (isPaid && isValidHexColor(pStyle?.accent_color)) {
    (profileStripVars as Record<string, string>)["--prof-accent"] = pStyle.accent_color.toLowerCase();
  }

  const bannerImgStyle: CSSProperties | undefined = bannerUrl
    ? {
        objectPosition: `${clamp(pStyle?.banner_pos_x, 0, 100, 50).toFixed(1)}% ${clamp(pStyle?.banner_pos_y, 0, 100, 50).toFixed(1)}%`,
        transform:
          clamp(pStyle?.banner_zoom, 1, 2.2, 1) > 1.001
            ? `scale(${clamp(pStyle?.banner_zoom, 1, 2.2, 1).toFixed(3)})`
            : clamp(pStyle?.banner_blur, 0, 16, 0) > 0.1
              ? "scale(1.06)"
              : undefined,
        transformOrigin: `${clamp(pStyle?.banner_pos_x, 0, 100, 50).toFixed(1)}% ${clamp(pStyle?.banner_pos_y, 0, 100, 50).toFixed(1)}%`,
        filter:
          clamp(pStyle?.banner_blur, 0, 16, 0) > 0.1
            ? `blur(${clamp(pStyle?.banner_blur, 0, 16, 0).toFixed(1)}px)`
            : undefined,
      }
    : undefined;

  return (
    <section className="subpage account-page">
      <div className="subpage-top">
        <button type="button" className="back-link" onClick={onNavigateHome}>
          ← {ru ? "На главную" : "Back to home"}
        </button>
      </div>

      {!auth ? (
        <div className="auth-layout">
          <div className="head">
            <h1>{ru ? "Личный кабинет" : "Account"}</h1>
            <p>
              {ru
                ? "Войди в свой аккаунт Vessel, чтобы посмотреть активный тариф, оформить Vessel+ или Елисей Pro либо подарить подписку другу."
                : "Sign in to your Vessel account to check your active plan, get Vessel+ or Елисей Pro, or gift a subscription to a friend."}
            </p>
            <div className="auth-meta">
              <p>
                {ru ? "Подписка активируется автоматически в приложении сразу после оплаты." : "Subscriptions activate automatically inside the app right after payment."}
              </p>
              <a href={SUPPORT_TELEGRAM_URL} target="_blank" rel="noopener noreferrer">
                {ru ? `Поддержка в Telegram: ${SUPPORT_TELEGRAM_HANDLE}` : `Telegram support: ${SUPPORT_TELEGRAM_HANDLE}`}
              </a>
            </div>
          </div>

          <div className="glass-card auth-card">
            <SlidingTabs
              className="auth-tabs"
              role="tablist"
              ariaLabel={ru ? "Вход или регистрация" : "Sign in or create account"}
              value={authMode}
              onChange={(next) => { setAuthMode(next); setAuthError(null); }}
              items={[
                { id: "login", label: ru ? "Вход" : "Sign in" },
                { id: "register", label: ru ? "Регистрация" : "Create account" },
              ]}
            />

            {authError && <div className="notice notice-err" role="alert">{authError}</div>}
            {authStatus && <div className="notice notice-info">{authStatus}</div>}

            <form className="form-stack" onSubmit={handleAuthSubmit}>
              <div className={`collapse-box ${authMode === "register" ? "open" : ""}`} aria-hidden={authMode !== "register"}>
                <div className="collapse-inner">
                  <label className="field">
                    <span>{ru ? "Никнейм" : "Nickname"}</span>
                    <input
                      type="text"
                      value={nickname}
                      onChange={(e) => setNickname(e.target.value)}
                      placeholder={ru ? "Как тебя показывать в Vessel" : "Your display name"}
                      autoComplete="nickname"
                      maxLength={64}
                      required={authMode === "register"}
                      tabIndex={authMode === "register" ? 0 : -1}
                    />
                  </label>
                </div>
              </div>

              <label className="field">
                <span>{ru ? "Логин Vessel" : "Vessel username"}</span>
                <input
                  type="text"
                  value={username}
                  onChange={(e) => setUsername(e.target.value)}
                  placeholder="username"
                  autoComplete="username"
                  maxLength={32}
                  required
                />
              </label>

              <label className="field">
                <span>{ru ? "Пароль" : "Password"}</span>
                <input
                  type="password"
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  placeholder="••••••••"
                  autoComplete={authMode === "login" ? "current-password" : "new-password"}
                  minLength={authMode === "register" ? 8 : undefined}
                  required
                />
              </label>

              <div className={`collapse-box ${captcha ? "open" : ""}`} aria-hidden={!captcha}>
                <div className="collapse-inner">
                  {captcha && (
                    <div className="field captcha-field">
                      <div className="captcha-head">
                        <span>{ru ? "Нажмите символы по порядку" : "Click symbols in order"}</span>
                        <button type="button" className="text-btn" onClick={() => void loadCaptcha()}>
                          {ru ? "Обновить" : "Refresh"}
                        </button>
                      </div>
                      {safeCaptchaImageUrl(captcha.prompt_svg) && (
                        <img className="captcha-prompt" src={safeCaptchaImageUrl(captcha.prompt_svg)} alt="" />
                      )}
                      {safeCaptchaImageUrl(captcha.board_svg) && (
                        <div className="captcha-board">
                          <img src={safeCaptchaImageUrl(captcha.board_svg)} alt="" />
                          {captcha.items.map((item) => {
                            const orderIdx = captchaClicks.indexOf(item.id);
                            return (
                              <button
                                key={item.id}
                                type="button"
                                className={`captcha-dot ${orderIdx >= 0 ? "picked" : ""}`}
                                style={{ left: `${item.x}%`, top: `${item.y}%` }}
                                onClick={() => toggleCaptchaItem(item.id)}
                              >
                                {orderIdx >= 0 ? orderIdx + 1 : ""}
                              </button>
                            );
                          })}
                        </div>
                      )}
                    </div>
                  )}
                </div>
              </div>

              <button type="submit" className="get form-submit" disabled={authBusy}>
                {authBusy
                  ? (ru ? "Входим..." : "Signing in...")
                  : authMode === "login"
                    ? (ru ? "Войти в кабинет" : "Sign in")
                    : (ru ? "Создать аккаунт" : "Create account")}
              </button>
            </form>

            <p className="legal-hint">
              {ru ? "Входя в кабинет, вы принимаете " : "By signing in you agree to the "}
              <a href="#terms">{ru ? "Пользовательское соглашение" : "Terms of Service"}</a>
              {ru ? " и " : " and "}
              <a href="#privacy">{ru ? "Политику конфиденциальности" : "Privacy Policy"}</a>.
            </p>
          </div>
        </div>
      ) : (
        <div className="cabinet-wrap">
          <div className={`glass-card profile-card ${bannerUrl ? "profile-card-with-banner" : ""}`} style={profileStripVars}>
            {bannerUrl && (
              <div className="profile-banner-top" aria-hidden="true">
                <img src={bannerUrl} alt="" style={bannerImgStyle} />
                <div
                  className="profile-banner-scrim"
                  style={{ opacity: clamp(pStyle?.banner_dim, 0, 75, 15) / 100 }}
                />
              </div>
            )}
            <div className="profile-strip">
              <div className="profile-who">
                {avatarUrl ? (
                  <img className="profile-ava" src={avatarUrl} alt="" width="84" height="84" />
                ) : (
                  <span className="profile-ava profile-ava-fallback" aria-hidden="true">{initialLetter}</span>
                )}
                <div className="profile-meta-col">
                  <div className="profile-name-row">
                    <h2 className={profileNameClasses(pStyle, isPaid)}>{displayName}</h2>
                    {isPaid && (
                      <span className="profile-tier-inline">
                        <TierWordmark tier={paidTierId} withIcon iconSize={14} />
                      </span>
                    )}
                  </div>
                  <p className="profile-sub">
                    @{profile?.username}
                    {profile?.status?.trim() ? ` · ${profile.status.trim()}` : ""}
                  </p>
                  {isPaid && (
                    <p className="profile-active-plan">
                      <span>{ru ? "Активный тариф:" : "Active plan:"}</span>
                      <TierWordmark tier={paidTierId} />
                      <span className="profile-plan-expiry">
                        {expiryText
                          ? (ru ? `· до ${expiryText}` : `· until ${expiryText}`)
                          : (ru ? "· навсегда" : "· lifetime")}
                      </span>
                    </p>
                  )}
                </div>
              </div>

              <div className="profile-actions">
                <button type="button" className="pill-btn" onClick={() => void refreshAccount()} disabled={refreshing}>
                  {refreshing ? (ru ? "Обновляем..." : "Refreshing...") : (ru ? "Обновить статус" : "Refresh status")}
                </button>
                <button type="button" className="pill-btn pill-btn-muted" onClick={() => void handleLogout()}>
                  {ru ? "Выйти" : "Sign out"}
                </button>
              </div>
            </div>
          </div>

          <div className="checkout-grid">
            <form className="glass-card checkout-form" onSubmit={handleCheckout}>
              <div className="checkout-row-head">
                <h3>{ru ? "Оформление подписки" : "Subscription checkout"}</h3>
                <SlidingTabs
                  ariaLabel={ru ? "Получатель" : "Recipient"}
                  value={buyMode}
                  onChange={(next) => { setBuyMode(next); setCheckoutNotice(null); }}
                  items={[
                    { id: "self", label: ru ? "Себе" : "For me" },
                    { id: "gift", label: ru ? "Подарить" : "Gift" },
                  ]}
                />
              </div>

              <div className="field">
                <span>{ru ? "Тариф" : "Plan"}</span>
                <div className="tier-pick">
                  {(["plus", "elisey_pro"] as const).map((id) => {
                    const item = PAID_TIERS[id];
                    const active = tier === id;
                    return (
                      <button
                        key={id}
                        type="button"
                        className={`tier-choice ${active ? "active" : ""} tier-choice-${id}`}
                        aria-pressed={active}
                        onClick={() => { setTier(id); setCheckoutNotice(null); }}
                      >
                        <strong><TierWordmark tier={id} withIcon iconSize={16} /></strong>
                        <span>{formatRub(item.monthlyRub, lang)} / {ru ? "мес" : "mo"}</span>
                      </button>
                    );
                  })}
                </div>
              </div>

              <div className={`collapse-box collapse-box-tight ${buyMode === "gift" ? "open" : ""}`} aria-hidden={buyMode !== "gift"}>
                <div className="collapse-inner">
                  <label className="field">
                    <span>{ru ? "Получатель подарка (@username в Vessel)" : "Gift recipient (@username in Vessel)"}</span>
                    <input
                      type="text"
                      value={giftUsername}
                      onChange={(e) => setGiftUsername(e.target.value)}
                      placeholder="@username"
                      maxLength={33}
                      required={buyMode === "gift"}
                      tabIndex={buyMode === "gift" ? 0 : -1}
                    />
                  </label>
                </div>
              </div>

              <div className="field">
                <span>{ru ? "Период" : "Period"}</span>
                <div className="period-grid">
                  {BILLING_PERIODS.map((p) => {
                    const active = period === p.id;
                    return (
                      <button
                        key={p.id}
                        type="button"
                        className={`period-tile ${active ? "active" : ""}`}
                        aria-pressed={active}
                        onClick={() => { setPeriod(p.id); setCheckoutNotice(null); }}
                      >
                        <span className="period-tile-top">
                          <strong>{ru ? p.shortRu : p.shortEn}</strong>
                          {p.discountPercent > 0 && <em className="disc">-{p.discountPercent}%</em>}
                        </span>
                        <small>{formatRub(selectedTier.pricesRub[p.id], lang)}</small>
                      </button>
                    );
                  })}
                </div>
              </div>

              <div className="field">
                <span>{ru ? "Способ оплаты" : "Payment method"}</span>
                <div className="pay-grid">
                  <button
                    type="button"
                    className={`pay-tile ${paymentMethod === "sbp" ? "active" : ""}`}
                    aria-pressed={paymentMethod === "sbp"}
                    onClick={() => setPaymentMethod("sbp")}
                  >
                    <strong>{ru ? "СБП (НСПК)" : "SBP (Bank QR)"}</strong>
                    <small>{ru ? "QR-код или ссылка в банке" : "QR code or bank app link"}</small>
                  </button>
                  <button
                    type="button"
                    className={`pay-tile ${paymentMethod === "crypto" ? "active" : ""}`}
                    aria-pressed={paymentMethod === "crypto"}
                    onClick={() => setPaymentMethod("crypto")}
                  >
                    <strong>{ru ? "Криптовалюта" : "Crypto"}</strong>
                    <small>{ru ? "USDT, TON, BTC и другие" : "USDT, TON, BTC and more"}</small>
                  </button>
                </div>
              </div>

              <label className="field">
                <span>{ru ? "E-mail для чека *" : "Receipt email *"}</span>
                <input
                  type="email"
                  value={email}
                  onChange={(e) => { setEmail(e.target.value); setCheckoutNotice(null); }}
                  placeholder="you@example.com"
                  autoComplete="email"
                  maxLength={254}
                  required
                />
                <small className="field-hint">
                  {ru
                    ? "Обязательное поле: на эту почту придёт чек об оплате."
                    : "Required: payment receipt will be sent to this address."}
                </small>
              </label>

              {checkoutNotice && (
                <div className={`notice ${checkoutNotice.kind === "error" ? "notice-err" : "notice-info"}`} role="status">
                  {checkoutNotice.text}
                </div>
              )}

              <button type="submit" className="get form-submit" disabled={checkoutBusy}>
                {checkoutBusy
                  ? (ru ? "Переход к оплате..." : "Creating payment...")
                  : buyMode === "gift"
                    ? (ru ? `Подарить за ${formatRub(totalRub, lang)}` : `Gift for ${formatRub(totalRub, lang)}`)
                    : (ru ? `Оплатить ${formatRub(totalRub, lang)}` : `Pay ${formatRub(totalRub, lang)}`)}
              </button>

              <p className="legal-hint">
                {ru ? "Нажимая кнопку, вы принимаете " : "By continuing, you agree to the "}
                <a href="#terms">{ru ? "Пользовательское соглашение" : "Terms of Service"}</a>
                {ru ? " и " : " and "}
                <a href="#privacy">{ru ? "Политику конфиденциальности" : "Privacy Policy"}</a>.
                {" "}
                {ru
                  ? "Платёжный шлюз может взимать комиссию за обработку платежа — итоговая сумма отображается перед подтверждением."
                  : "The payment gateway may apply a processing fee — the final total is shown before confirmation."}
              </p>
            </form>

            <aside className="glass-card summary-card">
              <h3><TierWordmark tier={tier} withIcon iconSize={20} /></h3>
              <p className="summary-sub">{ru ? selectedTier.taglineRu : selectedTier.taglineEn}</p>

              <div className="summary-price">
                <strong>{formatRub(totalRub, lang)}</strong>
                <span>
                  {period === "1m"
                    ? (ru ? "за 1 месяц" : "for 1 month")
                    : (ru
                      ? `за ${selectedPeriod.labelRu} (${formatRub(perMonthRub, lang)}/мес)`
                      : `for ${selectedPeriod.labelEn} (${formatRub(perMonthRub, lang)}/mo)`)}
                </span>
              </div>

              <ul className="plan-perks">
                {(ru ? selectedTier.perksRu : selectedTier.perksEn).map((perk) => (
                  <li key={perk}>
                    <svg className="chk" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="2.1" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                      <polyline points="4 10.5 8 14.5 16 6" />
                    </svg>
                    <span>{perk}</span>
                  </li>
                ))}
              </ul>

              <div className="summary-support">
                <span>{ru ? "Нужна помощь с оплатой или аккаунтом?" : "Need help with billing or your account?"}</span>
                <a href={SUPPORT_TELEGRAM_URL} target="_blank" rel="noopener noreferrer">
                  Telegram {SUPPORT_TELEGRAM_HANDLE} →
                </a>
              </div>
            </aside>
          </div>
        </div>
      )}
    </section>
  );
}
