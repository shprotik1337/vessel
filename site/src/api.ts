import { ensureDeviceToken } from "./deviceAuth";

const STORAGE_AUTH_KEY = "vessel_site_auth_v1";
const STORAGE_EMAIL_KEY = "vessel_site_receipt_email_v1";

const PROFILE_MEDIA_PATH_RE = /^\/api\/v1\/media\/profile\/[a-f0-9]{64}\.(?:webp|jpe?g|png|gif)$/i;
const SAFE_RASTER_DATA_URI_RE = /^data:image\/(?:png|jpeg|jpg|webp|gif);base64,[A-Za-z0-9+/=]+$/i;

const API_ORIGINS = import.meta.env.DEV
  ? [""]
  : [
      "",
      "https://api.vesselmusic.fun:7700",
      "https://api2.vesselmusic.fun",
    ];

let activeOriginIndex = 0;

export interface ProfileStyleData {
  accent_color?: string | null;
  banner_pos_x?: number;
  banner_pos_y?: number;
  banner_zoom?: number;
  banner_blur?: number;
  banner_dim?: number;
  background_color?: string | null;
  name_font?: string | null;
  name_effect?: string | null;
}

export interface UserInfo {
  id: string;
  username: string;
  display_name?: string | null;
  avatar_url?: string | null;
  banner_url?: string | null;
  status?: string | null;
  bio?: string | null;
  profile_style?: ProfileStyleData | null;
  created_at_ms?: number | null;
}

export interface AccountEntitlements {
  plan_code: string;
  plan_name: string;
  is_paid: boolean;
  status?: string;
  current_period_end_ms?: number | null;
}

export interface CaptchaChallenge {
  id: string;
  prompt_svg?: string;
  board_svg?: string;
  items: Array<{ id: number; x: number; y: number }>;
}

interface AuthResponse {
  token?: string;
  access_token?: string;
  refresh_token?: string;
  user: UserInfo;
}

export interface StoredAuth {
  accessToken: string;
  refreshToken: string;
  user: UserInfo;
}

type AuthListener = (auth: StoredAuth | null) => void;
const authListeners = new Set<AuthListener>();

function notifyAuthChange(auth: StoredAuth | null): void {
  authListeners.forEach((fn) => {
    try { fn(auth); } catch { /* игнорируем ошибки подписчика */ }
  });
}

export function subscribeAuthChange(listener: AuthListener): () => void {
  authListeners.add(listener);
  const onStorage = (e: StorageEvent) => {
    if (e.key === STORAGE_AUTH_KEY) {
      listener(loadStoredAuth());
    }
  };
  window.addEventListener("storage", onStorage);
  return () => {
    authListeners.delete(listener);
    window.removeEventListener("storage", onStorage);
  };
}

export function getActiveApiOrigin(): string {
  return API_ORIGINS[activeOriginIndex] ?? API_ORIGINS[0];
}

