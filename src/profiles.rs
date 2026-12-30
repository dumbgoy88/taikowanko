//! Players sharing one computer. Each has a whole database of their own, so nothing one person plays
//! can reach another's level, advice or exercises.
//!
//! The first player keeps `taikowanko.sqlite` at the top of the data folder; others live in
//! `profiles/<id>/`. Chart files on disk are named by their content and safely shared.

use crate::coach;
use crate::db::{Db, data_dir};
use crate::settings::Settings;
use anyhow::{Context, Result, bail, ensure};
use std::path::PathBuf;

pub const MAIN: &str = "main";
const FILE: &str = "taikowanko.sqlite";
const NAME: &str = "profile_name";
const ACTIVE: &str = "active_profile";
pub const NAME_MAX: usize = 24;

#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    pub id: String,
    pub name: String,
    /// Practice sessions here, without imported osu! plays.
    pub sessions: usize,
    pub last: Option<i64>,
    /// Working level, once a rated song says something about it.
    pub stars: Option<f64>,
}

pub struct Profiles {
    root: PathBuf,
}

impl Default for Profiles {
    fn default() -> Self {
        Profiles::at(data_dir())
    }
}

impl Profiles {
    pub fn at(root: PathBuf) -> Profiles {
        Profiles { root }
    }

    fn dir(&self) -> PathBuf {
        self.root.join("profiles")
    }

    /// The main player first, then the others in the order they were added.
    pub fn ids(&self) -> Vec<String> {
        let mut v: Vec<(u32, String)> = std::fs::read_dir(self.dir())
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().join(FILE).is_file())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter_map(|n| Some((n.strip_prefix('p')?.parse().ok()?, n)))
            .collect();
        v.sort();
        std::iter::once(MAIN.to_string()).chain(v.into_iter().map(|x| x.1)).collect()
    }

    pub fn open(&self, id: &str) -> Result<Db> {
        ensure!(self.ids().iter().any(|x| x == id), "that player no longer exists");
        Db::open(&if id == MAIN { self.root.join(FILE) } else { self.dir().join(id).join(FILE) })
    }

    pub fn name(&self, id: &str, db: &Db) -> String {
        db.get(NAME).unwrap_or_else(|| {
            if id == MAIN { std::env::var("USER").ok().filter(|s| !s.is_empty()).unwrap_or("Player 1".into()) } else { id.into() }
        })
    }

    /// Whoever played last, or the main player if they are gone.
    pub fn active(&self) -> String {
        let last: Option<String> = self.open(MAIN).ok().and_then(|db| db.get(ACTIVE));
        last.filter(|id| self.ids().contains(id)).unwrap_or(MAIN.into())
    }

    pub fn set_active(&self, id: &str) -> Result<()> {
        self.open(MAIN)?.set(ACTIVE, &id)
    }

    /// Everyone, with enough to recognise themselves by. One unreadable database does not hide the rest.
    pub fn list(&self) -> Vec<Player> {
        self.sweep();
        self.ids()
            .into_iter()
            .map(|id| match self.open(&id) {
                Ok(db) => {
                    let (sessions, last) = db
                        .conn
                        .query_row("SELECT COUNT(*), MAX(started) FROM sessions WHERE simulated=0 AND activity<>'osu! play'", [], |r| {
                            Ok((r.get::<_, i64>(0)? as usize, r.get(1)?))
                        })
                        .unwrap_or_default();
                    let rated = coach::rated(&db, 60).is_ok_and(|s| !coach::level_history(&s).is_empty());
                    let stars = rated.then(|| coach::estimate_level(&db).stars);
                    Player { name: self.name(&id, &db), sessions, last, stars, id }
                }
                Err(_) => Player { name: format!("{id} (unreadable)"), id, sessions: 0, last: None, stars: None },
            })
            .collect()
    }

    /// Find a player by name, for the command line.
    pub fn find(&self, name: &str) -> Result<String> {
        let all = self.list();
        match all.iter().find(|p| p.name.to_lowercase() == name.trim().to_lowercase()) {
            Some(p) => Ok(p.id.clone()),
            None => bail!("no player called {name}. Players: {}", all.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ")),
        }
    }

    fn check(&self, name: &str, except: Option<&str>) -> Result<String> {
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        ensure!(!name.is_empty(), "A player needs a name.");
        ensure!(name.chars().count() <= NAME_MAX, "Please keep the name under {} letters.", NAME_MAX + 1);
        let taken = self.list().iter().any(|p| Some(p.id.as_str()) != except && p.name.to_lowercase() == name.to_lowercase());
        ensure!(!taken, "There is already a player called {name}.");
        Ok(name)
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<()> {
        let name = self.check(name, Some(id))?;
        self.open(id)?.set(NAME, &name)
    }

    /// Add a player who starts from nothing but knows this computer: the drum, its calibration and
    /// the chart library come from `from`, results and tastes do not. No name makes a guest.
    pub fn create(&self, name: &str, from: &Db, st: &Settings) -> Result<String> {
        let name = if name.trim().is_empty() {
            (1..).map(|n| if n == 1 { "Guest".to_string() } else { format!("Guest {n}") }).find(|n| self.check(n, None).is_ok()).unwrap()
        } else {
            self.check(name, None)?
        };
        std::fs::create_dir_all(self.dir()).with_context(|| format!("creating {}", self.dir().display()))?;
        // Making the folder claims the number, even against a second copy of the app.
        let id = (2..10_000).map(|n| format!("p{n}")).find(|id| std::fs::create_dir(self.dir().join(id)).is_ok()).context("could not create a folder for this player")?;
        let dir = self.dir().join(&id);
        let fill = || -> Result<()> {
            let db = Db::open(&dir.join(FILE))?;
            db.set(NAME, &name)?;
            db.set("settings", &st.for_new_player())?;
            // The osu! account on this computer belongs to somebody else.
            db.set(coach::OSU_PLAYS, &false)?;
            db.copy_library(from)
        };
        if let Err(e) = fill() {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(e);
        }
        Ok(id)
    }

    /// Delete a player and everything recorded for them. The main player cannot be removed.
    pub fn remove(&self, id: &str) -> Result<()> {
        ensure!(id != MAIN, "The first player cannot be removed.");
        ensure!(self.ids().iter().any(|x| x == id), "that player no longer exists");
        ensure!(self.active() != id, "Switch to somebody else first.");
        self.sweep();
        // Moved aside first. Windows refuses while a scan still has a file open there, and then nothing
        // has been deleted; otherwise the player is gone, and the files as soon as nobody reads them.
        std::fs::rename(self.dir().join(id), self.dir().join(format!("removed-{id}"))).context("This player's data is still in use. Try again in a moment")?;
        self.sweep();
        Ok(())
    }

    /// Finish removals that an open file held up.
    fn sweep(&self) {
        for e in std::fs::read_dir(self.dir()).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("removed-p")) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}
