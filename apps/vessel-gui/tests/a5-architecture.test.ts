import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import {
  hasLegacyCustomizationFields,
  sanitizeConfig,
} from "../src/customization/configSanitizer.ts";
import {
  isPrivateExternalPlaylistUrl,
  isShareableExternalPlaylistUrl,
} from "../src/lib/utils.ts";
import {
  attachVesselQueryLifecycle,
  createVesselQueryClient,
  HOME_EXPLORE_STORAGE_KEY,
  HOME_RECS_STORAGE_KEY,
  queryKeys,
} from "../src/lib/queryClient.ts";
import { emitAppEvent } from "../src/lib/appEvents.ts";
import {
  beginWaveRequest,
  cancelWaveOnAccountChange,
  createWaveLifecycleState,
  finishWaveRequest,
  isWaveRequestCurrent,
} from "../src/lib/waveLifecycle.ts";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const GUI_SRC = path.resolve(__dirname, "../src");
const VECTORS_PATH = path.resolve(__dirname, "../../../spec/vectors/client-contracts.json");

function walkSourceFiles(dir: string, out: string[] = []): string[] {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) walkSourceFiles(full, out);
    else if (entry.name.endsWith(".ts") || entry.name.endsWith(".tsx")) out.push(full);
  }
  return out;
}

test("TEST-1 configSanitizer: blocks prototype pollution in nested maps, clamps bounds, handles malformed inputs", () => {
  const payload = JSON.parse(`{
    "__proto__": { "a5PollutedRoot": true },
    "constructor": { "prototype": { "a5PollutedCtor": true } },
    "sidebar": { "style": "floating", "width": 9999, "position": "invalid" },
    "player": { "height": 12, "style": "unknown", "position": "left" },
    "home": {
      "blockWidths": {
        "__proto__": "full",
        "constructor": "half",
        "prototype": "third",
        "wave": "half",
        "invalid": "huge"
      },
      "canvasPositions": {
        "__proto__": { "x": 100, "y": 200 },
        "constructor": { "x": 1, "y": 2 },
        "wave": { "x": 10, "y": 20, "w": 400, "widthPreset": "half", "offsetX": 5 }
      }
    }
  }`);

  const clean = sanitizeConfig(payload);
  assert.equal(({} as Record<string, unknown>).a5PollutedRoot, undefined);
  assert.equal(({} as Record<string, unknown>).a5PollutedCtor, undefined);
  assert.equal(clean.sidebar.style, "island");
  assert.equal(clean.sidebar.width, 360);
  assert.equal(clean.sidebar.position, "left");
  assert.equal(clean.player.height, 68);
  assert.equal(clean.player.style, "progress_fill");
  assert.equal(clean.player.position, "bottom");
  assert.equal(clean.home.blockWidths.wave, "half");
  assert.equal(Object.prototype.hasOwnProperty.call(clean.home.blockWidths, "__proto__"), false);
  assert.equal(Object.prototype.hasOwnProperty.call(clean.home.blockWidths, "constructor"), false);
  assert.equal(Object.prototype.hasOwnProperty.call(clean.home.canvasPositions, "__proto__"), false);
  assert.equal(clean.home.canvasPositions?.wave?.x, 10);

  // Malformed inputs never throw and return valid defaults
  for (const malformed of [null, undefined, 42, "str", [], true]) {
    const fallback = sanitizeConfig(malformed);
    assert.equal(fallback.sidebar.position, "left");
    assert.equal(fallback.player.style, "progress_fill");
  }

  // Lower-bound clamping & NaN handling
  const clampedLow = sanitizeConfig({ sidebar: { width: 5 }, player: { height: Number.NaN } });
  assert.equal(clampedLow.sidebar.width, 58);
  assert.equal(clampedLow.player.height, 68);

  assert.equal(hasLegacyCustomizationFields({ sidebar: { style: "floating" } }), true);
  assert.equal(hasLegacyCustomizationFields({ sidebar: { style: "island" } }), false);
});

