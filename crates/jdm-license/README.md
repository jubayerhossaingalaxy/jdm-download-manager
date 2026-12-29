# jdm-license

JDM-এর নিজস্ব licensing — clean-room design (`docs/jdm-licensing-design.md`),
IDM-এর serial algorithm reverse করা হয়নি, হবে না।

| অংশ | কাজ |
|---|---|
| Serial | `JDM-XXXX-XXXX-XXXX-XXXX-XXXX`, Crockford base32 (I/L/O/U বাদ), 52-bit payload (version/edition/expiry/serial-no) + 48-bit HMAC-SHA256 tag, buyer email-এর সাথে bound |
| Trial | 30 দিন, HMAC-signed record, clock rollback-এ trial বাড়ে না, শেষে limited mode (2 connection, video capture/scheduler বন্ধ) |
| Crypto | নিজের SHA-256 + HMAC (FIPS 180-4 / RFC 2104), zero dependency, published test vector দিয়ে pinned |

## Secret ও keygen নীতি (গুরুত্বপূর্ণ)

- Production secret এই repo-তে **নেই**, কখনো print/commit করা হবে না।
  Owner fresh secret generate করে repo-র বাইরে রাখবেন; app crate
  integration-এর সময় secret split/obfuscated আকারে binary-তে যাবে।
- **Keygen ship করা হয় না।** Serial issuance `issuer` feature-এর পেছনে
  (default off); release app-এ শুধু verification থাকে। Issuing tool
  installer-এর বাইরে, owner-এর নিজের machine-এ চলবে।
- Test-এ থাকা secret শুধু test-এর জন্য, production-এ ব্যবহার নিষেধ।
- সৎ সীমা: HMAC offline verification-এ secret binary-র ভিতরে থাকতেই হয়,
  তাই দৃঢ় attacker শেষ পর্যন্ত বের করতে পারে। লক্ষ্য জাল করা কঠিন করা,
  100% অসম্ভব করা নয় (design doc-এর অবস্থানই এটা)।

## Integration note (parent)

Root `Cargo.toml`-এ member যোগ করে এই crate-এর `Cargo.toml` থেকে খালি
`[workspace]` table সরাতে হবে। Version তখন `version.workspace = true` করা যায়।
