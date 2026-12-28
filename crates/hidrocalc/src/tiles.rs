//! Dalele OpenStreetMap: descărcare pe fire de lucru, cache pe disc și în memorie
//! (LRU, max. 400 de texturi), cu dala părinte afișată cât timp se încarcă cea curentă.
//!
//! Politica OSM: User-Agent propriu, cache local, fără descărcări în masă.

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub type TileKey = (u8, u32, u32);

const MAX_TEXTURES: usize = 400;
const ERROR_RETRY: Duration = Duration::from_secs(15);
const WORKERS: usize = 4;
/// Peste această mărime, cache-ul de pe disc se curăță la pornire…
const DISK_MAX_BYTES: u64 = 500 * 1024 * 1024;
/// …ștergând dalele cele mai vechi până sub acest prag.
const DISK_KEEP_BYTES: u64 = 350 * 1024 * 1024;
pub const USER_AGENT: &str = concat!("HidroCalc/", env!("CARGO_PKG_VERSION"), " (desktop app)");

/// De unde vin dalele hărții de fundal.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum MapSource {
    #[default]
    Osm,
    /// Serviciu de dale ales de utilizator, cu `{z}`, `{x}`, `{y}` în adresă.
    Url { url: String, attribution: String },
    /// Fișier MBTiles de pe calculator: merge fără internet.
    File { path: PathBuf },
}

impl MapSource {
    pub fn key(&self) -> &'static str {
        match self {
            MapSource::Osm => "osm",
            MapSource::Url { .. } => "url",
            MapSource::File { .. } => "file",
        }
    }

    pub fn is_valid(&self) -> bool {
        match self {
            MapSource::Url { url, .. } => url.starts_with("https://") && ["{z}", "{x}", "{y}"].iter().all(|k| url.contains(k)),
            _ => true,
        }
    }

    fn tile_url(&self, (z, x, y): TileKey) -> Option<String> {
        match self {
            MapSource::Osm => Some(format!("https://tile.openstreetmap.org/{z}/{x}/{y}.png")),
            MapSource::Url { url, .. } if self.is_valid() => Some(url.replace("{z}", &z.to_string()).replace("{x}", &x.to_string()).replace("{y}", &y.to_string())),
            _ => None,
        }
    }

    /// Cache-ul de pe disc al sursei: fiecare adresă are dosarul ei.
    fn disk_dir(&self) -> Option<PathBuf> {
        match self {
            MapSource::Osm => crate::db::cache_dir("osm-tiles"),
            MapSource::Url { url, .. } => {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                url.hash(&mut h);
                crate::db::cache_dir(&format!("tiles-{:016x}", h.finish()))
            }
            MapSource::File { .. } => None,
        }
    }
}

/// Mărimea maximă a unei dale comprimate.
const MAX_TILE_BYTES: u64 = 8 * 1024 * 1024;

/// Fișier MBTiles (o bază SQLite cu dale), deschis doar pentru citire.
struct MbTiles(rusqlite::Connection);

impl MbTiles {
    fn open(path: &std::path::Path) -> Result<Self, String> {
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map(Self).map_err(|e| e.to_string())
    }

    fn meta(&self, name: &str) -> Option<String> {
        self.0.query_row("SELECT value FROM metadata WHERE name = ?1", [name], |r| r.get(0)).ok()
    }

