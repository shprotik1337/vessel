import * as ed from "@noble/ed25519";

const STORAGE_KEY_IDENTITY = "vessel_site_device_identity_v1";
const STORAGE_KEY_TOKEN = "vessel_site_device_token_v1";
const HEX64_RE = /^[0-9a-f]{64}$/i;
const DEVICE_ID_RE = /^[A-Za-z0-9_-]{8,64}$/;

interface StoredDeviceIdentity {
  deviceId: string;
  privateKeyHex: string;
  publicKeyHex: string;
  registeredOrigins: string[];
}

interface StoredDeviceToken {
  origin: string;
  token: string;
  expiresAtMs: number;
}

const inFlightTokens = new Map<string, Promise<string>>();

function bytesToHex(bytes: Uint8Array): string {
  return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
}

function hexToBytes(hex: string): Uint8Array {
  if (hex.length % 2 !== 0 || !/^[0-9a-f]+$/i.test(hex)) {
    throw new Error("Некорректный формат ключа устройства");
  }
  const out = new Uint8Array(hex.length / 2);
  for (let i = 0; i < out.length; i++) {
    out[i] = parseInt(hex.slice(i * 2, i * 2 + 2), 16);
  }
  return out;
}

function hasLeadingZeroBits(bytes: Uint8Array, bits: number): boolean {
  const fullBytes = Math.floor(bits / 8);
  const remBits = bits % 8;
  if (bytes.length < fullBytes + (remBits > 0 ? 1 : 0)) return false;
  for (let i = 0; i < fullBytes; i++) {
    if (bytes[i] !== 0) return false;
  }
  if (remBits > 0) {
    const mask = (0xff << (8 - remBits)) & 0xff;
    if ((bytes[fullBytes] & mask) !== 0) return false;
  }
  return true;
}

async function sha256(input: string): Promise<Uint8Array> {
  const data = new TextEncoder().encode(input);
  const digest = await crypto.subtle.digest("SHA-256", data);
  return new Uint8Array(digest);
}

async function solvePow(
  challengeId: string,
  nonce: string,
  deviceId: string,
  difficultyBits: number,
): Promise<number> {
  const capped = Math.max(1, Math.min(Number(difficultyBits) || 18, 22));
  let powNonce = 0;
  while (powNonce < 5_000_000) {
    const input = `vessel-pow:v1:${challengeId}:${nonce}:${deviceId}:${powNonce}`;
    const digest = await sha256(input);
    if (hasLeadingZeroBits(digest, capped)) return powNonce;
    powNonce += 1;
    if (powNonce % 2500 === 0) {
      await new Promise((r) => setTimeout(r, 0));
    }
  }
  throw new Error("Не удалось пройти проверку устройства. Попробуйте снова.");
}

async function getOrCreateIdentity(): Promise<StoredDeviceIdentity> {
  try {
    const raw = localStorage.getItem(STORAGE_KEY_IDENTITY);
    if (raw) {
      const parsed = JSON.parse(raw) as StoredDeviceIdentity;
      if (
        typeof parsed.deviceId === "string" &&
        DEVICE_ID_RE.test(parsed.deviceId) &&
        typeof parsed.privateKeyHex === "string" &&
        HEX64_RE.test(parsed.privateKeyHex) &&
        typeof parsed.publicKeyHex === "string" &&
        HEX64_RE.test(parsed.publicKeyHex)
      ) {
        return {
          ...parsed,
          registeredOrigins: Array.isArray(parsed.registeredOrigins)
            ? parsed.registeredOrigins.filter((x): x is string => typeof x === "string")
            : [],
        };
      }
    }
  } catch { /* перегенерируем повреждённое состояние */ }

  const priv = ed.utils.randomPrivateKey();
  const pub = await ed.getPublicKeyAsync(priv);
  const randBytes = new Uint8Array(12);
  crypto.getRandomValues(randBytes);
  const identity: StoredDeviceIdentity = {
    deviceId: `site-${bytesToHex(randBytes)}`,
    privateKeyHex: bytesToHex(priv),
    publicKeyHex: bytesToHex(pub),
    registeredOrigins: [],
  };
  saveIdentity(identity);
  return identity;
}

function saveIdentity(identity: StoredDeviceIdentity): void {
  try {
    localStorage.setItem(STORAGE_KEY_IDENTITY, JSON.stringify(identity));
  } catch { /* хранилище закрыто */ }
}

