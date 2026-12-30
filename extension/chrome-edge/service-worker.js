/*
 * JDM extension background logic.
 * Chrome/Edge: MV3 service worker (protocol loaded via importScripts).
 * Firefox: MV3 event page (manifest lists shared/protocol.js first).
 * Own clean-room code; talks to crates/jdm-msghost via native messaging.
 *
 * Capture safety rule: a browser download is only cancelled after the
 * native host has acknowledged the request. If JDM is not installed or
 * not running, the browser download proceeds untouched and the badge
 * shows "!" so the user knows capture is off.
 */
"use strict";

if (typeof JDMProtocol === "undefined" && typeof importScripts === "function") {
  importScripts("shared/protocol.js");
}
var P = JDMProtocol;

var DEFAULT_SETTINGS = {
  captureEnabled: true,
  videoPanelEnabled: true,
  excludedHosts: [],
  minSizeBytes: 0,
};

function getSettings() {
  return new Promise(function (resolve) {
    chrome.storage.local.get(DEFAULT_SETTINGS, function (items) {
      resolve(Object.assign({}, DEFAULT_SETTINGS, items || {}));
    });
  });
}

function setBadge(text, title) {
  try {
    chrome.action.setBadgeText({ text: text || "" });
    if (text === "\u2715" && chrome.action.setBadgeBackgroundColor) {
      chrome.action.setBadgeBackgroundColor({ color: "#C0392B" });
    }
    if (title) chrome.action.setTitle({ title: title });
  } catch (e) {
    /* badge is cosmetic; never break capture over it */
  }
}

/* Owner behaviour: clicking the toolbar icon opens NO popup — it
 * toggles capture. Disabled shows a cross badge; clicking again
 * removes the cross and re-enables. State persists in storage. */
function applyCaptureBadge(enabled) {
  if (enabled) {
    setBadge("", "Jubayer Download Manager — capture on, click to turn off");
  } else {
    setBadge("\u2715", "Jubayer Download Manager — capture off, click to turn on");
  }
}
function refreshCaptureBadge() {
  return getSettings().then(function (settings) {
    applyCaptureBadge(settings.captureEnabled !== false);
    return settings;
  });
}
chrome.action.onClicked.addListener(function () {
  getSettings().then(function (settings) {
    var next = settings.captureEnabled === false;
    chrome.storage.local.set({ captureEnabled: next }, function () {
      applyCaptureBadge(next);
    });
  });
});

/* One short-lived native connection per message: simple, and the host
 * (jdm-msghost) spools the request even if the JDM window is closed. */
function sendToHost(message) {
  return new Promise(function (resolve, reject) {
    if (!message) {
      reject(new Error("invalid request"));
      return;
    }
    var port;
    try {
      port = chrome.runtime.connectNative(P.HOST_NAME);
    } catch (e) {
      reject(e);
      return;
    }
    var settled = false;
    var timer = setTimeout(function () {
      if (!settled) {
        settled = true;
        try { port.disconnect(); } catch (e) {}
        reject(new Error("JDM native host timed out"));
      }
    }, 5000);
    port.onMessage.addListener(function (reply) {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      try { port.disconnect(); } catch (e) {}
      if (reply && reply.ok) resolve(reply);
      else reject(new Error((reply && reply.error) || "JDM rejected the request"));
    });
    port.onDisconnect.addListener(function () {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      var err = chrome.runtime.lastError;
      reject(new Error(err ? err.message : "JDM native host disconnected"));
    });
    port.postMessage(message);
  });
}

function pingHost() {
  return sendToHost(P.makePing()).then(
    function (reply) {
      refreshCaptureBadge();
      return { connected: true, hostVersion: reply.hostVersion || "" };
    },
    function (err) {
      getSettings().then(function (settings) {
        if (settings.captureEnabled === false) applyCaptureBadge(false);
        else setBadge("!", "Jubayer Download Manager — app not reachable");
      });
      return { connected: false, error: String(err && err.message || err) };
    }
  );
}

