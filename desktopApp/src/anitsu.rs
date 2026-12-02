//! Cliente somente leitura da nuvem Anitsu. Sem log de Cookie.

#![allow(dead_code)] // ligado à UI no próximo passo (sessão + listagem)

use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub fn default_base() -> &'static str {
    crate::config::nuvem_url()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FileInfo {
    pub name: String,
    pub is_directory: bool,
    pub size: i64,
    pub modified: String,
    pub extension: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DirectoryListing {
    pub path: String,
    pub parent: Option<String>,
    pub files: Vec<FileInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SearchResult {
    pub name: String,
    pub path: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SearchResponse {
    pub query: String,
    pub results: Vec<SearchResult>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum ErrorDetail {
    Text { detail: String },
    Validation { detail: Vec<ValidationItem> },
    Other(serde_json::Value),
}

#[derive(Debug, Clone, Deserialize)]
pub struct ValidationItem {
    #[serde(rename = "type")]
    pub kind: String,
    pub loc: Vec<serde_json::Value>,
    pub msg: String,
}

#[derive(Debug)]
pub enum Error {
    InvalidCookie,
    Http(reqwest::Error),
    Status { status: u16, detail: String },
    Body(String),
    Cancelled,
    RangeIgnored,
    Io(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InvalidCookie => write!(f, "cookie de sessão inválido"),
            Error::Http(e) => write!(f, "falha de rede: {e}"),
            Error::Status { status, detail } => write!(f, "HTTP {status}: {detail}"),
            Error::Body(e) => write!(f, "resposta inesperada: {e}"),
            Error::Cancelled => write!(f, "download cancelado"),
            Error::RangeIgnored => write!(f, "servidor ignorou Range; use download sequencial"),
            Error::Io(e) => write!(f, "falha de arquivo: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        Error::Http(e)
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.to_string())
    }
}

/// Resultado de um probe de tamanho via `GET Range: bytes=0-0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Probe {
    pub total: u64,
    pub partial: bool,
}

pub struct Client {
    http: reqwest::blocking::Client,
    base: String,
    cookie: String,
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Nunca imprimir o Cookie.
        f.debug_struct("Client").field("base", &self.base).finish_non_exhaustive()
    }
}

impl Client {
    pub fn new(base: &str, cookie: &str) -> Result<Self, Error> {
        if cookie.contains('\r') || cookie.contains('\n') || cookie.is_empty() {
            return Err(Error::InvalidCookie);
        }
        let http = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(30))
            .user_agent("AniGUI/0.1")
            .build()?;
        Ok(Self {
            http,
            base: base.trim_end_matches('/').to_owned(),
            cookie: cookie.to_owned(),
        })
    }

    pub fn list(&self, path: &str) -> Result<DirectoryListing, Error> {
        let url = format!("{}/api/files", self.base);
        let resp = self
            .http
            .get(url)
            .query(&[("path", path)])
            .header(reqwest::header::COOKIE, &self.cookie)
            .header(reqwest::header::ACCEPT, "application/json")
            .send()?;
        read_json(resp)
    }

    pub fn search(&self, q: &str) -> Result<SearchResponse, Error> {
        let url = format!("{}/api/search", self.base);
        let resp = self
            .http
            .get(url)
            .query(&[("q", q)])
            .header(reqwest::header::COOKIE, &self.cookie)
            .header(reqwest::header::ACCEPT, "application/json")
            .send()?;
        read_json(resp)
    }

    /// Tamanho sem baixar o arquivo. `HEAD` não funciona; usa `Range: bytes=0-0`.
    pub fn probe(&self, path: &str) -> Result<Probe, Error> {
        let url = format!("{}/api/download", self.base);
        let resp = self
            .http
            .get(url)
            .query(&[("path", path)])
            .header(reqwest::header::COOKIE, &self.cookie)
            .header(reqwest::header::RANGE, "bytes=0-0")
            .send()?;
        let status = resp.status();
        if !status.is_success() {
            return Err(status_error(resp));
        }
        let partial = status.as_u16() == 206;
        let total = resp
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_content_range)
            .ok_or_else(|| Error::Body("sem Content-Range válido".to_owned()))?;
        Ok(Probe { total, partial })
    }

    /// Baixa para `dest` com `.part` e retomada sequencial. Sem hash: só tamanho.
    pub fn download(
        &self,
        path: &str,
        dest: &std::path::Path,
        progress: &mut dyn FnMut(u64, u64),
        cancel: &std::sync::atomic::AtomicBool,
        pause: &std::sync::atomic::AtomicBool,
    ) -> Result<u64, Error> {
        use std::io::{Read, Write};
        use std::sync::atomic::Ordering;

        let total = self.probe(path)?.total;
        let mut part_os = dest.as_os_str().to_owned();
        part_os.push(".part");
        let part = std::path::PathBuf::from(part_os);
        let existing = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        if existing == total && total > 0 {
            std::fs::rename(&part, dest)?;
            progress(total, total);
            return Ok(total);
        }
        let start = existing.min(total);

        let url = format!("{}/api/download", self.base);
        let mut req = self
            .http
            .get(url)
            .query(&[("path", path)])
            .header(reqwest::header::COOKIE, &self.cookie)
            // Streaming: o timeout padrão de 30 s mataria arquivos grandes ou pausas longas.
            .timeout(Duration::from_secs(3600));
        if start > 0 {
            req = req.header(reqwest::header::RANGE, format!("bytes={start}-"));
        }
        let mut resp = req.send()?;
        if !resp.status().is_success() {
            return Err(status_error(resp));
        }

        let (mut done, mut file) = if resp.status().as_u16() == 206 {
            let from = resp
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(parse_content_range_start)
                .ok_or_else(|| Error::Body("206 sem Content-Range inicial".to_owned()))?;
            if from != start {
                return Err(Error::Body(format!("range começou em {from}, esperado {start}")));
            }
            let f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&part)?;
            (start, f)
        } else {
            // Servidor ignorou o Range: recomeça do zero para não misturar bytes.
            (0, std::fs::File::create(&part)?)
        };

        let mut buf = [0u8; 64 * 1024];
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            wait_pause(cancel, pause)?;
            let n = resp.read(&mut buf)?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])?;
            done += n as u64;
            progress(done, total);
        }
        file.flush()?;
        drop(file);
        if done != total {
            return Err(Error::Body(format!("tamanho final {done} != {total}")));
        }
        std::fs::rename(&part, dest)?;
        Ok(done)
    }

    /// Baixa em `ranges` partes paralelas, cada uma em `.part.N`, concatenando no fim.
    /// Retoma pelo tamanho de cada parte; cancelar deixa as partes para a próxima execução.
    pub fn download_parallel(
        &self,
        path: &str,
        dest: &std::path::Path,
        ranges: u32,
        progress: &(dyn Fn(u64, u64) + Send + Sync),
        cancel: &std::sync::atomic::AtomicBool,
        pause: &std::sync::atomic::AtomicBool,
    ) -> Result<u64, Error> {
        use std::io::{Read, Write};
        use std::sync::atomic::{AtomicU64, Ordering};

        let total = self.probe(path)?.total;
        if total == 0 {
            return Err(Error::Body("arquivo vazio".to_owned()));
        }
        let n = ranges.clamp(1, 8) as u64;
        let chunk = ((total + n - 1) / n).max(4 * 1024 * 1024);
        let mut chunks = Vec::new();
        let mut start = 0u64;
        while start < total {
            let end = (start + chunk).min(total) - 1;
            chunks.push((start, end));
            start = end + 1;
        }

        let done = AtomicU64::new(0);
        for (i, (s, e)) in chunks.iter().copied().enumerate() {
            let have = std::fs::metadata(part_path(dest, i)).map(|m| m.len()).unwrap_or(0);
            done.fetch_add(have.min(e - s + 1), Ordering::Relaxed);
        }
        progress(done.load(Ordering::Relaxed), total);

        let url = format!("{}/api/download", self.base);
        let cookie = self.cookie.clone();
        std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for (i, (s, e)) in chunks.iter().copied().enumerate() {
                let url = &url;
                let cookie = cookie.as_str();
                let done = &done;
                let cancel = &*cancel;
                let pause = &*pause;
                handles.push(scope.spawn(move || -> Result<(), Error> {
                    let part = part_path(dest, i);
                    let len = e - s + 1;
                    let have = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0).min(len);
                    if have == len {
                        return Ok(());
                    }
                    let from = s + have;
                    let http = reqwest::blocking::Client::builder()
                        .timeout(Duration::from_secs(3600))
                        .user_agent("AniGUI/0.1")
                        .build()?;
                    let mut resp = http
                        .get(url)
                        .query(&[("path", path)])
                        .header(reqwest::header::COOKIE, cookie)
                        .header(reqwest::header::RANGE, format!("bytes={from}-{e}"))
                        .send()?;
                    let status = resp.status();
                    if status.as_u16() == 200 {
                        return Err(Error::RangeIgnored);
                    }
                    if status.as_u16() != 206 {
                        return Err(status_error(resp));
                    }
                    let cr = resp
                        .headers()
                        .get(reqwest::header::CONTENT_RANGE)
                        .and_then(|v| v.to_str().ok())
                        .and_then(parse_content_range_start)
                        .ok_or_else(|| Error::Body("206 sem Content-Range".to_owned()))?;
                    if cr != from {
                        return Err(Error::Body(format!("range começou em {cr}, esperado {from}")));
                    }
                    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&part)?;
                    let mut buf = [0u8; 64 * 1024];
                    let mut got = have;
                    loop {
                        if cancel.load(Ordering::Relaxed) {
                            return Err(Error::Cancelled);
                        }
                        wait_pause(cancel, pause)?;
                        let k = resp.read(&mut buf)?;
                        if k == 0 {
                            break;
                        }
                        file.write_all(&buf[..k])?;
                        got += k as u64;
                        done.fetch_add(k as u64, Ordering::Relaxed);
                        progress(done.load(Ordering::Relaxed), total);
                    }
                    file.flush()?;
                    if got != len {
                        return Err(Error::Body(format!("parte {i} com {got} de {len} bytes")));
                    }
                    Ok(())
                }));
            }
            let mut first: Option<Error> = None;
            for handle in handles {
                match handle.join() {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => {
                        first.get_or_insert(e);
                    }
                    Err(_) => {
                        first.get_or_insert(Error::Body("thread de download falhou".to_owned()));
                    }
                }
            }
            match first {
                Some(e) => Err(e),
                None => Ok(()),
            }
        })?;

        let mut joined_os = dest.as_os_str().to_owned();
        joined_os.push(".part.final");
        let joined = std::path::PathBuf::from(joined_os);
        {
            let mut out = std::fs::File::create(&joined)?;
            for (i, (s, e)) in chunks.iter().copied().enumerate() {
                let part = part_path(dest, i);
                let len = std::fs::metadata(&part)?.len();
                if len != e - s + 1 {
                    return Err(Error::Body(format!("parte {i} incompleta")));
                }
                let mut input = std::fs::File::open(&part)?;
                std::io::copy(&mut input, &mut out)?;
                let _ = std::fs::remove_file(&part);
            }
            out.flush()?;
        }
        if std::fs::metadata(&joined)?.len() != total {
            return Err(Error::Body("arquivo concatenado com tamanho errado".to_owned()));
        }
        if dest.exists() {
            std::fs::remove_file(dest)?;
        }
        std::fs::rename(&joined, dest)?;
        Ok(total)
    }
}

