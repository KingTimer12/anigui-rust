//! Catálogo e busca local do acervo.
//!
//! Fonte: o worker do catálogo legado (`aniapi.kingvegeta.workers.dev`), que já
//! entrega todos os animes com metadados do Jikan. Uma carga completa custa 6
//! requisições e fica em cache por 4 h; a nuvem Anitsu só é tocada ao abrir uma
//! pasta ou baixar, então não há varredura repetida no acervo.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const WORKER: &str = "https://aniapi.kingvegeta.workers.dev";
pub const CACHE_SECS: i64 = 4 * 3600;

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct Entry {
    pub id: i64,
    pub name: String,
    pub path: String,
    pub title: String,
    pub year: Option<i64>,
    pub score: Option<f64>,
    pub episodes: Option<i64>,
    pub image: String,
}

impl Entry {
    /// Caminho completo na nuvem: `path` + `/` + `name`.
    pub fn folder(&self) -> String {
        if self.path.is_empty() {
            self.name.clone()
        } else {
            format!("{}/{}", self.path, self.name)
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Cache {
    fetched_at: i64,
    entries: Vec<Entry>,
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn http() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(90))
        .user_agent("AniGUI/0.3")
        .build()
        .map_err(|e| e.to_string())
}

/// Lê o cache se ainda estiver dentro da validade. Nunca falha por cache ausente.
pub fn load_cache(max_age: i64) -> Option<Vec<Entry>> {
    let raw = std::fs::read_to_string(file()).ok()?;
    let cache: Cache = serde_json::from_str(&raw).ok()?;
    (now() - cache.fetched_at <= max_age && !cache.entries.is_empty()).then_some(cache.entries)
}

fn save_cache(entries: &[Entry]) -> Result<(), String> {
    let text = serde_json::to_string(&Cache { fetched_at: now(), entries: entries.to_vec() })
        .map_err(|e| e.to_string())?;
    if let Some(dir) = file().parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(file(), text).map_err(|e| e.to_string())
}

fn file() -> std::path::PathBuf {
    crate::vault::data_dir().join("catalog.json")
}

/// Busca o catálogo inteiro no worker, paginando de 1000 em 1000.
pub fn fetch(report: &mut dyn FnMut(usize, usize)) -> Result<Vec<Entry>, String> {
    let http = http()?;
    let mut out: Vec<Entry> = Vec::new();
    let mut total;
    let mut page = 1u32;
    loop {
        let resp = http
            .get(format!("{WORKER}/api/catalog"))
            .query(&[("page", page.to_string()), ("limit", "1000".to_owned())])
            .send()
            .map_err(|e| format!("catálogo: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("catálogo: HTTP {}", resp.status().as_u16()));
        }
        let body: serde_json::Value = resp.json().map_err(|e| format!("catálogo: {e}"))?;
        total = body["total"].as_u64().unwrap_or(0) as usize;
        let Some(items) = body["animes"].as_array() else { break };
        if items.is_empty() {
            break;
        }
        for item in items {
            let Some(id) = item["id"].as_i64() else { continue };
            let Some(name) = item["name"].as_str() else { continue };
            if name.trim().is_empty() {
                continue;
            }
            let jikan = match &item["jikan"] {
                serde_json::Value::String(s) => serde_json::from_str::<serde_json::Value>(s).unwrap_or_default(),
                v => v.clone(),
            };
            let title = jikan["title_english"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| jikan["title"].as_str())
                .unwrap_or(name)
                .to_owned();
            let image = jikan["images"]["jpg"]["image_url"]
                .as_str()
                .or_else(|| jikan["images"]["jpg"]["small_image_url"].as_str())
                .unwrap_or_default()
                .to_owned();
            let year = jikan["year"]
                .as_i64()
                .or_else(|| jikan["aired"]["prop"]["from"]["year"].as_i64());
            out.push(Entry {
                id,
                name: name.to_owned(),
                path: item["path"].as_str().unwrap_or("").to_owned(),
                title,
                year,
                score: jikan["score"].as_f64(),
                episodes: jikan["episodes"].as_i64(),
                image,
            });
        }
        report(out.len(), total.max(out.len()));
        if out.len() >= total {
            break;
        }
        page += 1;
        if page > 12 {
            break;
        }
    }
    if out.is_empty() {
        return Err("catálogo vazio".to_owned());
    }
    let _ = save_cache(&out);
    Ok(out)
}

/// `true` se o texto contém a consulta normalizada ou todas as palavras dela.
pub fn matches(text: &str, query: &str) -> bool {
    let n = normalize(text);
    let q = normalize(query);
    if q.is_empty() {
        return true;
    }
    if n.contains(&q) {
        return true;
    }
    let words: Vec<String> = query.split_whitespace().map(normalize).filter(|w| !w.is_empty()).collect();
    words.len() > 1 && words.iter().all(|w| n.contains(w))
}

/// Minúsculas sem acentos latinos nem pontuação: `Re:Zero` → `rezero`, `Pokémon` → `pokemon`.
/// Dobra só caracteres latinos para não alterar kanas japoneses (ex.: `が` ≠ `か`).
pub fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.to_lowercase().chars().filter(|c| c.is_alphanumeric()) {
        match c {
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            'ß' => out.push_str("ss"),
            'ĳ' => out.push_str("ij"),
            _ => out.push(fold_latin(c)),
        }
    }
    out
}

/// Primeira letra/dígito para o índice A–Z do catálogo, dobrando acentos latinos (`É` → `E`).
pub fn initial_letter(s: &str) -> Option<char> {
    let ch = s.chars().find(|c| c.is_alphanumeric())?;
    let lower = ch.to_lowercase().next()?;
    let ascii = match lower {
        'æ' => 'a',
        'œ' => 'o',
        'ß' => 's',
        'ĳ' => 'i',
        other => fold_latin(other),
    };
    Some(ascii.to_ascii_uppercase())
}

fn fold_latin(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' | 'đ' => 'd',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' | 'ħ' => 'h',
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' | 'ŋ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' => 's',
        'ţ' | 'ť' | 'ŧ' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        _ => c,
    }
}

/// Busca local: exata > prefixo > contém > todas as palavras. Nada de aproximate
/// do servidor, que devolvia `Radiant` para `re:zero`.
pub fn search<'a>(entries: &'a [Entry], query: &str) -> Vec<&'a Entry> {
    let qn = normalize(query);
    if qn.is_empty() {
        return Vec::new();
    }
    let words: Vec<String> = query.split_whitespace().map(normalize).filter(|w| !w.is_empty()).collect();
    let mut hits: Vec<(i32, &Entry)> = Vec::new();
    for entry in entries {
        let mut best = 0;
        for field in [&entry.name, &entry.title] {
            let n = normalize(field);
            if n.is_empty() {
                continue;
            }
            let score = if n == qn {
                1000
            } else if n.starts_with(&qn) {
                800 - (n.len() as i32 - qn.len() as i32).min(100)
            } else if qn.starts_with(&n) && n.len() >= 3 {
                700 - (qn.len() as i32 - n.len() as i32).min(100)
            } else if let Some(pos) = n.find(&qn) {
                600 - (pos as i32).min(100)
            } else if words.len() > 1 && words.iter().all(|w| n.contains(w)) {
                400
            } else {
                0
            };
            best = best.max(score);
        }
        if best > 0 {
            hits.push((best, entry));
        }
    }
    hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.title.to_lowercase().cmp(&b.1.title.to_lowercase())));
    hits.into_iter().map(|(_, e)| e).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: i64, name: &str, title: &str) -> Entry {
        Entry { id, name: name.to_owned(), title: title.to_owned(), ..Entry::default() }
    }

    #[test]
    fn normalize_ignores_punctuation_and_case() {
        assert_eq!(normalize("Re:Zero"), "rezero");
        assert_eq!(normalize("re zero"), "rezero");
        assert_eq!(normalize("Re-Zero kara Hajimeru"), "rezerokarahajimeru");
    }

    #[test]
    fn search_prefers_exact_over_fuzzy_noise() {
        let entries = vec![
            entry(1, "Radiant", "Radiant"),
            entry(2, "Re-Kan", "Re-Kan"),
            entry(3, "Re-Zero kara Hajimeru Isekai Seikatsu", "Re:Zero kara Hajimeru Isekai Seikatsu"),
            entry(4, "Naruto", "Naruto"),
        ];
        let hits = search(&entries, "re:zero");
        assert_eq!(hits.first().map(|e| e.id), Some(3));
        assert!(hits.iter().all(|e| e.id == 3), "Ruído do servidor não deve voltar: {hits:?}");
        assert_eq!(search(&entries, "naruto").first().map(|e| e.id), Some(4));
        assert!(search(&entries, "zero").iter().any(|e| e.id == 3));
    }

    #[test]
    fn matches_filters_server_noise() {
        assert!(matches("Re-Zero kara Hajimeru", "re:zero"));
        assert!(matches("Re:ZERO -Starting Life", "re:zero"));
        assert!(!matches("Radiant", "re:zero"));
        assert!(!matches("Ragnastrike Angels", "re zero"));
        assert!(matches("Naruto Shippuuden", "naruto shipp"));
    }

    #[test]
    fn normalize_folds_latin_accents_and_preserves_kana() {
        assert_eq!(normalize("Pokémon"), "pokemon");
        assert_eq!(normalize("Tōkyō Ghoul"), "tokyoghoul");
        assert_eq!(normalize("Coração"), "coracao");
        assert_ne!(normalize("が"), normalize("か"));
        assert_eq!(initial_letter("Éclair"), Some('E'));
        assert_eq!(initial_letter("Ōkami-san"), Some('O'));

        let entries = vec![entry(10, "Pokémon", "Pokémon")];
        assert_eq!(search(&entries, "Pokemon").first().map(|e| e.id), Some(10));
        assert!(matches("Tōkyō Ghoul", "tokyo"));
    }

    #[test]
    fn folder_joins_path_name() {
        let e = Entry { path: "Animes/Letra R".into(), name: "Re-Zero".into(), ..Entry::default() };
        assert_eq!(e.folder(), "Animes/Letra R/Re-Zero");
    }
}
