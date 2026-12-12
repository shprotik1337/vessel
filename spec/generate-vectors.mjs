#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const VECTOR_PATH = path.join(__dirname, "vectors", "client-contracts.json");
const checkMode = process.argv.includes("--check");

// --- Independent formal specs (derived from spec/contracts.md) ---

function normalizeText(value) {
  return String(value).trim().split(/\s+/u).filter(Boolean).join(" ").toLowerCase();
}

function canonicalKey(title, artists) {
  const normArtists = (artists || []).map(normalizeText).join("|");
  return `${normalizeText(title)}::${normArtists}`;
}

function isPrivateYoutubeListId(listId) {
  const upper = String(listId).trim().toUpperCase();
  if (["LM", "WL", "LL", "SE", "SS"].includes(upper)) return true;
  return upper.startsWith("RD") || upper.startsWith("OLAK5UY_");
}

function isPrivateExternalPlaylistUrl(raw) {
  const trimmed = String(raw).trim();
  if (!trimmed) return false;
  try {
    const u = new URL(trimmed);
    const host = u.hostname.toLowerCase();
    const lowerFull = u.toString().toLowerCase();
    if (host.includes("soundcloud.com") && lowerFull.includes("/s-")) {
      return true;
    }
    if (host.includes("youtube.") || host.includes("youtu.be")) {
      for (const [k, v] of u.searchParams.entries()) {
        if (k.toLowerCase() === "list" && isPrivateYoutubeListId(v)) {
          return true;
        }
      }
    }
    if (host.includes("music.yandex.")) {
      const segs = u.pathname.split("/").filter(Boolean);
      for (let i = 0; i + 1 < segs.length; i++) {
        if (segs[i].toLowerCase() === "playlists" && segs[i + 1] === "3") {
          return true;
        }
      }
    }
    return false;
  } catch {
    const lower = trimmed.toLowerCase();
    return lower.includes("/s-") || lower.includes("/playlists/3");
  }
}

function isPrivatePlaylistTitle(title) {
  const lower = String(title).trim().toLowerCase();
  return lower.includes("лайки") || lower.includes("liked") || lower.includes("любимые");
}

function parseSemver(ver) {
  const trimmed = String(ver).trim();
  const body = trimmed.startsWith("v") || trimmed.startsWith("V") ? trimmed.slice(1) : trimmed;
  const parts = body.split(".");
  if (parts.length !== 3) return null;
  const nums = [];
  for (const p of parts) {
    if (!p || !/^[0-9]+$/.test(p)) return null;
    const n = Number(p);
    if (!Number.isSafeInteger(n)) return null;
    nums.push(n);
  }
  return nums;
}

function isWindowsReservedDeviceName(stem) {
  const base = String(stem).split(".")[0].trim().toUpperCase();
  return /^(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])$/.test(base);
}

const RESERVED_PROTO_KEYS = new Set(["__proto__", "constructor", "prototype"]);
function hasForbiddenProtoKeys(obj) {
  if (!obj || typeof obj !== "object") return false;
  for (const key of Object.getOwnPropertyNames(obj)) {
    if (RESERVED_PROTO_KEYS.has(key)) return true;
    const v = obj[key];
    if (v && typeof v === "object" && hasForbiddenProtoKeys(v)) return true;
  }
  return false;
}

function encodeBase64UrlNoPad(obj) {
  return Buffer.from(JSON.stringify(obj), "utf8").toString("base64url");
}

function validateCredentialsHeader(raw) {
  const MAX_LEN = 16 * 1024;
  const trimmed = String(raw).trim();
  if (trimmed.length > MAX_LEN) return { ok: false, reason: "exceeds_max_len" };
  try {
    const jsonText = Buffer.from(trimmed, "base64url").toString("utf8");
    const parsed = JSON.parse(jsonText);
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
      return { ok: false, reason: "not_object" };
    }
    for (const val of Object.values(parsed)) {
      if (typeof val === "string" && /[\u0000-\u001f\u007f]/.test(val)) {
        return { ok: false, reason: "control_char" };
      }
    }
    return { ok: true, reason: null };
  } catch {
    return { ok: false, reason: "invalid_encoding" };
  }
}

// --- Test Vector Corpus (Positive + Negative + Boundary) ---

const canonicalCases = [
  { id: "canon-basic", title: "  Song   Name ", artists: ["Artist"], expected: canonicalKey("  Song   Name ", ["Artist"]) },
  { id: "canon-lower", title: "song name", artists: ["  artist  "], expected: canonicalKey("song name", ["  artist  "]) },
  { id: "canon-multi", title: "Track", artists: ["First Artist", "Second  Artist"], expected: canonicalKey("Track", ["First Artist", "Second  Artist"]) },
  { id: "canon-empty-artists", title: "Instrumental", artists: [], expected: canonicalKey("Instrumental", []) },
];

