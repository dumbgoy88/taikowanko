//! SQLite storage: chart index, practice history and settings.

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};
use std::path::{Path, PathBuf};

const MIGRATIONS: &[&str] = &[
    // 1: initial schema
    "CREATE TABLE charts(
        id INTEGER PRIMARY KEY, key TEXT NOT NULL UNIQUE, md5 TEXT NOT NULL, source TEXT NOT NULL,
        kind TEXT NOT NULL, set_key TEXT NOT NULL, osu_ref TEXT NOT NULL, audio_ref TEXT, bg_ref TEXT,
        stamp TEXT NOT NULL, stars REAL NOT NULL, stars_by TEXT NOT NULL, stats_version INTEGER NOT NULL,
        meta TEXT NOT NULL, stats TEXT NOT NULL, excluded INTEGER NOT NULL DEFAULT 0, offset_ms REAL NOT NULL DEFAULT 0);
     CREATE INDEX charts_kind ON charts(kind, stars);
     CREATE TABLE sessions(
        id INTEGER PRIMARY KEY, started INTEGER NOT NULL, chart_key TEXT NOT NULL, title TEXT NOT NULL,
        activity TEXT NOT NULL, speed REAL NOT NULL, config TEXT NOT NULL, summary TEXT NOT NULL, stars REAL NOT NULL,
        simulated INTEGER NOT NULL DEFAULT 0);
     CREATE TABLE hits(
        session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE, idx INTEGER NOT NULL,
        data TEXT NOT NULL, PRIMARY KEY(session_id, idx)) WITHOUT ROWID;
     CREATE TABLE training(
        id INTEGER PRIMARY KEY, slot INTEGER NOT NULL, chart_key TEXT NOT NULL UNIQUE, created INTEGER NOT NULL, info TEXT NOT NULL);
     CREATE TABLE kv(key TEXT PRIMARY KEY, value TEXT NOT NULL);",
    // 2: beat grids for local songs, keyed by path and size/mtime stamp
    "CREATE TABLE songs(
        path TEXT PRIMARY KEY, stamp TEXT NOT NULL, title TEXT NOT NULL, artist TEXT NOT NULL,
        duration_ms REAL NOT NULL, grid TEXT NOT NULL);",
];

pub struct Db {
    pub conn: Connection,
    /// Where it lives, so background work can open the same one even if the player changes meanwhile.
    pub path: PathBuf,
}

pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("TAIKOWANKO_DATA") {
        return PathBuf::from(d);
    }
    if cfg!(windows) {
        return std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| home().join("AppData/Local")).join("Taikowanko");
    }
    let base = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".local/share"));
    base.join("taikowanko")
}

pub fn home() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_else(|| "/".into())
}

impl Db {
    pub fn open(path: &Path) -> Result<Db> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).with_context(|| format!("creating {}", d.display()))?;
        }
        Self::init(Connection::open(path).with_context(|| format!("opening {}", path.display()))?, path)
    }

    pub fn memory() -> Result<Db> {
        Self::init(Connection::open_in_memory()?, Path::new(""))
    }

    fn init(conn: Connection, path: &Path) -> Result<Db> {
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=4000;")?;
        let mut db = Db { conn, path: path.into() };
        db.migrate(MIGRATIONS.len())?;
        Ok(db)
    }

    pub fn migrate(&mut self, target: usize) -> Result<()> {
        let have: i64 = self.conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        anyhow::ensure!(have as usize <= MIGRATIONS.len(), "database was written by a newer Taikowanko");
        for (i, sql) in MIGRATIONS.iter().enumerate().take(target).skip(have as usize) {
            let tx = self.conn.transaction()?;
            tx.execute_batch(sql).with_context(|| format!("migration {}", i + 1))?;
            tx.pragma_update(None, "user_version", i as i64 + 1)?;
            tx.commit()?;
        }
        Ok(())
    }

    /// Take over what `from` knows about songs and charts, but nothing about how they were played.
    pub fn copy_library(&self, from: &Db) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for (table, filter) in [
            ("charts", "WHERE kind IN ('native','converted','generated')"),
            ("songs", ""),
            ("kv", "WHERE key LIKE 'info:generated:%'"),
        ] {
            let mut q = from.conn.prepare(&format!("SELECT * FROM {table} {filter}"))?;
            let n = q.column_count();
            let mut put = tx.prepare(&format!("INSERT INTO {table}({}) VALUES({})", q.column_names().collect::<Vec<_>>().join(","), vec!["?"; n].join(",")))?;
            let mut rows = q.query([])?;
            while let Some(r) = rows.next()? {
                let v = (0..n).map(|i| r.get::<_, rusqlite::types::Value>(i)).collect::<rusqlite::Result<Vec<_>>>()?;
                put.execute(rusqlite::params_from_iter(v))?;
            }
        }
        // Hidden charts are a matter of taste.
        tx.execute("UPDATE charts SET excluded=0", [])?;
        tx.commit()?;
        Ok(())
    }

    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        let v: Option<String> =
            self.conn.query_row("SELECT value FROM kv WHERE key=?1", [key], |r| r.get(0)).optional().ok().flatten();
        v.and_then(|v| serde_json::from_str(&v).ok())
    }

    pub fn set<T: Serialize>(&self, key: &str, v: &T) -> Result<()> {
        self.conn.execute(
            "INSERT INTO kv(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, serde_json::to_string(v)?],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_keep_existing_data() {
        let conn = Connection::open_in_memory().unwrap();
        let mut db = Db { conn, path: PathBuf::new() };
        db.migrate(1).unwrap();
        db.set("probe", &vec![1, 2, 3]).unwrap();
        db.migrate(MIGRATIONS.len()).unwrap();
        db.migrate(MIGRATIONS.len()).unwrap(); // idempotent
        assert_eq!(db.get::<Vec<i32>>("probe"), Some(vec![1, 2, 3]));
        db.conn.execute("INSERT INTO songs VALUES('a','b','c','d',1.0,'{}')", []).unwrap();
        db.conn.pragma_update(None, "user_version", 99).unwrap();
        assert!(db.migrate(MIGRATIONS.len()).is_err(), "must refuse a newer schema");
    }
}
