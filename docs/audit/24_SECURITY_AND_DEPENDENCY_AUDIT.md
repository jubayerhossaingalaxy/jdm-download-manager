# 24 — Security and Dependency Audit

Authorised scope: the owner's own repository, static review only. Tools: `cargo metadata`, `cargo tree -e features --offline` (ran). `cargo audit` / `cargo deny`: **not installed → NOT RUN**.

| ID | Finding | Severity / status | Evidence |
|---|---|---|---|
| SEC-01 | Request-line injection: no CR/LF (control-char) rejection between the URL and the HTTP/1.1 request line / `Host` / `CONNECT` line; only the extension path filters control characters | P2 CONFIRMED (code) · exploitability POTENTIAL | `jdm-engine/src/lib.rs:1262–1265, 955–957, 202–226`; filter only in `jdm-msghost/src/lib.rs:102` |
| SEC-02 | Resume integrity: no `If-Range`, no ETag/Last-Modified, no `Content-Range` validation on 206 → a changed same-size remote file yields a silently corrupt "Complete" file | P2 CONFIRMED | `jdm-engine/src/lib.rs:1783–1795` |
| SEC-03 | HTTP/1.1 response head read without size limit (CONNECT reader caps at 64 KiB) → memory exhaustion by a malicious server | P2 CONFIRMED | `jdm-engine/src/lib.rs:1378` vs `910` |
| SEC-04 | Update manifest has no signature; trust = `https://` prefix + SHA-256 from the same manifest; no Authenticode check, no rollback | P2 CONFIRMED | `jdm-update/src/lib.rs:250, 324–338` |
| SEC-05 | Registration accepts any `XXXX-XXXX-XXXX-XXXX` string; the licence crate's format is `JDM-` + five groups; `verify_serial` has no caller; no secret exists in the repo (correct) | P2 CONFIRMED | `jdm-ui/src/settings.rs:589–595`, `jdm-license/src/lib.rs:16` |
| SEC-06 | `WinDivert.dll` loaded by bare name without a signature check (DLL planting next to a portable exe) | P3 CONFIRMED | `jdm-netmon/src/lib.rs:238–239` |
| SEC-07 | WinDivert needs administrator rights; the app runs unelevated and has no elevated helper → the monitor cannot work even when wired | P2 CONFIRMED (design gap) | `jdm-netmon/src/lib.rs:17–20`, installer runs app as user |
| SEC-08 | Only Mozilla roots trusted; enterprise TLS-inspection roots rejected (availability, not a vulnerability) | P4 | `jdm-engine/src/lib.rs:368` |
| SEC-09 | Device names `COM¹.txt`, `CONIN$.txt` pass file-name sanitising | P4 CONFIRMED (repro) | `jdm-core/src/lib.rs:439–489` |
| SEC-10 | `Content-Disposition` rename updates only the DB row; `dest` keeps the URL name → "Open file" may point to a missing name | P3 CONFIRMED | `win.rs:2844` vs `2917` |
| SEC-11 | Resume segment table not validated for overlap/gaps/range | P3 CONFIRMED | engine resume path |
| SEC-12 | User-Agent hard-coded `JDM/0.2`; `ui.user_agent` setting unenforced | P4 | `jdm-engine/src/lib.rs:1219` |
| SEC-13 | HLS key URI not checked against https→http downgrade | P4 | `media.rs:203` |
| OK | TLS: rustls 0.23 (ring) + webpki-roots, no `dangerous` verifier; `file://`/custom schemes rejected at every redirect hop; credentials bound to origin; HTTP/2 caps (1 MiB frames, 256 KiB header block) | VERIFIED | engine |
| OK | Native host: 4 MiB inbound cap before allocation, JSON depth 32, bounds-checked indices, URL scheme/control-char checks, `allowed_origins` in the manifest | VERIFIED | `jdm-msghost/src/lib.rs:243–249, 433–454` |
| OK | Secrets: serial stored only as a fingerprint; passwords in memory only; nothing logs URLs/cookies/IPs (no logging framework at all — also no diagnostics) | VERIFIED | `dialogs.rs:2035`, `win.rs:614` |
| P4 | Name and email stored in plaintext settings | CONFIRMED | `dialogs.rs:2030–2032` |

## Dependencies (`Cargo.lock`)

| Crate | Direct dependencies |
|---|---|
| jdm-engine | rustls 0.23.49 · webpki-roots 1.0.12 (dev: rcgen 0.14.12) |
| jdm-store | rusqlite 0.32.1 (bundled SQLite) |
| jdm-ui | windows 0.58.0 |
| jdm-update | jdm-license |
| others | none |

- Third-party surface is small (4 crates + their transitive deps; 103 unique packages in the lockfile).
- Unused by the app: `jdm-update`, `jdm-license`, `jdm-netmon` (no consumer).
- Duplicates: `getrandom` 0.2/0.4, `syn` — benign.
- Licence field present on all 9 crates (`LicenseRef-Proprietary`).
- Advisories: NOT RUN (tools absent). Recommendation: add `cargo audit` to CI (`docs/ci/ci.yml`).
- Supply chain: no `rust-version` pin; `Cargo.lock` committed ✅; no SBOM generated.
