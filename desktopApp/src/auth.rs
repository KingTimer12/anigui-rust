//! OAuth PKCE do Anitsu via Supabase (Discord), com callback fixo em `127.0.0.1:3000`.
//! Sessão é um JSON do Supabase; o Cookie da nuvem é esse JSON em base64url, fatiado.

use std::fmt;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand::RngCore;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::Url;

fn auth_base() -> &'static str {
    crate::config::supabase_url()
}
/// Chave anon pública do cliente Anitsu (não é segredo de usuário).
pub const ANON_KEY: &str = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJyb2xlIjoiYW5vbiIsImlzcyI6InN1cGFiYXNlIiwiaWF0IjoxNzkxNzMwNDI5LCJleHAiOjE5NDk0MTA0Mjl9.vVKdnGvA4q4lZyZlLzQeO7qjc3J8kUlfnEke495fgjU";
pub const REDIRECT: &str = "http://localhost:3000/auth/callback";
const CHUNK: usize = 3000;
const LOGIN_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Debug)]
pub enum Error {
    PortBusy,
    Timeout,
    Denied(String),
    Net(String),
    Shape(String),
    Browser(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::PortBusy => write!(f, "porta 3000 ocupada (feche o AniGUI antigo?)"),
            Error::Timeout => write!(f, "login expirou sem callback"),
            Error::Denied(e) => write!(f, "login recusado: {e}"),
            Error::Net(e) => write!(f, "falha de rede: {e}"),
            Error::Shape(e) => write!(f, "resposta de sessão inesperada: {e}"),
            Error::Browser(e) => write!(f, "não foi possível abrir o navegador: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl Error {
    /// Token recusado pelo servidor: repetir com a mesma sessão salva nunca vai funcionar.
    pub fn is_auth(&self) -> bool {
        matches!(self, Error::Denied(_))
    }
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn pkce_pair() -> (String, String) {
    let mut raw = [0u8; 48];
    rand::rng().fill_bytes(&mut raw);
    let verifier = URL_SAFE_NO_PAD.encode(raw);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    (verifier, challenge)
}

#[allow(dead_code)] // usado nos testes de vetor PKCE
pub fn challenge_for(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

pub fn authorize_url(challenge: &str) -> String {
    let mut url = Url::parse(&format!("{}/auth/v1/authorize", auth_base())).expect("URL da config");
    url.query_pairs_mut()
        .append_pair("provider", "discord")
        .append_pair("redirect_to", REDIRECT)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "s256");
    url.into()
}

/// Prepara o login: porta do callback, URL de autorização e verifier do PKCE.
pub fn login_begin() -> Result<(TcpListener, String, String), Error> {
    let listener = TcpListener::bind("127.0.0.1:3000").map_err(|_| Error::PortBusy)?;
    listener.set_nonblocking(true).map_err(|e| Error::Net(e.to_string()))?;
    let (verifier, challenge) = pkce_pair();
    let url = authorize_url(&challenge);
    Ok((listener, url, verifier))
}

/// Espera o navegador voltar no callback e troca o código pela sessão.
pub fn login_wait(listener: &TcpListener, verifier: &str) -> Result<Value, Error> {
    let code = wait_for_code(listener)?;
    exchange(&code, verifier)
}

/// Igual a `login_wait`, mas abre a URL por um meio próprio (teste manual/CI).
pub fn login_with_opener(open: impl FnOnce(&str) -> Result<(), Error>) -> Result<Value, Error> {
    let (listener, url, verifier) = login_begin()?;
    open(&url)?;
    login_wait(&listener, &verifier)
}

/// Abre a URL no navegador padrão.
///
/// No Windows vai por `rundll32 url.dll,FileProtocolHandler`, que roda em outro processo e entrega
/// o URL inteiro (com `?`/`&`) ao handler padrão. As alternativas falharam medidas nesta máquina:
/// o crate `webbrowser` executa a linha de comando da associação do protocolo `http` e não abre
/// nada (mas devolve Ok, deixando o login parado em "Aguardando autorização"); `ShellExecuteW`
/// daqui devolveu 42 sem abrir; e `cmd /c start` corta o URL no `&`.
pub fn open_url(url: &str) -> Result<(), Error> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|e| Error::Browser(e.to_string()))
    }
    #[cfg(not(target_os = "windows"))]
    {
        webbrowser::open(url).map(|_| ()).map_err(|e| Error::Browser(e.to_string()))
    }
}

