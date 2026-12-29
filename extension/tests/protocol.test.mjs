import { test } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const P = require("../shared/protocol.js");

test("url validation accepts only http/https with a host", () => {
  assert.equal(P.isHttpUrl("https://example.com/a.zip"), true);
  assert.equal(P.isHttpUrl("http://127.0.0.1:8080/x"), true);
  for (const bad of [
    "file:///etc/passwd",
    "javascript:alert(1)",
    "data:text/plain,hi",
    "https:///no-host",
    "https://exa mple.com/",
    "",
    null,
    42,
  ]) {
    assert.equal(P.isHttpUrl(bad), false, String(bad));
  }
});

test("capture decision: extension list, exclusions, toggle, min size", () => {
  const item = { url: "https://cdn.example.com/files/movie.MKV?token=1" };
  assert.equal(P.shouldCapture(item, {}), true);
  assert.equal(P.shouldCapture(item, { enabled: false }), false);
  assert.equal(P.shouldCapture(item, { excludedHosts: ["example.com"] }), false);
  assert.equal(P.shouldCapture(item, { excludedHosts: ["other.com"] }), true);
  assert.equal(P.shouldCapture({ url: "https://example.com/page.html" }, {}), false);
  assert.equal(P.shouldCapture({ url: "https://example.com/download?id=5", filename: "a.zip" }, {}), true);
  assert.equal(
    P.shouldCapture({ url: "https://example.com/a.zip", size: 10 }, { minSizeBytes: 100 }),
    false
  );
  assert.equal(
    P.shouldCapture({ url: "https://example.com/a.zip", size: -1 }, { minSizeBytes: 100 }),
    true,
    "unknown size must not block capture"
  );
});

test("filename helpers sanitize Windows-illegal characters", () => {
  assert.equal(P.filenameFromUrl("https://example.com/dir/my%20file.zip?x=1"), "my file.zip");
  assert.equal(P.sanitizeFilename('a/b\\c:d*e?f"g<h>i|j.zip'), "a_b_c_d_e_f_g_h_i_j.zip");
  assert.equal(P.sanitizeFilename(".."), "");
  assert.equal(P.extensionOf("archive.tar.gz"), "gz");
  assert.equal(P.extensionOf("no-extension"), "");
});

test("download envelope keeps only allow-listed browser headers", () => {
  const msg = P.makeDownload({
    url: "https://example.com/a.zip",
    referer: "https://example.com/page",
    headers: { cookie: "SID=fixture", origin: "https://example.com", userAgent: "BrowserUA/1", referer: "https://example.com/page", Authorization: "Bearer x" },
    explicit: true,
    size: 123.9,
  });
  assert.equal(msg.v, 1);
  assert.equal(msg.type, "download");
  assert.equal(msg.payload.filename, "a.zip");
  assert.equal(msg.payload.size, 123);
  assert.deepEqual(msg.payload.headers, { cookie: "SID=fixture",
    origin: "https://example.com", userAgent: "BrowserUA/1",
    referer: "https://example.com/page" });
  assert.equal(P.sanitizeHeaders({ cookie: "a\r\nX-Evil: 1" }), null);
  assert.equal(P.makeDownload({ url: "file:///etc/passwd" }), null);
});

test("video candidate envelope", () => {
  const msg = P.makeVideoCandidate({
    pageUrl: "https://example.com/watch/1",
    mediaUrl: "https://cdn.example.com/v.mp4",
    title: "  Some video  ",
  });
  assert.equal(msg.type, "video_candidate");
  assert.equal(msg.payload.title, "Some video");
  assert.equal(P.makeVideoCandidate({ pageUrl: "about:blank" }), null);
  assert.equal(P.isVideoUrl("https://cdn.example.com/v.webm"), true);
  assert.equal(P.isVideoUrl("https://cdn.example.com/v.zip"), false);
});

test("exclusion patterns: host, wildcard path, scheme; force/prevent keys", () => {
  assert.equal(P.matchesExclusionPattern("https://www.example.com/a.zip", "example.com"), true);
  assert.equal(P.matchesExclusionPattern("https://x.cdn.test/private/a.zip", "*.cdn.test/private/*"), true);
  assert.equal(P.matchesExclusionPattern("https://x.cdn.test/public/a.zip", "*.cdn.test/private/*"), false);
  assert.equal(P.matchesExclusionPattern("http://secure.test/a.zip", "https://secure.test/*"), false);
  const item = { url: "https://cdn.test/page", filename: "page" };
  assert.equal(P.shouldCapture(item, { forceKey: true }), true);
  assert.equal(P.shouldCapture(item, { forceKey: true, preventKey: true }), false);
  assert.equal(P.shouldCapture(item, { forceKey: true, enabled: false }), false);
  assert.equal(
    P.shouldCapture({ url: "https://example.com/a.zip" }, { forceKey: true, excludedHosts: ["example.com"] }),
    false
  );
});
