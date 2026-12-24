//! Minimal, strictly read-only reader for Realm Core files (format 20-24), as used by osu!lazer.
//!
//! lazer stores every beatmap file under its SHA-256, so the only record of "this hash is
//! `audio.mp3` of that set" is in `client.realm`. We never open the live database through a
//! Realm library: the file is copied to memory and this module walks the B+tree nodes directly.
//! Anything unexpected returns an error instead of guessing.
//!
//! Node layout reference: realm-core `node_header.hpp`, `cluster.cpp`, `array_string.cpp`.

use anyhow::{Context, Result, bail, ensure};
use std::collections::HashMap;

#[derive(Clone)]
pub struct Realm {
    data: Vec<u8>,
    tables: HashMap<String, usize>,
}

#[derive(Clone, Copy)]
struct Node<'a> {
    data: &'a [u8],
    at: usize,
    flags: u8,
    size: usize,
}

impl<'a> Node<'a> {
    fn inner(&self) -> bool {
        self.flags & 0x80 != 0
    }
    fn has_refs(&self) -> bool {
        self.flags & 0x40 != 0
    }
    fn context(&self) -> bool {
        self.flags & 0x20 != 0
    }
    fn wtype(&self) -> u8 {
        (self.flags >> 3) & 3
    }
    fn width(&self) -> usize {
        (1usize << (self.flags & 7)) >> 1
    }
    fn bytes(&self, from: usize, len: usize) -> Result<&'a [u8]> {
        let start = self.at + 8 + from;
        self.data.get(start..start + len).context("node payload out of bounds")
    }
    fn get(&self, i: usize) -> Result<i64> {
        ensure!(i < self.size, "index {i} out of node bounds {}", self.size);
        Ok(match self.width() {
            0 => 0,
            1 => (self.bytes(i / 8, 1)?[0] as i64 >> (i % 8)) & 1,
            2 => (self.bytes(i / 4, 1)?[0] as i64 >> ((i % 4) * 2)) & 3,
            4 => (self.bytes(i / 2, 1)?[0] as i64 >> ((i % 2) * 4)) & 15,
            8 => self.bytes(i, 1)?[0] as i8 as i64,
            16 => i16::from_le_bytes(self.bytes(i * 2, 2)?.try_into()?) as i64,
            32 => i32::from_le_bytes(self.bytes(i * 4, 4)?.try_into()?) as i64,
            _ => i64::from_le_bytes(self.bytes(i * 8, 8)?.try_into()?),
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct Col {
    leaf_index: usize,
}

/// A decoded table: rows keyed by object key, with lazily chosen columns.
pub struct Table<'a> {
    realm: &'a Realm,
    cols: HashMap<String, Col>,
    leaves: Vec<(i64, usize)>,
}

impl Realm {
    pub fn open(path: &std::path::Path) -> Result<Self> {
        Self::from_bytes(std::fs::read(path).with_context(|| format!("reading {}", path.display()))?)
    }

    pub fn from_bytes(data: Vec<u8>) -> Result<Self> {
        ensure!(data.len() > 24 && &data[16..20] == b"T-DB", "not a Realm file (or encrypted)");
        let select = (data[23] & 1) as usize;
        let version = data[20 + select];
        ensure!((20..=24).contains(&version), "unsupported Realm file format {version}");
        let top = u64::from_le_bytes(data[select * 8..select * 8 + 8].try_into()?) as usize;
        let mut realm = Realm { data, tables: HashMap::new() };
        let mut tables = HashMap::new();
        {
            let group = realm.node(top)?;
            let names = realm.node(realm.child(&group, 0)?)?;
            let refs = realm.node(realm.child(&group, 1)?)?;
            for i in 0..names.size {
                let r = refs.get(i)?;
                if r == 0 || r & 1 == 1 {
                    continue;
                }
                if let Some(name) = realm.string_leaf(&names, i)? {
                    tables.insert(name.trim_start_matches("class_").to_string(), r as usize);
                }
            }
        }
        realm.tables = tables;
        Ok(realm)
    }

    fn node(&self, at: usize) -> Result<Node<'_>> {
        ensure!(at != 0 && at % 8 == 0, "bad ref {at}");
        let h = self.data.get(at..at + 8).context("ref out of file bounds")?;
        Ok(Node {
            data: &self.data,
            at,
            flags: h[4],
            size: (h[5] as usize) << 16 | (h[6] as usize) << 8 | h[7] as usize,
        })
    }

    fn child(&self, n: &Node, i: usize) -> Result<usize> {
        let v = n.get(i)?;
        ensure!(v > 0 && v & 1 == 0, "expected a ref, found {v}");
        Ok(v as usize)
    }

    /// Key arrays are unsigned; undo the sign extension of narrow widths.
    fn unsigned(&self, at: usize, i: usize) -> Result<i64> {
        let n = self.node(at)?;
        let raw = n.get(i)?;
        Ok(match n.width() {
            8 => raw as u8 as i64,
            16 => raw as u16 as i64,
            32 => raw as u32 as i64,
            _ => raw,
        })
    }

    fn string_leaf(&self, n: &Node, i: usize) -> Result<Option<String>> {
        let text = |b: &[u8]| Some(String::from_utf8_lossy(b).into_owned());
        if !n.has_refs() {
            // Short strings: fixed-width slots whose last byte counts the padding.
            ensure!(n.wtype() == 1 || n.width() == 0, "enumerated string columns are not supported");
            let w = n.width();
            if w == 0 {
                return Ok(None);
            }
            let slot = n.bytes(i * w, w)?;
            let pad = slot[w - 1] as usize;
            return Ok(if pad >= w { None } else { text(&slot[..w - 1 - pad]) });
        }
        if n.context() {
            // Big blobs: one ref per string, zero-terminated.
            let r = n.get(i)?;
            if r == 0 {
                return Ok(None);
            }
            let blob = self.node(r as usize)?;
            let b = blob.bytes(0, blob.size)?;
            return Ok(text(b.strip_suffix(&[0]).unwrap_or(b)));
        }
        // Medium strings: [end offsets, blob, nulls].
        let offsets = self.node(self.child(n, 0)?)?;
        let blob = self.node(self.child(n, 1)?)?;
        let begin = if i == 0 { 0 } else { offsets.get(i - 1)? as usize };
        let end = offsets.get(i)? as usize;
        ensure!(begin <= end, "corrupt string offsets");
        if begin == end {
            return Ok(None);
        }
        let b = blob.bytes(begin, end - begin)?;
        Ok(text(b.strip_suffix(&[0]).unwrap_or(b)))
    }

    pub fn table_names(&self) -> impl Iterator<Item = &String> {
        self.tables.keys()
    }

    pub fn table(&self, name: &str) -> Result<Table<'_>> {
        let at = *self.tables.get(name).with_context(|| format!("table {name} is missing"))?;
        let top = self.node(at)?;
        let spec = self.node(self.child(&top, 0)?)?;
        let names = self.node(self.child(&spec, 1)?)?;
        let keys = self.node(self.child(&spec, 5)?)?;
        let mut cols = HashMap::new();
        for i in 0..names.size {
            if let Some(n) = self.string_leaf(&names, i)? {
                cols.insert(n, Col { leaf_index: (keys.get(i)? & 0xffff) as usize });
            }
        }
        let mut leaves = Vec::new();
        self.collect_clusters(self.child(&top, 2)?, 0, &mut leaves, 0)?;
        Ok(Table { realm: self, cols, leaves })
    }

    fn collect_clusters(&self, at: usize, offset: i64, out: &mut Vec<(i64, usize)>, depth: usize) -> Result<()> {
        ensure!(depth < 12 && out.len() < 100_000, "cluster tree is implausibly large");
        let n = self.node(at)?;
        ensure!(n.size <= 1024, "cluster node is implausibly wide");
        if !n.inner() {
            out.push((offset, at));
            return Ok(());
        }
        let key_ref = n.get(0)?;
        let sub_depth = n.get(1)? >> 1;
        // Slots: [0] child key offsets, [1] tagged depth, [2] tagged subtree size, [3..] children.
        for i in 3..n.size {
            let k = if key_ref != 0 && key_ref & 1 == 0 {
                self.unsigned(key_ref as usize, i - 3)?
            } else {
                ((i - 3) as i64) << (8 * sub_depth)
            };
            self.collect_clusters(self.child(&n, i)?, offset + k, out, depth + 1)?;
        }
        Ok(())
    }

    /// Leaf values of a `BPlusTree<ObjKey>` (used for lists of links/embedded objects).
    fn key_list(&self, at: usize, out: &mut Vec<i64>, depth: usize) -> Result<()> {
        ensure!(depth < 12 && out.len() < 1_000_000, "list is implausibly long");
        let n = self.node(at)?;
        if n.inner() {
            for i in 1..n.size.saturating_sub(1) {
                self.key_list(self.child(&n, i)?, out, depth + 1)?;
            }
        } else {
            for i in 0..n.size {
                out.push(n.get(i)?); // non-nullable keys: no +1 bias, unlike link columns
            }
        }
        Ok(())
    }
}