fn wait_for_code(listener: &TcpListener) -> Result<String, Error> {
    let deadline = Instant::now() + LOGIN_TIMEOUT;
    while Instant::now() < deadline {
        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut buf = [0u8; 8192];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let target = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/");
                if !target.starts_with("/auth/callback") {
                    respond(&mut stream, "404 Not Found", "não encontrado");
                    continue;
                }
                let parsed = match Url::parse(&format!("http://127.0.0.1{target}")) {
                    Ok(u) => u,
                    Err(_) => {
                        respond(&mut stream, "400 Bad Request", "pedido inválido");
                        continue;
                    }
                };
                let mut code = None;
                let mut denied = None;
                for (k, v) in parsed.query_pairs() {
                    match k.as_ref() {
                        "code" => code = Some(v.into_owned()),
                        "error" | "error_description" => denied = Some(v.into_owned()),
                        _ => {}
                    }
                }
                if let Some(reason) = denied {
                    respond(&mut stream, "200 OK", "Login cancelado. Volte ao AniGUI.");
                    return Err(Error::Denied(reason));
                }
                if let Some(code) = code {
                    respond(&mut stream, "200 OK", "Login concluído. Pode fechar esta aba.");
                    return Ok(code);
                }
                respond(&mut stream, "400 Bad Request", "callback sem código");
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(200));
            }
            Err(e) => return Err(Error::Net(e.to_string())),
        }
    }
    Err(Error::Timeout)
}

