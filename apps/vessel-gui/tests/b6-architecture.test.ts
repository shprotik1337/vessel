import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import {
  acceptSliceSeq,
  applyFullSnapshotSeq,
  createStateSeqTracker,
  evaluateFullSnapshotSeq,
} from "../src/store/stateSeqGuard.ts";
import { mergeCloudSettingsOnConflict } from "../src/store/cloudSettingsMerge.ts";
import { STORAGE_KEYS } from "../src/lib/storageKeys.ts";
import { computeLyricLineIndex } from "../src/components/lyrics/lyricIndex.ts";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const GUI_SRC = path.resolve(__dirname, "../src");

test("B6-1 stateSeqGuard: drops stale slices & snapshots without starving sibling slices", () => {
  const tracker = createStateSeqTracker(0);

  // Full snapshot at seq=10 sets baseline for all slices
  assert.equal(applyFullSnapshotSeq(tracker, 10), true);
  assert.equal(acceptSliceSeq(tracker, "queue", 9), false);
  assert.equal(acceptSliceSeq(tracker, "queue", 10), false);

  // Sibling slices from same driver tick (11, 12) both apply independently
  assert.equal(acceptSliceSeq(tracker, "queue", 11), true);
  assert.equal(acceptSliceSeq(tracker, "playback", 12), true);
  assert.equal(acceptSliceSeq(tracker, "library", 13), true);
  assert.equal(acceptSliceSeq(tracker, "history", 14), true);

  // Duplicate history or stale full snapshot (< maxSeen=14) are rejected
  assert.equal(acceptSliceSeq(tracker, "history", 14), false);
  assert.equal(applyFullSnapshotSeq(tracker, 12), false);

  // Fresh full snapshot (20) advances all slices and blocks belated delta events
  assert.equal(applyFullSnapshotSeq(tracker, 20), true);
  assert.equal(acceptSliceSeq(tracker, "playback", 19), false);
  assert.equal(acceptSliceSeq(tracker, "library", 21), true);
});

test("B6-1 P0-2 stateSeqGuard: startup delta before initial get_state never leaves slices null", () => {
  const tracker = createStateSeqTracker(0);

  // Delta arrives before initial get_state() resolves — returns false (slice is still null)
  // and flags missedDeltaBeforeHydration so initial get_state schedules a follow-up refresh
  assert.equal(acceptSliceSeq(tracker, "playback", 5), false);
  assert.equal(tracker.hydrated, false);
  assert.equal(tracker.missedDeltaBeforeHydration, true);

  // Initial get_state(seq=3) MUST hydrate all slices and schedule a follow-up refresh
  const initDecision = evaluateFullSnapshotSeq(tracker, 3);
  assert.equal(initDecision.appliedAny, true);
  assert.equal(initDecision.applyPlayback, true);
  assert.equal(initDecision.applyLibrary, true);
  assert.equal(initDecision.applySession, true);
  assert.equal(initDecision.needsFollowUpRefresh, true);
  assert.equal(tracker.hydrated, true);

  // Post-hydration, a stale full snapshot for playback (seq=4 < delta seq=7) does not clobber playback
  assert.equal(acceptSliceSeq(tracker, "playback", 7), true);
  const partialDecision = evaluateFullSnapshotSeq(tracker, 5);
  assert.equal(partialDecision.applyPlayback, false);
  assert.equal(partialDecision.applyLibrary, true);
});

test("B6-2 mergeCloudSettingsOnConflict: prevents lost update across concurrent devices", () => {
  const base = {
    schema_version: 2,
    auto_similar: true,
    audio_agc: false,
    autoplay_last: false,
    crossfade_enabled: false,
    crossfade_sec: 5,
    font: "Inter",
  };
  // Local device changed only crossfade_sec (5 -> 8)
  const local = { ...base, crossfade_sec: 8 };
  // Remote device concurrently toggled audio_agc (false -> true) and font
  const remote = { ...base, audio_agc: true, font: "Manrope" };

  const merged = mergeCloudSettingsOnConflict(base, local, remote);
  assert.equal(merged.crossfade_sec, 8, "local change must be preserved");
  assert.equal(merged.audio_agc, true, "remote change to untouched field must NOT be clobbered");
  assert.equal(merged.font, "Manrope", "remote font change must NOT be clobbered");
});

test("B6-2 computeLyricLineIndex: respects offsetMs and unsynced/empty lines", () => {
  const lines = [{ time: 2 }, { time: 6.5 }, { time: 12 }];
  assert.equal(computeLyricLineIndex([], true, 5000, 0), -1);
  assert.equal(computeLyricLineIndex(lines, false, 7000, 0), -1);
  assert.equal(computeLyricLineIndex(lines, true, 1500, 0), -1);
  assert.equal(computeLyricLineIndex(lines, true, 1500, 700), 0);
  assert.equal(computeLyricLineIndex(lines, true, 6600, 0), 1);
  assert.equal(computeLyricLineIndex(lines, true, 6600, -500), 0);
  assert.equal(computeLyricLineIndex(lines, true, 20000, 0), 2);
});

test("B6-2 STORAGE_KEYS registry has unique values", () => {
  const vals = Object.values(STORAGE_KEYS);
  assert.equal(new Set(vals).size, vals.length, "STORAGE_KEYS must not contain duplicates");
});