/// One row position inside a table.
#[derive(Clone, Copy)]
pub struct Row {
    pub key: i64,
    leaf: usize,
    index: usize,
}

impl<'a> Table<'a> {
    pub fn rows(&self) -> Result<Vec<Row>> {
        let mut rows = Vec::new();
        for &(offset, at) in &self.leaves {
            let n = self.realm.node(at)?;
            let k = n.get(0)?;
            // A cluster holds at most 256 rows. Anything else is damage, not data.
            ensure!(rows.len() < 5_000_000, "table is implausibly large");
            if k & 1 == 1 {
                ensure!((0..=1024).contains(&(k >> 1)), "impossible row count {}", k >> 1);
                for i in 0..(k >> 1) as usize {
                    rows.push(Row { key: offset + i as i64, leaf: at, index: i });
                }
            } else if k != 0 {
                let keys = self.realm.node(k as usize)?;
                ensure!(keys.size <= 1024, "impossible row count {}", keys.size);
                for i in 0..keys.size {
                    rows.push(Row { key: offset + self.realm.unsigned(k as usize, i)?, leaf: at, index: i });
                }
            }
        }
        Ok(rows)
    }

    fn column(&self, row: Row, name: &str) -> Result<Node<'a>> {
        let col = self.cols.get(name).with_context(|| format!("column {name} is missing"))?;
        let leaf = self.realm.node(row.leaf)?;
        self.realm.node(self.realm.child(&leaf, col.leaf_index + 1)?)
    }

    pub fn string(&self, row: Row, name: &str) -> Result<String> {
        Ok(self.realm.string_leaf(&self.column(row, name)?, row.index)?.unwrap_or_default())
    }

    pub fn double(&self, row: Row, name: &str) -> Result<f64> {
        let n = self.column(row, name)?;
        Ok(f64::from_le_bytes(n.bytes(row.index * 8, 8)?.try_into()?))
    }

    pub fn int(&self, row: Row, name: &str) -> Result<i64> {
        self.column(row, name)?.get(row.index)
    }

    pub fn link(&self, row: Row, name: &str) -> Result<Option<i64>> {
        let v = self.column(row, name)?.get(row.index)?;
        Ok((v != 0).then_some(v - 1))
    }

    pub fn list(&self, row: Row, name: &str) -> Result<Vec<i64>> {
        let r = self.column(row, name)?.get(row.index)?;
        let mut out = Vec::new();
        if r != 0 {
            if r & 1 == 1 {
                bail!("list column {name} holds a tagged value");
            }
            self.realm.key_list(r as usize, &mut out, 0)?;
        }
        Ok(out)
    }
}