const privacyUrlCases = [
  { url: "https://soundcloud.com/user/sets/mix/s-secretToken", expectedPrivate: isPrivateExternalPlaylistUrl("https://soundcloud.com/user/sets/mix/s-secretToken") },
  { url: "https://music.youtube.com/playlist?list=lm", expectedPrivate: isPrivateExternalPlaylistUrl("https://music.youtube.com/playlist?list=lm") },
  { url: "https://music.youtube.com/playlist?list=RDAMVMabc", expectedPrivate: isPrivateExternalPlaylistUrl("https://music.youtube.com/playlist?list=RDAMVMabc") },
  { url: "https://music.youtube.com/playlist?list=OLAK5UY_xyz", expectedPrivate: isPrivateExternalPlaylistUrl("https://music.youtube.com/playlist?list=OLAK5UY_xyz") },
  { url: "https://music.yandex.ru/users/test/playlists/3", expectedPrivate: isPrivateExternalPlaylistUrl("https://music.yandex.ru/users/test/playlists/3") },
  { url: "not-a-valid-url/playlists/3", expectedPrivate: isPrivateExternalPlaylistUrl("not-a-valid-url/playlists/3") },
  { url: "https://music.yandex.ru/users/test/playlists/1003", expectedPrivate: isPrivateExternalPlaylistUrl("https://music.yandex.ru/users/test/playlists/1003") },
  { url: "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M", expectedPrivate: isPrivateExternalPlaylistUrl("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M") },
];

const privacyTitleCases = [
  { title: "Лайки Spotify", expectedPrivate: isPrivatePlaylistTitle("Лайки Spotify") },
  { title: "любимые треки", expectedPrivate: isPrivatePlaylistTitle("любимые треки") },
  { title: "Liked Songs", expectedPrivate: isPrivatePlaylistTitle("Liked Songs") },
  { title: "Вечерний вайб", expectedPrivate: isPrivatePlaylistTitle("Вечерний вайб") },
];

const semverCases = [
  { input: "1.8.3", expected: parseSemver("1.8.3") },
  { input: " v1.8.3 ", expected: parseSemver(" v1.8.3 ") },
  { input: "V2.0.10", expected: parseSemver("V2.0.10") },
  { input: "v64", expected: parseSemver("v64") },
  { input: "1.8", expected: parseSemver("1.8") },
  { input: "+1.8.3", expected: parseSemver("+1.8.3") },
  { input: "1.8.3-rc1", expected: parseSemver("1.8.3-rc1") },
];

const winReservedCases = [
  { stem: "CON", expectedReserved: isWindowsReservedDeviceName("CON") },
  { stem: "nul.mp3", expectedReserved: isWindowsReservedDeviceName("nul.mp3") },
  { stem: " com4 ", expectedReserved: isWindowsReservedDeviceName(" com4 ") },
  { stem: "LPT9.flac", expectedReserved: isWindowsReservedDeviceName("LPT9.flac") },
  { stem: "Concert Track", expectedReserved: isWindowsReservedDeviceName("Concert Track") },
];

const credValidHeader = encodeBase64UrlNoPad({ sp_dc: "dummy_token_value" });
const credBadCtrlHeader = encodeBase64UrlNoPad({ yandex_token: "abc\ndef" });
const credOversizeHeader = "a".repeat(16 * 1024 + 1);

const credentialsHeaderCases = [
  { id: "cred-valid", raw: credValidHeader, ...validateCredentialsHeader(credValidHeader) },
  { id: "cred-control-newline", raw: credBadCtrlHeader, ...validateCredentialsHeader(credBadCtrlHeader) },
  { id: "cred-oversize", length: credOversizeHeader.length, ...validateCredentialsHeader(credOversizeHeader) },
];

const protoNegativeRaw = JSON.parse('{"__proto__":{"polluted":true},"sidebar":{"style":"dock"}}');
const protoFilterCases = [
  { id: "proto-key-detected", hasForbidden: hasForbiddenProtoKeys(protoNegativeRaw) },
  { id: "proto-clean", hasForbidden: hasForbiddenProtoKeys({ sidebar: { style: "dock" } }) },
];

const document = {
  schemaVersion: 1,
  generator: "spec/generate-vectors.mjs",
  constants: {
    dpapiMagicAscii: "VSLDPAPI1",
    maxCredentialsHeaderLen: 16384,
    tokenPrefixes: {
      access: "vsl_acc_",
      refresh: "vsl_ref_",
      device: "vsl_dev_",
      legacy: "vsl_usr_",
    },
  },
  vectors: {
    canonicalKey: canonicalCases,
    playlistPrivacyUrls: privacyUrlCases,
    playlistPrivacyTitles: privacyTitleCases,
    semver: semverCases,
    windowsReservedNames: winReservedCases,
    credentialsHeader: credentialsHeaderCases,
    protoPollution: protoFilterCases,
  },
};

const serialized = JSON.stringify(document, null, 2) + "\n";

if (checkMode) {
  if (!fs.existsSync(VECTOR_PATH)) {
    console.error(`FAIL: missing vector file ${VECTOR_PATH}`);
    process.exit(1);
  }
  const existing = fs.readFileSync(VECTOR_PATH, "utf8").replace(/\r\n/g, "\n");
  if (existing !== serialized) {
    console.error("FAIL: spec/vectors/client-contracts.json is out of date with generator.");
    process.exit(1);
  }
  console.log("OK: client spec vectors match deterministic generator output.");
} else {
  fs.mkdirSync(path.dirname(VECTOR_PATH), { recursive: true });
  fs.writeFileSync(VECTOR_PATH, serialized, "utf8");
  console.log(`Generated ${VECTOR_PATH}`);
}
