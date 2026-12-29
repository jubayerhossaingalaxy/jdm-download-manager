import { test } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const V = require("../shared/video-formats.js");
const P = require("../shared/protocol.js");

// Fixture shaped like a watch-page player response (own invented
// values/URLs; no site data copied).
const player = {
  videoDetails: { title: "Fixture Clip", videoId: "abc123", lengthSeconds: "120" },
  streamingData: {
    formats: [
      {
        itag: 18, url: "https://cdn.example/v18.mp4", mimeType: 'video/mp4; codecs="avc1, mp4a"',
        width: 640, height: 360, fps: 30, bitrate: 500000, contentLength: "7500000",
        qualityLabel: "360p", audioQuality: "AUDIO_QUALITY_LOW",
      },
      {
        itag: 22, url: "https://cdn.example/v22.mp4", mimeType: 'video/mp4; codecs="avc1, mp4a"',
        width: 1280, height: 720, fps: 30, bitrate: 2000000, contentLength: "30000000",
        qualityLabel: "720p", audioQuality: "AUDIO_QUALITY_MEDIUM",
      },
    ],
    adaptiveFormats: [
      {
        itag: 137, url: "https://cdn.example/v137.mp4", mimeType: 'video/mp4; codecs="avc1"',
        width: 1920, height: 1080, fps: 30, bitrate: 4500000, contentLength: "67500000",
        qualityLabel: "1080p",
      },
      {
        itag: 140, url: "https://cdn.example/a140.m4a", mimeType: 'audio/mp4; codecs="mp4a"',
        bitrate: 128000, contentLength: "1920000", audioQuality: "AUDIO_QUALITY_MEDIUM",
        audioSampleRate: "44100",
      },
      {
        itag: 248, signatureCipher: "s=secret&sp=sig&url=https://cdn.example/v248.webm",
        mimeType: 'video/webm; codecs="vp9"', width: 1920, height: 1080, bitrate: 2600000,
        qualityLabel: "1080p",
      },
    ],
    hlsManifestUrl: "https://cdn.example/live.m3u8",
    dashManifestUrl: "https://cdn.example/manifest.mpd",
  },
};

test("player response: resolution/size/bitrate/audio-video list", () => {
  const parsed = V.parsePlayerResponse(player);
  assert.equal(parsed.title, "Fixture Clip");
  assert.equal(parsed.durationMs, 120000);
  // Combined first (720p before 360p), then video-only, then audio.
  assert.equal(parsed.formats[0].height, 720);
  assert.equal(parsed.formats[0].hasAudio, true);
  assert.match(parsed.formats[0].label, /720p - 1280x720 - MP4 - 28\.6 MB - 2\.0 Mbps - video\+audio/);
  const v1080 = parsed.formats.find((f) => f.itag === 137);
  assert.equal(v1080.hasAudio, false);
  assert.match(v1080.label, /1080p.*64\.4 MB.*video only/);
  const audio = parsed.formats.find((f) => f.itag === 140);
  assert.equal(audio.hasVideo, false);
  assert.match(audio.label, /audio only/);
  const protectedFmt = parsed.formats.find((f) => f.itag === 248);
  assert.equal(protectedFmt.protected, true);
  assert.equal(protectedFmt.url, "");
  assert.ok(parsed.formats.some((f) => f.kind === "hls"));
  assert.ok(parsed.formats.some((f) => f.kind === "dash"));
});

test("extract player response from watch-page html fixture", () => {
  const html =
    "<script>var ytInitialPlayerResponse = " + JSON.stringify(player) + ";</script>";
  const extracted = V.extractPlayerResponse(html);
  assert.equal(extracted.videoDetails.title, "Fixture Clip");
  assert.equal(V.extractPlayerResponse("<html>no player</html>"), null);
});

test("hls master and dash manifest fixtures", () => {
  const hls = [
    "#EXTM3U",
    '#EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=640x360,CODECS="avc1,mp4a"',
    "low/index.m3u8",
    '#EXT-X-STREAM-INF:BANDWIDTH=2500000,RESOLUTION=1280x720,CODECS="avc1,mp4a"',
    "hi/index.m3u8",
  ].join("\n");
  const variants = V.parseHlsMaster(hls, "https://cdn.example/master.m3u8");
  assert.equal(variants.length, 2);
  assert.equal(variants[0].height, 720);
  assert.equal(variants[0].url, "https://cdn.example/hi/index.m3u8");
  assert.match(variants[0].label, /720p.*HLS/);

  const mpd =
    '<MPD><Period><AdaptationSet mimeType="video/mp4">' +
    '<Representation id="v1" bandwidth="1000000" width="854" height="480" codecs="avc1"/>' +
    '<Representation id="v2" bandwidth="3000000" width="1920" height="1080" codecs="avc1"/>' +
    '</AdaptationSet><AdaptationSet mimeType="audio/mp4">' +
    '<Representation id="a1" bandwidth="128000" codecs="mp4a"/>' +
    "</AdaptationSet></Period></MPD>";
  const reps = V.parseDashManifest(mpd, "https://cdn.example/manifest.mpd");
  assert.equal(reps.length, 3);
  assert.equal(reps[0].height, 1080);
  assert.equal(reps[0].kind, "dash");
  assert.equal(reps[2].hasAudio, true);
});

test("protocol carries sanitised formats, drops junk", () => {
  const parsed = V.parsePlayerResponse(player);
  const msg = P.makeVideoCandidate({
    pageUrl: "https://www.youtube.com/watch?v=abc123",
    title: parsed.title,
    formats: parsed.formats.concat([{ url: "javascript:alert(1)", height: 9999 }]),
  });
  assert.ok(msg.payload.formats.length >= 5);
  assert.ok(msg.payload.formats.every((f) => !String(f.url).startsWith("javascript:")));
  const top = msg.payload.formats[0];
  assert.equal(top.height, 720);
  assert.ok(top.size > 0 && top.bitrate > 0 && top.label.includes("720p"));
});
