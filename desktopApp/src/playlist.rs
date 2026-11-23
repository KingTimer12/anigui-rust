//! Playlists: listas de episódios remotos, salvas em JSON ao lado das preferências.
//!
//! O item guarda só o caminho na nuvem; nada é baixado ao adicionar.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Item {
    pub path: String,
    pub name: String,
    #[serde(default)]
    pub size: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Playlist {
    pub id: u64,
    pub name: String,
    /// `anime:<id>` (capa do catálogo) ou `file:<nome>` dentro de `covers/`. Ausente = capa do primeiro anime.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    #[serde(default)]
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Store {
    #[serde(default)]
    pub playlists: Vec<Playlist>,
}

impl Store {
    pub fn get(&self, id: u64) -> Option<&Playlist> {
        self.playlists.iter().find(|p| p.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Playlist> {
        self.playlists.iter_mut().find(|p| p.id == id)
    }

    pub fn create(&mut self, name: &str) -> u64 {
        let id = self.playlists.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        let name = name.trim();
        self.playlists.push(Playlist {
            id,
            name: if name.is_empty() { format!("Playlist {id}") } else { name.to_owned() },
            cover: None,
            items: Vec::new(),
        });
        id
    }

    /// Junta os itens novos no fim, ignorando caminho repetido. Devolve quantos entraram.
    pub fn add(&mut self, id: u64, items: Vec<Item>) -> usize {
        let Some(playlist) = self.get_mut(id) else { return 0 };
        let mut added = 0;
        for item in items {
            if item.path.trim().is_empty() || playlist.items.iter().any(|i| i.path == item.path) {
                continue;
            }
            playlist.items.push(item);
            added += 1;
        }
        added
    }

    pub fn remove_item(&mut self, id: u64, index: usize) {
        if let Some(playlist) = self.get_mut(id) {
            if index < playlist.items.len() {
                playlist.items.remove(index);
            }
        }
    }

    /// Apaga a playlist inteira; nenhum arquivo baixado é tocado.
    pub fn remove(&mut self, id: u64) {
        self.playlists.retain(|p| p.id != id);
    }
}

pub fn load() -> Store {
    load_from(&file()).unwrap_or_default()
}

/// JSON inválido ou ausente vira store vazio: nunca derruba o app por playlist.
pub fn load_from(path: &Path) -> Option<Store> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn save(store: &Store) -> Result<(), String> {
    save_to(&file(), store)
}

/// Grava em `.tmp` e renomeia, para crash no meio não deixar JSON pela metade.
pub fn save_to(path: &Path, store: &Store) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("criar {dir:?}: {e}"))?;
    }
    let text = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("gravar playlist: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("trocar playlist: {e}"))
}

fn file() -> PathBuf {
    crate::vault::data_dir().join("playlists.json")
}

/// Fisher-Yates com xorshift: ordem aleatória sem dependência nova.
pub fn shuffled(items: &[Item], seed: u64) -> Vec<Item> {
    let mut out = items.to_vec();
    let mut state = seed | 1;
    for i in (1..out.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let j = (state % (i as u64 + 1)) as usize;
        out.swap(i, j);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(path: &str) -> Item {
        Item { path: path.to_owned(), name: path.rsplit('/').next().unwrap().to_owned(), size: 1 }
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("anigui-playlist-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("playlists.json")
    }

    #[test]
    fn adds_in_order_and_ignores_duplicates() {
        let mut store = Store::default();
        let id = store.create("Maratona");
        assert_eq!(id, 1);
        let added = store.add(id, vec![item("Animes/B/1.mkv"), item("Animes/C/2.mkv"), item("Animes/B/1.mkv")]);
        assert_eq!(added, 2);
        let paths: Vec<&str> = store.get(id).unwrap().items.iter().map(|i| i.path.as_str()).collect();
        assert_eq!(paths, ["Animes/B/1.mkv", "Animes/C/2.mkv"]);
    }

    #[test]
    fn ids_keep_growing_and_empty_name_gets_default() {
        let mut store = Store::default();
        store.create("A");
        let second = store.create("  ");
        assert_eq!(second, 2);
        assert_eq!(store.get(second).unwrap().name, "Playlist 2");
    }

    #[test]
    fn roundtrip_and_atomic_save() {
        let path = temp("roundtrip");
        let mut store = Store::default();
        let id = store.create("Domingo");
        store.add(id, vec![item("Animes/F/1.mkv")]);
        save_to(&path, &store).unwrap();
        let back = load_from(&path).unwrap();
        assert_eq!(back.playlists, store.playlists);
        assert!(!path.with_extension("json.tmp").exists());
    }

    #[test]
    fn corrupt_file_is_empty_not_fatal() {
        let path = temp("corrupt");
        std::fs::write(&path, "{ nao é json").unwrap();
        assert!(load_from(&path).is_none());
        assert_eq!(Store::default().playlists.len(), 0);
    }

    #[test]
    fn remove_item() {
        let mut store = Store::default();
        let id = store.create("X");
        store.add(id, vec![item("a/1.mkv"), item("a/2.mkv")]);
        store.remove_item(id, 0);
        assert_eq!(store.get(id).unwrap().items[0].path, "a/2.mkv");
    }

    #[test]
    fn remove_deletes_only_the_chosen_playlist() {
        let mut store = Store::default();
        let keep = store.create("Fica");
        let gone = store.create("Sai");
        store.add(gone, vec![item("a/1.mkv")]);
        store.remove(gone);
        assert!(store.get(gone).is_none());
        assert_eq!(store.get(keep).unwrap().name, "Fica");
        store.remove(gone);
        assert_eq!(store.playlists.len(), 1);
    }

    #[test]
    fn cover_survives_roundtrip_and_old_json_loads_without_it() {
        let path = temp("cover");
        let mut store = Store::default();
        let id = store.create("Com capa");
        store.get_mut(id).unwrap().cover = Some("anime:42".to_owned());
        save_to(&path, &store).unwrap();
        let back = load_from(&path).unwrap();
        assert_eq!(back.get(id).unwrap().cover.as_deref(), Some("anime:42"));

        std::fs::write(&path, r#"{"playlists":[{"id":1,"name":"Antiga","items":[]}]}"#).unwrap();
        assert!(load_from(&path).unwrap().get(1).unwrap().cover.is_none());
    }

    #[test]
    fn shuffle_is_stable_per_seed_and_keeps_items() {
        let items: Vec<Item> = (0..8).map(|i| item(&format!("a/{i}.mkv"))).collect();
        let one = shuffled(&items, 42);
        assert_eq!(one, shuffled(&items, 42));
        assert_ne!(one, items);
        let mut got: Vec<&str> = one.iter().map(|i| i.path.as_str()).collect();
        got.sort();
        let mut want: Vec<&str> = items.iter().map(|i| i.path.as_str()).collect();
        want.sort();
        assert_eq!(got, want);
    }
}
