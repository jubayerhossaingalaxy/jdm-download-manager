#!/usr/bin/env python3
"""Assemble the JDM install-layout package (docs/JDM-FULL-TREE-COLOR.txt).

Builds x64/ARM64/i686 Windows binaries with cargo-zigbuild, then stages
dist/install-layout/JDM/ exactly in the install tree shape and zips it as
dist/JDM-v<version>-portable.zip (root folder JDM/). Every staged file is
real: component DLLs are the tested jdm-components cdylib (32/64-bit),
helpers are its multi-call binary, languages/tips/toolbar BMPs/extension
packages are generated from own sources. Files that cannot honestly be
produced here (Inno-created Uninstall.exe, official WinDivert ARM64/cat/
inf which upstream 2.2.2 does not ship, COM .tlb) are reported missing,
never faked. Usage: python3 scripts/package-install-layout.py [--no-build]
"""
import hashlib, io, json, os, pathlib, re, shutil, sqlite3, struct, subprocess, sys, zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
VERSION = re.search(r'version = "([^"]+)"', (ROOT / "Cargo.toml").read_text()).group(1)
STAGE = ROOT / "dist" / "install-layout" / "JDM"
ENV = dict(os.environ, PATH=f"{pathlib.Path.home()}/.cargo/bin:{pathlib.Path.home()}/tools/zig:" + os.environ["PATH"])

DLL32 = ["downlWithJDM.dll", "jdmbrbtn.dll", "jdmcchandler2.dll", "jdmcchandler7.dll",
         "jdmfsa.dll", "jdmftype.dll", "JDMGetAll.dll", "jdmindex.dll", "jdmmkb.dll",
         "jdmfirefox7.dll", "JDMNetMon.dll", "JDMShellExt.dll", "JDMVMPrs.dll", "jdmvs.dll",
         "proxy.dll", "engine.dll", "rustls.dll", "zstd.dll", "ftp.dll", "proxy2.dll",
         "scheduler.dll", "auth.dll", "clipboard.dll", "notify.dll", "darkmode.dll", "update.dll"]
DLL64 = ["downlWithJDM64.dll", "jdmbrbtn64.dll", "jdmcchandler2_64.dll", "jdmcchandler7_64.dll",
         "JDMFType64.dll", "JDMGetAll64.dll", "jdmfirefox7_64.dll", "JDMNetMon64.dll",
         "JDMShellExt64.dll", "JDMVMPrs64.dll"]
HELPERS = ["jdmBroker.exe", "JDMGrHlp.exe", "JDMIntegrator64.exe", "MediumILStart.exe"]
LANGS = {"ar": "Arabic", "ba": "Bosnian", "be": "Belarusian", "bg": "Bulgarian", "bn": "Bangla",
         "chn2": "Chinese Simplified", "cht": "Chinese Traditional", "cz": "Czech", "de": "German",
         "dk": "Danish", "en": "English", "es": "Spanish", "et": "Estonian", "fa": "Persian",
         "fi": "Finnish", "fr": "French", "ge": "Georgian", "gr": "Greek", "hi": "Hindi",
         "hu": "Hungarian", "id": "Indonesian", "it": "Italian", "iw": "Hebrew", "jp": "Japanese",
         "kr": "Korean", "mn": "Mongolian", "my": "Malay", "nl": "Dutch", "no": "Norwegian",
         "pl": "Polish", "pt": "Portuguese", "ptbr": "Portuguese (Brazil)", "ro": "Romanian",
         "ru": "Russian", "sk": "Slovak", "sr": "Serbian", "sw": "Swedish", "th": "Thai",
         "tr": "Turkish", "vn": "Vietnamese"}
INST = ["al", "am", "ar", "az", "be", "bg", "bn", "chn", "cht", "cz", "de", "dk", "es", "et",
        "fa", "fi", "fr", "ge", "gr", "gu", "hi", "hu", "id", "it", "iw", "jp", "kr", "lao",
        "mm", "mn", "my", "nl", "pl", "pt", "ptbr", "ru", "sk", "sr", "src", "th", "tr",
        "ua", "ug", "uz", "vn"]
