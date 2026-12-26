//! Local file server for songs (2026-12-09).
//!
//! Songs and song videos used to stream through Tauri's `asset://` protocol
//! (wry's WKURLSchemeHandler). When WebKit cancels a media request (seeking,
//! switching songs, a merged file replacing the old one), wry can still call
//! `didFinish` on the stopped task; that panics inside an ObjC callback and
//! aborts the whole app (panic.log: `url_scheme_handler::start_task … response`).
//!
//! This server streams those files over plain HTTP on 127.0.0.1 instead, where a
//! cancelled request is only a closed socket. It:
//! * listens on 127.0.0.1 on a random port, never on the network;
//! * requires a random token as the first path segment (`/<token>/<path>`);
//! * serves only files inside the current lockin' data folder;
//! * supports `Range` (seeking), HEAD and keep-alive, and sends
//!   `Access-Control-Allow-Origin: *` so Web Audio may read the sound.
//! The webview gets the base URL from `lk_media_base`.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// Returns the folder files may be served from (the current data folder).
pub type RootFn = Arc<dyn Fn() -> Option<PathBuf> + Send + Sync>;

static BASE: OnceLock<String> = OnceLock::new();

/// `http://127.0.0.1:<port>/<token>`, once `start` has run.
pub fn base() -> Option<String> {
    BASE.get().cloned()
}

fn token() -> String {
    let mut s = String::new();
    for i in 0..2u64 {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(i ^ std::process::id() as u64);
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        s.push_str(&format!("{:016x}", h.finish()));
    }
    s
}

pub fn start(root: RootFn) {
    if BASE.get().is_some() {
        return;
    }
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(l) => l,
        Err(e) => {
            eprintln!("[media] could not start: {e}");
            return;
        }
    };
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    let tok = token();
    let _ = BASE.set(format!("http://127.0.0.1:{port}/{tok}"));
    std::thread::Builder::new()
        .name("lk-media".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let root = root.clone();
                let tok = tok.clone();
                let _ = std::thread::Builder::new().name("lk-media-conn".into()).spawn(move || {
                    let _ = serve(stream, &tok, &root);
                });
            }
        })
        .ok();
}

fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn mime(p: &Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "m4a" => "audio/mp4",
        "mp3" => "audio/mpeg",
        "aac" => "audio/aac",
        "ogg" | "opus" | "oga" => "audio/ogg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "application/octet-stream",
    }
}

/// One connection: requests until the client closes it (or 30 s idle).
fn serve(stream: TcpStream, tok: &str, root: &RootFn) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    let _ = stream.set_nodelay(true);
    let mut out = stream.try_clone()?;
    let mut rd = BufReader::new(stream);
    loop {
        let mut line = String::new();
        if rd.read_line(&mut line)? == 0 {
            return Ok(());
        }
        let mut parts = line.split_whitespace();
        let method = parts.next().unwrap_or("").to_string();
        let target = parts.next().unwrap_or("").to_string();
        let mut range: Option<String> = None;
        let mut close = false;
        loop {
            let mut h = String::new();
            if rd.read_line(&mut h)? == 0 {
                return Ok(());
            }
            let h = h.trim_end();
            if h.is_empty() {
                break;
            }
            if let Some((k, v)) = h.split_once(':') {
                let k = k.trim().to_ascii_lowercase();
                if k == "range" {
                    range = Some(v.trim().to_string());
                } else if k == "connection" && v.trim().eq_ignore_ascii_case("close") {
                    close = true;
                }
            }
        }
        respond(&mut out, &method, &target, range.as_deref(), tok, root)?;
        if close {
            return Ok(());
        }
    }
}

fn simple(out: &mut TcpStream, code: &str) -> std::io::Result<()> {
    write!(out, "HTTP/1.1 {code}\r\nContent-Length: 0\r\nAccess-Control-Allow-Origin: *\r\n\r\n")
}

