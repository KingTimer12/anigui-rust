//! URLs do cliente, lidas de `client.config.json` (embutido no binário).

use std::sync::OnceLock;

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientConfig {
    #[allow(dead_code)] // siteUrl fica carregado na config para uso futuro
    pub site_url: String,
    pub nuvem_url: String,
    pub supabase_url: String,
    /// Application ID do Discord Developer Portal (Rich Presence); vazio desliga.
    #[serde(default)]
    pub discord_client_id: String,
}

static CONFIG: OnceLock<ClientConfig> = OnceLock::new();

fn clean_url(raw: &str) -> String {
    raw.trim().trim_end_matches('/').to_owned()
}

pub fn get() -> &'static ClientConfig {
    CONFIG.get_or_init(|| {
        let mut c: ClientConfig = serde_json::from_str(include_str!("../client.config.json"))
            .expect("client.config.json inválido");
        c.site_url = clean_url(&c.site_url);
        c.nuvem_url = clean_url(&c.nuvem_url);
        c.supabase_url = clean_url(&c.supabase_url);
        c
    })
}

pub fn nuvem_url() -> &'static str {
    &get().nuvem_url
}

pub fn supabase_url() -> &'static str {
    &get().supabase_url
}

pub fn discord_client_id() -> &'static str {
    get().discord_client_id.trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_parses() {
        for raw in [get().site_url.as_str(), nuvem_url(), supabase_url()] {
            assert!(raw.starts_with("https://"), "URL esperada com https://: {raw}");
            assert!(!raw.ends_with('/'));
            let parsed = url::Url::parse(raw).expect("URL válida na config");
            assert!(parsed.host_str().is_some());
        }
    }
}