    /// `None` = dala nu e în fișier.
    fn tile(&self, (z, x, y): TileKey) -> Result<Option<Vec<u8>>, String> {
        // MBTiles numără rândurile de jos în sus.
        let row = (1i64 << z) - 1 - y as i64;
        match self.0.query_row(
            "SELECT CASE WHEN length(tile_data) <= ?4 THEN tile_data END FROM tiles WHERE zoom_level = ?1 AND tile_column = ?2 AND tile_row = ?3",
            [z as i64, x as i64, row, MAX_TILE_BYTES as i64],
            |r| r.get(0),
        ) {
            Ok(b) => Ok(Some(b)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn zoom_range(&self) -> (f64, f64) {
        let (lo, hi) = self.0.query_row("SELECT MIN(zoom_level), MAX(zoom_level) FROM tiles", [], |r| Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, Option<i64>>(1)?))).unwrap_or((None, None));
        (lo.unwrap_or(0).clamp(0, 22) as f64, hi.unwrap_or(19).clamp(0, 22) as f64)
    }
}

/// Fișierul are dale imagine (cele vectoriale nu se pot desena).
pub fn check_mbtiles(path: &std::path::Path) -> Result<(), String> {
    let f = MbTiles::open(path)?;
    let sample: Vec<u8> = f.0.query_row("SELECT CASE WHEN length(tile_data) <= ?1 THEN tile_data END FROM tiles LIMIT 1", [MAX_TILE_BYTES as i64], |r| r.get(0)).map_err(|e| e.to_string())?;
    decode(&sample).map(|_| ())
}

/// Rezultatul unei cereri: `Ok(None)` = sursa nu are dala.
type Loaded = Result<Option<ColorImage>, String>;

enum Entry {
    /// Sursa nu are această dală; nu e o eroare.
    Missing,
    Ready(TextureHandle, u64),
    Error(Instant),
}

pub struct TileCache {
    entries: HashMap<TileKey, Entry>,
    inflight: HashSet<TileKey>,
    req_tx: Sender<TileKey>,
    /// `None` = cererea a fost abandonată (dala nu mai era pe ecran când i-a venit rândul).
    res_rx: Receiver<(TileKey, Option<Loaded>)>,
    /// Dalele cerute în cadrul curent; firele de lucru sar peste cele care nu mai sunt aici,
    /// ca la deplasarea rapidă a hărții să nu se descarce dale deja ieșite din ecran.
    wanted: Arc<Mutex<HashSet<TileKey>>>,
    clock: u64,
    source: MapSource,
    zoom_range: (f64, f64),
    attribution: String,
}

fn decode(bytes: &[u8]) -> Result<ColorImage, String> {
    // O dală are cel mult 1024 px. Limita se aplică înainte de decodare: un fișier mic poate
    // descrie o imagine uriașă.
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height, limits.max_alloc) = (Some(1024), Some(1024), Some(16 * 1024 * 1024));
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|e| e.to_string())?;
    reader.limits(limits);
    let img = reader.decode().map_err(|e| e.to_string())?.to_rgba8();
    Ok(ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()))
}

/// Descrierea erorii fără adresă: aceasta poate conține cheia utilizatorului la furnizor.
fn describe_error(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, _) => format!("HTTP {code}"),
        ureq::Error::Transport(t) => t.kind().to_string(),
    }
}

fn download(url: &str, agent: &ureq::Agent) -> Result<Vec<u8>, String> {
    let resp = agent.get(url).call().map_err(describe_error)?;
    let mut b = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(resp.into_reader(), MAX_TILE_BYTES), &mut b).map_err(|e| e.to_string())?;
    Ok(b)
}

/// Dala din cache sau, dacă lipsește ori e stricată, descărcată cu `fetch`. În cache ajung
/// doar imagini valide (un portal Wi-Fi poate răspunde cu o pagină în locul dalei).
fn load(path: Option<PathBuf>, fetch: impl FnOnce() -> Result<Vec<u8>, String>) -> Result<ColorImage, String> {
    if let Some(img) = path.as_ref().and_then(|p| std::fs::read(p).ok()).and_then(|b| decode(&b).ok()) {
        return Ok(img);
    }
    let bytes = fetch()?;
    let img = decode(&bytes)?;
    if let Some((p, dir)) = path.as_ref().and_then(|p| Some((p, p.parent()?))) {
        let _ = std::fs::create_dir_all(dir);
        let tmp = p.with_extension("tmp");
        if std::fs::write(&tmp, &bytes).is_ok() {
            let _ = std::fs::rename(&tmp, p);
        }
    }
    Ok(img)
}