/// `filename -> sha256` for each beatmap set, plus local scores.
#[derive(Default, Debug)]
pub struct LazerIndex {
    pub sets: Vec<LazerSet>,
    pub scores: Vec<LazerScore>,
    /// Star ratings lazer computed itself, keyed by .osu SHA-256. Used to cross-check ours.
    pub stars: HashMap<String, f64>,
}

#[derive(Debug, Clone)]
pub struct LazerSet {
    pub files: HashMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct LazerScore {
    pub osu_hash: String,
    pub replay_hash: String,
    pub ruleset: String,
    pub accuracy: f64,
    pub mods: String,
}

pub fn read_lazer(realm: &Realm) -> Result<LazerIndex> {
    let files = realm.table("File")?;
    let mut hash_of = HashMap::new();
    for r in files.rows()? {
        hash_of.insert(r.key, files.string(r, "Hash")?);
    }
    let usage = realm.table("RealmNamedFileUsage")?;
    let mut named = HashMap::new();
    for r in usage.rows()? {
        if let Some(h) = usage.link(r, "File")?.and_then(|k| hash_of.get(&k)) {
            named.insert(r.key, (usage.string(r, "Filename")?, h.clone()));
        }
    }
    let mut out = LazerIndex::default();
    let sets = realm.table("BeatmapSet")?;
    for r in sets.rows()? {
        if sets.int(r, "DeletePending")? != 0 {
            continue;
        }
        let files = sets.list(r, "Files")?.iter().filter_map(|k| named.get(k).cloned()).collect();
        out.sets.push(LazerSet { files });
    }
    let maps = realm.table("Beatmap")?;
    let mut map_hash = HashMap::new();
    for r in maps.rows()? {
        let h = maps.string(r, "Hash")?;
        out.stars.insert(h.clone(), maps.double(r, "StarRating")?);
        map_hash.insert(r.key, h);
    }
    // Scores are a bonus: a schema change there must not cost us the library.
    if let Err(e) = (|| -> Result<()> {
        let rulesets = realm.table("Ruleset")?;
        let mut rs = HashMap::new();
        for r in rulesets.rows()? {
            rs.insert(r.key, rulesets.string(r, "ShortName")?);
        }
        let scores = realm.table("Score")?;
        for r in scores.rows()? {
            if scores.int(r, "DeletePending")? != 0 {
                continue;
            }
            let replay = scores.list(r, "Files")?.iter().find_map(|k| named.get(k)).map(|f| f.1.clone());
            let map = scores.link(r, "BeatmapInfo")?.and_then(|k| map_hash.get(&k).cloned());
            if let (Some(replay_hash), Some(osu_hash)) = (replay, map) {
                out.scores.push(LazerScore {
                    osu_hash,
                    replay_hash,
                    ruleset: scores.link(r, "Ruleset")?.and_then(|k| rs.get(&k).cloned()).unwrap_or_default(),
                    accuracy: scores.double(r, "Accuracy")?,
                    mods: scores.string(r, "Mods")?,
                });
            }
        }
        Ok(())
    })() {
        eprintln!("lazer scores unavailable: {e:#}");
    }
    Ok(out)
}
