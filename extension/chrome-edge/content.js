/*
 * JDM content script: IDM-style video download panel overlay.
 * Own clean-room code/assets. A small panel sits over HTML5 videos;
 * clicking it discovers the downloadable formats the page publishes
 * (YouTube player response, HLS master, DASH MPD, direct media) and
 * sends the format list (resolution/size/bitrate/audio-video) to the
 * JDM app, which shows the picker dialog. Cookies are never sent.
 */
"use strict";

(function () {
  var P = typeof JDMProtocol !== "undefined" ? JDMProtocol : null;
  var V = typeof JDMVideoFormats !== "undefined" ? JDMVideoFormats : null;
  if (!P) return;

  var PANEL_CLASS = "jdm-video-panel";
  var settings = { videoPanelEnabled: true };

  try {
    chrome.storage.local.get({ videoPanelEnabled: true }, function (items) {
      settings.videoPanelEnabled = !items || items.videoPanelEnabled !== false;
      if (settings.videoPanelEnabled) scan();
    });
    chrome.storage.onChanged.addListener(function (changes, area) {
      if (area === "local" && changes.videoPanelEnabled) {
        settings.videoPanelEnabled = changes.videoPanelEnabled.newValue !== false;
        if (!settings.videoPanelEnabled) removeAllPanels();
        else scan();
      }
    });
  } catch (e) {
    /* storage unavailable: panel stays enabled, capture still explicit */
  }

  function mediaUrlOf(video) {
    var src = video.currentSrc || video.src || "";
    if (P.isHttpUrl(src)) return src;
    var sources = video.querySelectorAll ? video.querySelectorAll("source[src]") : [];
    for (var i = 0; i < sources.length; i++) {
      if (P.isHttpUrl(sources[i].src)) return sources[i].src;
    }
    return "";
  }

  /* ---- format discovery ------------------------------------------- */

  function fetchText(url) {
    return fetch(url, { credentials: "same-origin" }).then(function (r) {
      if (!r.ok) throw new Error("HTTP " + r.status);
      return r.text();
    });
  }

  function collectYouTube() {
    if (!V) return Promise.resolve(null);
    return fetchText(location.href)
      .then(function (html) {
        var player = V.extractPlayerResponse(html);
        var parsed = player ? V.parsePlayerResponse(player) : null;
        return parsed && parsed.formats.length ? parsed : null;
      })
      .catch(function () {
        return null;
      });
  }

  function manifestUrls(video) {
    var urls = [];
    var direct = mediaUrlOf(video);
    if (direct) urls.push(direct);
    try {
      performance.getEntriesByType("resource").forEach(function (entry) {
        var name = entry.name || "";
        if (/\.(m3u8|mpd)(\?|$)/i.test(name) && urls.indexOf(name) === -1) urls.push(name);
      });
    } catch (e) {
      /* performance entries are best-effort */
    }
    return urls.slice(0, 6);
  }

  function collectGeneric(video) {
    var formats = [];
    var jobs = manifestUrls(video).map(function (url) {
      if (/\.m3u8(\?|$)/i.test(url) && V) {
        return fetchText(url)
          .then(function (text) {
            formats = formats.concat(V.parseHlsMaster(text, url));
          })
          .catch(function () {});
      }
      if (/\.mpd(\?|$)/i.test(url) && V) {
        return fetchText(url)
          .then(function (text) {
            formats = formats.concat(V.parseDashManifest(text, url));
          })
          .catch(function () {});
      }
      formats.push({
        itag: 0,
        kind: "direct",
        url: url,
        protected: false,
        mime: "",
        container: P.extensionOf(url),
        width: video.videoWidth || 0,
        height: video.videoHeight || 0,
        fps: 0,
        bitrate: 0,
        size: 0,
        hasVideo: true,
        hasAudio: true,
        label: V
          ? V.formatLabel({
              width: video.videoWidth || 0,
              height: video.videoHeight || 0,
              container: P.extensionOf(url),
              size: 0,
              bitrate: 0,
              hasVideo: true,
              hasAudio: true,
              kind: "direct",
            })
          : "Direct video",
      });
      return Promise.resolve();
    });
    return Promise.all(jobs).then(function () {
      return { title: document.title, formats: formats };
    });
  }

  /* Discover formats for a video element (or the page's main video). */
  function collectFormats(video) {
    var target =
      video ||
      Array.prototype.slice
        .call(document.querySelectorAll("video"))
        .sort(function (a, b) {
          return b.clientWidth * b.clientHeight - a.clientWidth * a.clientHeight;
        })[0];
    if (V && V.isYouTubePage(location.href)) {
      return collectYouTube().then(function (parsed) {
        if (parsed) return parsed;
        return target ? collectGeneric(target) : { title: document.title, formats: [] };
      });
    }
    return target
      ? collectGeneric(target)
      : Promise.resolve({ title: document.title, formats: [] });
  }

  function sendVideo(video) {
    return collectFormats(video).then(function (found) {
      return new Promise(function (resolve) {
        chrome.runtime.sendMessage(
          {
            kind: "jdm-video",
            mediaUrl: (video && mediaUrlOf(video)) || undefined,
            pageUrl: location.href,
            title: (found && found.title) || document.title,
            formats: (found && found.formats) || [],
          },
          function (reply) {
            var failed = chrome.runtime.lastError || !reply || !reply.ok;
            resolve({
              ok: !failed,
              count: found && found.formats ? found.formats.length : 0,
              error: reply && reply.error,
            });
          }
        );
      });
    });
  }

  /* ---- panel overlay ------------------------------------------------ */

  function removeAllPanels() {
    document.querySelectorAll("." + PANEL_CLASS).forEach(function (el) {
      el.remove();
    });
    document.querySelectorAll("video[data-jdm-panel]").forEach(function (v) {
      delete v.dataset.jdmPanel;
    });
  }

  function attachPanel(video) {
    if (!settings.videoPanelEnabled) return;
    if (video.dataset && video.dataset.jdmPanel === "1") return;
    var rect = video.getBoundingClientRect();
    if (rect.width < 200 || rect.height < 110) return; // too small to be a player
    if (video.dataset) video.dataset.jdmPanel = "1";

    var panel = document.createElement("div");
    panel.className = PANEL_CLASS;
    panel.style.cssText = [
      "position:absolute",
      "z-index:2147483647",
      "display:flex",
      "align-items:center",
      "gap:6px",
      "padding:5px 8px",
      "border:1px solid rgba(255,255,255,.25)",
      "border-radius:4px",
      "background:rgba(32,32,32,.92)",
      "color:#fff",
      "font:600 12px/1.2 system-ui,sans-serif",
      "box-shadow:0 2px 8px rgba(0,0,0,.4)",
    ].join(";");

    var label = document.createElement("span");
    label.textContent = "JDM";
    label.style.cssText = "color:#ffb25e;font-weight:700";
    var button = document.createElement("button");
    button.type = "button";
    button.textContent = "Download this video";
    button.title = "Show resolutions and sizes in Jubayer Download Manager";
    button.style.cssText = [
      "border:0",
      "border-radius:3px",
      "padding:4px 10px",
      "background:#e86a17",
      "color:#fff",
      "font:600 12px/1.2 system-ui,sans-serif",
      "cursor:pointer",
    ].join(";");
    panel.appendChild(label);
    panel.appendChild(button);

    function position() {
      if (!video.isConnected) {
        panel.remove();
        return;
      }
      var r = video.getBoundingClientRect();
      panel.style.left = window.scrollX + r.left + 8 + "px";
      panel.style.top = window.scrollY + r.top + 8 + "px";
      panel.style.display = r.width >= 200 && r.height >= 110 ? "flex" : "none";
    }
    position();
    document.body.appendChild(panel);
    window.addEventListener("scroll", position, { passive: true });
    window.addEventListener("resize", position);
    var timer = setInterval(position, 1000);
    panel.addEventListener("DOMNodeRemoved", function () {
      clearInterval(timer);
    });

    button.addEventListener("click", function (event) {
      event.preventDefault();
      event.stopPropagation();
      button.textContent = "Finding formats...";
      button.disabled = true;
      sendVideo(video).then(function (result) {
        button.textContent = result.ok
          ? result.count
            ? "Sent " + result.count + " formats to JDM"
            : "Sent to JDM"
          : "JDM not reachable";
        setTimeout(function () {
          button.textContent = "Download this video";
          button.disabled = false;
        }, 3000);
      });
    });
  }

  function scan() {
    if (!document.body) return;
    document.querySelectorAll("video").forEach(attachPanel);
  }

  /* Context menu ("Find videos on this page") asks the content
   * script to collect formats, since only it can read the page. */
  try {
    chrome.runtime.onMessage.addListener(function (request, sender, sendResponse) {
      if (request && request.kind === "jdm-collect-video") {
        sendVideo(null).then(function (result) {
          sendResponse(result);
        });
        return true;
      }
      return false;
    });
  } catch (e) {
    /* runtime messaging unavailable */
  }

  var observer = new MutationObserver(function () {
    if (settings.videoPanelEnabled) scan();
  });
  function start() {
    scan();
    if (document.body) {
      observer.observe(document.body, { childList: true, subtree: true });
    }
    // SPA navigation (YouTube watch -> watch) swaps the player.
    window.addEventListener("yt-navigate-finish", function () {
      setTimeout(scan, 500);
    });
    setInterval(scan, 3000);
  }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", start);
  } else {
    start();
  }
})();
