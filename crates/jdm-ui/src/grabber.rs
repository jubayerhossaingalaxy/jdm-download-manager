//! Site Grabber pure logic: link extraction from HTML, relative-URL
//! resolution, and result filtering. Cross-platform and unit-tested;
//! the Win32 dialog (`win::dialogs`) only binds controls and fetches
//! pages through the engine (the engine has no grabber API yet, so
//! extraction lives here in the UI crate — own clean-room code).

use std::collections::HashSet;

/// Grabber dialog model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrabberConfig {
    pub url: String,
    /// How many link levels to follow from the start page (1 = only
    /// links found on the start page).
    pub depth: u32,
    /// Extensions to keep, lower-case without dot. Empty = keep all.
    pub extensions: Vec<String>,
    pub same_host_only: bool,
    pub max_links: usize,
}

impl Default for GrabberConfig {
    fn default() -> Self {
        Self {
            url: String::new(),
            depth: 1,
            extensions: Vec::new(),
            same_host_only: true,
            max_links: 500,
        }
    }
}

impl GrabberConfig {
    pub fn sanitized(mut self) -> Self {
        self.url = self.url.trim().to_string();
        self.depth = self.depth.clamp(1, 5);
        self.max_links = self.max_links.clamp(1, 5000);
        self.extensions = normalize_extensions(&self.extensions.join(" "));
        self
    }

    /// Human-readable problems; empty means the config can run.
    pub fn validate(&self) -> Vec<&'static str> {
        let mut problems = Vec::new();
        let url = self.url.trim();
        if !(url.starts_with("http://") || url.starts_with("https://")) || host_of(url).is_none() {
            problems.push("Enter a full http:// or https:// address.");
        }
        problems
    }
}

/// "ZIP, .mp4  mkv" -> ["zip", "mp4", "mkv"] (deduped, order kept).
pub fn normalize_extensions(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in text.split(|c: char| c.is_whitespace() || c == ',' || c == ';') {
        let ext = part.trim().trim_start_matches('.').to_ascii_lowercase();
        if !ext.is_empty() && ext.chars().all(|c| c.is_ascii_alphanumeric()) && !out.contains(&ext)
        {
            out.push(ext);
        }
    }
    out
}

/// Host part of an absolute URL, lower-case, without port/userinfo.
pub fn host_of(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next()?;
    let authority = authority.rsplit('@').next()?;
    let host = if let Some(stripped) = authority.strip_prefix('[') {
        stripped.split(']').next()?
    } else {
        authority.split(':').next()?
    };
    if host.is_empty() {
        None
    } else {
        Some(host.to_ascii_lowercase())
    }
}

/// File extension of a URL path (query/fragment ignored), lower-case.
pub fn extension_of(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next()?;
    let name = path.rsplit('/').next()?;
    let (stem, ext) = name.rsplit_once('.')?;
    if stem.is_empty() || ext.is_empty() || ext.len() > 10 {
        return None;
    }
    Some(ext.to_ascii_lowercase())
}

/// Does this URL look like an HTML page worth following at depth > 1?
pub fn looks_like_page(url: &str) -> bool {
    match extension_of(url).as_deref() {
        None => true,
        Some("html" | "htm" | "php" | "asp" | "aspx" | "jsp") => true,
        Some(_) => false,
    }
}

/// Resolve `href` against `base`. Returns None for non-downloadable
/// schemes (javascript:, mailto:, data:, tel:, bare fragments).
pub fn resolve_url(base: &str, href: &str) -> Option<String> {
    let href = href.trim();
    if href.is_empty() || href.starts_with('#') {
        return None;
    }
    let lower = href.to_ascii_lowercase();
    for scheme in ["javascript:", "mailto:", "data:", "tel:", "blob:", "about:"] {
        if lower.starts_with(scheme) {
            return None;
        }
    }
    // Strip fragment; keep query.
    let href = href.split('#').next().unwrap_or(href);
    if href.is_empty() {
        return None;
    }
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Some(href.to_string());
    }
    if href.contains("://") {
        return None; // ftp: etc. — engine is http/https only
    }
    let (scheme, rest) = base.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty() {
        return None;
    }
    if let Some(stripped) = href.strip_prefix("//") {
        return Some(format!("{scheme}://{stripped}"));
    }
    if href.starts_with('/') {
        return Some(format!("{scheme}://{authority}{href}"));
    }
    if let Some(query) = href.strip_prefix('?') {
        let base_path = base.split(['?', '#']).next().unwrap_or(base);
        return Some(format!("{base_path}?{query}"));
    }
    // Relative to the base page's directory, with ./ and ../ handling.
    let base_path = rest
        .split(['?', '#'])
        .next()
        .unwrap_or(rest)
        .strip_prefix(authority)
        .unwrap_or("/");
    let dir = match base_path.rfind('/') {
        Some(i) => &base_path[..=i],
        None => "/",
    };
    let mut segments: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    let mut rel = href;
    loop {
        if let Some(r) = rel.strip_prefix("../") {
            segments.pop();
            rel = r;
        } else if let Some(r) = rel.strip_prefix("./") {
            rel = r;
        } else {
            break;
        }
    }
    let mut path = String::from("/");
    if !segments.is_empty() {
        path.push_str(&segments.join("/"));
        path.push('/');
    }
    path.push_str(rel);
    Some(format!("{scheme}://{authority}{path}"))
}

