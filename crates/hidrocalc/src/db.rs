//! Persistența proiectelor în SQLite.
//!
//! Aceeași schemă ca aplicația Tauri (`projects`: id, name, locality, created_at,
//! updated_at, data = JSON-ul complet al proiectului). La prima pornire, dacă baza
//! nouă e goală, proiectele din baza aplicației Tauri (`ro.hidro.calc/hidro.db`)
//! sunt COPIATE aici — baza veche nu e modificată.

use hidro_core::model::ProjectData;
use rusqlite::{params, Connection, OpenFlags};
use std::path::{Path, PathBuf};

const CREATE_TABLE: &str = "
  CREATE TABLE IF NOT EXISTS projects (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL DEFAULT '',
    locality    TEXT NOT NULL DEFAULT '',
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    data        TEXT NOT NULL
  );
  CREATE TABLE IF NOT EXISTS trash (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    locality    TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    data        TEXT NOT NULL,
    deleted_at  TEXT NOT NULL
  );
  CREATE TABLE IF NOT EXISTS versions (
    vid         INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id  TEXT NOT NULL,
    saved_at    TEXT NOT NULL,
    label       TEXT,
    data        TEXT NOT NULL
  );
  CREATE INDEX IF NOT EXISTS versions_by_project ON versions (project_id, vid)";

/// Proiectele șterse se păstrează atâtea zile.
pub const TRASH_DAYS: i64 = 30;
/// Versiunile automate: cel mult una la atâtea minute, ultimele atâtea de fiecare proiect.
const VERSION_EVERY_MIN: i64 = 10;
const AUTO_VERSIONS: i64 = 30;
/// Câte copii de siguranță zilnice se păstrează.
const BACKUPS: usize = 14;

/// O versiune din istoricul unui proiect; `label` = numele dat de utilizator.
#[derive(Debug, Clone, PartialEq)]
pub struct Version {
    pub vid: i64,
    pub saved_at: String,
    pub label: Option<String>,
}
/// Numele sub care apar în listă proiectele fără nume.
pub const UNNAMED: &str = "Proiect fără nume";
/// Valoarea `user_version` după importul din aplicația veche.
const LEGACY_IMPORTED: i64 = 1;

#[derive(Debug, Clone)]
pub struct IndexEntry {
    pub id: String,
    pub name: String,
    pub locality: String,
    pub updated_at: String,
}

pub struct Db {
    conn: Connection,
}

fn project_dirs() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from("ro", "hidro", "HidroCalc")
}

/// Directorul de date al aplicației (ex. macOS: `~/Library/Application Support/ro.hidro.HidroCalc`).
pub fn data_dir() -> Option<PathBuf> {
    project_dirs().map(|d| d.data_dir().to_path_buf())
}

/// Un subdirector din cache-ul aplicației (dale OSM, dale de altitudini).
pub fn cache_dir(sub: &str) -> Option<PathBuf> {
    project_dirs().map(|d| d.cache_dir().join(sub))
}

/// Cache-ul dalelor de altitudini (Terrarium), pe nivelul de zoom folosit.
pub fn dem_cache_dir() -> Option<PathBuf> {
    cache_dir("terrarium").map(|d| d.join(hidro_core::elevation::ZOOM.to_string()))
}

/// Baza de date a aplicației Tauri (`app_config_dir()/hidro.db`, identifier `ro.hidro.calc`).
pub fn legacy_db_path() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|b| b.config_dir().join("ro.hidro.calc").join("hidro.db"))
}

/// Copiile zilnice din `dir`, cele mai noi primele.
pub fn list_backups(dir: &Path) -> Vec<PathBuf> {
    let is_ours = |p: &PathBuf| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("hidro-") && n.ends_with(".db"));
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).filter(is_ours).collect()).unwrap_or_default();
    v.sort();
    v.reverse();
    v
}

pub fn backup_dir() -> Option<PathBuf> {
    data_dir().map(|d| d.join("backups"))
}