fn respond(out: &mut TcpStream, method: &str, target: &str, range: Option<&str>, tok: &str, root: &RootFn) -> std::io::Result<()> {
    if method == "OPTIONS" {
        return write!(out, "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Range\r\nContent-Length: 0\r\n\r\n");
    }
    if method != "GET" && method != "HEAD" {
        return simple(out, "405 Method Not Allowed");
    }
    let path_part = target.split('?').next().unwrap_or("");
    let rest = match path_part.strip_prefix('/').and_then(|p| p.strip_prefix(tok)).and_then(|p| p.strip_prefix('/')) {
        Some(r) => r,
        None => return simple(out, "403 Forbidden"),
    };
    let wanted = PathBuf::from(pct_decode(rest));
    let (Some(root), Ok(file_path)) = (root(), std::fs::canonicalize(&wanted)) else {
        return simple(out, "404 Not Found");
    };
    let root = std::fs::canonicalize(&root).unwrap_or(root);
    if !file_path.starts_with(&root) || !file_path.is_file() {
        return simple(out, "404 Not Found");
    }
    let mut f = match std::fs::File::open(&file_path) {
        Ok(f) => f,
        Err(_) => return simple(out, "404 Not Found"),
    };
    let size = f.metadata()?.len();
    let (mut start, mut end, partial) = (0u64, size.saturating_sub(1), false);
    let mut partial = partial;
    if let Some(r) = range.and_then(|r| r.strip_prefix("bytes=")) {
        let (a, b) = r.split_once('-').unwrap_or((r, ""));
        let a = a.trim();
        let b = b.split(',').next().unwrap_or("").trim();
        if a.is_empty() {
            // suffix range: last N bytes
            if let Ok(n) = b.parse::<u64>() {
                start = size.saturating_sub(n);
            }
        } else if let Ok(s) = a.parse::<u64>() {
            start = s;
            if let Ok(e) = b.parse::<u64>() {
                end = e.min(size.saturating_sub(1));
            }
        }
        if start >= size || start > end {
            return write!(out, "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{size}\r\nContent-Length: 0\r\nAccess-Control-Allow-Origin: *\r\n\r\n");
        }
        partial = true;
    }
    let len = if size == 0 { 0 } else { end - start + 1 };
    let status = if partial { "206 Partial Content" } else { "200 OK" };
    let mut head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {}\r\nContent-Length: {len}\r\nAccept-Ranges: bytes\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-cache\r\n",
        mime(&file_path)
    );
    if partial {
        head.push_str(&format!("Content-Range: bytes {start}-{end}/{size}\r\n"));
    }
    head.push_str("\r\n");
    out.write_all(head.as_bytes())?;
    if method == "HEAD" || len == 0 {
        return Ok(());
    }
    f.seek(SeekFrom::Start(start))?;
    // a cancelled request ends here as a write error: nothing else to clean up
    std::io::copy(&mut f.take(len), out)?;
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    fn req(base: &str, path: &str, extra: &str) -> (String, Vec<u8>) {
        let hostport = base.trim_start_matches("http://").split('/').next().unwrap().to_string();
        let mut s = TcpStream::connect(&hostport).unwrap();
        write!(s, "GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n{extra}\r\n").unwrap();
        let mut buf = Vec::new();
        s.read_to_end(&mut buf).unwrap();
        let i = buf.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        (String::from_utf8_lossy(&buf[..i]).into_owned(), buf[i + 4..].to_vec())
    }

    #[test]
    fn serves_ranges_and_refuses_the_rest() {
        let dir = std::env::temp_dir().join(format!("lkmedia-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("assets/audio")).unwrap();
        let data: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let f = dir.join("assets/audio/a b.m4a");
        std::fs::write(&f, &data).unwrap();
        let outside = std::env::temp_dir().join(format!("lkmedia-out-{}.txt", std::process::id()));
        std::fs::write(&outside, b"secret").unwrap();
        let root = dir.clone();
        start(Arc::new(move || Some(root.clone())));
        let base = base().unwrap();
        let tok = base.rsplit('/').next().unwrap().to_string();
        let enc = |p: &Path| p.to_string_lossy().replace('%', "%25").replace(' ', "%20").replace('/', "%2F");

        let (h, b) = req(&base, &format!("/{tok}/{}?v=1", enc(&f)), "Range: bytes=1000-1999\r\n");
        assert!(h.starts_with("HTTP/1.1 206"), "{h}");
        assert!(h.contains("Content-Range: bytes 1000-1999/200000") && h.contains("audio/mp4") && h.contains("Access-Control-Allow-Origin: *"), "{h}");
        assert_eq!(b, &data[1000..2000]);

        let (h, b) = req(&base, &format!("/{tok}/{}", enc(&f)), "");
        assert!(h.starts_with("HTTP/1.1 200"), "{h}");
        assert_eq!(b.len(), data.len());

        let (h, _) = req(&base, &format!("/{tok}/{}", enc(&f)), "Range: bytes=-500\r\n");
        assert!(h.contains("bytes 199500-199999/200000"), "{h}");

        let (h, _) = req(&base, &format!("/wrongtoken/{}", enc(&f)), "");
        assert!(h.starts_with("HTTP/1.1 403"), "{h}");
        let (h, _) = req(&base, &format!("/{tok}/{}", enc(&outside)), "");
        assert!(h.starts_with("HTTP/1.1 404"), "{h}");
        let (h, _) = req(&base, &format!("/{tok}/{}", enc(&dir.join("assets/audio/../../../etc/passwd"))), "");
        assert!(h.starts_with("HTTP/1.1 404"), "{h}");

        // a request dropped mid-transfer must not hurt the server
        {
            let hostport = base.trim_start_matches("http://").split('/').next().unwrap().to_string();
            let mut s = TcpStream::connect(&hostport).unwrap();
            write!(s, "GET /{tok}/{} HTTP/1.1\r\n\r\n", enc(&f)).unwrap();
            let mut tiny = [0u8; 64];
            let _ = s.read(&mut tiny);
        }
        // keep-alive: two requests on one connection
        let hostport = base.trim_start_matches("http://").split('/').next().unwrap().to_string();
        let mut s = TcpStream::connect(&hostport).unwrap();
        write!(s, "GET /{tok}/{p} HTTP/1.1\r\nRange: bytes=0-9\r\n\r\nGET /{tok}/{p} HTTP/1.1\r\nRange: bytes=10-19\r\nConnection: close\r\n\r\n", p = enc(&f)).unwrap();
        let mut buf = Vec::new();
        s.read_to_end(&mut buf).unwrap();
        assert_eq!(String::from_utf8_lossy(&buf).matches("HTTP/1.1 206").count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(&outside);
    }
}