fn part_path(dest: &std::path::Path, index: usize) -> std::path::PathBuf {
    let mut os = dest.as_os_str().to_owned();
    os.push(format!(".part.{index}"));
    std::path::PathBuf::from(os)
}

/// Pausa mantendo a conexão aberta; se o servidor derrubar, a próxima tentativa
/// retoma pelo `.part`. `shortcut`: pausa longa pode custar a conexão, aceitável.
fn wait_pause(
    cancel: &std::sync::atomic::AtomicBool,
    pause: &std::sync::atomic::AtomicBool,
) -> Result<(), Error> {
    use std::sync::atomic::Ordering;
    while pause.load(Ordering::Relaxed) {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        std::thread::sleep(Duration::from_millis(120));
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(Error::Cancelled);
    }
    Ok(())
}

fn read_json<T: for<'de> Deserialize<'de>>(resp: reqwest::blocking::Response) -> Result<T, Error> {
    if !resp.status().is_success() {
        return Err(status_error(resp));
    }
    resp.json::<T>().map_err(|e| Error::Body(e.to_string()))
}

fn status_error(resp: reqwest::blocking::Response) -> Error {
    let status = resp.status().as_u16();
    let body = resp.text().unwrap_or_default();
    let detail = serde_json::from_str::<ErrorDetail>(&body)
        .map(|d| match d {
            ErrorDetail::Text { detail } => detail,
            ErrorDetail::Validation { detail } => detail
                .first()
                .map(|v| v.msg.clone())
                .unwrap_or_else(|| "validação".to_owned()),
            ErrorDetail::Other(v) => v.to_string(),
        })
        .unwrap_or_else(|_| body.chars().take(200).collect());
    Error::Status { status, detail }
}