export function loadStoredAuth(): StoredAuth | null {
  try {
    const raw = localStorage.getItem(STORAGE_AUTH_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as StoredAuth;
    if (parsed.accessToken && parsed.user?.id) return parsed;
  } catch { /* игнорируем */ }
  return null;
}

export function saveStoredAuth(auth: StoredAuth | null): void {
  try {
    if (!auth) localStorage.removeItem(STORAGE_AUTH_KEY);
    else localStorage.setItem(STORAGE_AUTH_KEY, JSON.stringify(auth));
  } catch { /* хранилище закрыто */ }
  notifyAuthChange(auth);
}

export function loadSavedEmail(): string {
  try {
    return localStorage.getItem(STORAGE_EMAIL_KEY) ?? "";
  } catch {
    return "";
  }
}

export function saveReceiptEmail(email: string): void {
  try {
    const clean = email.trim();
    if (clean) localStorage.setItem(STORAGE_EMAIL_KEY, clean);
  } catch { /* хранилище закрыто */ }
}

export function clearReceiptEmail(): void {
  try {
    localStorage.removeItem(STORAGE_EMAIL_KEY);
  } catch { /* хранилище закрыто */ }
}

export function resolveMediaUrl(url?: string | null): string | undefined {
  if (!url) return undefined;
  const trimmed = url.trim();
  if (!trimmed || /[\u0000-\u001f\u007f]/.test(trimmed)) return undefined;

  if (PROFILE_MEDIA_PATH_RE.test(trimmed)) {
    return `${getActiveApiOrigin()}${trimmed}`;
  }
  if (SAFE_RASTER_DATA_URI_RE.test(trimmed)) {
    return trimmed;
  }
  if (/^https:\/\//i.test(trimmed)) {
    try {
      const parsed = new URL(trimmed);
      if (parsed.protocol === "https:" && !parsed.username && !parsed.password) {
        return parsed.toString();
      }
    } catch {
      return undefined;
    }
  }
  return undefined;
}

export class ApiHttpError extends Error {
  status: number;
  constructor(message: string, status: number) {
    super(message);
    this.name = "ApiHttpError";
    this.status = status;
  }
}

async function parseError(resp: Response): Promise<ApiHttpError> {
  const body = await resp.json().catch(() => null);
  const detail =
    body && typeof body.detail === "string"
      ? body.detail
      : `Ошибка сервера (HTTP ${resp.status})`;
  return new ApiHttpError(detail, resp.status);
}

async function fetchWithFailover(
  path: string,
  buildInit: (origin: string) => Promise<RequestInit>,
  allowRetryOnServerError = true,
): Promise<Response> {
  let lastError: unknown = null;
  const attempts = allowRetryOnServerError ? API_ORIGINS.length : 1;
  for (let attempt = 0; attempt < attempts; attempt++) {
    const idx = (activeOriginIndex + attempt) % API_ORIGINS.length;
    const origin = API_ORIGINS[idx];
    try {
      const init = await buildInit(origin);
      const resp = await fetch(`${origin}${path}`, init);
      if (
        allowRetryOnServerError &&
        resp.status >= 502 &&
        resp.status <= 504 &&
        attempt < attempts - 1
      ) {
        continue;
      }
      activeOriginIndex = idx;
      return resp;
    } catch (err) {
      lastError = err;
    }
  }
  throw lastError instanceof Error
    ? lastError
    : new Error("Не удалось связаться с сервером Vessel");
}

let refreshInFlight: Promise<StoredAuth | null> | null = null;

async function performRefreshLocked(staleAccessToken?: string): Promise<StoredAuth | null> {
  const current = loadStoredAuth();
  if (!current) return null;
  // Другая вкладка уже обновила токен, пока мы ждали блокировку
  if (staleAccessToken && current.accessToken && current.accessToken !== staleAccessToken) {
    return current;
  }
  if (!current.refreshToken) {
    saveStoredAuth(null);
    return null;
  }
  // Не повторяем неидемпотентный refresh на 502–504, чтобы не вызвать ложный replay-отзыв семьи сессий
  const resp = await fetchWithFailover(
    "/api/v1/auth/refresh",
    async () => ({
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ refresh_token: current.refreshToken }),
    }),
    false,
  );
  if (!resp.ok) {
    if (resp.status === 401 || resp.status === 403) {
      saveStoredAuth(null);
    }
    return null;
  }
  const data = (await resp.json()) as AuthResponse;
  const accessToken = data.access_token || data.token || "";
  const refreshToken = data.refresh_token || current.refreshToken;
  if (!accessToken) {
    saveStoredAuth(null);
    return null;
  }
  const next: StoredAuth = {
    accessToken,
    refreshToken,
    user: data.user || current.user,
  };
  saveStoredAuth(next);
  return next;
}

async function refreshSession(staleAccessToken?: string): Promise<StoredAuth | null> {
  if (refreshInFlight) return refreshInFlight;
  const run = async (): Promise<StoredAuth | null> => {
    const locks = typeof navigator !== "undefined" ? navigator.locks : undefined;
    if (locks && typeof locks.request === "function") {
      return locks.request("vessel_site_auth_refresh", () => performRefreshLocked(staleAccessToken));
    }
    return performRefreshLocked(staleAccessToken);
  };
  refreshInFlight = run();
  try {
    return await refreshInFlight;
  } finally {
    refreshInFlight = null;
  }
}

async function apiRequest<T>(
  path: string,
  options: RequestInit & { authMode?: "user" | "device" | "none"; retryOnServerError?: boolean } = {},
): Promise<T> {
  const { authMode = "user", retryOnServerError = true, headers: rawHeaders, ...rest } = options;
  const initialToken = authMode === "user" ? loadStoredAuth()?.accessToken : undefined;

  const makeInit = async (origin: string, forceToken?: string): Promise<RequestInit> => {
    const h = new Headers(rawHeaders);
    if (!h.has("Content-Type") && rest.body && typeof rest.body === "string") {
      h.set("Content-Type", "application/json");
    }
    if (authMode === "user") {
      const tok = forceToken || loadStoredAuth()?.accessToken;
      if (tok) h.set("Authorization", `Bearer ${tok}`);
    } else if (authMode === "device") {
      const devTok = await ensureDeviceToken(origin);
      h.set("Authorization", `Bearer ${devTok}`);
    }
    return { ...rest, headers: h };
  };

  let resp = await fetchWithFailover(path, (origin) => makeInit(origin), retryOnServerError);

  if (resp.status === 401 && authMode === "user") {
    const refreshed = await refreshSession(initialToken);
    if (refreshed?.accessToken) {
      resp = await fetchWithFailover(
        path,
        (origin) => makeInit(origin, refreshed.accessToken),
        retryOnServerError,
      );
      if (resp.status === 401) {
        saveStoredAuth(null);
      }
    }
  }

  if (!resp.ok) {
    throw await parseError(resp);
  }
  if (resp.status === 204) return undefined as unknown as T;
  const text = await resp.text();
  if (!text) return undefined as unknown as T;
  return JSON.parse(text) as T;
}