function cookieHeader(url) {
  return new Promise(function (resolve) {
    if (!url || !chrome.cookies || !chrome.cookies.getAll) { resolve(""); return; }
    try {
      chrome.cookies.getAll({ url: url }, function (cookies) {
        if (chrome.runtime.lastError || !Array.isArray(cookies)) { resolve(""); return; }
        resolve(cookies.map(function (c) { return c.name + "=" + c.value; })
          .join("; ").slice(0, 8192));
      });
    } catch (e) { resolve(""); }
  });
}
function originOf(url) {
  try { return new URL(url).origin; } catch (e) { return ""; }
}
function browserHeaders(url, pageUrl) {
  return cookieHeader(url).then(function (cookie) {
    var headers = { userAgent: navigator.userAgent };
    if (cookie) headers.cookie = cookie;
    if (pageUrl) { headers.referer = pageUrl; headers.origin = originOf(pageUrl); }
    return headers;
  });
}
function queueDownload(fields) {
  var pageUrl = fields.pageUrl || fields.referer;
  return browserHeaders(fields.url, pageUrl).then(function (headers) {
    fields.headers = headers;
    var message = P.makeDownload(fields);
    if (!message) throw new Error("only http/https downloads can be sent to JDM");
    return sendToHost(message);
  });
}
function queueVideo(fields) {
  var formats = Array.isArray(fields.formats) ? fields.formats : [];
  return browserHeaders(fields.pageUrl, fields.pageUrl).then(function (headers) {
    fields.headers = headers;
    return Promise.all(formats.map(function (f) {
      if (!f || !f.url) return Promise.resolve(f);
      return browserHeaders(f.url, fields.pageUrl).then(function (fh) {
        return Object.assign({}, f, { headers: fh });
      });
    }));
  }).then(function (enriched) {
    fields.formats = freshMediaFor(enriched);
    var message = P.makeVideoCandidate(fields);
    if (!message) throw new Error("no downloadable video found");
    return sendToHost(message);
  });
}

/* ---- Automatic capture of browser downloads ---- */
chrome.downloads.onCreated.addListener(function (item) {
  if (!item || item.state !== "in_progress") return;
  getSettings().then(function (settings) {
    var candidate = {
      url: item.finalUrl || item.url,
      filename: item.filename || "",
      mime: item.mime || "",
      size: typeof item.fileSize === "number" && item.fileSize >= 0 ? item.fileSize : undefined,
    };
    if (!P.shouldCapture(candidate, {
      enabled: settings.captureEnabled,
      excludedHosts: settings.excludedHosts,
      minSizeBytes: settings.minSizeBytes,
    })) {
      return;
    }
    queueDownload({
      url: candidate.url,
      referer: item.referrer || undefined,
      filename: candidate.filename,
      mime: candidate.mime || undefined,
      size: candidate.size,
      userAgent: navigator.userAgent,
      explicit: false,
    }).then(
      function () {
        // Host acknowledged: now it is safe to stop the browser copy.
        chrome.downloads.cancel(item.id, function () {
          chrome.downloads.erase({ id: item.id }, function () {});
        });
        refreshCaptureBadge();
      },
      function () {
        // JDM unreachable: leave the browser download completely alone.
        setBadge("!", "Jubayer Download Manager — app not reachable, browser download kept");
      }
    );
  });
});

/* ---- Context menus (explicit user action) ---- */
function createMenus() {
  chrome.contextMenus.removeAll(function () {
    chrome.contextMenus.create({
      id: "jdm-download-link",
      title: "Download with JDM",
      contexts: ["link"],
    });
    chrome.contextMenus.create({
      id: "jdm-download-media",
      title: "Download media with JDM",
      contexts: ["video", "audio"],
    });
    chrome.contextMenus.create({
      id: "jdm-download-page-media",
      title: "Find videos on this page with JDM",
      contexts: ["page"],
    });
  });
}
chrome.runtime.onInstalled.addListener(function () {
  createMenus();
  refreshCaptureBadge();
  pingHost();
});
chrome.runtime.onStartup.addListener(function () {
  createMenus();
  refreshCaptureBadge();
  pingHost();
});