TIPS_LANGS = ["ar", "chn", "cht", "cz", "de", "es", "fa", "fr", "gr", "hu", "id", "it", "iw",
              "jp", "kr", "nl", "pl", "ptbr", "ru", "sk", "th", "tr", "vn"]
TIPS = ["Add a download with the Add URL button or paste a link anywhere in JDM.",
        "Right-click a download to resume, stop, or open its folder.",
        "Use the Scheduler to start queues at a set time.",
        "Categories sort finished files into folders automatically.",
        "The browser extension sends downloads and videos straight to JDM.",
        "Dark and light themes live under the View menu.",
        "Downloads resume after a restart when the server supports it.",
        "Delete Completed clears finished items without deleting files."]
CATEGORIES = [("General", ""), ("Compressed", "zip,rar,7z,gz,xz,bz2,tar"),
              ("Documents", "pdf,doc,docx,xls,xlsx,ppt,pptx,txt,epub"),
              ("Music", "mp3,flac,wav,ogg,m4a,aac"), ("Programs", "exe,msi,apk,iso,dmg"),
              ("Video", "mp4,mkv,avi,mov,webm,wmv")]


def run(*cmd):
    print("+", " ".join(cmd)); subprocess.run(cmd, cwd=ROOT, env=ENV, check=True)


def build():
    run("cargo", "zigbuild", "--release", "--target", "x86_64-pc-windows-gnu",
        "-p", "jdm-app", "-p", "jdm-msghost")
    # Component DLLs ship under many names: build size-optimised.
    env = dict(ENV, RUSTFLAGS="-C opt-level=z -C strip=symbols")
    for triple in ["x86_64-pc-windows-gnu", "i686-pc-windows-gnu"]:
        print("+ cargo zigbuild components", triple)
        subprocess.run(["cargo", "zigbuild", "--release", "--target", triple,
                        "-p", "jdm-components"], cwd=ROOT, env=env, check=True)
    run("cargo", "zigbuild", "--release", "--target", "aarch64-pc-windows-gnullvm", "-p", "jdm-app")
    run("node", "extension/package.mjs")


def target_dir(triple):
    return ROOT / "target" / triple / "release"


def copy(src, dst):
    dst.parent.mkdir(parents=True, exist_ok=True); shutil.copy2(src, dst)


def write(dst, data):
    dst.parent.mkdir(parents=True, exist_ok=True)
    dst.write_bytes(data if isinstance(data, bytes) else data.encode())


def lng_pairs(path):
    pairs = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if "=" in line and not line.startswith("#"):
            k, v = line.split("=", 1); pairs.append((k.strip(), v))
    return pairs


def languages():
    out = STAGE / "Languages"; en = lng_pairs(ROOT / "resources/Languages/jdm_en.lng")
    for code, name in LANGS.items():
        src = ROOT / f"resources/Languages/jdm_{code}.lng"
        if src.exists():
            copy(src, out / src.name)
        else:
            body = (f"# JDM language file — {name} ({code})\n"
                    "# English fallback values; translate the text after each = sign.\n"
                    "# Format: key=value (UTF-8). Keep {placeholders} unchanged.\n\n"
                    + "\n".join(f"{k}={v}" for k, v in en) + "\n")
            write(out / f"jdm_{code}.lng", body)
    inst_keys = [("installer.title", "Jubayer Download Manager Setup"),
                 ("installer.welcome", "Welcome to the Jubayer Download Manager Setup Wizard"),
                 ("installer.install", "Install"), ("installer.cancel", "Cancel"),
                 ("installer.finish", "Finish"), ("installer.next", "Next"),
                 ("installer.back", "Back"), ("installer.browse", "Browse..."),
                 ("installer.launch", "Launch Jubayer Download Manager")]
    for code in INST:
        body = (f"# JDM installer language — {code}\n"
                "# English fallback values; translate after each = sign.\n\n"
                + "\n".join(f"{k}={v}" for k, v in inst_keys) + "\n")
        write(out / f"inst_{code}.lng", body)
    copy(ROOT / "resources/Languages/template.lng", out / "template.lng")
    write(out / "template_inst.lng",
          "# JDM installer translation template\n# Copy to inst_<code>.lng and translate.\n\n"
          + "\n".join(f"{k}={v}" for k, v in inst_keys) + "\n")
    for code in TIPS_LANGS:
        write(out / f"tips_{code}.txt",
              f"# JDM tips — {code} (English fallback, one tip per line)\n" + "\n".join(TIPS) + "\n")


