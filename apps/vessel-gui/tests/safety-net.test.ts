import assert from "node:assert/strict";
import test from "node:test";

import { sanitizeConfig } from "../src/customization/configSanitizer.ts";
import {
  isPrivateExternalPlaylistUrl,
  isShareableExternalPlaylistUrl,
  resolveArtworkUrl,
  safeCssUrl,
} from "../src/lib/utils.ts";
import {
  canControlRoomPlayback,
  isRoomCoHost,
  isRoomGuestLocked,
  isRoomHost,
} from "../src/lib/roomPermissions.ts";

test("configSanitizer: strips prototype pollution keys and invalid skin/wallpaper values", () => {
  const polluted = JSON.parse(
    '{"__proto__":{"polluted":true},"theme":{"accentColor":"#1db954","appBgColor":"javascript:alert(1)","skin":"sugar-kitty","wallpaperData":"data:image/svg+xml;base64,PHN2Zz48L3N2Zz4="}}',
  );
  const clean = sanitizeConfig(polluted);
  assert.equal(({} as Record<string, unknown>).polluted, undefined);
  assert.equal(clean.theme.accentColor, "#1db954");
  assert.equal(clean.theme.appBgColor, "#000000");
  assert.equal(clean.theme.skin, "sugar-kitty");
  assert.equal(clean.theme.wallpaperData, null);

  const badSkin = sanitizeConfig({ theme: { skin: "unknown-skin" } });
  assert.equal(badSkin.theme.skin, null);

  const opiumSkin = sanitizeConfig({ theme: { skin: "opium-archive" } });
  assert.equal(opiumSkin.theme.skin, "opium-archive");

  const rainSkin = sanitizeConfig({ theme: { skin: "digital-rain" } });
  assert.equal(rainSkin.theme.skin, "digital-rain");

  const svgCursor = sanitizeConfig({
    theme: { customCursor: "data:image/svg+xml;base64,PHN2Zy8+" },
  });
  assert.equal(svgCursor.theme.customCursor, null);

  const externalCursor = sanitizeConfig({
    theme: { customCursor: "https://cdn.example.com/cursor.png" },
  });
  assert.equal(
    externalCursor.theme.customCursor,
    "http://vessel-img.localhost/?url=https%3A%2F%2Fcdn.example.com%2Fcursor.png",
  );
});

test("artwork & CSS URL sanitization blocks XSS/SVG/file schemes and escapes CSS injection", () => {
  assert.equal(resolveArtworkUrl("javascript:alert(1)"), undefined);
  assert.equal(resolveArtworkUrl("file:///C:/Windows/win.ini"), undefined);
  assert.equal(
    resolveArtworkUrl("data:image/svg+xml;base64,PHN2Zy8+"),
    undefined,
  );
  assert.equal(
    resolveArtworkUrl("data:image/png;base64,iVBORw0KGgo="),
    "data:image/png;base64,iVBORw0KGgo=",
  );
  assert.equal(
    resolveArtworkUrl("https://cdn.example.com/cover.jpg"),
    "http://vessel-img.localhost/?url=https%3A%2F%2Fcdn.example.com%2Fcover.jpg",
  );

  assert.equal(safeCssUrl(null), "none");
  const escaped = safeCssUrl('https://a.test/x");background:red;(');
  assert.ok(escaped.startsWith('url("') && escaped.endsWith('")'));
  assert.ok(!escaped.includes('");'));
  assert.ok(escaped.includes("%29"));
  assert.ok(escaped.includes("%28"));
  const slashEscaped = safeCssUrl("https://a.test/x\\");
  assert.equal(slashEscaped, 'url("https://a.test/x\\\\")');
});

test("isPrivateExternalPlaylistUrl matches C-PRIV-01 rules", () => {
  assert.equal(isPrivateExternalPlaylistUrl("https://soundcloud.com/user/sets/mix/s-secret123"), true);
  assert.equal(isPrivateExternalPlaylistUrl("https://music.youtube.com/playlist?list=LM"), true);
  assert.equal(isPrivateExternalPlaylistUrl("https://www.youtube.com/watch?v=abc&list=RDxyz"), true);
  assert.equal(isPrivateExternalPlaylistUrl("https://music.yandex.ru/users/foo/playlists/3"), true);
  assert.equal(isPrivateExternalPlaylistUrl("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M"), false);
  assert.equal(isPrivateExternalPlaylistUrl("https://soundcloud.com/artist/sets/public-album"), false);
  assert.equal(isPrivateExternalPlaylistUrl("https://vk.com/audios12345"), true);
  assert.equal(isPrivateExternalPlaylistUrl("https://m.vk.ru/audios-999"), true);
  assert.equal(isPrivateExternalPlaylistUrl("https://vk.com/music/playlist/12345_67_secretkey"), true);
  assert.equal(isPrivateExternalPlaylistUrl("https://vk.com/music/playlist/12345_67/secretkey"), true);
  assert.equal(isPrivateExternalPlaylistUrl("https://vk.ru/music?z=audio_playlist123_45/secretkey"), true);
  assert.equal(isPrivateExternalPlaylistUrl("https://vk.com/music/playlist/12345_67"), false);
  assert.equal(isShareableExternalPlaylistUrl("https://vk.com/music/playlist/12345_67"), true);
  assert.equal(isShareableExternalPlaylistUrl("https://vk.com/music/playlist/12345_67_secretkey"), false);
  assert.equal(isShareableExternalPlaylistUrl("https://vk.com/music/playlist/0_67"), false);
  assert.equal(isShareableExternalPlaylistUrl("https://vk.ru/music?z=audio_playlist123_45"), true);
  assert.equal(isShareableExternalPlaylistUrl("https://vk.ru/music?z=audio_playlist123_45/secretkey"), false);
  assert.equal(isShareableExternalPlaylistUrl("https://vk.com/audios12345"), false);
});

test("roomPermissions: host and co_host can control playback; guest is locked", () => {
  const room = {
    summary: { owner: { id: "u-host" } },
    members: [
      { user: { id: "u-host" }, role: "host", joined_at_ms: 1 },
      { user: { id: "u-cohost" }, role: "co_host", joined_at_ms: 2 },
      { user: { id: "u-guest" }, role: "guest", joined_at_ms: 3 },
    ],
  } as any;

  assert.equal(canControlRoomPlayback(null, "u-guest"), true);
  assert.equal(isRoomGuestLocked(null, "u-guest"), false);

  assert.equal(isRoomHost(room, "u-host"), true);
  assert.equal(canControlRoomPlayback(room, "u-host"), true);
  assert.equal(isRoomGuestLocked(room, "u-host"), false);

  assert.equal(isRoomHost(room, "u-cohost"), false);
  assert.equal(isRoomCoHost(room, "u-cohost"), true);
  assert.equal(canControlRoomPlayback(room, "u-cohost"), true);
  assert.equal(isRoomGuestLocked(room, "u-cohost"), false);

  assert.equal(canControlRoomPlayback(room, "u-guest"), false);
  assert.equal(isRoomGuestLocked(room, "u-guest"), true);
  assert.equal(isRoomGuestLocked(room, null), true);
});