export async function fetchCaptcha(): Promise<CaptchaChallenge> {
  return apiRequest<CaptchaChallenge>("/api/v1/auth/captcha", {
    method: "GET",
    authMode: "device",
  });
}

export async function loginUser(
  username: string,
  password: string,
  captcha?: { id: string; clicks: number[] },
): Promise<StoredAuth> {
  const data = await apiRequest<AuthResponse>("/api/v1/auth/login", {
    method: "POST",
    authMode: "device",
    body: JSON.stringify({
      username,
      password,
      captcha_id: captcha?.id ?? null,
      captcha_clicks: captcha?.clicks ?? null,
      device_label: "Vessel Site",
      token_mode: "v2",
    }),
  });
  const stored: StoredAuth = {
    accessToken: data.access_token || data.token || "",
    refreshToken: data.refresh_token || "",
    user: data.user,
  };
  saveStoredAuth(stored);
  return stored;
}

export async function registerUser(
  username: string,
  password: string,
  captchaId: string,
  captchaClicks: number[],
): Promise<StoredAuth> {
  const data = await apiRequest<AuthResponse>("/api/v1/auth/register", {
    method: "POST",
    authMode: "device",
    body: JSON.stringify({
      username,
      password,
      captcha_id: captchaId,
      captcha_clicks: captchaClicks,
      device_label: "Vessel Site",
      token_mode: "v2",
    }),
  });
  const stored: StoredAuth = {
    accessToken: data.access_token || data.token || "",
    refreshToken: data.refresh_token || "",
    user: data.user,
  };
  saveStoredAuth(stored);
  return stored;
}

export async function logoutUser(): Promise<void> {
  try {
    await apiRequest("/api/v1/auth/logout", { method: "POST" });
  } catch { /* игнорируем сетевую ошибку при выходе */ } finally {
    clearReceiptEmail();
    saveStoredAuth(null);
  }
}

export async function fetchUserProfile(): Promise<UserInfo> {
  return apiRequest<UserInfo>("/api/v1/user/profile", { method: "GET" });
}

export async function updateDisplayName(displayName: string): Promise<UserInfo> {
  const updated = await apiRequest<UserInfo>("/api/v1/user/profile", {
    method: "POST",
    body: JSON.stringify({ display_name: displayName }),
  });
  const current = loadStoredAuth();
  if (current) {
    saveStoredAuth({ ...current, user: updated });
  }
  return updated;
}

export async function fetchEntitlements(): Promise<AccountEntitlements> {
  return apiRequest<AccountEntitlements>("/api/v1/account/entitlements", { method: "GET" });
}

export interface BillingCheckoutRequest {
  plan_code: "plus" | "elisey_pro";
  period: "1m" | "3m" | "6m" | "1y";
  payment_method: "sbp" | "crypto";
  email: string;
  gift_username?: string | null;
}

export interface BillingCheckoutResponse {
  order_id: string;
  payment_url: string;
  amount_rub: number;
  status: string;
}

export interface BillingOrderStatusResponse {
  order_id: string;
  status: string;
  plan_code: string;
  period_code: string;
  amount_rub: number;
  is_gift: boolean;
  confirmed_at_ms?: number | null;
}

export async function createBillingCheckout(
  payload: BillingCheckoutRequest,
): Promise<BillingCheckoutResponse> {
  return apiRequest<BillingCheckoutResponse>("/api/v1/billing/checkout", {
    method: "POST",
    retryOnServerError: false,
    body: JSON.stringify(payload),
  });
}

export async function fetchBillingOrderStatus(
  orderId: string,
): Promise<BillingOrderStatusResponse> {
  return apiRequest<BillingOrderStatusResponse>(
    `/api/v1/billing/orders/${encodeURIComponent(orderId)}`,
    { method: "GET", retryOnServerError: false },
  );
}