test("TEST-1 playlist privacy: 100% parity with Rust golden vectors in spec/vectors/client-contracts.json", () => {
  const raw = fs.readFileSync(VECTORS_PATH, "utf8");
  const spec = JSON.parse(raw) as {
    vectors: {
      playlistPrivacyUrls: Array<{ id: string; url: string; expectedPrivate: boolean }>;
    };
  };

  assert.ok(spec.vectors.playlistPrivacyUrls.length >= 10, "expected golden playlist privacy vectors");
  for (const vec of spec.vectors.playlistPrivacyUrls) {
    const actual = isPrivateExternalPlaylistUrl(vec.url);
    assert.equal(
      actual,
      vec.expectedPrivate,
      `vector ${vec.id} (${vec.url}): expected ${vec.expectedPrivate}, got ${actual}`,
    );
  }

  // Additional edge cases for YouTube system playlists and shareability
  for (const listId of ["LM", "WL", "LL", "SE", "SS", "RD123", "OLAK5UY_abc"]) {
    const url = `https://music.youtube.com/playlist?list=${listId}`;
    assert.equal(isPrivateExternalPlaylistUrl(url), true, `YT list=${listId} must be private`);
    assert.equal(isShareableExternalPlaylistUrl(url), false, `YT list=${listId} must not be shareable`);
  }
  assert.equal(isShareableExternalPlaylistUrl("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M"), true);
});

test("TEST-1 QueryClient lifecycle: account-changed clears cache, server-reconnected and providers-changed invalidate cleanly", () => {
  const prevWindow = (globalThis as Record<string, unknown>).window;
  const prevStorage = (globalThis as Record<string, unknown>).localStorage;

  const target = new EventTarget();
  const storageMap = new Map<string, string>();
  (globalThis as Record<string, unknown>).window = target;
  (globalThis as Record<string, unknown>).localStorage = {
    getItem: (k: string) => storageMap.get(k) ?? null,
    setItem: (k: string, v: string) => {
      storageMap.set(k, String(v));
    },
    removeItem: (k: string) => {
      storageMap.delete(k);
    },
  };

  const client = createVesselQueryClient();
  const detach = attachVesselQueryLifecycle(client);

  try {
    // Seed caches & persisted storage
    storageMap.set(HOME_RECS_STORAGE_KEY, '{"tracks":[]}');
    storageMap.set(HOME_EXPLORE_STORAGE_KEY, '{"albums":[]}');
    client.setQueryData(queryKeys.workshopList({ kind: "all", sort: "popular", q: "", isAuth: true }), {
      pages: [],
      pageParams: [0],
    });
    client.setQueryData(queryKeys.homeRecs("u1", "all", true), [{ id: "t1" }]);
    client.setQueryData(queryKeys.explore("u1", "all"), { albums: [], artists: [] });
    client.setQueryData(queryKeys.charts(10), { tracks: [] });

    // 1. providers-changed invalidates recommendation queries & updates recProviders without touching workshop/charts
    emitAppEvent("vessel:providers-changed", "spotify,deezer");
    assert.equal(client.getQueryData(queryKeys.recProviders()), "spotify,deezer");
    assert.equal(storageMap.has(HOME_RECS_STORAGE_KEY), false);
    assert.equal(storageMap.has(HOME_EXPLORE_STORAGE_KEY), false);
    assert.equal(client.getQueryState(queryKeys.homeRecs("u1", "all", true))?.isInvalidated, true);
    assert.equal(client.getQueryState(queryKeys.explore("u1", "all"))?.isInvalidated, true);
    assert.equal(client.getQueryState(queryKeys.charts(10))?.isInvalidated, false);

    // 2. server-reconnected invalidates charts/workshop & empty recs without wiping fresh 4h persisted recs
    storageMap.set(HOME_RECS_STORAGE_KEY, '{"tracks":[{"id":"t1"}]}');
    client.setQueryData(queryKeys.personalMixes("u1", "all", true), [{ id: "m1" }]);
    client.setQueryData(queryKeys.searchRecs("u1", "all"), []);
    emitAppEvent("vessel:server-reconnected");
    assert.equal(storageMap.has(HOME_RECS_STORAGE_KEY), true);
    assert.equal(client.getQueryState(queryKeys.personalMixes("u1", "all", true))?.isInvalidated, false);
    assert.equal(client.getQueryState(queryKeys.searchRecs("u1", "all"))?.isInvalidated, true);
    assert.equal(client.getQueryState(queryKeys.charts(10))?.isInvalidated, true);
    assert.equal(
      client.getQueryState(queryKeys.workshopList({ kind: "all", sort: "popular", q: "", isAuth: true }))
        ?.isInvalidated,
      true,
    );

    // 3. account-changed completely clears QueryClient to prevent cross-account data leaks
    storageMap.set(HOME_EXPLORE_STORAGE_KEY, '{"albums":[]}');
    emitAppEvent("vessel:account-changed", { reason: "logout" });
    assert.equal(client.getQueryCache().getAll().length, 0);
    assert.equal(storageMap.has(HOME_EXPLORE_STORAGE_KEY), false);

    // 4. After detach, events no longer affect the client
    detach();
    client.setQueryData(queryKeys.charts(10), { tracks: ["keep"] });
    emitAppEvent("vessel:account-changed", { reason: "login" });
    assert.deepEqual(client.getQueryData(queryKeys.charts(10)), { tracks: ["keep"] });
  } finally {
    detach();
    client.clear();
    if (prevWindow === undefined) delete (globalThis as Record<string, unknown>).window;
    else (globalThis as Record<string, unknown>).window = prevWindow;
    if (prevStorage === undefined) delete (globalThis as Record<string, unknown>).localStorage;
    else (globalThis as Record<string, unknown>).localStorage = prevStorage;
  }
});

