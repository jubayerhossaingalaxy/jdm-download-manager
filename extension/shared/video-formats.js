/*
 * JDM video format discovery — own clean-room code.
 *
 * Parses data the page itself publishes (YouTube player response JSON
 * embedded in the watch page, HLS master playlists, DASH MPDs) into a
 * normalised format list: resolution, size, bitrate, audio/video.
 * No site code or assets are copied; only the public data shapes are
 * read. Formats whose URL is protected by a signature cipher are
 * listed with `protected: true` and no URL — JDM does not decipher
 * or bypass site protection.
 */
(function (global) {
  "use strict";

  var MAX_FORMATS = 80;

  function num(v) {
    var n = typeof v === "string" ? Number(v) : v;
    return typeof n === "number" && isFinite(n) && n > 0 ? n : 0;
  }

  function isHttpUrl(url) {
    return typeof url === "string" && /^https?:\/\/[^/?#\s]+/i.test(url) && url.length <= 8192;
  }

  function containerOf(mime) {
    var m = String(mime || "").toLowerCase();
    if (m.indexOf("mp4") !== -1) return "mp4";
    if (m.indexOf("webm") !== -1) return "webm";
    if (m.indexOf("mpegurl") !== -1 || m.indexOf("m3u8") !== -1) return "ts";
    if (m.indexOf("mp2t") !== -1) return "ts";
    if (m.indexOf("ogg") !== -1) return "ogg";
    if (m.indexOf("aac") !== -1) return "aac";
    if (m.indexOf("mpeg") !== -1) return "mp3";
    return "";
  }

  function codecsOf(mime) {
    var m = /codecs="([^"]+)"/i.exec(String(mime || ""));
    return m ? m[1] : "";
  }

  function humanSize(bytes) {
    if (!bytes) return "size unknown";
    var units = ["B", "KB", "MB", "GB"];
    var v = bytes;
    var i = 0;
    while (v >= 1024 && i < units.length - 1) {
      v /= 1024;
      i += 1;
    }
    return (i === 0 ? String(bytes) : v.toFixed(v >= 100 ? 0 : 1)) + " " + units[i];
  }

  function formatLabel(f) {
    var parts = [];
    if (f.height) parts.push(f.height + "p");
    if (f.width && f.height) parts.push(f.width + "x" + f.height);
    if (f.fps && f.fps > 30) parts.push(f.fps + "fps");
    if (f.container) parts.push(f.container.toUpperCase());
    parts.push(humanSize(f.size));
    if (f.bitrate) parts.push((f.bitrate / 1000000).toFixed(1) + " Mbps");
    parts.push(f.hasVideo && f.hasAudio ? "video+audio" : f.hasVideo ? "video only" : "audio only");
    if (f.kind && f.kind !== "direct") parts.push(f.kind.toUpperCase());
    if (f.protected) parts.push("protected");
    return parts.join(" - ");
  }

  function finish(formats) {
    var seen = {};
    var out = [];
    formats.forEach(function (f) {
      if (!f || (!f.url && !f.protected)) return;
      var key = [f.itag || "", f.url || "", f.height || 0, f.bitrate || 0, f.kind].join("|");
      if (seen[key]) return;
      seen[key] = true;
      f.label = formatLabel(f);
      out.push(f);
    });
    function rank(f) {
      return f.hasVideo && f.hasAudio ? 0 : f.hasVideo ? 1 : 2;
    }
    out.sort(function (a, b) {
      return (
        rank(a) - rank(b) ||
        (b.height || 0) - (a.height || 0) ||
        (b.bitrate || 0) - (a.bitrate || 0)
      );
    });
    return out.slice(0, MAX_FORMATS);
  }

  /* Extract a balanced {...} JSON object starting at index `start`. */
  function balancedJson(text, start) {
    var depth = 0;
    var inStr = false;
    var esc = false;
    for (var i = start; i < text.length; i += 1) {
      var c = text[i];
      if (inStr) {
        if (esc) esc = false;
        else if (c === "\\") esc = true;
        else if (c === '"') inStr = false;
      } else if (c === '"') inStr = true;
      else if (c === "{") depth += 1;
      else if (c === "}") {
        depth -= 1;
        if (depth === 0) return text.slice(start, i + 1);
      }
    }
    return "";
  }

  /* Find the player response object embedded in a watch page. */
  function extractPlayerResponse(html) {
    if (typeof html !== "string") return null;
    var markers = ["ytInitialPlayerResponse", '"playerResponse"'];
    for (var k = 0; k < markers.length; k += 1) {
      var at = html.indexOf(markers[k]);
      while (at !== -1) {
        var brace = html.indexOf("{", at + markers[k].length);
        if (brace === -1) break;
        // Only accept an object that actually carries streamingData
        // or videoDetails nearby (skips config stubs).
        var json = balancedJson(html, brace);
        if (json && (json.indexOf("streamingData") !== -1 || json.indexOf("videoDetails") !== -1)) {
          try {
            return JSON.parse(json);
          } catch (e) {
            /* keep searching */
          }
        }
        at = html.indexOf(markers[k], at + markers[k].length);
      }
    }
    return null;
  }

  function normalisePlayerFormat(raw, durationMs) {
    if (!raw || typeof raw !== "object") return null;
    var mime = String(raw.mimeType || "");
    var hasVideo = mime.indexOf("video/") === 0 || num(raw.width) > 0;
    var hasAudio =
      mime.indexOf("audio/") === 0 || !!raw.audioQuality || num(raw.audioSampleRate) > 0;
    // Progressive formats carry both tracks but may omit audio fields.
    if (hasVideo && raw.audioQuality === undefined && raw.qualityLabel && !raw.width) {
      hasAudio = true;
    }
    var size = num(raw.contentLength);
    var bitrate = num(raw.bitrate) || num(raw.averageBitrate);
    if (!size && bitrate && durationMs) size = Math.round((bitrate * durationMs) / 8000);
    var url = isHttpUrl(raw.url) ? raw.url : "";
    return {
      itag: num(raw.itag),
      kind: "direct",
      url: url,
      protected: !url && !!(raw.signatureCipher || raw.cipher),
      mime: mime.slice(0, 128),
      container: containerOf(mime),
      codecs: codecsOf(mime).slice(0, 64),
      width: num(raw.width),
      height: num(raw.height),
      fps: num(raw.fps),
      bitrate: bitrate,
      size: size,
      hasVideo: !!hasVideo,
      hasAudio: !!hasAudio,
      qualityLabel: String(raw.qualityLabel || "").slice(0, 32),
    };
  }

  /* Player response -> { title, videoId, durationMs, formats[] }.
   * HLS/DASH manifest URLs become selectable manifest formats too. */
  function parsePlayerResponse(player) {
    if (!player || typeof player !== "object") return null;
    var details = player.videoDetails || {};
    var streaming = player.streamingData || {};
    var durationMs = num(details.lengthSeconds) * 1000;
    var formats = [];
    (streaming.formats || []).forEach(function (raw) {
      var f = normalisePlayerFormat(raw, durationMs);
      if (f) {
        // Progressive formats are audio+video by definition.
        if (f.hasVideo) f.hasAudio = true;
        formats.push(f);
      }
    });
    (streaming.adaptiveFormats || []).forEach(function (raw) {
      var f = normalisePlayerFormat(raw, durationMs);
      if (f) formats.push(f);
    });
    if (isHttpUrl(streaming.hlsManifestUrl)) {
      formats.push({
        itag: 0, kind: "hls", url: streaming.hlsManifestUrl, protected: false,
        mime: "application/x-mpegURL", container: "ts", codecs: "",
        width: 0, height: 0, fps: 0, bitrate: 0, size: 0,
        hasVideo: true, hasAudio: true, qualityLabel: "HLS",
      });
    }
    if (isHttpUrl(streaming.dashManifestUrl)) {
      formats.push({
        itag: 0, kind: "dash", url: streaming.dashManifestUrl, protected: false,
        mime: "application/dash+xml", container: "mp4", codecs: "",
        width: 0, height: 0, fps: 0, bitrate: 0, size: 0,
        hasVideo: true, hasAudio: true, qualityLabel: "DASH",
      });
    }
    return {
      title: String(details.title || "").slice(0, 256),
      videoId: String(details.videoId || "").slice(0, 32),
      durationMs: durationMs,
      formats: finish(formats),
    };
  }

  function resolveUrl(base, rel) {
    try {
      return new URL(rel, base).href;
    } catch (e) {
      return "";
    }
  }

  /* HLS master playlist -> variant formats (media playlists return
   * one format pointing at the playlist itself). */
  function parseHlsMaster(text, baseUrl) {
    if (typeof text !== "string" || text.indexOf("#EXTM3U") === -1) return [];
    var lines = text.split(/\r?\n/);
    var formats = [];
    for (var i = 0; i < lines.length; i += 1) {
      var line = lines[i].trim();
      if (line.indexOf("#EXT-X-STREAM-INF:") !== 0) continue;
      var attrs = line.slice("#EXT-X-STREAM-INF:".length);
      var bw = /BANDWIDTH=(\d+)/.exec(attrs);
      var res = /RESOLUTION=(\d+)x(\d+)/.exec(attrs);
      var codecs = /CODECS="([^"]+)"/.exec(attrs);
      var uri = "";
      for (var j = i + 1; j < lines.length; j += 1) {
        var next = lines[j].trim();
        if (next && next[0] !== "#") {
          uri = next;
          break;
        }
      }
      var url = uri ? resolveUrl(baseUrl, uri) : "";
      if (!isHttpUrl(url)) continue;
      formats.push({
        itag: 0, kind: "hls", url: url, protected: false,
        mime: "application/x-mpegURL", container: "ts",
        codecs: codecs ? codecs[1].slice(0, 64) : "",
        width: res ? Number(res[1]) : 0,
        height: res ? Number(res[2]) : 0,
        fps: 0, bitrate: bw ? Number(bw[1]) : 0, size: 0,
        hasVideo: true, hasAudio: true, qualityLabel: "",
      });
    }
    if (!formats.length && isHttpUrl(baseUrl)) {
      formats.push({
        itag: 0, kind: "hls", url: baseUrl, protected: false,
        mime: "application/x-mpegURL", container: "ts", codecs: "",
        width: 0, height: 0, fps: 0, bitrate: 0, size: 0,
        hasVideo: true, hasAudio: true, qualityLabel: "",
      });
    }
    return finish(formats);
  }

  function attr(tag, name) {
    var m = new RegExp('(?<![\\w-])' + name + '="([^"]*)"').exec(tag);
    return m ? m[1] : "";
  }

  /* DASH MPD -> one format per Representation. The download URL is
   * the manifest itself; the app caps the engine at this
   * representation's bandwidth so the chosen quality is honoured. */
  function parseDashManifest(xml, baseUrl) {
    if (typeof xml !== "string" || xml.indexOf("<MPD") === -1) return [];
    var formats = [];
    var setRe = /<AdaptationSet\b([^>]*)>([\s\S]*?)<\/AdaptationSet>/g;
    var set;
    while ((set = setRe.exec(xml)) !== null) {
      var setMime = attr(set[1], "mimeType");
      var repRe = /<Representation\b([^>]*?)(?:\/>|>([\s\S]*?)<\/Representation>)/g;
      var rep;
      while ((rep = repRe.exec(set[2])) !== null) {
        var mime = attr(rep[1], "mimeType") || setMime;
        var hasVideo = mime.indexOf("video/") === 0 || num(attr(rep[1], "width")) > 0;
        formats.push({
          itag: 0, kind: "dash", url: baseUrl, protected: false,
          mime: mime.slice(0, 128), container: containerOf(mime) || "mp4",
          codecs: attr(rep[1], "codecs").slice(0, 64),
          width: num(attr(rep[1], "width")),
          height: num(attr(rep[1], "height")),
          fps: num(attr(rep[1], "frameRate")),
          bitrate: num(attr(rep[1], "bandwidth")),
          size: 0,
          hasVideo: !!hasVideo,
          hasAudio: mime.indexOf("audio/") === 0,
          qualityLabel: "",
        });
      }
    }
    return finish(formats.filter(function (f) { return isHttpUrl(f.url); }));
  }

  function isYouTubePage(url) {
    try {
      var u = new URL(url);
      return /(^|\.)youtube\.com$/.test(u.hostname) || u.hostname === "youtu.be";
    } catch (e) {
      return false;
    }
  }

  var api = {
    MAX_FORMATS: MAX_FORMATS,
    humanSize: humanSize,
    formatLabel: formatLabel,
    extractPlayerResponse: extractPlayerResponse,
    parsePlayerResponse: parsePlayerResponse,
    parseHlsMaster: parseHlsMaster,
    parseDashManifest: parseDashManifest,
    isYouTubePage: isYouTubePage,
  };
  global.JDMVideoFormats = api;
  if (typeof module !== "undefined" && module.exports) module.exports = api;
})(typeof globalThis !== "undefined" ? globalThis : this);