/// Fișierele din cache (recursiv), cu mărimea și data ultimei modificări.
fn disk_files(dir: &std::path::Path, out: &mut Vec<(PathBuf, u64, std::time::SystemTime)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let Ok(meta) = e.metadata() else { continue };
        if meta.is_dir() {
            disk_files(&e.path(), out);
        } else {
            out.push((e.path(), meta.len(), meta.modified().unwrap_or(std::time::UNIX_EPOCH)));
        }
    }
}

/// Ține cache-ul de dale de pe disc sub o limită: peste `max`, șterge dalele cele mai vechi
/// până sub `keep`. Întoarce numărul de fișiere șterse.
fn prune_disk_cache(dir: &std::path::Path, max: u64, keep: u64) -> usize {
    let mut files = Vec::new();
    disk_files(dir, &mut files);
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= max {
        return 0;
    }
    files.sort_by_key(|f| f.2);
    let mut removed = 0;
    for (path, size, _) in files {
        if total <= keep {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total -= size;
            removed += 1;
        }
    }
    removed
}

impl TileCache {
    pub fn new(ctx: &egui::Context, source: MapSource) -> Self {
        // Curățarea cache-ului de pe disc, o dată la pornire, pe un fir separat.
        if let Some(dir) = source.disk_dir() {
            std::thread::spawn(move || {
                let n = prune_disk_cache(&dir, DISK_MAX_BYTES, DISK_KEEP_BYTES);
                if n > 0 {
                    log::info!("cache dale OSM: {n} fișiere vechi șterse");
                }
            });
        }
        let (req_tx, req_rx) = channel::<TileKey>();
        let (res_tx, res_rx) = channel();
        let req_rx = Arc::new(Mutex::new(req_rx));
        let wanted: Arc<Mutex<HashSet<TileKey>>> = Arc::default();
        for _ in 0..WORKERS {
            let wanted = Arc::clone(&wanted);
            let rx = Arc::clone(&req_rx);
            let tx = res_tx.clone();
            let ctx = ctx.clone();
            let source = source.clone();
            std::thread::spawn(move || {
                let file = if let MapSource::File { path } = &source { Some(MbTiles::open(path)) } else { None };
                let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(15)).user_agent(USER_AGENT).build();
                loop {
                    let key = match rx.lock() {
                        Ok(r) => match r.recv() {
                            Ok(k) => k,
                            Err(_) => return,
                        },
                        Err(_) => return,
                    };
                    let still_wanted = wanted.lock().map(|w| w.contains(&key)).unwrap_or(true);
                    let res = still_wanted.then(|| match (&file, source.tile_url(key)) {
                        (Some(Ok(f)), _) => f.tile(key).and_then(|b| b.map(|b| decode(&b)).transpose()),
                        (Some(Err(e)), _) => Err(e.clone()),
                        (None, Some(url)) => {
                            let (z, x, y) = key;
                            load(source.disk_dir().map(|d| d.join(format!("{z}/{x}/{y}.png"))), || download(&url, &agent)).map(Some)
                        }
                        (None, None) => Err("sursă de hartă invalidă".into()),
                    });
                    if tx.send((key, res)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            });
        }
        let (zoom_range, attribution) = match &source {
            MapSource::Osm => ((0.0, 19.0), "© OpenStreetMap contributors".to_string()),
            MapSource::Url { attribution, .. } => ((0.0, 19.0), attribution.clone()),
            MapSource::File { path } => MbTiles::open(path).map_or(((0.0, 19.0), String::new()), |f| (f.zoom_range(), f.meta("attribution").unwrap_or_default())),
        };
        Self { entries: HashMap::new(), inflight: HashSet::new(), req_tx, res_rx, wanted, clock: 0, source, zoom_range, attribution }
    }

    pub fn source(&self) -> &MapSource {
        &self.source
    }

    /// Nivelurile de zoom pe care le are sursa.
    pub fn zoom_range(&self) -> (f64, f64) {
        self.zoom_range
    }

    pub fn attribution(&self) -> &str {
        &self.attribution
    }

    /// Preia dalele sosite de la firele de lucru.
    pub fn poll(&mut self, ctx: &egui::Context) {
        if let Ok(mut w) = self.wanted.lock() {
            w.clear();
        }
        while let Ok((key, res)) = self.res_rx.try_recv() {
            self.inflight.remove(&key);
            let Some(res) = res else { continue };
            self.clock += 1;
            let entry = match res {
                Ok(None) => Entry::Missing,
                Ok(Some(img)) => Entry::Ready(ctx.load_texture(format!("osm-{}-{}-{}", key.0, key.1, key.2), img, TextureOptions::LINEAR), self.clock),
                Err(e) => {
                    log::warn!("dală {key:?}: {e}");
                    Entry::Error(Instant::now())
                }
            };
            self.entries.insert(key, entry);
        }
        if self.entries.len() > MAX_TEXTURES {
            let mut ready: Vec<(TileKey, u64)> = self.entries.iter().filter_map(|(k, e)| if let Entry::Ready(_, t) = e { Some((*k, *t)) } else { None }).collect();
            ready.sort_by_key(|(_, t)| *t);
            for (k, _) in ready.into_iter().take(self.entries.len() - MAX_TEXTURES) {
                self.entries.remove(&k);
            }
        }
    }

    /// Textura dalei, dacă e încărcată; altfel o cere (o singură dată, cu reîncercare după eroare).
    pub fn get(&mut self, key: TileKey) -> Option<egui::TextureId> {
        self.clock += 1;
        let now = self.clock;
        match self.entries.get_mut(&key) {
            Some(Entry::Ready(tex, used)) => {
                *used = now;
                return Some(tex.id());
            }
            Some(Entry::Missing) => return None,
            Some(Entry::Error(at)) if at.elapsed() < ERROR_RETRY => return None,
            _ => {}
        }
        if let Ok(mut w) = self.wanted.lock() {
            w.insert(key);
        }
        if self.inflight.insert(key) {
            let _ = self.req_tx.send(key);
        }
        None
    }

    /// Cel puțin o dală a eșuat recent (de obicei: fără conexiune la internet).
    pub fn failing(&self) -> bool {
        self.entries.values().any(|e| matches!(e, Entry::Error(at) if at.elapsed() < ERROR_RETRY))
    }

    /// Mai sunt dale cerute care nu au sosit.
    pub fn loading(&self) -> bool {
        !self.inflight.is_empty()
    }

    /// Doar din cache (fără cerere), pentru dala părinte.
    pub fn peek(&self, key: TileKey) -> Option<egui::TextureId> {
        match self.entries.get(&key) {
            Some(Entry::Ready(tex, _)) => Some(tex.id()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mbtiles_are_read_from_the_bottom_row_up() {
        let dir = std::env::temp_dir().join(format!("hidrocalc-mb-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sat.mbtiles");
        let mut jpg = Vec::new();
        image::RgbImage::new(8, 8).write_to(&mut std::io::Cursor::new(&mut jpg), image::ImageFormat::Jpeg).unwrap();
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch(
            "CREATE TABLE metadata (name TEXT, value TEXT); CREATE TABLE tiles (zoom_level INT, tile_column INT, tile_row INT, tile_data BLOB); INSERT INTO metadata VALUES ('attribution', 'Test');",
        )
        .unwrap();
        assert!(check_mbtiles(&path).is_err(), "fără dale");
        c.execute("INSERT INTO tiles VALUES (3, 1, 7, ?1)", [&jpg]).unwrap();
        assert_eq!(check_mbtiles(&path), Ok(()));
        let f = MbTiles::open(&path).unwrap();
        assert!(f.tile((3, 1, 0)).unwrap().is_some() && f.tile((3, 1, 7)).unwrap().is_none());
        assert_eq!((f.zoom_range(), f.meta("attribution").as_deref()), ((3.0, 3.0), Some("Test")));
        c.execute("UPDATE tiles SET tile_data = ?1", [&b"vector"[..]]).unwrap();
        assert!(check_mbtiles(&path).is_err());
        c.execute("UPDATE tiles SET tile_data = zeroblob(?1)", [MAX_TILE_BYTES as i64 + 1]).unwrap();
        assert!(f.tile((3, 1, 0)).is_err(), "o dală prea mare nu se citește");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn oversized_images_are_refused() {
        let png = |w, h| {
            let mut b = Vec::new();
            image::RgbImage::new(w, h).write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Png).unwrap();
            b
        };
        assert!(decode(&png(1024, 1024)).is_ok());
        assert!(decode(&png(1025, 1)).is_err() && decode(&png(1, 1025)).is_err());
    }

    #[test]
    fn download_errors_do_not_reveal_the_address() {
        // Port local închis: nu se contactează niciun serviciu.
        let e = download("https://127.0.0.1:9/1/2/3.jpg?key=CHEIE", &ureq::agent()).unwrap_err();
        assert!(!e.contains("CHEIE") && !e.contains("127.0.0.1"), "{e}");
        let status = ureq::Error::Status(403, ureq::Response::new(403, "Forbidden", "").unwrap());
        assert_eq!(describe_error(status), "HTTP 403");
    }

    #[test]
    fn custom_sources_need_a_complete_secure_address() {
        let url = |u: &str| MapSource::Url { url: u.into(), attribution: String::new() };
        assert!(!url("http://a.ro/{z}/{x}/{y}.png").is_valid() && !url("https://a.ro/{z}/{x}.png").is_valid());
        let ok = url("https://a.ro/{z}/{y}/{x}.jpg?key=1");
        assert_eq!(ok.tile_url((5, 6, 7)).as_deref(), Some("https://a.ro/5/7/6.jpg?key=1"));
        assert_ne!(ok.disk_dir(), url("https://b.ro/{z}/{y}/{x}.jpg").disk_dir());
    }

    #[test]
    fn broken_tiles_are_not_cached_and_are_downloaded_again() {
        let dir = std::env::temp_dir().join(format!("hidrocalc-tile-{}", uuid::Uuid::new_v4()));
        let path = dir.join("1/2/3.png");
        let mut png = Vec::new();
        image::RgbaImage::new(2, 2).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        assert!(load(Some(path.clone()), || Ok(b"<html>autentificare</html>".to_vec())).is_err());
        assert!(!path.exists(), "o pagină web nu ajunge în cache");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"stricat").unwrap();
        assert!(load(Some(path.clone()), || Ok(png.clone())).is_ok(), "dala stricată din cache se descarcă din nou");
        assert!(load(Some(path), || Err("offline".into())).is_ok(), "apoi vine din cache");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn disk_cache_is_pruned_oldest_first_down_to_the_keep_size() {
        let dir = std::env::temp_dir().join(format!("hidrocalc-tiles-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("14/1")).unwrap();
        for i in 0..5u64 {
            let p = dir.join(format!("14/1/{i}.png"));
            std::fs::write(&p, vec![0u8; 100]).unwrap();
            let t = std::time::UNIX_EPOCH + Duration::from_secs(1_000_000 + i * 60);
            std::fs::File::options().write(true).open(&p).unwrap().set_modified(t).unwrap();
        }
        assert_eq!(prune_disk_cache(&dir, 1000, 300), 0, "sub limită nu se șterge nimic");
        assert_eq!(prune_disk_cache(&dir, 400, 300), 2);
        assert!(!dir.join("14/1/0.png").exists() && !dir.join("14/1/1.png").exists(), "cele mai vechi dispar primele");
        assert!(dir.join("14/1/4.png").exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
