//! CI helper: download one URL with the real engine and print bytes.
//! Usage: ci_download <url> <dest>
use std::path::Path;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (url, dest) = (&args[1], Path::new(&args[2]));
    let opts = jdm_engine::DownloadOptions {
        use_system_proxy: true,
        ..Default::default()
    };
    let out = if url.contains(".m3u8") {
        jdm_engine::download_hls(url, dest, &opts, |_, _, _| {})
    } else {
        let probe = jdm_engine::probe(url).expect("probe failed");
        println!(
            "probe status={} length={:?} resumable={}",
            probe.status, probe.content_length, probe.resumable
        );
        jdm_engine::download(url, dest, &opts, |_, _, _| {})
    }
    .expect("download failed");
    let bytes = std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
    println!("downloaded outcome={out:?} bytes={bytes}");
    assert!(bytes > 10_000, "suspiciously small video: {bytes}");
}
