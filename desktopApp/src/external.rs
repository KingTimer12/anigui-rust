//! Players externos (MPV e VLC). Para arquivos remotos, um proxy local injeta o
//! Cookie da sessão e repassa Range, então o player nunca recebe o Cookie.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[derive(Clone, Copy)]
pub enum Kind {
    Mpv,
    Vlc,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Kind> {
        match s {
            "mpv" => Some(Kind::Mpv),
            "vlc" => Some(Kind::Vlc),
            _ => None,
        }
    }
}

/// Enquanto existir, o proxy continua aceitando conexões do player.
pub struct Stream {
    stop: Arc<AtomicBool>,
    addr: std::net::SocketAddr,
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Acorda o accept bloqueante para a thread sair.
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(200));
    }
}

fn exe_path(kind: &Kind, configured: &str) -> String {
    if !configured.is_empty() {
        return configured.to_owned();
    }
    match kind {
        Kind::Mpv => "mpv".to_owned(),
        Kind::Vlc => {
            #[cfg(target_os = "windows")]
            {
                for base in ["ProgramFiles", "ProgramFiles(x86)"] {
                    if let Some(root) = std::env::var_os(base) {
                        let path = std::path::PathBuf::from(root).join("VideoLAN/VLC/vlc.exe");
                        if path.exists() {
                            return path.display().to_string();
                        }
                    }
                }
            }
            "vlc".to_owned()
        }
    }
}

/// Abre o player. `remote` é o path na nuvem; `local` é um arquivo já baixado.
/// Devolve o proxy (se houver) que precisa viver enquanto o player toca.
pub fn launch(
    kind: Kind,
    title: &str,
    local: Option<&str>,
    remote: Option<(&str, &str)>,
    configured: &str,
) -> Result<Option<Stream>, String> {
    let mut stream = None;
    let url = if let Some(file) = local {
        file.to_owned()
    } else if let Some((path, cookie)) = remote {
        let (url, handle) = start_proxy(path, cookie)?;
        stream = Some(handle);
        url
    } else {
        return Err("sem mídia para abrir".to_owned());
    };

    let exe = exe_path(&kind, configured);
    let mut cmd = std::process::Command::new(&exe);
    match kind {
        Kind::Mpv => {
            cmd.arg(format!("--title={title}"));
            cmd.arg("--force-window=yes");
            cmd.arg(&url);
        }
        Kind::Vlc => {
            cmd.arg(&url);
        }
    }
    cmd.spawn().map_err(|e| format!("não abriu {exe}: {e}"))?;
    Ok(stream)
}

/// Sobe um HTTP local que repassa GET/HEAD com Cookie e Range para a nuvem.
pub fn start_proxy(remote: &str, cookie: &str) -> Result<(String, Stream), String> {
    start_proxy_with(remote, cookie, &format!("{}/api/download", crate::config::nuvem_url()))
}

fn start_proxy_with(remote: &str, cookie: &str, upstream: &str) -> Result<(String, Stream), String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("proxy: {e}"))?;
    listener.set_nonblocking(true).map_err(|e| format!("proxy: {e}"))?;
    let addr = listener.local_addr().map_err(|e| format!("proxy: {e}"))?;
    let token = format!("{:016x}", rand::random::<u64>());
    let stop = Arc::new(AtomicBool::new(false));

    let url = format!("http://127.0.0.1:{}/{}", addr.port(), token);
    let stop_thread = stop.clone();
    let cookie = cookie.to_owned();
    let inner_token = token.clone();
    let remote = remote.to_owned();
    let upstream = upstream.to_owned();
    std::thread::spawn(move || {
        while !stop_thread.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((socket, _)) => {
                    let cookie = cookie.clone();
                    let token = inner_token.clone();
                    let path = remote.clone();
                    let upstream = upstream.clone();
                    std::thread::spawn(move || {
                        let _ = serve(socket, &token, &path, &cookie, &upstream);
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(_) => break,
            }
        }
    });

    Ok((url, Stream { stop, addr }))
}

struct Request {
    method: String,
    path: String,
    range: Option<String>,
}