function extractBalancedCallBodies(src: string, callee: string): string[] {
  const bodies: string[] = [];
  const re = new RegExp(`\\b${callee}\\s*\\(`, "g");
  let m: RegExpExecArray | null;
  while ((m = re.exec(src)) !== null) {
    let i = m.index + m[0].length;
    let parenDepth = 1;
    let inStr: string | null = null;
    while (i < src.length && parenDepth > 0) {
      const ch = src[i];
      if (inStr) {
        if (ch === "\\" && i + 1 < src.length) {
          i += 2;
          continue;
        }
        if (ch === inStr) inStr = null;
      } else if (ch === '"' || ch === "'" || ch === "`") {
        inStr = ch;
      } else if (ch === "(") {
        parenDepth += 1;
      } else if (ch === ")") {
        parenDepth -= 1;
      }
      i += 1;
    }
    bodies.push(src.slice(m.index, i));
  }
  return bodies;
}

test("B6 guardrails: 0 rAF setState in lyrics, scaleX bars, React Query AccountContext, clean zIndex", () => {
  for (const rel of [
    "components/fullscreen/useFullscreenLyrics.ts",
    "components/lyrics/useSyncedLyrics.ts",
    "components/lyrics/ActiveWordLine.tsx",
    "components/queue/CompactDrawerLyrics.tsx",
    "components/QueueDrawer.tsx",
  ]) {
    const src = fs.readFileSync(path.join(GUI_SRC, rel), "utf8");
    const rafBlocks = extractBalancedCallBodies(src, "requestAnimationFrame");
    for (const block of rafBlocks) {
      assert.equal(
        /\bset(PosMs|CurSeconds|ActiveIndex|State)\s*\(/.test(block),
        false,
        `Forbidden setState inside requestAnimationFrame in ${rel}`,
      );
    }
  }

  const bottomPlayer = fs.readFileSync(path.join(GUI_SRC, "components/BottomPlayer.tsx"), "utf8");
  const earlyReturnIdx = bottomPlayer.indexOf("if (!playbackLoaded || !player) return null;");
  const afterEarlyReturn = bottomPlayer.slice(earlyReturnIdx);
  assert.ok(earlyReturnIdx > 0, "BottomPlayer.tsx must guard on !playbackLoaded");
  assert.doesNotMatch(
    afterEarlyReturn,
    /\buse(State|Effect|Ref|Memo|Callback|LayoutEffect)\s*\(/,
    "No React hooks may appear after early return null in BottomPlayer.tsx",
  );

  const bottomBars = fs.readFileSync(path.join(GUI_SRC, "components/player/BottomPlayerBars.tsx"), "utf8");
  assert.match(bottomBars, /scaleX\(/, "BottomPlayerBars must animate with GPU scaleX");
  assert.doesNotMatch(bottomBars, /width:\s*`\$\{shownPercent\}%`/, "BottomPlayerBars must not animate layout width");

  const accountCtx = fs.readFileSync(path.join(GUI_SRC, "store/AccountContext.tsx"), "utf8");
  assert.match(accountCtx, /@tanstack\/react-query/, "AccountContext must use React Query");

  // Общий скан по всему src/**/*.{ts,tsx}: запрет любых сырых числовых zIndex >= 50 (только var(--z-*))
  function walkSrc(dir: string): string[] {
    const out: string[] = [];
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const full = path.join(dir, entry.name);
      if (entry.isDirectory()) out.push(...walkSrc(full));
      else if (entry.name.endsWith(".ts") || entry.name.endsWith(".tsx")) out.push(full);
    }
    return out;
  }
  for (const file of walkSrc(GUI_SRC)) {
    const rel = path.relative(GUI_SRC, file).replace(/\\/g, "/");
    const lines = fs.readFileSync(file, "utf8").split(/\r?\n/);
    for (let i = 0; i < lines.length; i += 1) {
      const t = lines[i].trim();
      if (t.startsWith("//") || t.startsWith("*")) continue;
      const m = t.match(/\bzIndex\s*:\s*(\d+)/);
      if (m && Number(m[1]) >= 50) {
        assert.ok(false, `Raw hardcoded zIndex >= 50 (${m[0]}) in ${rel}:${i + 1}; use var(--z-*)`);
      }
    }
  }

  // D4-2 performance guardrails: TrackRow uses singleton host, Kawarp releases WebGL, VirtualTrackList caches scrollParent
  const trackRow = fs.readFileSync(path.join(GUI_SRC, "components/TrackRow.tsx"), "utf8");
  assert.doesNotMatch(trackRow, /<MiniContextMenu/, "TrackRow must delegate to singleton TrackContextMenuHost");
  assert.doesNotMatch(trackRow, /\busePlaybackState\s*\(/, "TrackRow must not subscribe to full PlaybackState");
  assert.doesNotMatch(trackRow, /\buseLibrary\s*\(/, "TrackRow must not subscribe to full Library");

  const kawarp = fs.readFileSync(path.join(GUI_SRC, "components/fullscreen/KawarpBackground.tsx"), "utf8");
  assert.match(kawarp, /WEBGL_lose_context/, "KawarpBackground.dispose must release WebGL context");

  const vlist = fs.readFileSync(path.join(GUI_SRC, "components/VirtualTrackList.tsx"), "utf8");
  assert.match(vlist, /scrollParentRef/, "VirtualTrackList must cache scrollParentRef instead of calling getComputedStyle on rAF");

  const cssVars = fs.readFileSync(path.join(GUI_SRC, "customization/cssVariables.ts"), "utf8");
  assert.match(cssVars, /rule\.style\.setProperty/, "cssVariables.ts must update tokens incrementally via CSSOM setProperty");
});
