/*
 * JDM shared extension protocol — single source of truth for Chrome/Edge
 * (MV3 service worker), Firefox (MV3 event page), content script and popup.
 * Plain classic script on purpose: it must load via importScripts() in a
 * service worker, as a content-script file, via <script> in the popup,
 * and via require() in Node tests. No build step, no dependencies.
 *
 * Wire schema mirrors crates/jdm-msghost (both sides validate).
 * Headers: only cookie/userAgent/referer/origin for the requested
 * download are sent (signed CDNs 403 without them); never logged.
 */
(function (global) {
  "use strict";

  var PROTOCOL_VERSION = 1;
  var HOST_NAME = "com.jubayerhossain.jdm";
  var MAX_URL_LEN = 8192;

  // Capture extensions, aligned with jdm-core Category::defaults().
  var CAPTURE_EXTENSIONS = [
    // Compressed
    "zip", "rar", "7z", "gz", "xz", "bz2", "tar",
    // Documents
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "epub",
    // Music
    "mp3", "flac", "wav", "ogg", "m4a", "aac",
    // Programs
    "exe", "msi", "apk", "iso", "dmg",
    // Video
    "mp4", "mkv", "avi", "mov", "webm", "wmv",
  ];

  var VIDEO_EXTENSIONS = ["mp4", "mkv", "avi", "mov", "webm", "wmv", "m4v", "ts"];

  function isHttpUrl(url) {
    if (typeof url !== "string" || url.length === 0 || url.length > MAX_URL_LEN) return false;
    if (/[\s\u0000-\u001f\u007f]/.test(url)) return false;
    // Require a host immediately after the scheme. WHATWG URL would
    // otherwise normalise "https:///no-host" into a host, while the
    // Rust host rejects it — both sides must agree.
    if (!/^https?:\/\/[^/?#]+/i.test(url)) return false;
    try {
      var parsed = new URL(url);
      return (parsed.protocol === "http:" || parsed.protocol === "https:") && !!parsed.hostname;
    } catch (e) {
      return false;
    }
  }

  function extensionOf(nameOrUrl) {
    if (typeof nameOrUrl !== "string") return "";
    var clean = nameOrUrl.split(/[?#]/)[0];
    var lastSlash = Math.max(clean.lastIndexOf("/"), clean.lastIndexOf("\\"));
    var base = clean.slice(lastSlash + 1);
    var dot = base.lastIndexOf(".");
    if (dot <= 0 || dot === base.length - 1) return "";
    return base.slice(dot + 1).toLowerCase();
  }

  function filenameFromUrl(url) {
    if (!isHttpUrl(url)) return "";
    try {
      var parsed = new URL(url);
      var base = parsed.pathname.split("/").filter(Boolean).pop() || "";
      return sanitizeFilename(decodeURIComponent(base));
    } catch (e) {
      return "";
    }
  }

  // Strip path separators and characters Windows forbids in file names.
  function sanitizeFilename(name) {
    if (typeof name !== "string") return "";
    var clean = name
      .replace(/[\\/:*?"<>|\u0000-\u001f]/g, "_")
      .replace(/^\.+/, "")
      .trim()
      .slice(0, 200);
    return clean === "." || clean === ".." ? "" : clean;
  }

  function hostOf(url) {
    try {
      return new URL(url).hostname.toLowerCase();
    } catch (e) {
      return "";
    }
  }

  // Own exclusion syntax, shared with jdm-core state_data:
  // host, *.host, host/path/*, https://host/path/*
  function matchesExclusionPattern(url, entry) {
    if (!isHttpUrl(url)) return false;
    var raw = String(entry || "").trim().toLowerCase();
    if (!raw || /\s/.test(raw)) return false;
    var scheme = null;
    var rest = raw;
    var schemeAt = raw.indexOf("://");
    if (schemeAt !== -1) {
      scheme = raw.slice(0, schemeAt);
      if (scheme !== "http" && scheme !== "https") return false;
      rest = raw.slice(schemeAt + 3);
    }
    var slash = rest.indexOf("/");
    var patternHost = slash === -1 ? rest : rest.slice(0, slash);
    var patternPath = slash === -1 ? "" : rest.slice(slash).split(/[?#]/)[0];
    if (!patternHost) return false;
    var parsed = new URL(url);
    if (scheme && parsed.protocol !== scheme + ":") return false;
    var host = parsed.hostname.toLowerCase();
    var suffix = patternHost.replace(/^\*\./, "").replace(/^\./, "");
    if (!(host === suffix || host.endsWith("." + suffix))) return false;
    if (!patternPath || patternPath === "/*" || patternPath === "*") return true;
    if (patternPath.endsWith("*")) {
      return parsed.pathname.startsWith(patternPath.slice(0, -1));
    }
    return parsed.pathname === patternPath;
  }

  function isExcludedHost(url, excludedHosts) {
    if (!hostOf(url) || !Array.isArray(excludedHosts)) return false;
    return excludedHosts.some(function (entry) {
      return matchesExclusionPattern(url, entry);
    });
  }

  /*
   * Decide whether an automatic browser download should be captured.
   * opts: { enabled, excludedHosts, captureExtensions, minSizeBytes,
   *         forceKey, preventKey } — prevent wins over everything;
   *         force bypasses type/size but never disabled/excluded.
   * item: { url, filename, mime, size }
   * Explicit user actions (context menu/popup/panel) bypass this check.
   */
  function shouldCapture(item, opts) {
    opts = opts || {};
    if (opts.preventKey === true) return false;
    if (opts.enabled === false) return false;
    if (!item || !isHttpUrl(item.url)) return false;
    if (isExcludedHost(item.url, opts.excludedHosts)) return false;
    if (opts.forceKey === true) return true;
    var exts = Array.isArray(opts.captureExtensions) && opts.captureExtensions.length
      ? opts.captureExtensions
      : CAPTURE_EXTENSIONS;
    var ext = extensionOf(item.filename || "") || extensionOf(item.url);
    if (!ext || exts.indexOf(ext) === -1) return false;
    if (typeof opts.minSizeBytes === "number" && opts.minSizeBytes > 0 &&
        typeof item.size === "number" && item.size >= 0 && item.size < opts.minSizeBytes) {
      return false;
    }
    return true;
  }

  function isVideoUrl(url) {
    return isHttpUrl(url) && VIDEO_EXTENSIONS.indexOf(extensionOf(url)) !== -1;
  }

  var counter = 0;
  function nextId() {
    counter += 1;
    return "jdm-" + Date.now().toString(36) + "-" + counter.toString(36);
  }

  function envelope(type, payload) {
    return { v: PROTOCOL_VERSION, id: nextId(), type: type, payload: payload || {} };
  }

  function makePing() {
    return envelope("ping", {});
  }

  function makeGetStatus() {
    return envelope("get_status", {});
  }

  function sanitizeHeaders(h) {
    if (!h || typeof h !== "object") return null;
    var out = {};
    var limits = { cookie: 8192, userAgent: 1024, referer: MAX_URL_LEN, origin: 2048 };
    Object.keys(limits).forEach(function (key) {
      var v = h[key];
      if (typeof v === "string" && v && v.length <= limits[key] &&
          !/[\u0000-\u001f\u007f]/.test(v)) out[key] = v;
    });
    return Object.keys(out).length ? out : null;
  }

  // fields: url (required), referer, pageUrl, filename, userAgent, mime,
  // size, explicit, headers{cookie,userAgent,referer,origin}.
  function makeDownload(fields) {
    fields = fields || {};
    if (!isHttpUrl(fields.url)) return null;
    var payload = { url: fields.url, explicit: fields.explicit === true };
    ["referer", "pageUrl"].forEach(function (key) {
      if (isHttpUrl(fields[key])) payload[key] = fields[key];
    });
    var filename = sanitizeFilename(fields.filename || "") || filenameFromUrl(fields.url);
    if (filename) payload.filename = filename;
    if (typeof fields.userAgent === "string" && fields.userAgent.length <= 1024) {
      payload.userAgent = fields.userAgent;
    }
    if (typeof fields.mime === "string" && fields.mime.length <= 256) {
      payload.mime = fields.mime;
    }
    if (typeof fields.size === "number" && fields.size >= 0) {
      payload.size = Math.floor(fields.size);
    }
    var headers = sanitizeHeaders(fields.headers);
    if (headers) payload.headers = headers;
    return envelope("download", payload);
  }

  function cleanNum(v, max) {
    var n = typeof v === "string" ? Number(v) : v;
    if (typeof n !== "number" || !isFinite(n) || n < 0) return 0;
    return Math.min(Math.floor(n), max);
  }

  // One discovered video format (shared/video-formats.js shape).
  // Only http/https URLs survive; protected formats keep no URL.
  function sanitizeFormat(f) {
    if (!f || typeof f !== "object") return null;
    var kind = ["direct", "hls", "dash"].indexOf(f.kind) !== -1 ? f.kind : "direct";
    var url = isHttpUrl(f.url) ? f.url : "";
    var isProtected = f.protected === true && !url;
    if (!url && !isProtected) return null;
    return {
      itag: cleanNum(f.itag, 100000),
      kind: kind,
      url: url,
      protected: isProtected,
      mime: typeof f.mime === "string" ? f.mime.slice(0, 128) : "",
      container: typeof f.container === "string" ? f.container.slice(0, 16) : "",
      width: cleanNum(f.width, 16384),
      height: cleanNum(f.height, 16384),
      fps: cleanNum(f.fps, 240),
      bitrate: cleanNum(f.bitrate, 1000000000),
      size: cleanNum(f.size, 1099511627776),
      hasVideo: f.hasVideo === true,
      hasAudio: f.hasAudio === true,
      label: typeof f.label === "string" ? f.label.slice(0, 160) : "",
      headers: sanitizeHeaders(f.headers) || {},
    };
  }

  function makeVideoCandidate(fields) {
    fields = fields || {};
    if (!isHttpUrl(fields.pageUrl)) return null;
    var payload = { pageUrl: fields.pageUrl };
    if (isHttpUrl(fields.mediaUrl)) payload.mediaUrl = fields.mediaUrl;
    if (typeof fields.title === "string" && fields.title.trim()) {
      payload.title = fields.title.trim().slice(0, 512);
    }
    var headers = sanitizeHeaders(fields.headers);
    if (headers) payload.headers = headers;
    if (Array.isArray(fields.formats)) {
      var formats = fields.formats.map(sanitizeFormat).filter(Boolean).slice(0, 80);
      if (formats.length) payload.formats = formats;
    }
    return envelope("video_candidate", payload);
  }

  var api = {
    PROTOCOL_VERSION: PROTOCOL_VERSION,
    HOST_NAME: HOST_NAME,
    CAPTURE_EXTENSIONS: CAPTURE_EXTENSIONS,
    VIDEO_EXTENSIONS: VIDEO_EXTENSIONS,
    isHttpUrl: isHttpUrl,
    extensionOf: extensionOf,
    filenameFromUrl: filenameFromUrl,
    sanitizeFilename: sanitizeFilename,
    hostOf: hostOf,
    isExcludedHost: isExcludedHost,
    matchesExclusionPattern: matchesExclusionPattern,
    shouldCapture: shouldCapture,
    isVideoUrl: isVideoUrl,
    makePing: makePing,
    makeGetStatus: makeGetStatus,
    makeDownload: makeDownload,
    makeVideoCandidate: makeVideoCandidate,
    sanitizeFormat: sanitizeFormat,
    sanitizeHeaders: sanitizeHeaders,
  };

  global.JDMProtocol = api;
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api;
  }
})(typeof globalThis !== "undefined" ? globalThis : this);
