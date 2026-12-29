/*
 * JDM content script: small "Download with JDM" panel over HTML5 videos
 * (window inventory: Video Download Panel). Own styling, no page assets
 * copied. Only the page URL + media URL + title are sent — never cookies
 * or page content.
 */
"use strict";

(function () {
  var P = typeof JDMProtocol !== "undefined" ? JDMProtocol : null;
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

  function removeAllPanels() {
    document.querySelectorAll("." + PANEL_CLASS).forEach(function (el) {
      el.remove();
    });
  }

  function attachPanel(video) {
    if (!settings.videoPanelEnabled) return;
    if (video.dataset && video.dataset.jdmPanel === "1") return;
    var rect = video.getBoundingClientRect();
    if (rect.width < 160 || rect.height < 90) return; // too small to be a player
    if (video.dataset) video.dataset.jdmPanel = "1";

    var panel = document.createElement("button");
    panel.type = "button";
    panel.className = PANEL_CLASS;
    panel.textContent = "Download with JDM";
    panel.title = "Send this video to Jubayer Download Manager";
    panel.style.cssText = [
      "position:absolute",
      "z-index:2147483647",
      "padding:6px 10px",
      "border:0",
      "border-radius:6px",
      "background:#e86a17",
      "color:#fff",
      "font:600 12px/1.2 system-ui,sans-serif",
      "cursor:pointer",
      "box-shadow:0 2px 8px rgba(0,0,0,.35)",
      "opacity:.92",
    ].join(";");

    function position() {
      var r = video.getBoundingClientRect();
      panel.style.left = window.scrollX + r.left + 8 + "px";
      panel.style.top = window.scrollY + r.top + 8 + "px";
      panel.style.display = r.width >= 160 && r.height >= 90 ? "" : "none";
    }
    position();
    document.body.appendChild(panel);
    window.addEventListener("scroll", position, { passive: true });
    window.addEventListener("resize", position);

    panel.addEventListener("click", function (event) {
      event.preventDefault();
      event.stopPropagation();
      panel.textContent = "Sending…";
      panel.disabled = true;
      chrome.runtime.sendMessage(
        {
          kind: "jdm-video",
          mediaUrl: mediaUrlOf(video) || undefined,
          pageUrl: location.href,
          title: document.title,
        },
        function (reply) {
          var failed = chrome.runtime.lastError || !reply || !reply.ok;
          panel.textContent = failed ? "JDM not reachable" : "Sent to JDM";
          setTimeout(function () {
            panel.textContent = "Download with JDM";
            panel.disabled = false;
          }, 2500);
        }
      );
    });
  }

  function scan() {
    document.querySelectorAll("video").forEach(attachPanel);
  }

  var observer = new MutationObserver(function () {
    if (settings.videoPanelEnabled) scan();
  });
  function start() {
    scan();
    if (document.body) {
      observer.observe(document.body, { childList: true, subtree: true });
    }
  }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", start);
  } else {
    start();
  }
})();