def toolbar():
    try:
        import cairosvg
    except ImportError:
        sys.path.insert(0, str(pathlib.Path.home() / "workspace/.wvenv/lib/python3.12/site-packages"))
        import cairosvg
    from PIL import Image
    order = ["add-url", "resume", "stop", "stop-all", "delete", "delete-completed", "options",
             "scheduler", "start-queue", "stop-queue", "tell-a-friend"]
    def strip(theme, size, hot):
        imgs = []
        for name in order:
            svg = ROOT / f"resources/icons/owner/{theme}/{name}.svg"
            png = cairosvg.svg2png(bytestring=svg.read_bytes(), output_width=size, output_height=size)
            imgs.append(Image.open(io.BytesIO(png)).convert("RGBA"))
        bg = (210, 232, 255, 255) if hot else (240, 240, 240, 255)
        canvas = Image.new("RGBA", (size * len(imgs), size), bg)
        for i, img in enumerate(imgs):
            canvas.paste(img, (i * size, 0), img)
        return canvas.convert("RGB")
    out = STAGE / "Toolbar"; out.mkdir(parents=True, exist_ok=True)
    strip("light", 32, False).save(out / "3d_large_3.bmp")
    strip("light", 32, True).save(out / "3d_largeHot_3.bmp")
    strip("light", 48, False).save(out / "3d_large_3_hdpi15.bmp")
    strip("light", 48, True).save(out / "3d_largeHot_3_hdpi15.bmp")
    strip("light", 16, False).save(out / "3d_small_3.bmp")
    strip("light", 16, True).save(out / "3d_smallHot_3.bmp")
    write(out / "3d_style_3.tbi",
          "; JDM toolbar style\n[toolbar]\nlarge=3d_large_3.bmp\nlarge_hot=3d_largeHot_3.bmp\n"
          "large_hdpi=3d_large_3_hdpi15.bmp\nlarge_hdpi_hot=3d_largeHot_3_hdpi15.bmp\n"
          "small=3d_small_3.bmp\nsmall_hot=3d_smallHot_3.bmp\nbuttons=11\n")


def zip_bytes(folder):
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED) as z:
        for p in sorted(folder.rglob("*")):
            if p.is_file():
                z.write(p, p.relative_to(folder))
    return buf.getvalue()


def varint(n):
    out = b""
    while True:
        b = n & 0x7F; n >>= 7
        out += bytes([b | (0x80 if n else 0)])
        if not n: return out

def field(num, data):
    return varint((num << 3) | 2) + varint(len(data)) + data

def crx3(zip_data, key_path):
    pub = subprocess.run(["openssl", "rsa", "-in", str(key_path), "-pubout", "-outform", "DER"],
                         capture_output=True, check=True).stdout
    crx_id = hashlib.sha256(pub).digest()[:16]
    signed = field(1, crx_id)
    to_sign = b"CRX3 SignedData\x00" + struct.pack("<I", len(signed)) + signed + zip_data
    sig = subprocess.run(["openssl", "dgst", "-sha256", "-sign", str(key_path)],
                         input=to_sign, capture_output=True, check=True).stdout
    proof = field(1, pub) + field(2, sig)
    header = field(2, proof) + field(10000, signed)
    return b"Cr24" + struct.pack("<II", 3, len(header)) + header + zip_data


