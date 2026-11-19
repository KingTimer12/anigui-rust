//! Cofre da sessão: AES-256-GCM em arquivo, chave no cofre do SO (Credential Manager/Keychain/Secret Service).

use std::path::PathBuf;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rand::RngCore;

const SERVICE: &str = "AniGUI";
const USER: &str = "session-key";

pub fn save(json: &str) -> Result<(), String> {
    let key = key()?;
    let blob = seal(&key, json.as_bytes());
    let path = file();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("criar {dir:?}: {e}"))?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, blob).map_err(|e| format!("gravar cofre: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("publicar cofre: {e}"))?;
    Ok(())
}

pub fn load() -> Result<Option<String>, String> {
    let path = file();
    let blob = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("ler cofre: {e}")),
    };
    let key = key()?;
    open(&key, &blob)
        .map(Some)
        .ok_or_else(|| "cofre ilegível ou chave trocada".to_owned())
}

pub fn clear() {
    let _ = std::fs::remove_file(file());
}

fn file() -> PathBuf {
    data_dir().join("session.bin")
}

pub(crate) fn data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join("Library/Application Support"))
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(all(unix, not(target_os = "macos")))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(|h| PathBuf::from(h).join(".local/share"))
                .unwrap_or_else(std::env::temp_dir)
        });
    base.join("AniGUI")
}

fn key() -> Result<[u8; 32], String> {
    let entry = keyring::Entry::new(SERVICE, USER).map_err(|e| format!("cofre do SO: {e}"))?;
    if let Ok(text) = entry.get_password() {
        let bytes = STANDARD.decode(text).map_err(|_| "chave inválida no cofre".to_owned())?;
        if bytes.len() == 32 {
            let mut key = [0u8; 32];
            key.copy_from_slice(&bytes);
            return Ok(key);
        }
    }
    let mut key = [0u8; 32];
    rand::rng().fill_bytes(&mut key);
    entry
        .set_password(&STANDARD.encode(key))
        .map_err(|e| format!("gravar chave no cofre: {e}"))?;
    Ok(key)
}

pub(crate) fn seal(key: &[u8; 32], plain: &[u8]) -> Vec<u8> {
    let cipher = Aes256Gcm::new_from_slice(key).expect("chave de 32 bytes");
    let mut nonce = [0u8; 12];
    rand::rng().fill_bytes(&mut nonce);
    let ct = cipher.encrypt(Nonce::from_slice(&nonce), plain).expect("AES-GCM");
    let mut out = Vec::with_capacity(12 + ct.len());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    out
}

pub(crate) fn open(key: &[u8; 32], blob: &[u8]) -> Option<String> {
    if blob.len() <= 12 {
        return None;
    }
    let cipher = Aes256Gcm::new_from_slice(key).ok()?;
    let pt = cipher.decrypt(Nonce::from_slice(&blob[..12]), &blob[12..]).ok()?;
    String::from_utf8(pt).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seals_and_opens() {
        let key = [7u8; 32];
        let blob = seal(&key, br#"{"access_token":"x"}"#);
        assert_eq!(open(&key, &blob).as_deref(), Some(r#"{"access_token":"x"}"#));
    }

    #[test]
    fn wrong_key_or_truncated_fails() {
        let blob = seal(&[1u8; 32], b"segredo");
        assert!(open(&[2u8; 32], &blob).is_none());
        assert!(open(&[1u8; 32], &blob[..5]).is_none());
    }

    #[test]
    fn nonce_is_random_per_save() {
        let key = [1u8; 32];
        assert_ne!(seal(&key, b"a"), seal(&key, b"a"));
    }
}