fn respond(stream: &mut std::net::TcpStream, status: &str, message: &str) {
    let body = format!(
        "<!doctype html><meta charset=\"utf-8\"><title>AniGUI</title>\
         <body style=\"background:#0a0a0c;color:#dbdcdd;font:16px sans-serif;\
         display:grid;place-items:center;height:100vh;margin:0\">{message}</body>"
    );
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

fn exchange(code: &str, verifier: &str) -> Result<Value, Error> {
    let http = reqwest::blocking::Client::new();
    let resp = http
        .post(format!("{}/auth/v1/token?grant_type=pkce", auth_base()))
        .header("apikey", ANON_KEY)
        .header("Authorization", format!("Bearer {ANON_KEY}"))
        .json(&json!({ "auth_code": code, "code_verifier": verifier }))
        .send()
        .map_err(|e| Error::Net(e.to_string()))?;
    let status = resp.status();
    let body: Value = resp.json().map_err(|e| Error::Net(e.to_string()))?;
    if !status.is_success() {
        let msg = body["error_description"]
            .as_str()
            .or_else(|| body["msg"].as_str())
            .unwrap_or("token recusado");
        return Err(Error::Denied(msg.to_owned()));
    }
    normalize(body)
}

pub fn refresh(session: &Value) -> Result<Value, Error> {
    let token = session["refresh_token"]
        .as_str()
        .ok_or_else(|| Error::Shape("sessão sem refresh_token".to_owned()))?;
    let http = reqwest::blocking::Client::new();
    let resp = http
        .post(format!("{}/auth/v1/token?grant_type=refresh_token", auth_base()))
        .header("apikey", ANON_KEY)
        .header("Authorization", format!("Bearer {ANON_KEY}"))
        .json(&json!({ "refresh_token": token }))
        .send()
        .map_err(|e| Error::Net(e.to_string()))?;
    let status = resp.status();
    let body: Value = resp.json().map_err(|e| Error::Net(e.to_string()))?;
    if !status.is_success() {
        return Err(Error::Denied(
            body["error_description"]
                .as_str()
                .unwrap_or("refresh recusado")
                .to_owned(),
        ));
    }
    normalize(merge_refresh(session, body))
}

fn normalize(mut v: Value) -> Result<Value, Error> {
    if v["access_token"].as_str().is_none() {
        return Err(Error::Shape("sem access_token".to_owned()));
    }
    if v["refresh_token"].as_str().is_none() {
        return Err(Error::Shape("sem refresh_token".to_owned()));
    }
    if v["expires_at"].as_i64().is_none() {
        let ttl = v["expires_in"].as_i64().unwrap_or(3600);
        v["expires_at"] = json!(now() + ttl);
    }
    Ok(v)
}

/// Refresh pode não devolver `user`/provedor; preserva o que a sessão antiga tinha.
pub fn merge_refresh(old: &Value, mut new: Value) -> Value {
    for key in ["user", "provider_token", "provider_refresh_token", "token_type"] {
        if new.get(key).is_none() || new[key].is_null() {
            if let Some(v) = old.get(key) {
                new[key] = v.clone();
            }
        }
    }
    new
}

pub fn needs_refresh(session: &Value, now: i64) -> bool {
    match session["expires_at"].as_i64() {
        Some(exp) => exp <= now + 120,
        None => true,
    }
}

/// Cookie da nuvem: `base64-<json base64url>` fatiado em até 3000 chars por fragmento.
pub fn cookie_from_session(session: &Value) -> Result<String, Error> {
    let json = serde_json::to_vec(session).map_err(|e| Error::Shape(e.to_string()))?;
    let encoded = format!("base64-{}", URL_SAFE_NO_PAD.encode(json));
    let mut parts = Vec::new();
    for (i, chunk) in encoded.as_bytes().chunks(CHUNK).enumerate() {
        let chunk = std::str::from_utf8(chunk).map_err(|e| Error::Shape(e.to_string()))?;
        parts.push(format!("sb-auth-auth-token.{i}={chunk}"));
    }
    Ok(parts.join("; "))
}

#[allow(dead_code)] // usado no teste de ida e volta do Cookie
pub fn session_from_cookie(cookie: &str) -> Option<Value> {
    let mut parts: Vec<(usize, &str)> = Vec::new();
    for piece in cookie.split(';') {
        let piece = piece.trim();
        let (name, value) = piece.split_once('=')?;
        let idx = name.strip_prefix("sb-auth-auth-token.")?.parse().ok()?;
        parts.push((idx, value));
    }
    parts.sort_by_key(|(i, _)| *i);
    let joined: String = parts.into_iter().map(|(_, v)| v).collect();
    let raw = joined.strip_prefix("base64-")?;
    let json = URL_SAFE_NO_PAD.decode(raw).ok()?;
    serde_json::from_slice(&json).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_known_vector() {
        assert_eq!(challenge_for("test"), "n4bQgYhMfWWaL-qgxVrQFaO_TxsrC4Is0V1sFbDwCgg");
        let (v, c) = pkce_pair();
        assert_eq!(v.len(), 64);
        assert_eq!(c, challenge_for(&v));
    }

    #[test]
    fn authorize_url_encodes_redirect() {
        let url = authorize_url("abc");
        assert!(url.contains("provider=discord"));
        assert!(url.contains("code_challenge_method=s256"));
        assert!(url.contains("redirect_to=http%3A%2F%2Flocalhost%3A3000%2Fauth%2Fcallback"));
    }

    #[test]
    fn cookie_roundtrip_and_chunking() {
        let session = json!({
            "access_token": "a".repeat(5000),
            "refresh_token": "r1",
            "token_type": "bearer",
            "expires_at": 1_900_000_000i64,
            "user": {"id": "u", "email": null}
        });
        let cookie = cookie_from_session(&session).unwrap();
        assert!(cookie.starts_with("sb-auth-auth-token.0="));
        assert!(cookie.contains("; sb-auth-auth-token.1="));
        let back = session_from_cookie(&cookie).unwrap();
        assert_eq!(back["access_token"], session["access_token"]);
        assert_eq!(back["user"]["id"], "u");
    }

    #[test]
    fn expiry_and_merge() {
        let old = json!({
            "access_token": "a1",
            "refresh_token": "r1",
            "expires_at": 100i64,
            "user": {"id": "u"}
        });
        assert!(needs_refresh(&old, 0));
        assert!(!needs_refresh(&old, -50));
        let new = json!({"access_token": "a2", "refresh_token": "r2", "expires_in": 3600});
        let merged = merge_refresh(&old, new);
        let merged = normalize(merged).unwrap();
        assert_eq!(merged["access_token"], "a2");
        assert_eq!(merged["refresh_token"], "r2");
        assert_eq!(merged["user"]["id"], "u");
        assert!(merged["expires_at"].as_i64().unwrap() > now());
        assert!(!needs_refresh(&merged, now()));
    }

    #[test]
    fn recusa_de_token_nao_pede_retry() {
        // Só token recusado tira o usuário do app; erro de rede/tempo aceita "tentar de novo".
        assert!(Error::Denied("Invalid Refresh Token".to_owned()).is_auth());
        assert!(!Error::Net("timed out".to_owned()).is_auth());
        assert!(!Error::Shape("sem access_token".to_owned()).is_auth());
    }

    #[test]
    fn rejects_session_without_tokens() {
        assert!(normalize(json!({"user": {}})).is_err());
        assert!(normalize(json!({"access_token": "a", "refresh_token": "r"})).is_ok());
    }
}
