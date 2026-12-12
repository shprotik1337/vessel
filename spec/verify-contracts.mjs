#!/usr/bin/env node
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const VECTOR_PATH = path.join(__dirname, "vectors", "client-contracts.json");

// 1. Determinism check
execFileSync(process.execPath, [path.join(__dirname, "generate-vectors.mjs"), "--check"], {
  stdio: "inherit",
});

// 2. Semantic assertions on golden vectors
const doc = JSON.parse(fs.readFileSync(VECTOR_PATH, "utf8"));

assert.equal(doc.constants.dpapiMagicAscii, "VSLDPAPI1");
assert.equal(doc.constants.dpapiMagicAscii.length, 9);
assert.equal(doc.constants.maxCredentialsHeaderLen, 16384);

const canonMap = Object.fromEntries(doc.vectors.canonicalKey.map((c) => [c.id, c.expected]));
assert.equal(canonMap["canon-basic"], "song name::artist");
assert.equal(canonMap["canon-basic"], canonMap["canon-lower"]);
assert.equal(canonMap["canon-multi"], "track::first artist|second artist");
assert.equal(canonMap["canon-empty-artists"], "instrumental::");

const privUrls = doc.vectors.playlistPrivacyUrls;
assert.equal(privUrls.filter((x) => x.expectedPrivate).length, 6);
assert.equal(privUrls.filter((x) => !x.expectedPrivate).length, 2);

const privTitles = doc.vectors.playlistPrivacyTitles;
assert.equal(privTitles.filter((x) => x.expectedPrivate).length, 3);
assert.equal(privTitles.filter((x) => !x.expectedPrivate).length, 1);

const semver = Object.fromEntries(doc.vectors.semver.map((s) => [s.input, s.expected]));
assert.deepEqual(semver["1.8.3"], [1, 8, 3]);
assert.deepEqual(semver[" v1.8.3 "], [1, 8, 3]);
assert.equal(semver["v64"], null);
assert.equal(semver["+1.8.3"], null);
assert.equal(semver["1.8.3-rc1"], null);

const winRes = doc.vectors.windowsReservedNames;
assert.equal(winRes.filter((x) => x.expectedReserved).length, 4);
assert.equal(winRes.filter((x) => !x.expectedReserved).length, 1);

const creds = Object.fromEntries(doc.vectors.credentialsHeader.map((c) => [c.id, c]));
assert.equal(creds["cred-valid"].ok, true);
assert.equal(creds["cred-control-newline"].ok, false);
assert.equal(creds["cred-control-newline"].reason, "control_char");
assert.equal(creds["cred-oversize"].ok, false);
assert.equal(creds["cred-oversize"].reason, "exceeds_max_len");

const proto = Object.fromEntries(doc.vectors.protoPollution.map((p) => [p.id, p]));
assert.equal(proto["proto-key-detected"].hasForbidden, true);
assert.equal(proto["proto-clean"].hasForbidden, false);

console.log("OK: all client contract vector assertions passed.");
