#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const VECTOR_PATH = path.join(__dirname, "vectors", "client-contracts.json");
const checkMode = process.argv.includes("--check");

const utf8DecoderStrict = new TextDecoder("utf-8", { fatal: true });

// Rust char::is_whitespace subset matching Unicode White_Space (excludes U+FEFF)
function isRustWhitespace(ch) {
  const cp = ch.codePointAt(0);
  if (cp === 0x20 || (cp >= 0x09 && cp <= 0x0d)) return true;
  if (cp === 0x85 || cp === 0xa0) return true;
  if (cp === 0x1680 || (cp >= 0x2000 && cp <= 0x200a)) return true;
  return cp === 0x2028 || cp === 0x2029 || cp === 0x202f || cp === 0x205f || cp === 0x3000;
}

function splitRustWhitespace(str) {
  const out = [];
  let cur = "";
  for (const ch of String(str)) {
    if (isRustWhitespace(ch)) {
      if (cur.length > 0) {
        out.push(cur);
        cur = "";
      }
    } else {
      cur += ch;
    }
  }
  if (cur.length > 0) out.push(cur);
  return out;
}

function normalizeText(value) {
  return splitRustWhitespace(value).join(" ").toLowerCase();
}

function providerLabel(provider) {
  const map = {
    soundcloud: "SoundCloud",
    yandex_music: "Yandex Music",
    deezer: "Deezer",
    spotify: "Spotify",
    youtube_music: "YouTube Music",
    vk_music: "VK Музыка",
    local: "На устройстве",
  };
  return map[provider];
}

function providerKey(provider, id) {
  return `${providerLabel(provider)}:${String(id).trim()}`;
}

function canonicalKey(title, artists) {
  const normArtists = (artists || []).map(normalizeText).join("|");
  return `${normalizeText(title)}::${normArtists}`;
}

function asciiUpper(s) {
  return String(s).replace(/[a-z]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 32));
}

function isPrivateYoutubeListId(listId) {
  const upper = asciiUpper(String(listId).trim());
  if (["LM", "WL", "LL", "SE", "SS"].includes(upper)) return true;
  return (
    upper.startsWith("RD") ||
    upper.startsWith("OLAK5UY_") ||
    upper.startsWith("FE") ||
    upper.startsWith("MPRE")
  );
}

function normalizeHost(hostname) {
  return String(hostname).toLowerCase().replace(/\.+$/, "");
}

function hostMatches(host, domain) {
  return host === domain || host.endsWith(`.${domain}`);
}

function decodePercentStrict(raw) {
  try {
    return decodeURIComponent(raw);
  } catch {
    return null;
  }
}