test("TEST-1 wave race protection: overlapping regenerateWave / applyWaveTuning / offline errors never clobber newer state", () => {
  let state = createWaveLifecycleState();

  // Rapid mood/tuning changes start 3 overlapping requests
  const r1 = beginWaveRequest(state);
  state = r1.next;
  const r2 = beginWaveRequest(state);
  state = r2.next;
  const r3 = beginWaveRequest(state);
  state = r3.next;

  assert.equal(isWaveRequestCurrent(state, r1.reqId), false);
  assert.equal(isWaveRequestCurrent(state, r2.reqId), false);
  assert.equal(isWaveRequestCurrent(state, r3.reqId), true);

  // Stale r1 fails offline and finishes — must NOT stop spinner or mark offline
  const afterR1 = finishWaveRequest(state, r1.reqId, { offline: true, initialized: false });
  assert.deepEqual(afterR1, state);
  assert.equal(afterR1.building, true);
  assert.equal(afterR1.loading, true);
  assert.equal(afterR1.offline, false);

  // Stale r2 finishes — still ignored
  const afterR2 = finishWaveRequest(afterR1, r2.reqId, { initialized: true });
  assert.deepEqual(afterR2, state);

  // Current r3 finishes — clears spinner and marks initialized
  state = finishWaveRequest(afterR2, r3.reqId, { initialized: true, offline: false });
  assert.equal(state.building, false);
  assert.equal(state.loading, false);
  assert.equal(state.initialized, true);
  assert.equal(state.offline, false);

  // Account switch invalidates r3 and starts fresh generation for next account
  const afterSwitch = cancelWaveOnAccountChange(state);
  assert.equal(isWaveRequestCurrent(afterSwitch, r3.reqId), false);
  assert.equal(afterSwitch.initialized, false);
  const r4 = beginWaveRequest(afterSwitch);
  assert.ok(r4.reqId > r3.reqId);
  assert.equal(isWaveRequestCurrent(r4.next, r4.reqId), true);
});

test("TEST-1 A5 architecture guardrails: centralized Tauri events, no useApp/usePlayerCore, no Search DOM hack", () => {
  const files = walkSourceFiles(GUI_SRC);
  const eventsFile = path.resolve(GUI_SRC, "api/events.ts");
  const searchFile = path.resolve(GUI_SRC, "pages/Search.tsx");

  for (const file of files) {
    const content = fs.readFileSync(file, "utf8");
    const rel = path.relative(GUI_SRC, file);

    assert.equal(
      /\b(useApp|usePlayerCore)\s*\(/.test(content),
      false,
      `Legacy monolithic hook found in ${rel}`,
    );

    if (path.resolve(file) !== eventsFile) {
      assert.equal(
        content.includes("@tauri-apps/api/event") || content.includes("@tauri-apps/api/webview"),
        false,
        `Direct Tauri event/webview import outside src/api/events.ts found in ${rel}`,
      );
    }
  }

  const searchContent = fs.readFileSync(searchFile, "utf8");
  assert.equal(
    searchContent.includes('document.querySelector(".content")'),
    false,
    "Search.tsx must not mutate .content directly via document.querySelector",
  );
});
