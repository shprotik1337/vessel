import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import { equalizerResponseDb, type EqBand } from "../src/components/player/equalizerResponse.ts";
import { compareVersions, normalizeVersion, parseStrictSemver } from "../src/services/semver.ts";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const EQ_VECTORS_PATH = path.resolve(__dirname, "../../../spec/vectors/equalizer-response.json");
const CLIENT_VECTORS_PATH = path.resolve(__dirname, "../../../spec/vectors/client-contracts.json");

test("E4-4 equalizerResponseDb matches spec/vectors/equalizer-response.json directly", () => {
  const spec = JSON.parse(fs.readFileSync(EQ_VECTORS_PATH, "utf8")) as {
    cases: Array<{
      id: string;
      sampleRate: number;
      bands: EqBand[];
      response: Array<[number, number]>;
    }>;
  };
  assert.ok(spec.cases.length >= 4, "expected equalizer golden vector cases");
  for (const item of spec.cases) {
    const freqs = item.response.map(([hz]) => hz);
    const actual = equalizerResponseDb(item.bands, item.sampleRate, freqs);
    assert.equal(actual.length, item.response.length, `${item.id}: response length mismatch`);
    for (let i = 0; i < item.response.length; i += 1) {
      const [hz, expectedDb] = item.response[i];
      const diff = Math.abs(actual[i] - expectedDb);
      assert.ok(
        diff <= 1e-4,
        `${item.id} @ ${hz}Hz: expected ${expectedDb} dB, got ${actual[i]} dB (diff=${diff})`,
      );
    }
  }
});

test("E4-4 C-SEMVER-01 strict semver parser & comparator matches spec/vectors/client-contracts.json", () => {
  const spec = JSON.parse(fs.readFileSync(CLIENT_VECTORS_PATH, "utf8")) as {
    vectors: {
      semver: Array<{ id: string; input: string; parsed: [number, number, number] | null; normalized: string }>;
      semverCompare: Array<{ id: string; a: string; b: string; expected: number }>;
    };
  };

  for (const vec of spec.vectors.semver) {
    assert.deepEqual(
      parseStrictSemver(vec.input),
      vec.parsed,
      `semver parse mismatch for ${vec.id} (${vec.input})`,
    );
    assert.equal(
      normalizeVersion(vec.input),
      vec.normalized,
      `semver normalize mismatch for ${vec.id} (${vec.input})`,
    );
  }

  for (const vec of spec.vectors.semverCompare) {
    assert.equal(
      compareVersions(vec.a, vec.b),
      vec.expected,
      `semver compare mismatch for ${vec.id} (${vec.a} vs ${vec.b})`,
    );
  }
});
