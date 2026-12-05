//! Card set files: a set exported as one `.cl` file (Circle Learning). It is
//! a zip with `set.json` (the cards, their mind maps and the set's mind map,
//! without any learning statistics) and the cards' pictures in `images/`.

use crate::model::{self, now, Card, CardSet, Choice, Kind, MindMap, Pair, Stage, Store};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;

pub const EXTENSION: &str = "cl";
const FORMAT: &str = "circle-learning";

#[derive(Serialize, Deserialize)]
struct FileCard {
    id: u32,
    number: u32,
    title: String,
    #[serde(default)]
    kind: Kind,
    #[serde(default)]
    front: String,
    #[serde(default)]
    back: String,
    #[serde(default)]
    choices: Vec<Choice>,
    #[serde(default)]
    pairs: Vec<Pair>,
    /// Picture file inside the zip (`images/...`).
    #[serde(default)]
    image: Option<String>,
    #[serde(default = "one")]
    size: u8,
    #[serde(default)]
    mindmap: Option<MindMap>,
}

fn one() -> u8 {
    1
}

#[derive(Serialize, Deserialize)]
struct FileSet {
    format: String,
    version: u32,
    name: String,
    #[serde(default)]
    learning_minutes: Option<u32>,
    cards: Vec<FileCard>,
    #[serde(default)]
    mindmap: MindMap,
}

/// Write a set into a `.cl` file: cards, mind maps and pictures, no statistics.
pub fn export_set(set: &CardSet, path: &Path) -> Result<usize, String> {
    let mut images: Vec<(String, Vec<u8>)> = Vec::new();
    let mut cards = Vec::new();
    let mut list: Vec<&Card> = set.store.cards.iter().collect();
    list.sort_by_key(|c| c.number);
    for c in list {
        let image = c.image.as_ref().and_then(|name| {
            if name.contains(['/', '\\']) {
                return None;
            }
            let bytes = std::fs::read(model::pictures_dir().join(name)).ok()?;
            let inside = format!("images/{name}");
            if !images.iter().any(|(n, _)| *n == inside) {
                images.push((inside.clone(), bytes));
            }
            Some(inside)
        });
        cards.push(FileCard {
            id: c.id,
            number: c.number,
            title: c.title.clone(),
            kind: c.kind,
            front: c.front.clone(),
            back: c.back.clone(),
            choices: c.choices.clone(),
            pairs: c.pairs.clone(),
            image,
            size: c.size,
            mindmap: c.mindmap.clone(),
        });
    }
    let n = cards.len();
    let file = FileSet {
        format: FORMAT.into(),
        version: 1,
        name: set.name.clone(),
        learning_minutes: Some(set.store.session_minutes),
        cards,
        mindmap: set.store.mindmap.clone(),
    };
    let json = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;

    // Write next to the target first, so a failed export never leaves half a file.
    let tmp = path.with_extension("cl-part");
    let result = (|| -> Result<(), String> {
        let f = std::fs::File::create(&tmp).map_err(|e| format!("Could not write the file: {e}"))?;
        let mut zip = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("set.json", opts).map_err(|e| e.to_string())?;
        zip.write_all(json.as_bytes()).map_err(|e| e.to_string())?;
        let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, bytes) in &images {
            zip.start_file(name.as_str(), stored).map_err(|e| e.to_string())?;
            zip.write_all(bytes).map_err(|e| e.to_string())?;
        }
        zip.finish().map_err(|e| e.to_string())?;
        Ok(())
    })();
    match result {
        Ok(()) => std::fs::rename(&tmp, path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("Could not write the file: {e}")
        })?,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    }
    Ok(n)
}

