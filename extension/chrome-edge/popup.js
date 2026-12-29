"use strict";

var statusEl = document.getElementById("status");
var captureEl = document.getElementById("capture");
var videoPanelEl = document.getElementById("videoPanel");
var messageEl = document.getElementById("message");

function send(request) {
  return new Promise(function (resolve) {
    chrome.runtime.sendMessage(request, function (reply) {
      resolve(chrome.runtime.lastError ? { ok: false } : reply || { ok: false });
    });
  });
}

function refresh() {
  send({ kind: "jdm-status" }).then(function (reply) {
    if (reply.ok && reply.status && reply.status.connected) {
      statusEl.textContent =
        "Connected to JDM" +
        (reply.status.hostVersion ? " (host " + reply.status.hostVersion + ")" : "");
      statusEl.className = "status ok";
    } else {
      statusEl.textContent = "JDM not reachable. Open JDM once to register the browser host, then reopen this popup.";
      statusEl.className = "status bad";
    }
    if (reply.settings) {
      captureEl.checked = reply.settings.captureEnabled !== false;
      videoPanelEl.checked = reply.settings.videoPanelEnabled !== false;
    }
  });
}

captureEl.addEventListener("change", function () {
  send({ kind: "jdm-settings", captureEnabled: captureEl.checked });
});
videoPanelEl.addEventListener("change", function () {
  send({ kind: "jdm-settings", videoPanelEnabled: videoPanelEl.checked });
});

document.getElementById("addForm").addEventListener("submit", function (event) {
  event.preventDefault();
  var url = document.getElementById("url").value.trim();
  if (typeof JDMProtocol !== "undefined" && !JDMProtocol.isHttpUrl(url)) {
    messageEl.textContent = "Only http/https URLs can be added.";
    return;
  }
  messageEl.textContent = "Sending…";
  send({ kind: "jdm-add-url", url: url }).then(function (reply) {
    messageEl.textContent = reply.ok
      ? "Sent to JDM."
      : "Could not reach JDM: " + (reply.error || "unknown error");
    if (reply.ok) document.getElementById("url").value = "";
    refresh();
  });
});

refresh();
