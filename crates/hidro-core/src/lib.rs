#![recursion_limit = "512"] // `json!` din export/document.rs are multe chei

//! Logica de domeniu HidroCalc, independentă de interfață.
//!
//! - [`model`] — `ProjectData`, compatibil JSON cu aplicația React/Tauri
//! - [`calculations`] — formulele NP 133 / P 118/2-2013 (pașii 3–8)
//! - [`pipeline`] — lanțul de calcul al pașilor 3–7 direct pe `ProjectData`
//! - [`check`] — verificarea rețelei: presiuni, traseu critic, bilanț de debite
//! - [`progress`] — starea pașilor și valorile de afișat când lipsesc date
//! - [`schema`] — schema rețelei: scară, import topologie tronsoane
//! - [`defaults`] — valori implicite normative
//! - [`export`] — date pentru documente, cantități, DXF, Memoriu tehnic (.docx)
//! - [`geo`] — Web Mercator (dale OSM), ancora hărții, Stereo 70 → WGS84
//! - [`gis`], [`import_net`] — import de trasee (DXF, GeoJSON, Shapefile, EPANET)
//! - [`topo`] — import puncte topo (CSV/GPX/KML, Stereo 70)
//! - [`terrain`] — completarea automată a cotelor (DEM + topo)
//! - [`elevation`] — cote de teren din DEM (dale Terrarium/SRTM, cu cache pe disc)

pub mod calculations;
pub mod check;
pub mod defaults;
pub mod elevation;
pub mod export;
pub mod geo;
pub mod gis;
pub mod import_net;
pub mod model;
pub mod pipeline;
pub mod progress;
pub mod scene3d;
pub mod schema;
pub mod terrain;
pub mod topo;
