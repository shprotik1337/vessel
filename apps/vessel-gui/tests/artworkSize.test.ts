import assert from "node:assert/strict";
import test from "node:test";
import { sizedArtworkUrl } from "../src/lib/artworkSize.ts";

const deezer = "https://cdn-images.dzcdn.net/images/cover/abc/1000x1000-000000-80-0-0.jpg";

test("обложка просится с запасом под место на экране", () => {
  assert.match(sizedArtworkUrl(deezer, 41), /\/120x120-000000-80-0-0\.jpg$/);
  assert.match(sizedArtworkUrl(deezer, 156), /\/300x300-/);
  assert.match(sizedArtworkUrl(deezer, 205), /\/400x400-/);
  assert.match(sizedArtworkUrl(deezer, 41, 2), /\/200x200-/);
});

test("большая обложка и неизвестный размер остаются исходными", () => {
  assert.equal(sizedArtworkUrl(deezer, 400), deezer);
  assert.equal(sizedArtworkUrl(deezer, 0), deezer);
});

test("у каждой площадки своя запись размера", () => {
  const yt = "https://yt3.googleusercontent.com/x=w544-h544-l90-l90-rj";
  assert.equal(sizedArtworkUrl(yt, 94), "https://yt3.googleusercontent.com/x=w200-h200-l90-l90-rj");
  const sc = "https://i1.sndcdn.com/artworks-x-t500x500.jpg";
  assert.equal(sizedArtworkUrl(sc, 41), "https://i1.sndcdn.com/artworks-x-t120x120.jpg");
  assert.equal(sizedArtworkUrl(sc, 300), sc);
  const ya = "https://avatars.yandex.net/get-music-content/1/a/1000x1000";
  assert.equal(sizedArtworkUrl(ya, 41), "https://avatars.yandex.net/get-music-content/1/a/200x200");
  const sp = "https://i.scdn.co/image/ab67616d0000b273ff";
  assert.equal(sizedArtworkUrl(sp, 41), "https://i.scdn.co/image/ab67616d00001e02ff");
  assert.equal(sizedArtworkUrl(sp, 300), sp);
});

test("чужие, локальные и уже маленькие ссылки не меняются", () => {
  for (const url of [
    "https://example.com/1000x1000-1.jpg",
    "https://dzcdn.net.evil.com/1000x1000-1.jpg",
    "data:image/png;base64,AAAA",
    "/icons/a.png",
    "https://cdn-images.dzcdn.net/images/cover/abc/56x56-000000-80-0-0.jpg",
  ]) {
    assert.equal(sizedArtworkUrl(url, 41), url);
  }
});