/// Read a `.cl` file into a new card set. Every card starts as new; its
/// pictures are copied into the app's pictures folder.
pub fn import_set(path: &Path) -> Result<CardSet, String> {
    let f = std::fs::File::open(path).map_err(|e| format!("Could not open the file: {e}"))?;
    let mut zip = zip::ZipArchive::new(f).map_err(|_| "This is not a card set file (.cl).".to_string())?;
    let mut json = String::new();
    {
        let mut entry = zip.by_name("set.json").map_err(|_| "The file has no set.json inside.".to_string())?;
        if entry.size() > 64 * 1024 * 1024 {
            return Err("The card list inside is too large.".into());
        }
        entry.read_to_string(&mut json).map_err(|e| e.to_string())?;
    }
    let file: FileSet = serde_json::from_str(&json).map_err(|e| format!("The card list could not be read: {e}"))?;
    if file.format != FORMAT {
        return Err("This is not a Circle Learning card set.".into());
    }

    // Pictures: copy each one out under a fresh name.
    let dir = model::pictures_dir();
    let mut pictures: HashMap<String, String> = HashMap::new();
    for c in &file.cards {
        let Some(inside) = c.image.as_ref() else { continue };
        if pictures.contains_key(inside) {
            continue;
        }
        let Ok(mut entry) = zip.by_name(inside) else { continue };
        if entry.size() > 50 * 1024 * 1024 {
            continue;
        }
        let mut bytes = Vec::new();
        if entry.read_to_end(&mut bytes).is_err() {
            continue;
        }
        // Only pictures the app can show, saved again as PNG.
        let Ok(img) = image::load_from_memory(&bytes) else { continue };
        let _ = std::fs::create_dir_all(&dir);
        let name = format!("picture-{}-{}.png", (now() * 1000.0) as u64, pictures.len());
        if img.to_rgba8().save(dir.join(&name)).is_ok() {
            pictures.insert(inside.clone(), name);
        }
    }

    let mut store = Store {
        session_minutes: file.learning_minutes.filter(|m| (1..=60).contains(m)).unwrap_or(model::DEFAULT_SESSION),
        session_v2: true,
        ..Default::default()
    };
    let mut ids: HashMap<u32, u32> = HashMap::new();
    let mut fc = file.cards;
    fc.sort_by_key(|c| c.number);
    for c in &fc {
        let mut card = Card::new(&c.title, &c.front, &c.back);
        card.kind = c.kind;
        card.choices = c.choices.clone();
        card.pairs = c.pairs.clone();
        card.image = c.image.as_ref().and_then(|i| pictures.get(i).cloned());
        card.size = if [1, 2, 4].contains(&c.size) { c.size } else { 1 };
        card.stage = Stage::New;
        let id = store.add(card);
        ids.insert(c.id, id);
    }
    let remap = |m: &MindMap| -> MindMap {
        let mut m = m.clone();
        for n in m.nodes.iter_mut() {
            n.cards = n.cards.iter().filter_map(|c| ids.get(c).copied()).collect();
        }
        m
    };
    for c in &fc {
        if let (Some(m), Some(new_id)) = (c.mindmap.as_ref(), ids.get(&c.id)) {
            let m = remap(m);
            if let Some(card) = store.get_mut(*new_id) {
                card.mindmap = Some(m);
            }
        }
    }
    store.mindmap = remap(&file.mindmap);
    let name = if file.name.trim().is_empty() { "Imported cards".to_string() } else { file.name };
    Ok(CardSet { name, created: now(), store })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_and_import_keep_cards_and_maps_not_statistics() {
        let mut set = CardSet { name: "Sample cards".into(), created: 1.0, store: Store::samples() };
        // Some statistics that must not travel.
        for c in set.store.cards.iter_mut() {
            c.right = 3;
        }
        let dir = std::env::temp_dir().join(format!("lc-transfer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sample.cl");
        let n = export_set(&set, &path).unwrap();
        assert_eq!(n, set.store.cards.len());
        let back = import_set(&path).unwrap();
        assert_eq!(back.name, "Sample cards");
        assert_eq!(back.store.cards.len(), n);
        assert!(back.store.cards.iter().all(|c| c.stage == Stage::New && c.right == 0 && c.history.len() == 1));
        let titles: Vec<&str> = back.store.cards.iter().map(|c| c.title.as_str()).collect();
        assert!(titles.contains(&"Capitals") && titles.contains(&"Planets"));
        // Mind maps come along, and attached cards point at the new cards.
        let attached: Vec<u32> = back.store.mindmap.nodes.iter().flat_map(|n| n.cards.clone()).collect();
        assert!(!attached.is_empty());
        assert!(attached.iter().all(|id| back.store.get(*id).is_some()));
        assert!(back.store.cards.iter().any(|c| c.mindmap.is_some()));
        // Not a card set file.
        std::fs::write(dir.join("x.cl"), b"hello").unwrap();
        assert!(import_set(&dir.join("x.cl")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