impl Db {
    pub fn open_default() -> Result<Self, String> {
        let dir = data_dir().ok_or("Directorul de date nu e disponibil")?;
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let db = Self::open(&dir.join("hidro.db"))?;
        // Întâi copia de siguranță, apoi orice modificare a bazei.
        if let Err(e) = db.backup_daily(&dir.join("backups"), chrono::Local::now().date_naive()) {
            log::warn!("Copia de siguranță zilnică a eșuat: {e}");
        }
        if let Err(e) = db.purge_trash(chrono::Utc::now()) {
            log::warn!("Curățarea coșului a eșuat: {e}");
        }
        if let Some(legacy) = legacy_db_path().filter(|p| p.exists()) {
            match db.import_legacy_once(&legacy) {
                Ok(n) if n > 0 => log::info!("{n} proiecte copiate din {}", legacy.display()),
                Ok(_) => {}
                Err(e) => log::warn!("Importul din baza veche a eșuat: {e}"),
            }
        }
        Ok(db)
    }

    /// Copiază proiectele aplicației vechi o singură dată: `user_version` ține minte că s-a
    /// făcut, altfel proiectele șterse de utilizator ar reapărea la pornire.
    fn import_legacy_once(&self, legacy: &Path) -> Result<usize, String> {
        let done: i64 = self.conn.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(|e| e.to_string())?;
        if done >= LEGACY_IMPORTED {
            return Ok(0);
        }
        let n = if self.count()? == 0 { self.import_legacy(legacy)? } else { 0 };
        self.conn.pragma_update(None, "user_version", LEGACY_IMPORTED).map_err(|e| e.to_string())?;
        Ok(n)
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        let conn = Connection::open(path).map_err(|e| e.to_string())?;
        conn.execute_batch(CREATE_TABLE).map_err(|e| e.to_string())?;
        Ok(Self { conn })
    }

    fn count(&self) -> Result<i64, String> {
        self.conn.query_row("SELECT COUNT(*) FROM projects", [], |r| r.get(0)).map_err(|e| e.to_string())
    }

