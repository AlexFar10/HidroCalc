# HidroCalc (nativ: Rust + egui)

Aplicație desktop pentru dimensionarea rețelelor ramificate de alimentare cu apă
(NP 133, P 118/2-2013). Este versiunea nativă a aplicației Tauri + React din
repo-ul `Hidro`: totul e scris în Rust, interfața în [egui](https://github.com/emilk/egui).

## Structură

| Crate | Rol |
|---|---|
| `crates/hidro-core` | Logica de domeniu, fără interfață: modelul `ProjectData` (JSON compatibil cu aplicația React), formulele (pașii 3–9), lanțul de calcul, cotele de teren DEM. |
| `crates/hidrocalc` | Aplicația egui: ecranul de start, pașii, persistența SQLite, traducerile RO/EN. |
| `assets/locales` | Traducerile (aceleași chei ca în aplicația React, plus secțiunea `native`). |
| `assets/fonts` | Roboto (interfața) și DejaVu Sans, font de rezervă pentru săgeți și simboluri (licențe: `LICENSE_ROBOTO.txt`, `LICENSE_DEJAVU.txt`). |
| `assets/templates` | Șablonul Word al Memoriului tehnic (se reconstruiește cu `python3 tools/build_memoriu_template.py`). |

## Comenzi

```bash
cargo run -p hidrocalc            # pornește aplicația
cargo test                        # teste (calcule, model, DB, interfață)
cargo build --release -p hidrocalc
```

`cargo test -p hidrocalc snapshots` randează fără fereastră ecranul de start și cei
11 pași (temă luminoasă și întunecată) în `target/ui-snapshots/`, pentru verificare vizuală.

## Aplicații pentru macOS și Windows

Workflow-ul `.github/workflows/build.yml` construiește:

- **macOS** — `HidroCalc-<versiune>-macos-apple-silicon.dmg` (doar Apple Silicon: M1 și mai noi);
- **Windows** — `HidroCalc-<versiune>-windows-x64.zip` (`HidroCalc.exe`, cu iconiță).

La fiecare push pe `main` rulează testele, apoi se construiesc aplicațiile și se publică un
**Release** nou (`v<versiune>-<număr rulare>`), cu fișierele de macOS și Windows. Versiunea se schimbă
în `Cargo.toml`, iar notele sunt prima secțiune din `CHANGELOG.md`.

Aplicațiile nu sunt semnate cu certificat: pe macOS, prima deschidere cu clic dreapta → *Deschide*;
pe Windows, la SmartScreen *Mai multe informații* → *Rulează oricum*.

## Puncte topografice (import)

Pasul 8 → **Hartă** → *Puncte topo* (harta trebuie ancorată). Formate acceptate:

- **CSV / TXT** — câte un punct pe rând: `[Nume] X Y Z`; separator `;`, tab, spațiu sau virgulă;
  zecimalele cu `.` sau `,`. Rândurile de antet și cele care încep cu `#` sunt ignorate. Fără nume,
  dacă rândul are 4 numere, primul e numărul punctului.
- **GPX** — `wpt`, `trkpt`, `rtept` cu `<ele>` (cota).
- **KML** (Google Earth) — doar cu `altitudeMode` = `absolute` (implicit KML nu are cote reale).

Sistemul de coordonate (CSV): *Detectare automată* (WGS84 dacă valorile sunt grade, altfel Stereo 70),
*Stereo 70 — X = Nord, Y = Est* (convenția topografică românească), *Stereo 70 — Est, Nord* sau
*WGS84 — latitudine, longitudine* (ordinea longitudine, latitudine e recunoscută pentru România).
Cotele valide: între −500 și 9000 m. Exemplu Stereo 70:

```
Nr;X;Y;Z
P1;476000.00;208000.00;91.50
P2;476012.35;208040.10;92.10
```

Un punct aflat la cel mult *raza de preluare* (implicit 5 m) de un capăt de tronson îi dă cota, cu
prioritate față de modelul terenului (DEM); cotele introduse manual nu sunt suprascrise.

## Import de trasee și EPANET

- **DXF** (text), **GeoJSON**, **Shapefile** (`.shp`): pasul 8 → *Import trasee*. Coordonatele WGS84 și Stereo 70 se
  recunosc automat și se așază pe hartă; altfel traseele ajung în mijlocul desenului. Ramificațiile în T se rup automat,
  iar tronsoanele se orientează dinspre rezervorul desenat.
- **EPANET** (`.inp`): *Importă proiect* de pe ecranul de start. Pompele și vanele nu se importă, iar conductele care
  închid inele se calculează ca ramuri.
- Limite: 64 MB, 5.000 de tronsoane, 20.000 de elemente de desen.

## Rețea

Harta folosește dalele `tile.openstreetmap.org` (păstrate în cache-ul aplicației) și căutarea
Nominatim, cu User-Agent propriu, conform politicilor OSM. Cotele de teren vin din dalele publice
Terrarium (SRTM ~30 m). Testele care au nevoie de internet sunt marcate `#[ignore]`:

```bash
cargo test -p hidrocalc map_snapshot -- --ignored   # randare cu hartă reală
cargo test -p hidro-core elevation_known -- --ignored
```

## Date

- Proiectele se salvează în SQLite (`hidro.db`, aceeași schemă ca aplicația Tauri) în
  directorul de date al aplicației (macOS: `~/Library/Application Support/ro.hidro.HidroCalc`).
- La prima pornire, dacă baza e goală, proiectele aplicației Tauri (`ro.hidro.calc/hidro.db`)
  sunt **copiate** aici; baza veche nu se modifică.
- La prima pornire din zi se face o copie în `backups/` (ultimele 14). Proiectele șterse stau 30 de zile în coș.
- Import/export `.json` compatibil în ambele sensuri cu aplicația React. Câmpurile pe care
  versiunea nativă încă nu le editează (schema rețelei, setările canvas-ului etc.) se păstrează
  neschimbate.

## Stadiul migrării

Toate funcțiile aplicației React/Tauri sunt migrate.

| Funcție | Stare |
|---|---|
| Ecran de start, import/export JSON, salvare automată, RO/EN, temă luminoasă/întunecată | ✅ |
| Pașii 1–7 cu formule și rezultate | ✅ |
| Dimensionare: tabel tronsoane (override-uri), inspector, constante, diametre PEHD, calcul live | ✅ |
| Traseu: editor schemă — unelte, snap, zoom/pan, etichete, culori, subsisteme cu porturi, redimensionare, anulare | ✅ |
| Hartă OSM (cache pe disc), ancorare cu Nominatim, opacitate, rotire, blocare pan/zoom/rotire | ✅ |
| Cote teren automate din DEM și din puncte topo (CSV/GPX/KML, Stereo 70) | ✅ |
| Vedere 3D: teren DEM, conducte la adâncimea de pozare, noduri, etichete | ✅ (fără modele .gltf) |
| Rezultate: indicatori, grafice, tabel rezultate | ✅ |
| Documente (individual sau tot dosarul): JSON proiect, PNG/DXF plan 2D, PNG/DXF/GLB/STL 3D, Memoriu tehnic (.docx), raport și planșă (.pdf), Excel, EPANET, profil DXF | ✅ |

Diferențe față de versiunea React: vederea 3D e desenată cu egui (fără modele .gltf, cu modele procedurale);
Memoriul tehnic se generează ca .docx dintr-un șablon încorporat; imaginile PNG arată toată rețeaua, indiferent de mărirea de pe ecran.