chrome.contextMenus.onClicked.addListener(function (info, tab) {
  var pageUrl = (tab && tab.url) || info.pageUrl;
  if (info.menuItemId === "jdm-download-link" && info.linkUrl) {
    queueDownload({
      url: info.linkUrl,
      referer: pageUrl,
      pageUrl: pageUrl,
      userAgent: navigator.userAgent,
      explicit: true,
    }).catch(function () { pingHost(); });
  } else if (info.menuItemId === "jdm-download-media" && info.srcUrl) {
    queueDownload({
      url: info.srcUrl,
      referer: pageUrl,
      pageUrl: pageUrl,
      userAgent: navigator.userAgent,
      explicit: true,
    }).catch(function () { pingHost(); });
  } else if (info.menuItemId === "jdm-download-page-media") {
    // Only the content script can read the page's player data, so
    // ask it to collect formats; fall back to a bare candidate.
    var fallback = function () {
      queueVideo({ pageUrl: pageUrl, title: tab && tab.title })
        .catch(function () { pingHost(); });
    };
    if (tab && tab.id && chrome.tabs && chrome.tabs.sendMessage) {
      chrome.tabs.sendMessage(tab.id, { kind: "jdm-collect-video" }, function (reply) {
        if (chrome.runtime.lastError || !reply || !reply.ok) fallback();
      });
    } else {
      fallback();
    }
  }
});

/* ---- Messages from content script ---- */
chrome.runtime.onMessage.addListener(function (request, sender, sendResponse) {
  if (!request || typeof request.kind !== "string") return false;
  var pageUrl = (sender.tab && sender.tab.url) || request.pageUrl;

  if (request.kind === "jdm-video") {
    queueVideo({
      pageUrl: pageUrl,
      mediaUrl: request.mediaUrl,
      title: request.title,
      formats: request.formats,
    }).then(
      function () { sendResponse({ ok: true }); },
      function (err) {
        pingHost();
        sendResponse({ ok: false, error: String(err && err.message || err) });
      }
    );
    return true; // async response
  }

  if (request.kind === "jdm-add-url") {
    queueDownload({
      url: request.url,
      pageUrl: pageUrl,
      userAgent: navigator.userAgent,
      explicit: true,
    }).then(
      function () { sendResponse({ ok: true }); },
      function (err) { sendResponse({ ok: false, error: String(err && err.message || err) }); }
    );
    return true;
  }

  if (request.kind === "jdm-status") {
    Promise.all([pingHost(), getSettings()]).then(function (results) {
      sendResponse({ ok: true, status: results[0], settings: results[1] });
    });
    return true;
  }

  if (request.kind === "jdm-settings") {
    var next = {};
    if (typeof request.captureEnabled === "boolean") next.captureEnabled = request.captureEnabled;
    if (typeof request.videoPanelEnabled === "boolean") {
      next.videoPanelEnabled = request.videoPanelEnabled;
    }
    chrome.storage.local.set(next, function () {
      sendResponse({ ok: true });
    });
    return true;
  }

  return false;
});

/* Observe real media requests the browser itself makes (fresh signed
 * videoplayback URLs) so format list can prefer a URL the browser
 * just used successfully over a stale player-response URL. */
var recentMedia = [];
try {
  if (chrome.webRequest && chrome.webRequest.onBeforeRequest) {
    chrome.webRequest.onBeforeRequest.addListener(function (d) {
      try {
        var u = new URL(d.url);
        if (/videoplayback/.test(u.pathname) || /\.(mp4|webm|m3u8|mpd)(\?|$)/i.test(d.url)) {
          recentMedia.push({ url: d.url, tabId: d.tabId, at: Date.now(),
            itag: u.searchParams.get("itag") || "" });
          recentMedia = recentMedia.filter(function (m) { return Date.now() - m.at < 600000; }).slice(-40);
        }
      } catch (e) {}
    }, { urls: ["https://*.googlevideo.com/*", "https://*/*.mp4*", "https://*/*.webm*"] });
  }
} catch (e) {}
function freshMediaFor(formats) {
  return formats.map(function (f) {
    if (!f || !f.itag) return f;
    var hit = null;
    recentMedia.forEach(function (m) { if (String(m.itag) === String(f.itag)) hit = m; });
    return hit ? Object.assign({}, f, { url: hit.url }) : f;
  });
}
