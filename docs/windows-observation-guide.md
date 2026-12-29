# 🪟 Windows Observation Guide

> তোমার Windows-এ IDM চালিয়ে আচরণ দেখা — clean-room, code copy নয়।

## Process Monitor
1. Process Monitor চালু করো, filter: Process Name = IDMan.exe
2. একটা download শুরু করো
3. দেখো: কোন file খোলে, কোথায় লেখে, registry কোথায় ছোঁয়
4. Screenshot / log আমাকে পাঠাও

## Wireshark / Fiddler
1. Download-এর সময় connection সংখ্যা দেখো
2. Range request pattern লক্ষ্য করো (HTTP হলে)
3. HTTPS-এ ভেতরের URL দেখা যাবে না — সেটাই স্বাভাবিক

## x64dbg / Frida
- Debugger/instrumentation দিয়ে license bypass করা যাবে না
- শুধু আচরণ বোঝার জন্য হলেও এখানে দরকার নেই; Process Monitor + Wireshark যথেষ্ট

## প্রযোজ্য নয়
- ILSpy/dnSpy: .NET app-এর জন্য, IDM native C/C++
- JADX/apktool: Android-এর জন্য
- Binwalk: firmware-এর জন্য
- Volatility: RAM forensics-এর জন্য