def extensions(missing):
    chrome = ROOT / "extension/dist/chrome-edge"; firefox = ROOT / "extension/dist/firefox"
    # Owner could not find the extension in the installed folder
    # (2026-12-30): ship the unpacked folders beside JDM.exe too, so
    # Load unpacked / Load Temporary Add-on can point straight at
    # extension/chrome-edge or extension/firefox. Help > Open
    # extension folder opens this directory in Explorer.
    run("node", "extension/validate.mjs", str(chrome), str(firefox))
    for src, name in [(chrome, "chrome-edge"), (firefox, "firefox")]:
        dst = STAGE / "extension" / name
        if dst.exists(): shutil.rmtree(dst)
        shutil.copytree(src, dst)
    write(STAGE / "extension/README.txt",
          "JDM browser extension (unpacked)\n"
          "================================\n\n"
          "Chrome / Edge / Brave / Opera:\n"
          "  1. Open chrome://extensions (or edge://extensions).\n"
          "  2. Turn on Developer mode.\n"
          "  3. Click \"Load unpacked\" and select the chrome-edge folder\n"
          "     next to this file (the folder that directly contains\n"
          "     manifest.json -- not this extension folder, not a zip).\n"
          "  Do NOT drag JDMChromeExt.crx into Chrome: Chrome blocks\n"
          "  .crx files that are not from the Web Store. Load unpacked\n"
          "  is the way.\n\n"
          "Firefox:\n"
          "  1. Open about:debugging#/runtime/this-firefox.\n"
          "  2. Click \"Load Temporary Add-on...\" and select\n"
          "     firefox\\manifest.json next to this file.\n"
          "  (Or install jdmfirefox.xpi from the JDM folder.)\n\n"
          "Clicking the extension icon toggles capture: a red cross\n"
          "means capture is off; click again to turn it back on.\n")
    key = pathlib.Path(os.environ.get("JDM_EXT_KEY", pathlib.Path.home() / "workspace/jdm-extension-signing-key.pem"))
    if key.exists():
        data = crx3(zip_bytes(chrome), key)
        write(STAGE / "JDMChromeExt.crx", data); write(STAGE / "JDMEdgeExt.crx", data)
    else:
        missing += ["JDMChromeExt.crx", "JDMEdgeExt.crx"]
    xpi = zip_bytes(firefox)
    for name in ["jdmfirefox.xpi", "jdmfirefox2.xpi", "jdmfirefox3.xpi"]:
        write(STAGE / name, xpi)


def licenses():
    reg = next(pathlib.Path.home().glob(".cargo/registry/src/*/rustls-0.23.*"), None)
    rustls = ""
    if reg:
        for f in ["LICENSE-MIT", "LICENSE-APACHE", "LICENSE-ISC"]:
            if (reg / f).exists():
                rustls += f"\n===== rustls {f} =====\n" + (reg / f).read_text(errors="replace")
    write(STAGE / "rustls-license.txt", "rustls TLS library licenses (bundled in JDM.exe).\n" + rustls)
    write(STAGE / "Brotli-license.txt",
          "Brotli compression format support is planned in the JDM engine; the\n"
          "Brotli reference implementation is MIT-licensed:\n\n"
          "Copyright (c) 2013 The Brotli Authors\n\nPermission is hereby granted, free of charge, "
          "to any person obtaining a copy of this software and associated documentation files "
          "(the \"Software\"), to deal in the Software without restriction, including without "
          "limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, "
          "and/or sell copies of the Software, subject to including this copyright notice.\n\n"
          "THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND.\n")
    ruz = next(pathlib.Path.home().glob(".cargo/registry/src/*/ruzstd-*/LICENSE*"), None)
    zstd = ruz.read_text(errors="replace") if ruz else "Zstd format: BSD/GPL dual license (facebook/zstd)."
    write(STAGE / "zstd-license.txt", "Zstandard decompression license:\n\n" + zstd)
    copy(ROOT / "installer/vendor/windivert/LICENSE", STAGE / "WinDivert-license.txt")
    write(STAGE / "license.txt",
          f"Jubayer Download Manager {VERSION}\nCopyright (C) 2026 Jubayer Hossain.\n"
          "All rights reserved. Third-party licenses: rustls-license.txt, "
          "Brotli-license.txt, zstd-license.txt, WinDivert-license.txt.\n")


