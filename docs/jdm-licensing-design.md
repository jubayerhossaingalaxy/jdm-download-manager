# 🔑 JDM নিজস্ব Licensing Design

> Clean-room: IDM-এর serial/license reverse engineering নয়, bypass নয় — JDM-এর নিজের software-এর জন্য নিজস্ব design। Design level-এর ধারণা, code নয়।

## 📊 এক নজরে

| অংশ | কাজ |
|---|---|
| Trial | নির্দিষ্ট দিন পূর্ণ সুবিধা, তারপর সীমিত mode |
| Serial key | Signed key, offline যাচাইযোগ্য |
| Offline activation | Internet ছাড়াই key যাচাই |
| Online activation | Server-এ key + machine নথি |
| Machine binding | এক key নির্দিষ্ট সংখ্যক PC-তে |
| Tamper resistance | Key জাল/বদল কঠিন করা |

## ⏳ Trial

| বিষয় | কাজ |
|---|---|
| মেয়াদ | যেমন 30 দিন পূর্ণ সুবিধা |
| শুরু গণনা | প্রথম চালুর তারিখ সংরক্ষণ |
| মেয়াদ শেষে | Download সীমিত, যেমন connection কম |
| Nag screen | মাঝে মাঝে কেনার অনুরোধ, বিরক্তিকর নয় |
| Clock rollback | তারিখ পেছালে trial বাড়বে না, যাচাই |

## 🔢 Serial Key Format

| বিষয় | কাজ |
|---|---|
| আকার | যেমন `JDM-XXXX-XXXX-XXXX-XXXX` |
| অক্ষর | বিভ্রান্তিকর অক্ষর বাদ, যেমন O/0, I/1 |
| ভেতরে তথ্য | Edition, মেয়াদ, ক্রেতা নম্বর |
| Signature | Private key দিয়ে sign, app-এ public key দিয়ে যাচাই |
| Checksum | ভুল টাইপ ধরার জন্য শেষ অংশ |

## 📴 Offline Activation

| বিষয় | কাজ |
|---|---|
| পদ্ধতি | Key-এর signature app নিজে যাচাই করে |
| Internet | লাগে না |
| সুবিধা | BDIX/offline user-এর জন্য সহজ |
| সীমা | এক key অনেক PC-তে চলতে পারে |

## 🌐 Online Activation

| বিষয় | কাজ |
|---|---|
| পদ্ধতি | Key + machine ID server-এ পাঠানো |
| Server যাচাই | Key বৈধ কিনা, কয়টা PC-তে সক্রিয় |
| ফলাফল | Signed activation token ফেরত |
| Offline grace | Server না পেলে কিছুদিন চলবে |
| Deactivate | পুরনো PC থেকে সরিয়ে নতুন PC-তে |

## 🖥️ Machine Binding

| বিষয় | কাজ |
|---|---|
| Machine ID | Hardware তথ্যের hash, ব্যক্তিগত তথ্য নয় |
| সীমা | যেমন এক key 1–3 PC |
| Hardware বদল | ছোট বদলে activation থাকবে |
| Privacy | কোন তথ্য যাচ্ছে user-কে স্পষ্ট জানানো |

## 🛡️ Tamper Resistance (Design Level)

| বিষয় | কাজ |
|---|---|
| Signed key | Signature ছাড়া key বানানো যাবে না |
| Signed token | Activation file বদলালে যাচাই ব্যর্থ |
| ছড়ানো যাচাই | এক জায়গায় নয়, কয়েক জায়গায় check |
| Obfuscation | যাচাই code সহজে খুঁজে পাওয়া কঠিন |
| সততা | 100% আটকানো যায় না, লক্ষ্য কঠিন করা |
| User অভিজ্ঞতা | বৈধ user-এর কষ্ট যেন না হয় |

## ⚖️ সিদ্ধান্তের বিষয়

| প্রশ্ন | বিকল্প |
|---|---|
| Free নাকি paid | Free + Pro edition |
| Trial মেয়াদ | 15 / 30 দিন |
| PC সীমা | 1 / 3 PC |
| Online বাধ্যতামূলক | না, offline key-ই যথেষ্ট হতে পারে |
| দাম ও payment | bKash/Nagad/card, পরে সিদ্ধান্ত |

## 🚫 যা করা হবে না

| বিষয় | কারণ |
|---|---|
| IDM serial reverse | অন্যের license ব্যবস্থা |
| License bypass | অবৈধ |
| User-এর গোপন তথ্য সংগ্রহ | Privacy |