function isPrivateExternalPlaylistUrl(raw) {
  const trimmed = String(raw).trim();
  if (!trimmed) return false;
  try {
    const u = new URL(trimmed);
    const host = normalizeHost(u.hostname);
    const rawSegs = u.pathname.split("/").filter(Boolean);
    const segs = [];
    for (const seg of rawSegs) {
      const dec = decodePercentStrict(seg);
      if (dec === null) return true; // fail-closed on malformed percent-encoding
      segs.push(dec);
    }
    const rawFrag = u.hash.startsWith("#") ? u.hash.slice(1) : u.hash;
    const frag = decodePercentStrict(rawFrag);
    if (frag === null) return true;
    const fragLower = frag.toLowerCase();

    if (hostMatches(host, "soundcloud.com")) {
      if (
        segs.some((s) => {
          const l = s.toLowerCase();
          return l.startsWith("s-") || l.includes("/s-");
        })
      ) {
        return true;
      }
      for (const [k, v] of u.searchParams.entries()) {
        if (/^secret_token$/i.test(k) && v.trim().length > 0) return true;
      }
      if (fragLower.includes("/s-") || fragLower.includes("secret_token")) {
        return true;
      }
    }
    if (hostMatches(host, "youtube.com") || hostMatches(host, "youtu.be")) {
      for (const [k, v] of u.searchParams.entries()) {
        if (/^list$/i.test(k) && isPrivateYoutubeListId(v)) {
          return true;
        }
      }
      if (
        segs.length >= 2 &&
        segs[0].toLowerCase() === "browse" &&
        segs[1].toUpperCase().startsWith("VL") &&
        isPrivateYoutubeListId(segs[1].slice(2))
      ) {
        return true;
      }
    }
    if (
      hostMatches(host, "music.yandex.ru") ||
      hostMatches(host, "music.yandex.com") ||
      hostMatches(host, "music.yandex.by") ||
      hostMatches(host, "music.yandex.kz")
    ) {
      for (let i = 0; i + 1 < segs.length; i++) {
        if (
          segs[i].toLowerCase() === "playlists" &&
          segs[i + 1].replace(/^0+/, "") === "3"
        ) {
          return true;
        }
      }
      if (
        segs.length >= 3 &&
        segs[0].toLowerCase() === "users" &&
        segs[2].toLowerCase() === "likes"
      ) {
        return true;
      }
      const fragSegs = fragLower.split("/").filter(Boolean);
      if (
        fragSegs.length >= 3 &&
        fragSegs[0] === "playlist" &&
        fragSegs[2].replace(/^0+/, "") === "3"
      ) {
        return true;
      }
    }
    if (hostMatches(host, "vk.com") || hostMatches(host, "vk.ru")) {
      const firstSeg = (segs[0] || "").toLowerCase();
      if (firstSeg.startsWith("audios") && firstSeg.length > "audios".length) {
        return true;
      }
      if (
        segs.length >= 3 &&
        segs[0].toLowerCase() === "music" &&
        segs[1].toLowerCase() === "playlist" &&
        (segs.length >= 4 || segs[2].includes("/") || segs[2].split("_").length >= 3)
      ) {
        return true;
      }
      for (const [k, v] of u.searchParams.entries()) {
        if (/^(access_key|access_hash|hash)$/i.test(k) && v.trim().length > 0) {
          return true;
        }
        if (!/^(z|act)$/i.test(k)) continue;
        const low = v.toLowerCase();
        if (low.startsWith("audio_playlist")) {
          const rest = low.slice("audio_playlist".length);
          if (rest.includes("/") || rest.split("_").length >= 3) {
            return true;
          }
        }
      }
      if (
        fragLower.includes("access_key=") ||
        (fragLower.includes("audio_playlist") &&
          (() => {
            const idx = fragLower.indexOf("audio_playlist");
            const rest = fragLower.slice(idx + "audio_playlist".length).split(/[&#?]/)[0];
            return rest.includes("/") || rest.split("_").length >= 3;
          })())
      ) {
        return true;
      }
    }
    if (host === "open.spotify.com" || host === "play.spotify.com") {
      if ((segs[0] || "").toLowerCase() === "collection") {
        return true;
      }
      for (const [k, v] of u.searchParams.entries()) {
        if (/^pt$/i.test(k) && v.trim().length > 0) return true;
      }
    }
    if (host === "deezer.com" || host === "www.deezer.com" || host === "m.deezer.com") {
      if (segs.some((s) => s.toLowerCase() === "loved" || s.toLowerCase() === "profile")) {
        return true;
      }
    }
    return false;
  } catch {
    const dec = decodePercentStrict(trimmed);
    const lower = (dec ?? trimmed).toLowerCase();
    return (
      lower.includes("/s-") ||
      lower.includes("/playlists/3") ||
      lower.includes("/likes") ||
      lower.includes("audios") ||
      lower.includes("audio_playlist") ||
      lower.includes("access_key=") ||
      lower.includes("secret_token=") ||
      lower.includes("list=lm") ||
      lower.includes("browse/vllm")
    );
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

function normalizeVersion(ver) {
  const p = parseSemver(ver);
  return p ? `${p[0]}.${p[1]}.${p[2]}` : "";
}

function compareSemver(a, b) {
  const pa = parseSemver(a);
  const pb = parseSemver(b);
  if (!pa || !pb) return -1;
  for (let i = 0; i < 3; i++) {
    if (pa[i] < pb[i]) return -1;
    if (pa[i] > pb[i]) return 1;
  }
  return 0;
}

function isWindowsReservedDeviceName(stem) {
  const base = asciiUpper(String(stem).split(".")[0].trim());
  return /^(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])$/.test(base);
}

function trackFileName(artistFirst, title, ext = "mp3") {
  const artist = artistFirst ?? "Unknown";
  let name = `${artist} - ${title}`.replace(/[\\/:*?"<>|\u0000]/g, " ");
  // Strip Rust char::is_control() characters (C0 + DEL + C1)
  name = [...name]
    .filter((ch) => {
      const cp = ch.codePointAt(0);
      return !(cp <= 0x1f || (cp >= 0x7f && cp <= 0x9f));
    })
    .join("");
  let cleaned = name.trim().replace(/^\.+|\.+$/g, "").trim();
  if (!cleaned || isWindowsReservedDeviceName(cleaned)) {
    cleaned = `track_${cleaned}`;
  }
  const chars = [...cleaned];
  if (chars.length > 160) {
    cleaned = chars.slice(0, 160).join("");
  }
  return `${cleaned}.${ext}`;
}

const KNOWN_CRED_FIELDS = [
  "soundcloud_client_id",
  "soundcloud_oauth_token",
  "yandex_token",
  "deezer_arl",
  "spotify_sp_dc",
  "spotify_oauth_refresh",
  "youtube_cookie",
  "youtube_oauth_refresh",
];

function decodeUrlSafeNoPadStrict(raw) {
  // base64::engine::general_purpose::URL_SAFE_NO_PAD rejects padding '=', newlines, invalid alphabet, and length % 4 == 1
  if (!/^[A-Za-z0-9_-]*$/.test(raw)) return null;
  if (raw.length % 4 === 1) return null;
  const padLen = (4 - (raw.length % 4)) % 4;
  const std = raw.replace(/-/g, "+").replace(/_/g, "/") + "=".repeat(padLen);
  const buf = Buffer.from(std, "base64");
  // Re-encode without padding to ensure canonical no-trailing-bit base64url matches Rust base64 crate
  const roundtrip = buf.toString("base64").replace(/=+$/, "").replace(/\+/g, "-").replace(/\//g, "_");
  if (roundtrip !== raw) return null;
  return buf;
}

function validateCredentialsHeader(raw) {
  const MAX_LEN = 16 * 1024;
  const trimmed = String(raw).trim();
  if (Buffer.byteLength(trimmed, "utf8") > MAX_LEN) {
    return { ok: false, reason: "exceeds_max_len", emptyEffective: true };
  }
  const decoded = decodeUrlSafeNoPadStrict(trimmed);
  if (!decoded) {
    return { ok: false, reason: "invalid_base64url", emptyEffective: true };
  }
  if (decoded.byteLength > MAX_LEN) {
    return { ok: false, reason: "decoded_exceeds_max_len", emptyEffective: true };
  }
  let jsonStr;
  try {
    jsonStr = utf8DecoderStrict.decode(decoded);
  } catch {
    return { ok: false, reason: "invalid_utf8", emptyEffective: true };
  }
  let parsed;
  try {
    parsed = JSON.parse(jsonStr);
  } catch {
    return { ok: false, reason: "invalid_json", emptyEffective: true };
  }
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
    return { ok: false, reason: "not_object", emptyEffective: true };
  }
  let hasAnyKnown = false;
  for (const field of KNOWN_CRED_FIELDS) {
    const val = parsed[field];
    if (val === undefined || val === null) continue;
    if (typeof val !== "string") {
      return { ok: false, reason: "invalid_field_type", emptyEffective: true };
    }
    hasAnyKnown = true;
    // Matches src/protocol.rs:123 exactly: contains(['\r', '\n', '\0'])
    if (/[\r\n\u0000]/.test(val)) {
      return { ok: false, reason: "control_char", emptyEffective: true };
    }
  }
  return { ok: true, reason: null, emptyEffective: !hasAnyKnown };
}

function encodeBase64UrlNoPad(obj) {
  return Buffer.from(JSON.stringify(obj), "utf8").toString("base64url");
}

const RESERVED_PROTO_KEYS = new Set(["__proto__", "constructor", "prototype"]);
function extractSafeRecordKeys(rawObj) {
  if (!rawObj || typeof rawObj !== "object" || Array.isArray(rawObj)) return [];
  const safeKeys = [];
  for (const k of Object.keys(rawObj)) {
    if (!RESERVED_PROTO_KEYS.has(k)) safeKeys.push(k);
  }
  // Check own property "__proto__" parsed via JSON.parse
  return safeKeys;
}

function checkProtoFilterPayload(rawJsonText) {
  const parsed = JSON.parse(rawJsonText);
  const blockWidthsRaw = parsed?.home?.blockWidths ?? {};
  const allowedWidths = new Set(["third", "half", "two-thirds", "full"]);
  const filteredWidths = {};
  for (const k of Object.getOwnPropertyNames(blockWidthsRaw)) {
    if (RESERVED_PROTO_KEYS.has(k)) continue;
    if (allowedWidths.has(blockWidthsRaw[k])) filteredWidths[k] = blockWidthsRaw[k];
  }
  return {
    rawJson: rawJsonText,
    detectedForbiddenInRaw: Object.getOwnPropertyNames(blockWidthsRaw).some((k) => RESERVED_PROTO_KEYS.has(k)),
    filteredKeys: Object.keys(filteredWidths),
  };
}

// --- Test Vector Corpus ---

const canonicalCases = [
  { id: "canon-basic", provider: "soundcloud", trackId: " 123 ", title: "  Song   Name ", artists: ["Artist"], expectedProviderKey: providerKey("soundcloud", " 123 "), expectedCanonicalKey: canonicalKey("  Song   Name ", ["Artist"]) },
  { id: "canon-lower", provider: "deezer", trackId: "99", title: "song name", artists: ["  artist  "], expectedProviderKey: providerKey("deezer", "99"), expectedCanonicalKey: canonicalKey("song name", ["  artist  "]) },
  { id: "canon-multi", provider: "spotify", trackId: "abc", title: "Track", artists: ["First Artist", "Second  Artist"], expectedProviderKey: providerKey("spotify", "abc"), expectedCanonicalKey: canonicalKey("Track", ["First Artist", "Second  Artist"]) },
  { id: "canon-reversed-differs", provider: "spotify", trackId: "abd", title: "Track", artists: ["Second  Artist", "First Artist"], expectedProviderKey: providerKey("spotify", "abd"), expectedCanonicalKey: canonicalKey("Track", ["Second  Artist", "First Artist"]) },
  { id: "canon-empty-artists", provider: "youtube_music", trackId: "yt1", title: "Instrumental", artists: [], expectedProviderKey: providerKey("youtube_music", "yt1"), expectedCanonicalKey: canonicalKey("Instrumental", []) },
  { id: "canon-bom-preserved", provider: "local", trackId: "l1", title: "\uFEFFTrack", artists: ["Artist"], expectedProviderKey: providerKey("local", "l1"), expectedCanonicalKey: canonicalKey("\uFEFFTrack", ["Artist"]) },
  { id: "canon-vk-music", provider: "vk_music", trackId: "-2000123_456789", title: "  Ночной Город ", artists: ["Группа"], expectedProviderKey: providerKey("vk_music", "-2000123_456789"), expectedCanonicalKey: canonicalKey("  Ночной Город ", ["Группа"]) },
];

const privacyUrlCases = [
  { id: "sc-secret", url: "https://soundcloud.com/user/sets/mix/s-secretToken", expectedPrivate: isPrivateExternalPlaylistUrl("https://soundcloud.com/user/sets/mix/s-secretToken") },
  { id: "sc-secret-pct", url: "https://soundcloud.com/user/sets/s%2dsecretToken", expectedPrivate: isPrivateExternalPlaylistUrl("https://soundcloud.com/user/sets/s%2dsecretToken") },
  { id: "sc-secret-query", url: "https://soundcloud.com/user/sets/mix?secret_token=s-xyz", expectedPrivate: isPrivateExternalPlaylistUrl("https://soundcloud.com/user/sets/mix?secret_token=s-xyz") },
  { id: "yt-lm-lower", url: "https://music.youtube.com/playlist?list=lm", expectedPrivate: isPrivateExternalPlaylistUrl("https://music.youtube.com/playlist?list=lm") },
  { id: "yt-browse-vllm", url: "https://music.youtube.com/browse/VLLM", expectedPrivate: isPrivateExternalPlaylistUrl("https://music.youtube.com/browse/VLLM") },
  { id: "yt-rd-mix", url: "https://music.youtube.com/playlist?list=RDAMVMabc", expectedPrivate: isPrivateExternalPlaylistUrl("https://music.youtube.com/playlist?list=RDAMVMabc") },
  { id: "yt-olak-album", url: "https://music.youtube.com/playlist?list=OLAK5UY_xyz", expectedPrivate: isPrivateExternalPlaylistUrl("https://music.youtube.com/playlist?list=OLAK5UY_xyz") },
  { id: "yt-sharp-s-ascii-only", url: "https://music.youtube.com/playlist?list=ß", expectedPrivate: isPrivateExternalPlaylistUrl("https://music.youtube.com/playlist?list=ß") },
  { id: "ym-likes-3", url: "https://music.yandex.ru/users/test/playlists/3", expectedPrivate: isPrivateExternalPlaylistUrl("https://music.yandex.ru/users/test/playlists/3") },
  { id: "ym-likes-path", url: "https://music.yandex.ru/users/test/likes", expectedPrivate: isPrivateExternalPlaylistUrl("https://music.yandex.ru/users/test/likes") },
  { id: "ym-likes-pct", url: "https://music.yandex.ru/users/test/playlists/%33", expectedPrivate: isPrivateExternalPlaylistUrl("https://music.yandex.ru/users/test/playlists/%33") },
  { id: "ym-double-slash-is-3", url: "https://music.yandex.ru/users/test/playlists//3", expectedPrivate: isPrivateExternalPlaylistUrl("https://music.yandex.ru/users/test/playlists//3") },
  { id: "invalid-url-playlists-3", url: "not-a-valid-url/playlists/3", expectedPrivate: isPrivateExternalPlaylistUrl("not-a-valid-url/playlists/3") },
  { id: "ym-public-1003", url: "https://music.yandex.ru/users/test/playlists/1003", expectedPrivate: isPrivateExternalPlaylistUrl("https://music.yandex.ru/users/test/playlists/1003") },
  { id: "sp-public", url: "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M", expectedPrivate: isPrivateExternalPlaylistUrl("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M") },
  { id: "sp-collection-private", url: "https://open.spotify.com/collection/tracks", expectedPrivate: isPrivateExternalPlaylistUrl("https://open.spotify.com/collection/tracks") },
  { id: "dz-loved-private", url: "https://www.deezer.com/profile/12345/loved", expectedPrivate: isPrivateExternalPlaylistUrl("https://www.deezer.com/profile/12345/loved") },
  { id: "vk-audios-private", url: "https://vk.com/audios12345", expectedPrivate: isPrivateExternalPlaylistUrl("https://vk.com/audios12345") },
  { id: "vk-trailing-dot-private", url: "https://vk.com./audios12345", expectedPrivate: isPrivateExternalPlaylistUrl("https://vk.com./audios12345") },
  { id: "vk-query-access-key-private", url: "https://vk.com/music/playlist/12345_67?access_key=secretKey", expectedPrivate: isPrivateExternalPlaylistUrl("https://vk.com/music/playlist/12345_67?access_key=secretKey") },
  { id: "vk-access-key-underscore-private", url: "https://vk.com/music/playlist/12345_67_secretKey", expectedPrivate: isPrivateExternalPlaylistUrl("https://vk.com/music/playlist/12345_67_secretKey") },
  { id: "vk-access-key-slash-private", url: "https://vk.com/music/playlist/12345_67/secretKey", expectedPrivate: isPrivateExternalPlaylistUrl("https://vk.com/music/playlist/12345_67/secretKey") },
  { id: "vk-public-playlist", url: "https://vk.com/music/playlist/12345_67", expectedPrivate: isPrivateExternalPlaylistUrl("https://vk.com/music/playlist/12345_67") },
];

const privacyTitleCases = [
  { id: "title-likes-ru", title: "Лайки Spotify", expectedPrivate: isPrivatePlaylistTitle("Лайки Spotify") },
  { id: "title-fav-ru", title: "любимые треки", expectedPrivate: isPrivatePlaylistTitle("любимые треки") },
  { id: "title-liked-en", title: "Liked Songs", expectedPrivate: isPrivatePlaylistTitle("Liked Songs") },
  { id: "title-public", title: "Вечерний вайб", expectedPrivate: isPrivatePlaylistTitle("Вечерний вайб") },
];

const semverCases = [
  { id: "sv-plain", input: "1.8.3", parsed: parseSemver("1.8.3"), normalized: normalizeVersion("1.8.3") },
  { id: "sv-trimmed-v", input: " v1.8.3 ", parsed: parseSemver(" v1.8.3 "), normalized: normalizeVersion(" v1.8.3 ") },
  { id: "sv-upper-v", input: "V2.0.10", parsed: parseSemver("V2.0.10"), normalized: normalizeVersion("V2.0.10") },
  { id: "sv-single-invalid", input: "v64", parsed: parseSemver("v64"), normalized: normalizeVersion("v64") },
  { id: "sv-two-part-invalid", input: "1.8", parsed: parseSemver("1.8"), normalized: normalizeVersion("1.8") },
  { id: "sv-plus-invalid", input: "+1.8.3", parsed: parseSemver("+1.8.3"), normalized: normalizeVersion("+1.8.3") },
  { id: "sv-prerelease-invalid", input: "1.8.3-rc1", parsed: parseSemver("1.8.3-rc1"), normalized: normalizeVersion("1.8.3-rc1") },
];

const semverCompareCases = [
  { id: "cmp-lt", a: "1.8.3", b: "1.8.4", expected: compareSemver("1.8.3", "1.8.4") },
  { id: "cmp-eq", a: "v1.8.3", b: "1.8.3", expected: compareSemver("v1.8.3", "1.8.3") },
  { id: "cmp-gt", a: "1.10.0", b: "1.9.9", expected: compareSemver("1.10.0", "1.9.9") },
  { id: "cmp-invalid-returns-neg1", a: "2.0.0", b: "bad", expected: compareSemver("2.0.0", "bad") },
];

const winReservedCases = [
  { id: "res-con", stem: "CON", expectedReserved: isWindowsReservedDeviceName("CON") },
  { id: "res-nul-ext", stem: "nul.mp3", expectedReserved: isWindowsReservedDeviceName("nul.mp3") },
  { id: "res-com4-spaces", stem: " com4 ", expectedReserved: isWindowsReservedDeviceName(" com4 ") },
  { id: "res-lpt9", stem: "LPT9.flac", expectedReserved: isWindowsReservedDeviceName("LPT9.flac") },
  { id: "ok-concert", stem: "Concert Track", expectedReserved: isWindowsReservedDeviceName("Concert Track") },
];

const trackFileNameCases = [
  { id: "fn-clean", artistFirst: "Artist", title: "Track: Name/1?", ext: "flac", expected: trackFileName("Artist", "Track: Name/1?", "flac") },
  { id: "fn-reserved-prefix", artistFirst: "CON.1", title: "Song", ext: "mp3", expected: trackFileName("CON.1", "Song", "mp3") },
  { id: "fn-nul-prefix", artistFirst: "nul.bak", title: "Test", ext: "mp3", expected: trackFileName("nul.bak", "Test", "mp3") },
  { id: "fn-ctrl-dots", artistFirst: "..Artist", title: "Track\u0007..", ext: "ogg", expected: trackFileName("..Artist", "Track\u0007..", "ogg") },
  { id: "fn-long-160", artistFirst: "A", title: "x".repeat(200), ext: "m4a", expected: trackFileName("A", "x".repeat(200), "m4a") },
];

const credValidHeader = encodeBase64UrlNoPad({ spotify_sp_dc: "dummy_token_value" });
const credTabAllowed = encodeBase64UrlNoPad({ yandex_token: "abc\tdef" });
const credUnknownKeyIgnored = encodeBase64UrlNoPad({ sp_dc: "ignored_unknown_key" });
const credBadCtrlNewline = encodeBase64UrlNoPad({ yandex_token: "abc\ndef" });
const credBadPadding = encodeBase64UrlNoPad({ spotify_sp_dc: "ab" }) + "==";
const credBadAlphabet = "@@not-base64@@";
const credOversizeHeader = "a".repeat(16 * 1024 + 1);

const credentialsHeaderCases = [
  { id: "cred-valid", raw: credValidHeader, ...validateCredentialsHeader(credValidHeader) },
  { id: "cred-tab-allowed-by-rust", raw: credTabAllowed, ...validateCredentialsHeader(credTabAllowed) },
  { id: "cred-unknown-key-empty-effective", raw: credUnknownKeyIgnored, ...validateCredentialsHeader(credUnknownKeyIgnored) },
  { id: "cred-control-newline", raw: credBadCtrlNewline, ...validateCredentialsHeader(credBadCtrlNewline) },
  { id: "cred-padding-rejected", raw: credBadPadding, ...validateCredentialsHeader(credBadPadding) },
  { id: "cred-bad-alphabet", raw: credBadAlphabet, ...validateCredentialsHeader(credBadAlphabet) },
  { id: "cred-oversize", rawLength: Buffer.byteLength(credOversizeHeader, "utf8"), ...validateCredentialsHeader(credOversizeHeader) },
];

const protoPayloadPoisoned = '{"home":{"blockWidths":{"__proto__":"full","constructor":"half","wave":"full"}}}';
const protoPayloadClean = '{"home":{"blockWidths":{"wave":"full"}}}';
const protoFilterCases = [
  { id: "proto-blockwidths-filtered", ...checkProtoFilterPayload(protoPayloadPoisoned) },
  { id: "proto-blockwidths-clean", ...checkProtoFilterPayload(protoPayloadClean) },
];

const document = {
  schemaVersion: 2,
  generator: "spec/generate-vectors.mjs",
  constants: {
    dpapiMagicAscii: "VSLDPAPI1",
    maxCredentialsHeaderLen: 16384,
    defaultNewPlaylistIsPublic: true,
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
    semverCompare: semverCompareCases,
    windowsReservedNames: winReservedCases,
    trackFileNames: trackFileNameCases,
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