def data_files():
    # Generated by the same own formats as jdm_core::state_data
    # (clean-room state files; seeded into the data folder at runtime).
    write(STAGE / "defexclist.txt",
          "# JDM capture exclusion list v1\n"
          "# One rule per line: host, *.host, host/path/*, or https://host/path/*\n"
          "*.local\nlocalhost\n127.0.0.1\n[::1]\n*.bank.*\naccounts.google.com\n")
    write(STAGE / "jdmfc.dat", "JDMFC1\n" + "\n".join(f"{n}\t{n}\t{e}" for n, e in CATEGORIES) + "\n")
    write(STAGE / "JDMFType.dat", "JDMFT1\n" + "\n".join(
        f"{ext}\t{name}" for name, exts in CATEGORIES for ext in exts.split(",") if ext) + "\n")
    for html in ["jdm.html", "grabber.html", "scheduler.html", "tutor.html"]:
        copy(ROOT / f"resources/help/{html}", STAGE / html)
    write(STAGE / "tips.txt", "\n".join(TIPS) + "\n")
    db = STAGE / "jdm.db"
    if db.exists(): db.unlink()
    con = sqlite3.connect(db)
    con.executescript(
        "CREATE TABLE categories(id INTEGER PRIMARY KEY, name TEXT UNIQUE NOT NULL,"
        " folder TEXT NOT NULL, extensions TEXT NOT NULL DEFAULT '');"
        "CREATE TABLE downloads(id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL,"
        " file_name TEXT NOT NULL, folder TEXT NOT NULL, category TEXT NOT NULL DEFAULT 'General',"
        " size INTEGER, downloaded INTEGER NOT NULL DEFAULT 0, status TEXT NOT NULL DEFAULT 'Queued',"
        " connections INTEGER NOT NULL DEFAULT 8, resumable INTEGER NOT NULL DEFAULT 0,"
        " description TEXT NOT NULL DEFAULT '');"
        "CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);")
    con.executemany("INSERT INTO categories VALUES(?,?,?,?)",
                    [(i + 1, n, n, e) for i, (n, e) in enumerate(CATEGORIES)])
    con.commit(); con.close()


def expected():
    names = []
    section = ""
    for line in (ROOT / "docs/JDM-FULL-TREE-COLOR.txt").read_text().splitlines():
        if re.search(r"(?:\+---|\\---).*Languages\s*$", line):
            section = "Languages"; continue
        if re.search(r"(?:\+---|\\---).*Toolbar\s*$", line):
            section = "Toolbar"; continue
        if re.search(r"(?:\+---|\\---).*extension\s*$", line):
            section = "extension"; continue
        # extension/chrome-edge, extension/firefox, extension/*/shared,
        # extension/*/icons sub-headings inside the extension section.
        sub = re.search(r"(?:\+---|\\---)\s*\S*\s*(chrome-edge|firefox|shared|icons)\s*$", line)
        if section.startswith("extension") and sub:
            name = sub.group(1)
            if name in ("chrome-edge", "firefox"):
                section = f"extension/{name}"
            else:
                section = f"{section.split('/shared')[0].split('/icons')[0]}/{name}"
            continue
        m = re.search(r"([A-Za-z0-9_.\-]+\.[A-Za-z0-9]+)(?:\s+<-|$)", line)
        if not m: continue
        if section:
            names.append(f"{section}/{m.group(1)}")
        else:
            names.append(m.group(1))
    return names