fn read_request(socket: &mut TcpStream) -> Option<Request> {
    let _ = socket.set_read_timeout(Some(Duration::from_secs(10)));
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < 32 * 1024 {
        let n = socket.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let head = String::from_utf8_lossy(&buf);
    let mut lines = head.lines();
    let mut first = lines.next()?.split_whitespace();
    let method = first.next()?.to_owned();
    let path = first.next()?.to_owned();
    let range = lines
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case("range").then(|| v.trim().to_owned())
        });
    Some(Request { method, path, range })
}

fn serve(mut socket: TcpStream, token: &str, path: &str, cookie: &str, upstream: &str) -> Result<(), String> {
    let Some(req) = read_request(&mut socket) else { return Ok(()) };
    if !req.path.trim_start_matches('/').starts_with(token) {
        let _ = socket.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return Ok(());
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(3600))
        .user_agent("AniGUI/0.3")
        .build()
        .map_err(|e| e.to_string())?;
    let mut upstream = client
        .get(upstream)
        .query(&[("path", path)])
        .header(reqwest::header::COOKIE, cookie);
    if let Some(range) = &req.range {
        upstream = upstream.header(reqwest::header::RANGE, range);
    }
    let mut resp = upstream.send().map_err(|e| e.to_string())?;
    let status = resp.status();
    let code = format!("{} {}", status.as_u16(), status.canonical_reason().unwrap_or("OK"));
    let length = resp
        .headers()
        .get(reqwest::header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let content_range = resp
        .headers()
        .get(reqwest::header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("video/mp4")
        .to_owned();

    let mut head = format!(
        "HTTP/1.1 {code}\r\nContent-Type: {content_type}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n"
    );
    if let Some(len) = &length {
        head.push_str(&format!("Content-Length: {len}\r\n"));
    } else if req.method == "HEAD" {
        head.push_str("Content-Length: 0\r\n");
    }
    if let Some(range) = &content_range {
        head.push_str(&format!("Content-Range: {range}\r\n"));
    }
    head.push_str("\r\n");
    socket.write_all(head.as_bytes()).map_err(|e| e.to_string())?;
    if req.method == "HEAD" {
        return Ok(());
    }

    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = resp.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        socket.write_all(&buf[..n]).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_range_header() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            s.write_all(b"GET /abc HTTP/1.1\r\nHost: x\r\nRange: bytes=0-99\r\n\r\n").unwrap();
            let req = read_request(&mut s).unwrap();
            assert_eq!(req.method, "GET");
            assert_eq!(req.path, "/abc");
            assert_eq!(req.range.as_deref(), Some("bytes=0-99"));
        });
        let mut client = TcpStream::connect(addr).unwrap();
        client.write_all(b"GET /abc HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        std::thread::sleep(Duration::from_millis(50));
    }

    #[test]
    fn proxy_forwards_cookie_and_range() {
        use std::io::{Read, Write};

        let body: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let payload = body.clone();
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).unwrap();
            let req = String::from_utf8_lossy(&buf[..n]).to_lowercase();
            assert!(req.contains("cookie: a=1"), "{req}");
            assert!(req.contains("range: bytes=10-19"), "{req}");
            let slice = &payload[10..20];
            let head = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes 10-19/{}\r\nContent-Type: video/mp4\r\nConnection: close\r\n\r\n",
                slice.len(),
                payload.len()
            );
            s.write_all(head.as_bytes()).unwrap();
            s.write_all(slice).unwrap();
        });

        let upstream = format!("http://{addr}/api/download");
        let (url, _stream) = start_proxy_with("Ani/File.mkv", "a=1", &upstream).unwrap();
        let token = url.rsplit('/').next().unwrap();
        let host = url.trim_start_matches("http://").split('/').next().unwrap();
        let mut client = TcpStream::connect(host).unwrap();
        write!(
            client,
            "GET /{token}/stream HTTP/1.1\r\nHost: local\r\nRange: bytes=10-19\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut resp = Vec::new();
        client.read_to_end(&mut resp).unwrap();
        let text = String::from_utf8_lossy(&resp);
        assert!(text.contains("206 Partial Content"), "{text}");
        assert!(resp.ends_with(&body[10..20]));
        server.join().unwrap();
    }

    #[test]
    fn kind_parse_rejects_embedded() {
        assert!(matches!(Kind::parse("mpv"), Some(Kind::Mpv)));
        assert!(matches!(Kind::parse("vlc"), Some(Kind::Vlc)));
        assert!(Kind::parse("embedded").is_none());
    }
}
