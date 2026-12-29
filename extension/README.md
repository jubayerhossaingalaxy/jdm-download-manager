# JDM Browser Extension

Chrome/Edge (MV3 service worker) + Firefox (MV3 event page), একই shared code।
Native host: `crates/jdm-msghost` (`com.jubayerhossain.jdm`)।

| ফাইল | কাজ |
|---|---|
| `shared/protocol.js` | একটাই protocol source: capture সিদ্ধান্ত, URL/filename যাচাই, message তৈরি। Cookie কখনো পাঠায় না |
| `chrome-edge/manifest.json` | Chrome/Edge MV3 manifest |
| `chrome-edge/service-worker.js` | Background: download capture, context menu, native host যোগাযোগ |
| `chrome-edge/content.js` | Video-র উপর "Download with JDM" panel |
| `chrome-edge/popup.html/.js/.css` | Popup: connection status, capture/video toggle, URL যোগ |
| `firefox/manifest.json` | Firefox MV3 manifest (background scripts, gecko id) |
| `native-host/*.json` | Native host manifest template — installer আসল path + extension id বসিয়ে registry-তে লিখবে |
| `package.mjs` | `dist/chrome-edge/` ও `dist/firefox/` loadable folder বানায় |
| `tests/protocol.test.mjs` | Node test (`node --test extension/tests/protocol.test.mjs`) |
| `icons/icon256.png` | JDM-এর নিজের icon (repo `resources/` থেকে) |

## Capture নিয়ম (নিরাপত্তা)

Browser download শুধু তখনই cancel হয় যখন native host request গ্রহণ করেছে।
JDM install/run না থাকলে browser download একদম ছোঁয়া হয় না, badge-এ `!` দেখায়।
Context menu / popup / video panel হলো explicit user action।

## Build ও test

```sh
node --test extension/tests/protocol.test.mjs
node extension/package.mjs   # তারপর dist/chrome-edge বা dist/firefox unpacked load
```

## সৎ সীমা (Not verified)

আসল Chrome/Edge/Firefox-এ load করে capture/video panel যাচাই হয়নি —
owner-এর Windows test লাগবে। Store submission-এর আগে icon-এর ছোট
size (16/32/48/128) বানাতে হবে; এখন শুধু 256 আছে।
Chrome Web Store extension id পেলে `native-host` template-এর
`__JDM_EXTENSION_ID__` বদলাতে হবে এবং `JDM_ALLOWED_ORIGINS` set করা যাবে।
