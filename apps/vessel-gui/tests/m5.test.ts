import assert from "node:assert/strict";
import test from "node:test";

import {
  beginWaveRequest,
  cancelWaveOnAccountChange,
  createWaveLifecycleState,
  finishWaveRequest,
  isWaveRequestCurrent,
} from "../src/lib/waveLifecycle.ts";
import {
  isCacheableExploreResult,
  isCacheableHomeRecs,
  isCacheablePersonalMixes,
} from "../src/lib/homeCacheGuard.ts";

test("BUG-1: cancelWaveOnAccountChange resets spinner state and invalidates in-flight request", () => {
  const initial = createWaveLifecycleState();
  const started = beginWaveRequest(initial);
  assert.equal(started.reqId, 1);
  assert.equal(started.next.building, true);
  assert.equal(started.next.loading, true);
  assert.equal(isWaveRequestCurrent(started.next, started.reqId), true);

  // Account switch happens while reqId 1 is still in flight
  const canceled = cancelWaveOnAccountChange(started.next);
  assert.equal(canceled.building, false);
  assert.equal(canceled.loading, false);
  assert.equal(canceled.initialized, false);
  assert.equal(isWaveRequestCurrent(canceled, started.reqId), false);

  // Stale request finishing later does not overwrite canceled state
  const afterStaleFinish = finishWaveRequest(canceled, started.reqId, { initialized: true });
  assert.deepEqual(afterStaleFinish, canceled);
});

test("BUG-2: homeCacheGuard rejects offline, empty, and artwork-less placeholder results", () => {
  assert.equal(isCacheableHomeRecs([], false), false);
  assert.equal(
    isCacheableHomeRecs([{ artwork_url: "https://cdn.example/art.jpg" }], true),
    false,
  );
  assert.equal(
    isCacheableHomeRecs([{ artwork_url: null }, { artwork_url: "  " }], false),
    false,
  );
  assert.equal(
    isCacheableHomeRecs([{ artwork_url: "https://cdn.example/art.jpg" }], false),
    true,
  );

  // Offline Explore placeholder artists without avatars must never be cached
  assert.equal(
    isCacheableExploreResult([], [{ avatarUrl: null, artwork_url: null }], false),
    false,
  );
  assert.equal(
    isCacheableExploreResult([{ artwork_url: "https://cdn.example/alb.jpg" }], [], true),
    false,
  );
  assert.equal(
    isCacheableExploreResult([{ cover_url: "https://cdn.example/alb.jpg" }], [], false),
    true,
  );

  assert.equal(isCacheablePersonalMixes([{ cover_url: null, tracks: [] }], false), false);
  assert.equal(
    isCacheablePersonalMixes(
      [{ tracks: [{ artwork_url: "https://cdn.example/mix.jpg" }] }],
      false,
    ),
    true,
  );
});

test("Step 3.2.1: account switch invalidates in-flight loadMoreWaveArc request id", () => {
  const initial = finishWaveRequest(beginWaveRequest(createWaveLifecycleState()).next, 1, {
    initialized: true,
  });
  const capturedReqId = initial.requestId;
  assert.equal(isWaveRequestCurrent(initial, capturedReqId), true);

  // User switches account while loadMoreWaveArc is awaiting nextServerWave()
  const afterAccountSwitch = cancelWaveOnAccountChange(initial);
  assert.equal(isWaveRequestCurrent(afterAccountSwitch, capturedReqId), false);
});
