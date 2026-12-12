#!/usr/bin/env node
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const VECTOR_PATH = path.join(__dirname, "vectors", "client-contracts.json");

execFileSync(process.execPath, [path.join(__dirname, "generate-vectors.mjs"), "--check"], {
  stdio: "inherit",
});

const doc = JSON.parse(fs.readFileSync(VECTOR_PATH, "utf8"));

assert.equal(doc.schemaVersion, 2);
assert.equal(doc.constants.dpapiMagicAscii, "VSLDPAPI1");
assert.equal(doc.constants.dpapiMagicAscii.length, 9);
assert.equal(doc.constants.maxCredentialsHeaderLen, 16384);
assert.equal(doc.constants.defaultNewPlaylistIsPublic, true);
assert.deepEqual(doc.constants.tokenPrefixes, {
  access: "vsl_acc_",
  refresh: "vsl_ref_",
  device: "vsl_dev_",
  legacy: "vsl_usr_",
});

const canonMap = Object.fromEntries(doc.vectors.canonicalKey.map((c) => [c.id, c]));
assert.equal(canonMap["canon-basic"].expectedProviderKey, "SoundCloud:123");
assert.equal(canonMap["canon-basic"].expectedCanonicalKey, "song name::artist");
assert.equal(canonMap["canon-lower"].expectedCanonicalKey, "song name::artist");
assert.equal(canonMap["canon-multi"].expectedCanonicalKey, "track::first artist|second artist");
assert.notEqual(canonMap["canon-reversed-differs"].expectedCanonicalKey, canonMap["canon-multi"].expectedCanonicalKey);
assert.equal(canonMap["canon-empty-artists"].expectedCanonicalKey, "instrumental::");
assert.equal(canonMap["canon-bom-preserved"].expectedCanonicalKey, "\uFEFFtrack::artist");

const privUrls = Object.fromEntries(doc.vectors.playlistPrivacyUrls.map((x) => [x.id, x.expectedPrivate]));
assert.deepEqual(privUrls, {
  "sc-secret": true,
  "yt-lm-lower": true,
  "yt-rd-mix": true,
  "yt-olak-album": true,
  "yt-sharp-s-ascii-only": false,
  "ym-likes-3": true,
  "ym-double-slash-not-3": false,
  "invalid-url-playlists-3": true,
  "ym-public-1003": false,
  "sp-public": false,
});

const privTitles = Object.fromEntries(doc.vectors.playlistPrivacyTitles.map((x) => [x.id, x.expectedPrivate]));
assert.deepEqual(privTitles, {
  "title-likes-ru": true,
  "title-fav-ru": true,
  "title-liked-en": true,
  "title-public": false,
});

const semver = Object.fromEntries(doc.vectors.semver.map((s) => [s.id, s]));
assert.deepEqual(semver["sv-plain"].parsed, [1, 8, 3]);
assert.equal(semver["sv-plain"].normalized, "1.8.3");
assert.deepEqual(semver["sv-trimmed-v"].parsed, [1, 8, 3]);
assert.deepEqual(semver["sv-upper-v"].parsed, [2, 0, 10]);
assert.equal(semver["sv-single-invalid"].parsed, null);
assert.equal(semver["sv-two-part-invalid"].parsed, null);
assert.equal(semver["sv-plus-invalid"].parsed, null);
assert.equal(semver["sv-prerelease-invalid"].parsed, null);

const cmp = Object.fromEntries(doc.vectors.semverCompare.map((s) => [s.id, s.expected]));
assert.deepEqual(cmp, {
  "cmp-lt": -1,
  "cmp-eq": 0,
  "cmp-gt": 1,
  "cmp-invalid-returns-neg1": -1,
});

const winRes = Object.fromEntries(doc.vectors.windowsReservedNames.map((x) => [x.id, x.expectedReserved]));
assert.deepEqual(winRes, {
  "res-con": true,
  "res-nul-ext": true,
  "res-com4-spaces": true,
  "res-lpt9": true,
  "ok-concert": false,
});

const fnMap = Object.fromEntries(doc.vectors.trackFileNames.map((x) => [x.id, x.expected]));
assert.equal(fnMap["fn-clean"], "Artist - Track  Name 1.flac");
assert.equal(fnMap["fn-reserved-prefix"], "track_CON.1 - Song.mp3");
assert.equal(fnMap["fn-nul-prefix"], "track_nul.bak - Test.mp3");
assert.equal(fnMap["fn-ctrl-dots"], "Artist - Track.ogg");
assert.equal([...fnMap["fn-long-160"]].length, 164); // 160 chars + ".m4a"

const creds = Object.fromEntries(doc.vectors.credentialsHeader.map((c) => [c.id, c]));
assert.equal(creds["cred-valid"].ok, true);
assert.equal(creds["cred-valid"].emptyEffective, false);
assert.equal(creds["cred-tab-allowed-by-rust"].ok, true);
assert.equal(creds["cred-unknown-key-empty-effective"].ok, true);
assert.equal(creds["cred-unknown-key-empty-effective"].emptyEffective, true);
assert.equal(creds["cred-control-newline"].ok, false);
assert.equal(creds["cred-control-newline"].reason, "control_char");
assert.equal(creds["cred-padding-rejected"].ok, false);
assert.equal(creds["cred-padding-rejected"].reason, "invalid_base64url");
assert.equal(creds["cred-bad-alphabet"].ok, false);
assert.equal(creds["cred-oversize"].ok, false);
assert.equal(creds["cred-oversize"].reason, "exceeds_max_len");

const proto = Object.fromEntries(doc.vectors.protoPollution.map((p) => [p.id, p]));
assert.equal(proto["proto-blockwidths-filtered"].detectedForbiddenInRaw, true);
assert.deepEqual(proto["proto-blockwidths-filtered"].filteredKeys, ["wave"]);
assert.equal(proto["proto-blockwidths-clean"].detectedForbiddenInRaw, false);
assert.deepEqual(proto["proto-blockwidths-clean"].filteredKeys, ["wave"]);

console.log("OK: all client contract vector assertions passed.");
