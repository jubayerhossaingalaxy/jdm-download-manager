# MDM Agent File Study — AI কীভাবে ব্যবহার করে, JDM-এর শিক্ষা

> Mister Download Manager (MDM) repo-র `AGENTS.md`, `CLAUDE.md`, `CONVENTIONS.md`, `DESIGN.md` ওয়েব থেকে পড়ে নিজের ভাষায় সারসংক্ষেপ। কোনো code run/build করা হয়নি। উদ্দেশ্য: JDM-এ AI দিয়ে কাজ করানোর নিয়ম সাজানো।

## ১. কোন file কী কাজে

| File | কাজ | AI কীভাবে ব্যবহার করে |
|---|---|---|
| `CLAUDE.md` | মূল agent guide | Session শুরুতেই পড়ে: project কী, আগে README + ARCHITECTURE পড়ো, ৭টা কঠিন নিয়ম, build/test command |
| `AGENTS.md` | সব AI tool-এর জন্য নিয়ম | Codex/Copilot/Cursor/Gemini/Claude সবাই পড়ে; PR-এর শর্ত, screenshot, Verified/Not verified |
| `CONVENTIONS.md` | Aider-এর conventions file | `.aider.conf.yml`-এ `read: [AGENTS.md, CONVENTIONS.md]` — প্রতি session-এ read-only context |
| `DESIGN.md` | Website design system | রঙ/font/spacing token + নাম-দেওয়া নিয়ম; website build script token পড়ে CSS বানায় |
| `.cursor/rules`, `.claude`, আরও অনেক tool folder | প্রতিটা AI tool-এর নিজের format | একটা মূল file থেকে script (`ai_rules.py`) দিয়ে generate করা — হাতে আলাদা করে লেখা নয় |

## ২. CLAUDE.md-এর মূল নিয়ম (নিজের ভাষায়)

| # | নিয়ম | মানে |
|---|---|---|
| 1 | Clean room | IDM-এর code/icon/text নেওয়া যাবে না, decompile/patch/license bypass নিষেধ; আচরণ শেখা শুধু public doc, screenshot, licensed copy-র black-box ব্যবহার থেকে |
| 2 | সব লেখা i18n দিয়ে | User-দেখা প্রতিটা text translation system-এ; নতুন text যোগ করলে extract script চালাতে হয় |
| 3 | Platform আলাদা file-এ | Windows call শুধু `win32.rs`-এ, বাকি সব safe portable Rust; feature সব system-এ চলবে, না পারলে কারণ লিখতে হবে |
| 4 | Root cause ঠিক করো | Producer-consumer data মিলিয়ে রাখো, প্রতিটা বদলের পর পুরো system যাচাই; PR-এ `Verified:` আর `Not verified:` লিখতেই হবে |
| 5 | Roadmap/changelog আলাদা file-এ | প্রতি PR নিজের `roadmap/<branch>.md` আর `changes/<branch>.md` আনে — একই file-এ দুই PR ধাক্কা খায় না |
| 6 | Screenshot বাধ্যতামূলক | এক pixel বদলালেও before/after screenshot: সব window/state, light+dark, লম্বা ভাষা (de), RTL (ar); না হলে merge নয় |
| 7 | AI Rulebook | কাজ অনুযায়ী role (feature-builder, bug-fixer, translator…) মেনে চলো, PR-এ কোন role লিখো; Rulebook সবসময় source থেকে fresh পড়ো, পুরনো copy নয় |

আর Commands অংশে build/test/clippy/fmt, extension test, installer build, website build — সব command এক জায়গায়, যাতে AI অনুমান না করে।

## ৩. AGENTS.md-এর জোরের জায়গা

| বিষয় | নিয়ম |
|---|---|
| আগে পড়ো | `CONTRIBUTING.md` পুরোটা, তারপর কাজ |
| Screenshot | Visible বদলে before/after ছাড়া PR merge হবে না — "ছোট বদল" অজুহাত চলবে না |
| Issue আগে | নতুন feature-এর design issue-তে ঠিক করে তারপর code |
| প্রমাণ | আসলে চালিয়ে দেখো, `Verified:` / `Not verified:` সৎভাবে লিখো |
| Rulebook ফেরত দাও | নতুন ফাঁদ/ভালো নিয়ম পেলে Rulebook-এ PR করো — ভুল থেকে নিয়ম বাড়ে |
| Bot check | PR description CI-র মতো আগেই নিজে check করো (`pr_body.py`) |

## ৪. DESIGN.md কীভাবে কাজ করে

| অংশ | কাজ |
|---|---|
| উপরে token (YAML) | রঙ, font, spacing, corner, component-এর exact মান |
| নিচে নাম-দেওয়া নিয়ম | যেমন সবুজ শুধু Download আর delivered-এ; সংখ্যা সবসময় tabular; depth মানে কাগজ বোর্ডের উপর |
| Build script পড়ে | `tools/website/build.py` token থেকে CSS generate করে — design আর code আলাদা হতে পারে না |
| AI-এর জন্য | Website বদলাতে গেলে AI token + নিয়ম দুটোই মানে, নিজের মতো রঙ বানায় না |

## ৫. JDM-এর জন্য শিক্ষা

| শিক্ষা | JDM-এ কীভাবে নেব |
|---|---|
| একটা মূল নিয়ম-file, বাকিগুলো generate | JDM-এর `AGENTS.md` একটাই সত্য; অন্য tool-এর file script দিয়ে বানাব, হাতে copy নয় |
| Clean-room নিয়ম সবার উপরে | JDM-এর file-এ প্রথম নিয়ম: IDM code/asset/serial নয়, শুধু আচরণ থেকে নিজের design |
| Screenshot প্রমাণ | প্রতি UI বদলে before/after screenshot — জুবায়েরের "hoinai" সমস্যা কমবে |
| Verified / Not verified | প্রতিটা build report-এ সৎভাবে: কী test হয়েছে, কী Windows-এ বাকি |
| Command এক জায়গায় | Build/test/installer command file-এ লেখা থাকবে, AI অনুমান করবে না |
| Design token + নিয়ম | JDM-এর রঙ/spacing token এক file-এ, সাথে নাম-দেওয়া নিয়ম (overlap নয়, gap সমান) |
| Role অনুযায়ী কাজ | Feature/bug/UI — কাজের ধরন অনুযায়ী checklist |
| ভুল থেকে নিয়ম | প্রতিটা ভুলের পর নিয়ম file-এ এক লাইন যোগ — একই ভুল দুইবার নয় |
| Roadmap আলাদা file | প্রতি কাজের নিজের note file, মূল file-এ ধাক্কা নয় |

## ৬. সীমাবদ্ধতা (সৎ নোট)

| বিষয় | অবস্থা |
|---|---|
| `CLAUDE.md`, `DESIGN.md` | সরাসরি পড়া হয়েছে |
| `AGENTS.md` | মূল file-এর সারাংশ + generate করা Cursor copy থেকে পড়া |
| `CONVENTIONS.md` | সরাসরি content পাওয়া যায়নি; `.aider.conf.yml`-এর `read:` তালিকা থেকে বোঝা গেছে Aider-এর জন্য |
| Code run/build | করা হয়নি — শুধু পড়া |