async function fetchOrBootstrapDeviceToken(origin: string): Promise<string> {
  const now = Date.now();
  try {
    const raw = localStorage.getItem(STORAGE_KEY_TOKEN);
    if (raw) {
      const cached = JSON.parse(raw) as StoredDeviceToken;
      if (
        cached.origin === origin &&
        typeof cached.token === "string" &&
        cached.token.length > 0 &&
        typeof cached.expiresAtMs === "number" &&
        cached.expiresAtMs - now > 5 * 60 * 1000
      ) {
        return cached.token;
      }
    }
  } catch { /* игнорируем */ }

  const identity = await getOrCreateIdentity();
  const privBytes = hexToBytes(identity.privateKeyHex);

  if (identity.registeredOrigins.includes(origin)) {
    const timestampMs = Date.now();
    const nonceBytes = new Uint8Array(16);
    crypto.getRandomValues(nonceBytes);
    const nonce = bytesToHex(nonceBytes);
    const msg = `vessel-device-token:v1:${identity.deviceId}:${timestampMs}:${nonce}`;
    const sig = await ed.signAsync(new TextEncoder().encode(msg), privBytes);
    const resp = await fetch(`${origin}/api/v1/device/token`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        device_id: identity.deviceId,
        timestamp_ms: timestampMs,
        nonce,
        signature_hex: bytesToHex(sig),
      }),
    });
    if (resp.ok) {
      const data = (await resp.json()) as { token: string; expires_at_ms: number };
      try {
        localStorage.setItem(
          STORAGE_KEY_TOKEN,
          JSON.stringify({ origin, token: data.token, expiresAtMs: data.expires_at_ms } satisfies StoredDeviceToken),
        );
      } catch { /* хранилище закрыто */ }
      return data.token;
    }
    if (resp.status === 403 || resp.status === 429) {
      const errBody = await resp.json().catch(() => ({}));
      throw new Error(
        (errBody as { detail?: string }).detail ||
          (resp.status === 429
            ? "Слишком много запросов. Подождите немного и попробуйте снова."
            : "Доступ для этого устройства ограничен."),
      );
    }
  }

  const chResp = await fetch(`${origin}/api/v1/device/challenge`);
  if (!chResp.ok) {
    const errBody = await chResp.json().catch(() => ({}));
    throw new Error(
      (errBody as { detail?: string }).detail || `Сервер недоступен (HTTP ${chResp.status})`,
    );
  }
  const challenge = (await chResp.json()) as {
    challenge_id: string;
    nonce: string;
    difficulty_bits: number;
  };
  const powNonce = await solvePow(
    challenge.challenge_id,
    challenge.nonce,
    identity.deviceId,
    challenge.difficulty_bits,
  );
  const regMsg = `vessel-device-register:v1:${identity.deviceId}:${challenge.challenge_id}:${powNonce}`;
  const regSig = await ed.signAsync(new TextEncoder().encode(regMsg), privBytes);

  const regResp = await fetch(`${origin}/api/v1/device/register`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      device_id: identity.deviceId,
      public_key_hex: identity.publicKeyHex,
      challenge_id: challenge.challenge_id,
      pow_nonce: powNonce,
      signature_hex: bytesToHex(regSig),
    }),
  });
  if (!regResp.ok) {
    const errBody = await regResp.json().catch(() => ({}));
    throw new Error(
      (errBody as { detail?: string }).detail ||
        `Ошибка регистрации браузера (HTTP ${regResp.status})`,
    );
  }
  const data = (await regResp.json()) as { token: string; expires_at_ms: number };
  if (!identity.registeredOrigins.includes(origin)) {
    identity.registeredOrigins.push(origin);
    saveIdentity(identity);
  }
  try {
    localStorage.setItem(
      STORAGE_KEY_TOKEN,
      JSON.stringify({ origin, token: data.token, expiresAtMs: data.expires_at_ms } satisfies StoredDeviceToken),
    );
  } catch { /* хранилище закрыто */ }
  return data.token;
}

export async function ensureDeviceToken(apiBaseUrl: string): Promise<string> {
  const origin = apiBaseUrl.replace(/\/+$/, "");
  const existing = inFlightTokens.get(origin);
  if (existing) return existing;

  const task = fetchOrBootstrapDeviceToken(origin).finally(() => {
    inFlightTokens.delete(origin);
  });
  inFlightTokens.set(origin, task);
  return task;
}