/// `Content-Range: bytes 0-0/52921308` -> 52921308. O 416 devolve o formato
/// não convencional (`bytes 0-0/TOTAL`), então quem chama decide pelo status.
pub fn parse_content_range(value: &str) -> Option<u64> {
    let total = value.rsplit('/').next()?.trim();
    if total == "*" {
        return None;
    }
    total.parse().ok()
}

/// `Content-Range: bytes 1048576-.../TOTAL` -> 1048576.
pub fn parse_content_range_start(value: &str) -> Option<u64> {
    let rest = value.strip_prefix("bytes ")?;
    rest.split('-').next()?.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_listing() {
        let listing: DirectoryListing = serde_json::from_str(
            r#"{
              "path": "Animes/Letra N/Naruto",
              "parent": "Animes",
              "files": [
                {"name": "Naruto - 01.mkv", "is_directory": false, "size": 52921308,
                 "modified": "2026-10-12T12:57:38", "extension": ".mkv"},
                {"name": "Instruções AniGUI.mp4", "is_directory": false, "size": 40381334,
                 "modified": "2026-10-03T20:09:42", "extension": ".mp4"}
              ]
            }"#,
        )
        .unwrap();
        assert_eq!(listing.parent.as_deref(), Some("Animes"));
        assert_eq!(listing.files.len(), 2);
        assert_eq!(listing.files[0].size, 52_921_308);
        assert_eq!(listing.files[0].modified, "2026-10-12T12:57:38");
        assert_eq!(listing.files[1].name, "Instruções AniGUI.mp4");
        assert_eq!(listing.files[1].extension.as_deref(), Some(".mp4"));
    }

    #[test]
    fn parses_search_and_preserves_trailing_space() {
        let search: SearchResponse = serde_json::from_str(
            r#"{
              "query": "Naruto",
              "results": [
                {"name": "Naruto", "path": "Animes/Letra N/Naruto", "kind": "anime"},
                {"name": "Narue no Sekai ", "path": "Animes/Letra N/Narue no Sekai ", "kind": "anime"}
              ]
            }"#,
        )
        .unwrap();
        assert_eq!(search.results.len(), 2);
        assert!(search.results[1].name.ends_with(' '));
        assert_eq!(search.results[1].path, "Animes/Letra N/Narue no Sekai ");
    }

    #[test]
    fn parses_error_details() {
        let unauth: ErrorDetail =
            serde_json::from_str(r#"{"detail": "Not authenticated. Please log in."}"#).unwrap();
        match unauth {
            ErrorDetail::Text { detail } => assert_eq!(detail, "Not authenticated. Please log in."),
            _ => panic!("esperava detail string"),
        }
        let validation: ErrorDetail = serde_json::from_str(
            r#"{"detail": [{"type": "missing", "loc": ["query", "path"],
                            "msg": "Field required", "input": null}]}"#,
        )
        .unwrap();
        match validation {
            ErrorDetail::Validation { detail } => {
                assert_eq!(detail[0].kind, "missing");
                assert_eq!(detail[0].msg, "Field required");
            }
            _ => panic!("esperava validation"),
        }
    }

    #[test]
    fn parses_content_range() {
        assert_eq!(parse_content_range("bytes 0-0/52921308"), Some(52_921_308));
        assert_eq!(parse_content_range("bytes 52921307-52921307/52921308"), Some(52_921_308));
        assert_eq!(parse_content_range("bytes 0-0/*"), None);
        assert_eq!(parse_content_range("lixo"), None);
    }

    #[test]
    fn rejects_cookie_injection_and_empty() {
        assert!(Client::new(default_base(), "").is_err());
        assert!(Client::new(default_base(), "a=1\r\nX: y").is_err());
        assert!(Client::new(default_base(), "a=1").is_ok());
    }

    #[test]
    fn builds_without_double_slash() {
        let c = Client::new(&format!("{}/", default_base()), "a=1").unwrap();
        assert_eq!(c.base, default_base());
    }

    fn temp_dest(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("anigui-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("file.bin")
    }

    /// Servidor local mínimo: probe 0-0 sempre 206; download honra ou ignora o Range.
    fn serve(body: Vec<u8>, honor_range: bool) -> (String, std::thread::JoinHandle<()>) {
        serve_n(body, honor_range, 2)
    }

    fn serve_n(body: Vec<u8>, honor_range: bool, requests: usize) -> (String, std::thread::JoinHandle<()>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            for _ in 0..requests {
                let Ok((mut s, _)) = listener.accept() else { return };
                let mut req = Vec::new();
                let mut buf = [0u8; 1024];
                loop {
                    let n = s.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    req.extend_from_slice(&buf[..n]);
                    if req.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                let text = String::from_utf8_lossy(&req).to_lowercase();
                let range = text
                    .lines()
                    .find_map(|l| l.strip_prefix("range:"))
                    .map(|v| v.trim().to_owned());
                let total = body.len() as u64;
                let (start, end, status) = match range.as_deref() {
                    Some(r) if r.starts_with("bytes=") => {
                        let spec = &r[6..];
                        let (a, b) = spec.split_once('-').unwrap_or((spec, ""));
                        let start: u64 = a.parse().unwrap_or(0);
                        if start == 0 && b == "0" {
                            (0, 0, 206u16)
                        } else if honor_range {
                            let end = if b.is_empty() {
                                total - 1
                            } else {
                                b.parse().unwrap_or(total - 1)
                            };
                            (start, end, 206)
                        } else {
                            (0, total - 1, 200)
                        }
                    }
                    _ => (0, total - 1, 200),
                };
                let slice = &body[start as usize..=end as usize];
                let extra = if status == 206 {
                    format!("Content-Range: bytes {start}-{end}/{total}\r\n")
                } else {
                    String::new()
                };
                let head = format!(
                    "HTTP/1.1 {status} {}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\n{extra}Connection: close\r\n\r\n",
                    if status == 206 { "Partial Content" } else { "OK" },
                    slice.len()
                );
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(slice);
            }
        });
        (format!("http://{addr}"), handle)
    }

    fn body() -> Vec<u8> {
        (0..200_000u32).map(|i| (i % 251) as u8).collect()
    }

    #[test]
    fn downloads_fresh_file_sequentially() {
        let data = body();
        let (base, server) = serve(data.clone(), true);
        let client = Client::new(&base, "a=1").unwrap();
        let dest = temp_dest("fresh");
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let pause = std::sync::atomic::AtomicBool::new(false);
        let mut last = 0;
        client.download("x", &dest, &mut |d, _| last = d, &cancel, &pause).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        assert_eq!(last, data.len() as u64);
        server.join().unwrap();
    }

    #[test]
    fn resumes_from_part_with_range() {
        let data = body();
        let (base, server) = serve(data.clone(), true);
        let client = Client::new(&base, "a=1").unwrap();
        let dest = temp_dest("resume");
        let part = std::path::PathBuf::from(format!("{}.part", dest.display()));
        std::fs::write(&part, &data[..5]).unwrap();
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let pause = std::sync::atomic::AtomicBool::new(false);
        client.download("x", &dest, &mut |_, _| {}, &cancel, &pause).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        server.join().unwrap();
    }

    #[test]
    fn restarts_when_server_ignores_range() {
        let data = body();
        let (base, server) = serve(data.clone(), false);
        let client = Client::new(&base, "a=1").unwrap();
        let dest = temp_dest("ignored");
        let part = std::path::PathBuf::from(format!("{}.part", dest.display()));
        std::fs::write(&part, &data[..5]).unwrap();
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let pause = std::sync::atomic::AtomicBool::new(false);
        client.download("x", &dest, &mut |_, _| {}, &cancel, &pause).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        server.join().unwrap();
    }

    fn big_body() -> Vec<u8> {
        (0..10 * 1024 * 1024u32).map(|i| (i % 251) as u8).collect()
    }

    #[test]
    fn parallel_download_concatenates_and_cleans_parts() {
        use std::sync::atomic::{AtomicU64, Ordering};
        let data = big_body();
        let (base, server) = serve_n(data.clone(), true, 3);
        let client = Client::new(&base, "a=1").unwrap();
        let dest = temp_dest("parallel");
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let pause = std::sync::atomic::AtomicBool::new(false);
        let last = AtomicU64::new(0);
        client
            .download_parallel("x", &dest, 2, &|d, _| {
                last.store(d, Ordering::Relaxed);
            }, &cancel, &pause)
            .unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        assert_eq!(last.load(Ordering::Relaxed), data.len() as u64);
        assert!(!std::path::PathBuf::from(format!("{}.part.0", dest.display())).exists());
        assert!(!std::path::PathBuf::from(format!("{}.part.1", dest.display())).exists());
        server.join().unwrap();
    }

    #[test]
    fn pause_holds_stream_until_released() {
        use std::sync::Arc;
        use std::sync::atomic::Ordering;

        let data = body();
        let (base, server) = serve(data.clone(), true);
        let client = Client::new(&base, "a=1").unwrap();
        let dest = temp_dest("paused");
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let pause = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let (d, c, p) = (dest.clone(), cancel.clone(), pause.clone());
        let worker = std::thread::spawn(move || client.download("x", &d, &mut |_, _| {}, &c, &p));
        std::thread::sleep(Duration::from_millis(250));
        assert!(!dest.exists(), "pausado não pode concluir");
        pause.store(false, Ordering::Relaxed);
        worker.join().unwrap().unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        server.join().unwrap();
    }

    #[test]
    fn parallel_resumes_each_part() {
        let data = big_body();
        let (base, server) = serve_n(data.clone(), true, 3);
        let client = Client::new(&base, "a=1").unwrap();
        let dest = temp_dest("parallel-resume");
        let part0 = std::path::PathBuf::from(format!("{}.part.0", dest.display()));
        std::fs::write(&part0, &data[..100_000]).unwrap();
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let pause = std::sync::atomic::AtomicBool::new(false);
        client
            .download_parallel("x", &dest, 2, &|_, _| {}, &cancel, &pause)
            .unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        server.join().unwrap();
    }

    #[test]
    fn parallel_reports_ignored_range() {
        let data = big_body();
        let (base, server) = serve_n(data, false, 3);
        let client = Client::new(&base, "a=1").unwrap();
        let dest = temp_dest("parallel-ignored");
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let pause = std::sync::atomic::AtomicBool::new(false);
        let result = client.download_parallel("x", &dest, 2, &|_, _| {}, &cancel, &pause);
        assert!(matches!(result, Err(Error::RangeIgnored)));
        server.join().unwrap();
    }
}
