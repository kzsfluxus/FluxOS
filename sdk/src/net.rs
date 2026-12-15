//! Reading from the internet (ABI v2, H1), through the host and only with the
//! user's consent: the app declares `net:fetch`, and the host asks the user once
//! per site (and remembers "Engedélyezem" in the settings). GET only, without
//! cookies or a referrer; at most 5 MB and 20 seconds; text formats (HTML, XML,
//! RSS, Atom, JSON) and pictures (PNG, JPEG, WebP, GIF). With a proxy set in Settings, requests go through it.
//!
//! A refused site gives `Denied`; no answer at all (offline, refused connection,
//! or a site that does not let a page from `file://` read it) gives `Network`.

use crate::files::{Error, Pending};

#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    /// The HTTP status (200…).
    pub status: u16,
    /// Where the answer came from, after redirects.
    pub url: String,
    pub content_type: String,
    pub body: Vec<u8>,
}

impl Response {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// Parses the host's answer: "HTTP <code>\n<url>\n<type>\n\n<body>".
fn parse(d: Vec<u8>) -> Response {
    let mut lines = 0;
    let mut at = 0;
    while lines < 4 && at < d.len() {
        if d[at] == b'\n' {
            lines += 1;
        }
        at += 1;
    }
    let head = String::from_utf8_lossy(&d[..at]).into_owned();
    let mut h = head.lines();
    let status = h.next().and_then(|l| l.strip_prefix("HTTP ")).and_then(|c| c.trim().parse().ok()).unwrap_or(0);
    let url = h.next().unwrap_or("").to_string();
    let content_type = h.next().unwrap_or("").to_string();
    Response { status, url, content_type, body: d[at.min(d.len())..].to_vec() }
}

/// Reads a URL (http or https). Poll the result every frame.
pub fn fetch(url: &str) -> Pending<Response> {
    let id = crate::sys::net_fetch(url);
    if id == 0 {
        return Pending::failed(Error::InvalidPath);
    }
    Pending::new(id, parse)
}

/// Opens a page in a new browser tab, outside FluxOS (after the user's click).
pub fn open_in_browser(url: &str) -> Result<(), Error> {
    match crate::sys::open_url(url) {
        0 => Ok(()),
        s => Err(Error::from_status(s)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_and_failures() {
        crate::sys::test_net_put("https://pelda.hu/rss", 200, "application/rss+xml", b"<rss/>");
        crate::sys::test_net_fail("https://lassu.hu/", -9);
        let r = fetch("https://pelda.hu/rss?x=1").poll().unwrap().unwrap();
        assert_eq!((r.status, r.content_type.as_str(), r.text().as_str()), (200, "application/rss+xml", "<rss/>"));
        assert!(r.ok() && r.url == "https://pelda.hu/rss");
        assert_eq!(fetch("https://lassu.hu/feed").poll().unwrap().err(), Some(Error::Network));
        assert_eq!(fetch("https://ismeretlen.hu/").poll().unwrap().err(), Some(Error::Network));
        assert_eq!(fetch("ftp://x").poll().unwrap().err(), Some(Error::InvalidPath));
        open_in_browser("https://pelda.hu/cikk").unwrap();
        assert_eq!(crate::sys::test_take_opened_urls(), vec!["https://pelda.hu/cikk"]);
    }
}