    /// Copiază rândurile din baza aplicației Tauri (deschisă doar pentru citire).
    pub fn import_legacy(&self, legacy: &Path) -> Result<usize, String> {
        let old = Connection::open_with_flags(legacy, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
        let mut stmt = old.prepare("SELECT id, name, locality, created_at, updated_at, data FROM projects").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?)))
            .map_err(|e| e.to_string())?;
        let mut n = 0;
        for row in rows {
            let (id, name, locality, created, updated, data) = row.map_err(|e| e.to_string())?;
            self.conn
                .execute(
                    "INSERT OR IGNORE INTO projects (id, name, locality, created_at, updated_at, data)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![id, name, locality, created, updated, data],
                )
                .map_err(|e| e.to_string())?;
            n += 1;
        }
        Ok(n)
    }

    pub fn list(&self) -> Result<Vec<IndexEntry>, String> {
        self.entries("SELECT id, name, locality, updated_at FROM projects ORDER BY updated_at DESC")
    }

    fn entries(&self, sql: &str) -> Result<Vec<IndexEntry>, String> {
        let mut stmt = self.conn.prepare(sql).map_err(|e| e.to_string())?;
        let rows = stmt.query_map([], |r| Ok(IndexEntry { id: r.get(0)?, name: r.get(1)?, locality: r.get(2)?, updated_at: r.get(3)? })).map_err(|e| e.to_string())?;
        rows.collect::<Result<_, _>>().map_err(|e| e.to_string())
    }

    pub fn load(&self, id: &str) -> Result<Option<ProjectData>, String> {
        let data: Option<String> = self
            .conn
            .query_row("SELECT data FROM projects WHERE id = ?1", [id], |r| r.get(0))
            .map(Some)
            .or_else(|e| if e == rusqlite::Error::QueryReturnedNoRows { Ok(None) } else { Err(e) })
            .map_err(|e| e.to_string())?;
        data.map(|d| serde_json::from_str(&d).map_err(|e| format!("Date corupte pentru proiectul {id}: {e}"))).transpose()
    }

    pub fn save(&self, p: &ProjectData) -> Result<(), String> {
        self.keep_version(p)?;
        let json = serde_json::to_string(p).map_err(|e| e.to_string())?;
        let name = if p.general.name.is_empty() { UNNAMED } else { &p.general.name };
        let locality = if p.general.locality.is_empty() { "-" } else { &p.general.locality };
        self.conn
            .execute(
                "INSERT OR REPLACE INTO projects (id, name, locality, created_at, updated_at, data)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![p.id, name, locality, p.created_at, p.updated_at, json],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Face scrierile să eșueze (pentru testele de eroare la salvare).
    #[cfg(test)]
    pub fn break_for_test(&self) {
        self.conn.execute("DROP TABLE projects", []).unwrap();
    }

    /// Mută proiectul în coș.
    pub fn delete(&self, id: &str) -> Result<(), String> {
        self.transfer(
            "INSERT OR REPLACE INTO trash SELECT id, name, locality, created_at, updated_at, data, ?2 FROM projects WHERE id = ?1",
            params![id, crate::app::now_iso()],
            "DELETE FROM projects WHERE id = ?1",
            id,
        )
    }

    /// Scoate proiectul din coș.
    pub fn restore(&self, id: &str) -> Result<(), String> {
        self.transfer("INSERT OR REPLACE INTO projects SELECT id, name, locality, created_at, updated_at, data FROM trash WHERE id = ?1", params![id], "DELETE FROM trash WHERE id = ?1", id)
    }

    fn transfer(&self, copy: &str, args: &[&dyn rusqlite::ToSql], remove: &str, id: &str) -> Result<(), String> {
        let tx = self.conn.unchecked_transaction().map_err(|e| e.to_string())?;
        if tx.execute(copy, args).map_err(|e| e.to_string())? > 0 {
            tx.execute(remove, [id]).map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())
    }

    /// Proiectele din coș, cele șterse ultimele primele (`updated_at` = momentul ștergerii).
    pub fn trash(&self) -> Result<Vec<IndexEntry>, String> {
        self.entries("SELECT id, name, locality, deleted_at FROM trash ORDER BY deleted_at DESC")
    }

    /// Șterge definitiv proiectele aflate în coș de peste `TRASH_DAYS` zile, cu istoricul lor.
    fn purge_trash(&self, now: chrono::DateTime<chrono::Utc>) -> Result<(), String> {
        let limit = (now - chrono::Duration::days(TRASH_DAYS)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        self.conn.execute("DELETE FROM trash WHERE deleted_at < ?1", [limit]).map_err(|e| e.to_string())?;
        self.conn.execute("DELETE FROM versions WHERE project_id NOT IN (SELECT id FROM projects UNION SELECT id FROM trash)", []).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Înainte de o salvare, varianta veche intră în istoric, dacă ultima versiune automată e
    /// destul de veche.
    fn keep_version(&self, p: &ProjectData) -> Result<(), String> {
        let read = |sql: &str| -> Result<Option<String>, String> {
            self.conn.query_row(sql, [&p.id], |r| r.get(0)).map(Some).or_else(|e| if e == rusqlite::Error::QueryReturnedNoRows { Ok(None) } else { Err(e.to_string()) })
        };
        let Some(old) = read("SELECT updated_at FROM projects WHERE id = ?1")? else { return Ok(()) };
        let last = read("SELECT saved_at FROM versions WHERE project_id = ?1 AND label IS NULL ORDER BY vid DESC LIMIT 1")?;
        let time = |s: &str| chrono::DateTime::parse_from_rfc3339(s).ok();
        let recent = last.as_deref().and_then(time).zip(time(&p.updated_at)).is_some_and(|(a, b)| (b - a).num_minutes() < VERSION_EVERY_MIN);
        if recent {
            return Ok(());
        }
        // Momentul versiunii e cel al salvării ei; pragul se măsoară de la ultima păstrată.
        let at = if last.is_some() { p.updated_at.clone() } else { old };
        self.conn.execute("INSERT INTO versions (project_id, saved_at, label, data) SELECT id, ?2, NULL, data FROM projects WHERE id = ?1", params![p.id, at]).map_err(|e| e.to_string())?;
        self.conn
            .execute(
                "DELETE FROM versions WHERE project_id = ?1 AND label IS NULL AND vid NOT IN
                 (SELECT vid FROM versions WHERE project_id = ?1 AND label IS NULL ORDER BY vid DESC LIMIT ?2)",
                params![p.id, AUTO_VERSIONS],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Păstrează starea dată sub un nume; versiunile cu nume nu se șterg automat.
    pub fn add_version(&self, p: &ProjectData, label: &str) -> Result<(), String> {
        let data = serde_json::to_string(p).map_err(|e| e.to_string())?;
        self.conn.execute("INSERT INTO versions (project_id, saved_at, label, data) VALUES (?1, ?2, ?3, ?4)", params![p.id, crate::app::now_iso(), label, data]).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn versions(&self, project_id: &str) -> Result<Vec<Version>, String> {
        let mut stmt = self.conn.prepare("SELECT vid, saved_at, label FROM versions WHERE project_id = ?1 ORDER BY vid DESC").map_err(|e| e.to_string())?;
        let rows = stmt.query_map([project_id], |r| Ok(Version { vid: r.get(0)?, saved_at: r.get(1)?, label: r.get(2)? })).map_err(|e| e.to_string())?;
        rows.collect::<Result<_, _>>().map_err(|e| e.to_string())
    }

    pub fn load_version(&self, vid: i64) -> Result<ProjectData, String> {
        let data: String = self.conn.query_row("SELECT data FROM versions WHERE vid = ?1", [vid], |r| r.get(0)).map_err(|e| e.to_string())?;
        serde_json::from_str(&data).map_err(|e| e.to_string())
    }

    /// Copiază toată baza într-un fișier nou.
    pub fn backup_to(&self, path: &Path) -> Result<(), String> {
        // Întâi într-un fișier alăturat: o copie întreruptă nu înlocuiește una bună.
        let tmp = path.with_extension("partial");
        let _ = std::fs::remove_file(&tmp);
        self.conn.execute("VACUUM INTO ?1", [tmp.to_string_lossy()]).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }

    /// Prima pornire din zi face o copie; se păstrează ultimele `BACKUPS`.
    fn backup_daily(&self, dir: &Path, today: chrono::NaiveDate) -> Result<(), String> {
        let path = dir.join(format!("hidro-{}.db", today.format("%Y-%m-%d")));
        if path.exists() || self.count()? == 0 {
            return Ok(());
        }
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        self.backup_to(&path)?;
        for old in list_backups(dir).into_iter().skip(BACKUPS) {
            let _ = std::fs::remove_file(old);
        }
        Ok(())
    }

    /// O copie de siguranță, deschisă doar pentru citire.
    pub fn open_backup(path: &Path) -> Result<Self, String> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
        Ok(Self { conn })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_load_list_delete() {
        let dir = std::env::temp_dir().join(format!("hidrocalc-db-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::open(&dir.join("t.db")).unwrap();
        let mut p = ProjectData::new("p1".into(), "2026-01-01T00:00:00.000Z".into(), "2026-01-01".into());
        p.general.name = "Sat".into();
        db.save(&p).unwrap();
        assert_eq!(db.list().unwrap()[0].name, "Sat");
        assert_eq!(db.load("p1").unwrap().unwrap(), p);
        db.delete("p1").unwrap();
        assert!(db.load("p1").unwrap().is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    fn at(id: &str, name: &str, updated: &str) -> ProjectData {
        let mut p = ProjectData::new(id.into(), updated.into(), "2026-01-01".into());
        p.general.name = name.into();
        p
    }

    #[test]
    fn deleted_projects_wait_in_the_trash() {
        let dir = std::env::temp_dir().join(format!("hidrocalc-trash-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::open(&dir.join("t.db")).unwrap();
        let p = at("p", "Sat", "2026-01-01T00:00:00.000Z");
        db.save(&p).unwrap();
        db.delete("p").unwrap();
        assert_eq!((db.list().unwrap().len(), db.trash().unwrap().len()), (0, 1));
        db.purge_trash(chrono::Utc::now()).unwrap();
        db.restore("p").unwrap();
        assert_eq!((db.load("p").unwrap(), db.trash().unwrap().len()), (Some(p), 0));
        db.delete("p").unwrap();
        db.purge_trash(chrono::Utc::now() + chrono::Duration::days(TRASH_DAYS + 1)).unwrap();
        assert!(db.trash().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn history_keeps_spaced_automatic_versions_and_all_named_ones() {
        let dir = std::env::temp_dir().join(format!("hidrocalc-hist-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::open(&dir.join("t.db")).unwrap();
        db.save(&at("p", "v0", "2026-01-01T10:00:00.000Z")).unwrap();
        assert!(db.versions("p").unwrap().is_empty());
        db.save(&at("p", "v1", "2026-01-01T10:01:00.000Z")).unwrap(); // păstrează v0
        db.save(&at("p", "v2", "2026-01-01T10:05:00.000Z")).unwrap(); // prea curând
        assert_eq!(db.versions("p").unwrap().len(), 1);
        db.add_version(&at("p", "numit", "2026-01-01T10:05:00.000Z"), "Predat").unwrap();
        for h in 0..40 {
            db.save(&at("p", &format!("w{h}"), &format!("2026-01-{:02}T{:02}:00:00.000Z", 2 + h / 24, h % 24))).unwrap();
        }
        let v = db.versions("p").unwrap();
        assert_eq!(v.iter().filter(|x| x.label.is_none()).count() as i64, AUTO_VERSIONS);
        let named = v.iter().find(|x| x.label.as_deref() == Some("Predat")).unwrap();
        assert_eq!(db.load_version(named.vid).unwrap().general.name, "numit");
        assert_eq!(db.load_version(v[0].vid).unwrap().general.name, "w38", "ultima versiune e starea dinaintea ultimei salvări");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn daily_backups_are_readable_and_limited() {
        let dir = std::env::temp_dir().join(format!("hidrocalc-bak-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::open(&dir.join("t.db")).unwrap();
        let day = |d: u32| chrono::NaiveDate::from_ymd_opt(2026, 1, d).unwrap();
        let bak = dir.join("backups");
        db.backup_daily(&bak, day(1)).unwrap();
        assert!(list_backups(&bak).is_empty(), "o bază goală nu se copiază");
        db.save(&at("p", "Sat", "2026-01-01T00:00:00.000Z")).unwrap();
        for d in 1..=20 {
            db.backup_daily(&bak, day(d)).unwrap();
        }
        let files = list_backups(&bak);
        assert_eq!(files.len(), BACKUPS);
        assert!(files[0].ends_with("hidro-2026-01-20.db"));
        db.delete("p").unwrap();
        let copy = Db::open_backup(&files[0]).unwrap();
        assert_eq!(copy.load("p").unwrap().unwrap().general.name, "Sat");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn deleted_legacy_projects_do_not_come_back() {
        let dir = std::env::temp_dir().join(format!("hidrocalc-legacy-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let legacy = dir.join("vechi.db");
        Db::open(&legacy).unwrap().save(&ProjectData::new("vechi".into(), "2026-01-01T00:00:00.000Z".into(), "2026-01-01".into())).unwrap();
        let db = Db::open(&dir.join("nou.db")).unwrap();
        assert_eq!(db.import_legacy_once(&legacy), Ok(1));
        db.delete("vechi").unwrap();
        drop(db);
        let db = Db::open(&dir.join("nou.db")).unwrap();
        assert_eq!(db.import_legacy_once(&legacy), Ok(0));
        assert!(db.list().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Verifică pe baza reală a aplicației Tauri (dacă există) că toate proiectele
    /// se citesc și se rescriu fără pierderi: `cargo test -- --ignored legacy`.
    #[test]
    #[ignore]
    fn legacy_projects_roundtrip_losslessly() {
        let Some(path) = legacy_db_path().filter(|p| p.exists()) else { return };
        let old = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let mut stmt = old.prepare("SELECT id, data FROM projects").unwrap();
        let rows: Vec<(String, String)> = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect();
        for (id, data) in &rows {
            let orig: serde_json::Value = serde_json::from_str(data).unwrap();
            let p: ProjectData = serde_json::from_value(orig.clone()).unwrap_or_else(|e| panic!("{id}: {e}"));
            let back = serde_json::to_value(&p).unwrap();
            assert!(json_eq(&orig, &back), "proiectul {id} nu se păstrează identic");
        }
        println!("{} proiecte verificate", rows.len());
    }

    /// `a` (originalul) e conținut în `b`: orice cheie din original există în rezultat
    /// cu aceeași valoare (1 == 1.0). Cheile noi din `b` (valori implicite) sunt permise.
    fn json_eq(a: &serde_json::Value, b: &serde_json::Value) -> bool {
        use serde_json::Value::*;
        match (a, b) {
            (Number(x), Number(y)) => x.as_f64() == y.as_f64(),
            (Object(x), Object(y)) => x.iter().all(|(k, v)| y.get(k).is_some_and(|w| json_eq(v, w))),
            (Array(x), Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(v, w)| json_eq(v, w)),
            _ => a == b,
        }
    }
}