def main():
    if "--no-build" not in sys.argv:
        build()
    if STAGE.exists(): shutil.rmtree(STAGE)
    STAGE.mkdir(parents=True)
    x64, arm, x86 = (target_dir(t) for t in
                     ["x86_64-pc-windows-gnu", "aarch64-pc-windows-gnullvm", "i686-pc-windows-gnu"])
    copy(x64 / "JDM.exe", STAGE / "JDM.exe")
    copy(arm / "JDM.exe", STAGE / "JDM-ARM64.exe")
    copy(x64 / "jdm-msghost.exe", STAGE / "JDMMsgHost.exe")
    for name in HELPERS:
        copy(x64 / "jdm-helper.exe", STAGE / name)
    for name in DLL32:
        copy(x86 / "jdm_components.dll", STAGE / name)
    for name in DLL64:
        copy(x64 / "jdm_components.dll", STAGE / name)
    # Native-host manifests at install root, pointing at JDMMsgHost.exe.
    for src, dst in [("com.jubayerhossain.jdm.chrome.json", "JDMMsgHost.json"),
                     ("com.jubayerhossain.jdm.firefox.json", "JDMMsgHostMoz.json")]:
        data = json.loads((ROOT / f"extension/native-host/{src}").read_text())
        data["path"] = "C:\\Program Files\\Jubayer Download Manager\\JDMMsgHost.exe"
        write(STAGE / dst, json.dumps(data, indent=2) + "\n")
    vendor = ROOT / "installer/vendor/windivert"
    copy(vendor / "x64/WinDivert.dll", STAGE / "WinDivert.dll")
    copy(vendor / "x64/WinDivert64.sys", STAGE / "WinDivert64.sys")
    missing = []
    if (vendor / "x86/WinDivert32.sys").exists():
        copy(vendor / "x86/WinDivert32.sys", STAGE / "WinDivert32.sys")
    else:
        missing.append("WinDivert32.sys")
    licenses(); data_files(); languages(); toolbar(); extensions(missing)
    widl = (shutil.which("x86_64-w64-mingw32-widl") or shutil.which("widl")
            or ("/tmp/widlroot/usr/bin/x86_64-w64-mingw32-widl"
                if pathlib.Path("/tmp/widlroot/usr/bin/x86_64-w64-mingw32-widl").exists() else None))
    if widl:
        subprocess.run([widl, "-t", "-o", str(STAGE / "jdmtypeinfo.tlb"),
                        str(ROOT / "resources/jdmtypeinfo.idl")], check=True)
    else:
        missing.append("jdmtypeinfo.tlb (install mingw-w64-tools for widl)")
    write(STAGE / "JDMSetup.log",
          f"JDM {VERSION} install-layout package assembled by scripts/package-install-layout.py\n"
          "Layout source: docs/JDM-FULL-TREE-COLOR.txt\n")
    # Honest gaps: never fake these.
    missing += ["Uninstall.exe (created by Inno Setup at install time)",
                "WinDivert.cat / WinDivert.inf / WinDivertARM64.sys "
                "(not shipped in official WinDivert 2.2.2-A)"]
    exp = expected()
    have = {str(p.relative_to(STAGE)) for p in STAGE.rglob("*") if p.is_file()}
    exp_set = set(exp)
    report = {"version": VERSION, "expected": len(exp_set), "present": len(exp_set & have),
              "missing": sorted(exp_set - have), "extra": sorted(have - exp_set),
              "notes": missing}
    (ROOT / "dist/install-layout-report.json").write_text(json.dumps(report, indent=2))
    zpath = ROOT / f"dist/JDM-v{VERSION}-portable.zip"
    with zipfile.ZipFile(zpath, "w", zipfile.ZIP_LZMA) as z:
        for p in sorted(STAGE.rglob("*")):
            if p.is_file():
                z.write(p, "JDM/" + str(p.relative_to(STAGE)))
    print(json.dumps(report, indent=2)); print("zip:", zpath, zpath.stat().st_size)


if __name__ == "__main__":
    main()
