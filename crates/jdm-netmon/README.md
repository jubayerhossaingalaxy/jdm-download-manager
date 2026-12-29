# jdm-netmon

WinDivert দিয়ে network observation — browser-এর বাইরের download hint ধরার জন্য।

| অংশ | কাজ |
|---|---|
| FFI | `WinDivert.dll` runtime-এ dynamic load (build-time link নয়), documented API: Open/Recv/Send/Close |
| Mode | `SNIFF + RECV_ONLY` — packet-এর copy দেখে, traffic কখনো আটকায় না, crash হলেও net ভাঙে না |
| Filter | নিজের builder, শুধু সংখ্যা/keyword — injection surface নেই; default outbound TCP 80/443, loopback বাদ |
| Parser | IPv4/IPv6 + TCP/UDP header, HTTP request line + Host, TLS ClientHello SNI — pure code, Linux-এ test হয় |
| Fallback | DLL/driver না থাকলে `DriverUnavailable` honest error; extension + clipboard capture চলতে থাকে |

## সৎ সীমা (Not verified)

- আসল driver আচরণ Windows-এ যাচাই হয়নি — owner-এর Windows test / windows CI লাগবে।
- `WinDivertOpen`-এ admin অধিকার লাগে, app normal user হিসেবে চলে। তাই
  elevated helper/service কীভাবে হবে সেটা parent/installer-এর সিদ্ধান্ত;
  এই crate error সৎভাবে জানায়, কাজের ভান করে না।
- Driver install/uninstall installer-এর কাজ (signed WinDivert driver,
  নিজের kernel driver নয়)। এই crate driver file ship করে না।
- `WINDIVERT_ADDRESS` bit layout documented অনুযায়ী; Windows-এ মিলিয়ে দেখতে হবে।
