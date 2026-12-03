//! URLs do cliente, lidas de `client.config.json` (embutido no binário).

#![allow(dead_code)] // site_url ainda sem uso

use std::sync::OnceLock;

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientConfig {
    pub site_url: String,
    pub nuvem_url: String,
    pub supabase_url: String,
}

static CONFIG: OnceLock<ClientConfig> = OnceLock::new();

pub fn get() -> &'static ClientConfig {
    CONFIG.get_or_init(|| {
        let mut c: ClientConfig = serde_json::from_str(include_str!("../client.config.json"))
            .expect("client.config.json inválido");
        for u in [&mut c.site_url, &mut c.nuvem_url, &mut c.supabase_url] {
            while u.ends_with('/') {
                u.pop();
            }
        }
        c
    })
}

pub fn site_url() -> &'static str {
    &get().site_url
}

pub fn nuvem_url() -> &'static str {
    &get().nuvem_url
}

pub fn supabase_url() -> &'static str {
    &get().supabase_url
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_parses() {
        assert!(nuvem_url().starts_with("https://"));
        assert!(supabase_url().starts_with("https://"));
        assert!(site_url().starts_with("https://"));
    }
}