/// Extract downloadable links (href/src/action attributes) from HTML,
/// resolved against `base`, deduped in first-seen order.
pub fn extract_links(html: &str, base: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let lower = html.to_ascii_lowercase();
    let bytes = html.as_bytes();
    for attr in ["href", "src", "action"] {
        let mut from = 0usize;
        while let Some(pos) = lower[from..].find(attr) {
            let start = from + pos;
            from = start + attr.len();
            // Attribute name must not be the tail of a longer name
            // (data-href is fine to include; xhref is not an attr).
            if start > 0 {
                let prev = bytes[start - 1];
                if prev.is_ascii_alphanumeric() || prev == b'_' {
                    continue;
                }
            }
            let mut i = from;
            while i < bytes.len() && (bytes[i] as char).is_whitespace() {
                i += 1;
            }
            if i >= bytes.len() || bytes[i] != b'=' {
                continue;
            }
            i += 1;
            while i < bytes.len() && (bytes[i] as char).is_whitespace() {
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }
            let value = if bytes[i] == b'"' || bytes[i] == b'\'' {
                let quote = bytes[i];
                let vstart = i + 1;
                let mut vend = vstart;
                while vend < bytes.len() && bytes[vend] != quote {
                    vend += 1;
                }
                &html[vstart..vend]
            } else {
                let vstart = i;
                let mut vend = vstart;
                while vend < bytes.len()
                    && !(bytes[vend] as char).is_whitespace()
                    && bytes[vend] != b'>'
                {
                    vend += 1;
                }
                &html[vstart..vend]
            };
            // Minimal entity decoding for the common case.
            let decoded = value.replace("&amp;", "&");
            if let Some(url) = resolve_url(base, &decoded) {
                if seen.insert(url.clone()) {
                    out.push(url);
                }
            }
        }
    }
    out
}

/// Apply the dialog filters to extracted links.
pub fn filter_links(links: Vec<String>, config: &GrabberConfig) -> Vec<String> {
    let base_host = host_of(&config.url);
    let mut out = Vec::new();
    for link in links {
        if config.same_host_only {
            if let (Some(want), Some(got)) = (&base_host, host_of(&link)) {
                if *want != got {
                    continue;
                }
            }
        }
        if !config.extensions.is_empty() {
            match extension_of(&link) {
                Some(ext) if config.extensions.contains(&ext) => {}
                _ => continue,
            }
        }
        out.push(link);
        if out.len() >= config.max_links {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_resolves_and_dedupes() {
        let html = r##"<a href="/files/a.zip">a</a>
            <a href='b.mp4'>b</a>
            <img src="//cdn.example.com/i.png">
            <a href="https://other.com/x.pdf">x</a>
            <a href="/files/a.zip">dup</a>
            <a href="javascript:void(0)">no</a>
            <a href="#top">no</a>
            <a href="mailto:a@b.c">no</a>
            <form action="submit.php?x=1&amp;y=2"></form>
            <a href=plain.txt>unquoted</a>"##;
        let links = extract_links(html, "https://example.com/dir/page.html");
        assert_eq!(
            links,
            vec![
                "https://example.com/files/a.zip",
                "https://example.com/dir/b.mp4",
                "https://other.com/x.pdf",
                "https://example.com/dir/plain.txt",
                "https://cdn.example.com/i.png",
                "https://example.com/dir/submit.php?x=1&y=2",
            ]
        );
    }

    #[test]
    fn resolve_relative_forms() {
        let base = "http://h.com/a/b/page.html?z=1";
        assert_eq!(
            resolve_url(base, "../up.zip").as_deref(),
            Some("http://h.com/a/up.zip")
        );
        assert_eq!(
            resolve_url(base, "./same.zip").as_deref(),
            Some("http://h.com/a/b/same.zip")
        );
        assert_eq!(
            resolve_url(base, "?q=2").as_deref(),
            Some("http://h.com/a/b/page.html?q=2")
        );
        assert_eq!(resolve_url(base, "ftp://h.com/x"), None);
        assert_eq!(
            resolve_url("http://h.com", "x.zip").as_deref(),
            Some("http://h.com/x.zip")
        );
    }

    #[test]
    fn filter_by_host_extension_and_cap() {
        let config = GrabberConfig {
            url: "https://example.com/".into(),
            extensions: normalize_extensions("ZIP, .mp4"),
            same_host_only: true,
            max_links: 2,
            ..Default::default()
        }
        .sanitized();
        let links = vec![
            "https://example.com/a.zip".into(),
            "https://other.com/b.zip".into(),
            "https://example.com/c.txt".into(),
            "https://example.com/d.MP4?dl=1".into(),
            "https://example.com/e.zip".into(),
        ];
        assert_eq!(
            filter_links(links, &config),
            vec![
                "https://example.com/a.zip".to_string(),
                "https://example.com/d.MP4?dl=1".to_string()
            ]
        );
    }

    #[test]
    fn config_validation_and_helpers() {
        assert!(!GrabberConfig::default().validate().is_empty());
        let ok = GrabberConfig {
            url: " https://example.com/x ".into(),
            depth: 99,
            ..Default::default()
        }
        .sanitized();
        assert!(ok.validate().is_empty());
        assert_eq!(ok.depth, 5);
        assert_eq!(
            host_of("https://user@Example.COM:8443/a").as_deref(),
            Some("example.com")
        );
        assert_eq!(
            extension_of("https://h/a.tar.gz?x=1").as_deref(),
            Some("gz")
        );
        assert_eq!(extension_of("https://h/noext"), None);
        assert!(looks_like_page("https://h/dir/"));
        assert!(!looks_like_page("https://h/a.zip"));
    }
}
