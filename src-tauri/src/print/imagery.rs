//! Map imagery under a printed map. The window names the online map it shows; native code fetches
//! that service's tiles for each page's area, at a resolution that suits the paper, through the
//! same client, cache, consent and limits as the map on screen, and stitches them into one JPEG
//! that the composer stretches over the map box, under the photos and drawings. The service's
//! credit is printed with the page's other credits. The window never sends an address or a key.

use super::progress::{self, Meter, Stage};
use super::{map_placement, Jpeg, Paper, Scene};
use crate::tiles::Source;
use image::{RgbImage, RgbaImage};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// Resolution the imagery is stitched at: sharp on paper, and a page stays a few megabytes.
pub const PRINT_DPI: f64 = 200.0;
/// The tile size every service is asked for, as on the map.
pub const TILE_PX: u32 = 256;
/// Most tiles one page fetches; a page that would need more is stitched from a lower zoom.
pub const MAX_PAGE_TILES: usize = 256;
/// Most tiles one file fetches over all its pages, shared out evenly between the pages.
pub const MAX_FILE_TILES: usize = 3_000;
/// The same for OpenStreetMap's volunteer-run tile servers, whose policy bars "automated scans
/// across wide bounding boxes, especially at high zoom": a file asks for about as many tiles as
/// looking around a few screens of the map does, and a large set prints at a coarser zoom.
pub const OSM_FILE_TILES: usize = 250;
/// Longest side of a page's image, in pixels.
pub const MAX_SIDE_PX: u32 = 4_000;
/// MapTiler's print allowance: "a maximum size of A4 at 300 DPI" (Cloud terms 5.3).
pub const MAPTILER_MAX_DPI: f64 = 300.0;
const JPEG_QUALITY: u8 = 85;
/// Downloads at once; the tile client admits two at a time anyway.
const WORKERS: usize = 2;
const WHITE: [u8; 3] = [255, 255, 255];

/// The online map the window asks to print under the pages: the name its map layer uses
/// (`usgs`, `esri`, `custom-<id>` ...), and, for MapTiler, whether the person says their plan
/// includes printing.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImageryChoice {
    pub source: String,
    #[serde(default)]
    pub plan_prints: bool,
    /// For Google's map, the number of the capture made for this print (`plan_google_print`).
    #[serde(default)]
    pub capture: Option<u64>,
}

/// What one tile request came back with.
#[derive(Debug, Clone, PartialEq)]
pub enum Fetched {
    Image(Vec<u8>),
    /// The service has no imagery there (USGS outside the US, MapTiler's empty tiles).
    Missing,
}

/// A tile service as the printer sees it: the map's own client, under the person's consent.
pub trait TileSource: Sync {
    fn max_zoom(&self) -> u32;
    /// A zoom at which the service covers the whole world, for one whose deeper tiles are partly
    /// empty. Its picture from there shows wherever a deeper tile is see-through or missing.
    fn floor_zoom(&self) -> Option<u32> {
        None
    }
    fn fetch(&self, z: u32, x: u32, y: u32) -> Result<Fetched, String>;
    /// Drops a kept copy of a tile that turned out not to decode, so a later try fetches it again.
    fn forget(&self, _z: u32, _x: u32, _y: u32) {}
}

/// How one page's imagery is made: the zoom its tiles come from, the image's size in pixels, and
/// the map's edges in pixels of the whole world at that zoom (west, north, east, south). The east
/// edge may lie past the world's width when the map crosses the antimeridian.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plan {
    pub z: u32,
    pub width: u32,
    pub height: u32,
    edges: [f64; 4],
}

impl Plan {
    /// First and last tile column (before wrapping) and row the map touches.
    fn range(&self) -> (i64, i64, i64, i64) {
        let n = 1i64 << self.z;
        let t = f64::from(TILE_PX);
        let [left, top, right, bottom] = self.edges;
        let col = |v: f64| (v / t).floor() as i64;
        let row = |v: f64| ((v / t).floor() as i64).clamp(0, n - 1);
        // An edge exactly on a tile boundary does not touch the tile beyond it.
        (
            col(left),
            col(right - 1e-6).max(col(left)),
            row(top),
            row(bottom - 1e-6).max(row(top)),
        )
    }

    /// The tiles to fetch, each once, as (x, y) within the world, in rows from the north-west.
    pub fn tiles(&self) -> Vec<(u32, u32)> {
        let n = 1i64 << self.z;
        let (x0, x1, y0, y1) = self.range();
        let mut out = Vec::new();
        for y in y0..=y1 {
            for x in x0..=x1.min(x0 + n - 1) {
                out.push((x.rem_euclid(n) as u32, y as u32));
            }
        }
        out
    }
}

/// Plans one page's imagery at `dpi`, from the highest zoom the service has that does not need
/// more than `budget` tiles. The image is never larger than the tiles' own detail, so a page at
/// a fixed scale past the service's last zoom is enlarged by the PDF viewer, not stored larger.
pub fn plan(scene: &Scene, max_zoom: u32, dpi: f64, budget: usize) -> Plan {
    let (map_box, sw, ne) = map_placement(scene);
    let span = ((ne[0] - sw[0]) / std::f64::consts::TAU).max(f64::MIN_POSITIVE);
    let mut px = [map_box[2] / 72.0 * dpi, map_box[3] / 72.0 * dpi];
    let long = px[0].max(px[1]);
    if long > f64::from(MAX_SIDE_PX) {
        px = px.map(|v| v * f64::from(MAX_SIDE_PX) / long);
    }
    let wanted = (px[0] / (span * f64::from(TILE_PX))).log2().ceil();
    let mut z = if wanted.is_finite() {
        wanted.clamp(0.0, f64::from(max_zoom)) as u32
    } else {
        0
    };
    loop {
        let p = at_zoom(z, sw, ne, px, span);
        if z == 0 || p.tiles().len() <= budget.max(1) {
            return p;
        }
        z -= 1;
    }
}

fn at_zoom(z: u32, sw: [f64; 2], ne: [f64; 2], px: [f64; 2], span: f64) -> Plan {
    let world = f64::from(TILE_PX) * 2f64.powi(z as i32);
    let gx = |x: f64| (x + std::f64::consts::PI) / std::f64::consts::TAU * world;
    let gy = |y: f64| (std::f64::consts::PI - y) / std::f64::consts::TAU * world;
    // No more pixels than the tiles hold across the map.
    let cap = (span * world).ceil().max(1.0);
    let scale = (cap / px[0]).min(1.0);
    let size = |v: f64| ((v * scale).round() as u32).clamp(1, MAX_SIDE_PX);
    Plan {
        z,
        width: size(px[0]),
        height: size(px[1]),
        edges: [gx(sw[0]), gy(ne[1]), gx(ne[0]), gy(sw[1])],
    }
}

/// One tile with its transparency, at the map's tile size. Esri's 512-pixel tiles cover the same
/// ground as a 256-pixel tile with the same numbers, so they are scaled down to it.
fn decode_rgba(bytes: &[u8]) -> Result<RgbaImage, String> {
    let rgba = image::load_from_memory(bytes)
        .map_err(|e| format!("a tile could not be read ({e})"))?
        .to_rgba8();
    Ok(if rgba.dimensions() == (TILE_PX, TILE_PX) {
        rgba
    } else {
        image::imageops::resize(
            &rgba,
            TILE_PX,
            TILE_PX,
            image::imageops::FilterType::Triangle,
        )
    })
}

/// `rgba` laid over `under`, pixel by pixel.
fn lay_over(under: &mut RgbImage, rgba: &RgbaImage) {
    for (x, y, p) in rgba.enumerate_pixels() {
        let [r, g, b, a] = p.0;
        let below = under.get_pixel(x, y).0;
        let mix = |c: u8, d: u8| {
            let (c, d, a) = (u32::from(c), u32::from(d), u32::from(a));
            ((c * a + d * (255 - a) + 127) / 255) as u8
        };
        under.put_pixel(
            x,
            y,
            image::Rgb([mix(r, below[0]), mix(g, below[1]), mix(b, below[2])]),
        );
    }
}

/// One tile as RGB on white, at the map's tile size. Transparent parts (a street map's PNG edges)
/// show white, as paper does.
fn decode(bytes: &[u8]) -> Result<RgbImage, String> {
    let rgba = decode_rgba(bytes)?;
    let mut tile = RgbImage::from_pixel(TILE_PX, TILE_PX, image::Rgb(WHITE));
    lay_over(&mut tile, &rgba);
    Ok(tile)
}

/// Every tile of the plan, fetched by a few workers and read with `read`. The first failure stops
/// the rest.
fn fetch_all<T: Send>(
    source: &dyn TileSource,
    z: u32,
    wanted: &[(u32, u32)],
    read: fn(&[u8]) -> Result<T, String>,
    meter: &Meter,
) -> Result<HashMap<(u32, u32), T>, String> {
    let next = AtomicUsize::new(0);
    let got = Mutex::new(HashMap::new());
    let failed: Mutex<Option<String>> = Mutex::new(None);
    std::thread::scope(|s| {
        for _ in 0..WORKERS.min(wanted.len()) {
            s.spawn(|| loop {
                if failed.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
                    return;
                }
                let Some(&(x, y)) = wanted.get(next.fetch_add(1, Ordering::Relaxed)) else {
                    return;
                };
                let result = match source.fetch(z, x, y) {
                    Ok(Fetched::Image(bytes)) => read(&bytes).map(Some).inspect_err(|_| {
                        // A damaged tile (cut short, say) must not be served again on a retry.
                        source.forget(z, x, y);
                    }),
                    Ok(Fetched::Missing) => Ok(None),
                    Err(e) => Err(e),
                };
                if result.is_ok() {
                    meter.did(progress::TILE);
                }
                match result {
                    Ok(Some(tile)) => {
                        got.lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .insert((x, y), tile);
                    }
                    Ok(None) => {}
                    Err(e) => {
                        failed
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .get_or_insert(e);
                        return;
                    }
                }
            });
        }
    });
    match failed.into_inner().unwrap_or_else(|e| e.into_inner()) {
        Some(e) => Err(e),
        None => Ok(got.into_inner().unwrap_or_else(|e| e.into_inner())),
    }
}

/// The tiles `down` zooms up that cover `tiles`, each once.
fn parents(tiles: &[(u32, u32)], down: u32) -> Vec<(u32, u32)> {
    let mut parents: Vec<(u32, u32)> = tiles.iter().map(|&(x, y)| (x >> down, y >> down)).collect();
    parents.sort_unstable();
    parents.dedup();
    parents
}

/// How many tiles to expect for a page: its own, and every one that could be fetched from the
/// `floor` to show through them.
fn expected_tiles(plan: &Plan, floor: Option<u32>) -> usize {
    let tiles = plan.tiles();
    tiles.len() + floor.map_or(0, |f| parents(&tiles, plan.z - f).len())
}

/// The plan's tiles with the service's coarse world picture showing wherever they are see-through
/// or missing, as off the coast in USGS's aerial photos. Parent tiles are fetched only for those;
/// `meter` counts the others as done once it is known that they are not needed.
fn fetch_floored(
    source: &dyn TileSource,
    plan: &Plan,
    floor: u32,
    meter: &Meter,
) -> Result<HashMap<(u32, u32), RgbImage>, String> {
    let wanted = plan.tiles();
    let detail = fetch_all(source, plan.z, &wanted, decode_rgba, meter)?;
    let down = plan.z - floor;
    let holed: Vec<(u32, u32)> = wanted
        .iter()
        .copied()
        .filter(|key| {
            detail
                .get(key)
                .is_none_or(|tile| tile.pixels().any(|p| p.0[3] < 255))
        })
        .collect();
    let needed = parents(&holed, down);
    meter.did((parents(&wanted, down).len() - needed.len()) * progress::TILE);
    let coarse = fetch_all(source, floor, &needed, decode, meter)?;
    // The part of a parent one tile covers, in the parent's pixels.
    let side = (TILE_PX >> down).max(1);
    let within = |v: u32| ((v & ((1 << down) - 1)) * TILE_PX) >> down;
    let mut tiles = HashMap::new();
    for key in wanted {
        let mut tile = match coarse.get(&(key.0 >> down, key.1 >> down)) {
            Some(parent) if holed.contains(&key) => {
                let part =
                    image::imageops::crop_imm(parent, within(key.0), within(key.1), side, side)
                        .to_image();
                image::imageops::resize(
                    &part,
                    TILE_PX,
                    TILE_PX,
                    image::imageops::FilterType::Triangle,
                )
            }
            _ => RgbImage::from_pixel(TILE_PX, TILE_PX, image::Rgb(WHITE)),
        };
        if let Some(over) = detail.get(&key) {
            lay_over(&mut tile, over);
        }
        tiles.insert(key, tile);
    }
    Ok(tiles)
}

/// The page's image: each pixel sampled from the tiles with bilinear filtering. Pixels where the
/// service had no tile stay white.
fn stitch(plan: &Plan, tiles: &HashMap<(u32, u32), RgbImage>) -> RgbImage {
    let t = i64::from(TILE_PX);
    let n = 1i64 << plan.z;
    let (x0, x1, y0, y1) = plan.range();
    let (gx0, gx1) = (x0 * t, (x1 + 1) * t - 1);
    let (gy0, gy1) = (y0 * t, (y1 + 1) * t - 1);
    let texel = |gx: i64, gy: i64| -> [f64; 3] {
        let (gx, gy) = (gx.clamp(gx0, gx1), gy.clamp(gy0, gy1));
        let key = (
            gx.div_euclid(t).rem_euclid(n) as u32,
            gy.div_euclid(t) as u32,
        );
        let c = tiles.get(&key).map_or(WHITE, |tile| {
            tile.get_pixel(gx.rem_euclid(t) as u32, gy.rem_euclid(t) as u32)
                .0
        });
        c.map(f64::from)
    };
    let [left, top, right, bottom] = plan.edges;
    let (w, h) = (f64::from(plan.width), f64::from(plan.height));
    RgbImage::from_fn(plan.width, plan.height, |i, j| {
        // Centre of the output pixel, then the texel centres around it.
        let x = left + (f64::from(i) + 0.5) / w * (right - left) - 0.5;
        let y = top + (f64::from(j) + 0.5) / h * (bottom - top) - 0.5;
        let (fx, fy) = (x.floor(), y.floor());
        let (ax, ay) = (x - fx, y - fy);
        let (ix, iy) = (fx as i64, fy as i64);
        let (a, b) = (texel(ix, iy), texel(ix + 1, iy));
        let (c, d) = (texel(ix, iy + 1), texel(ix + 1, iy + 1));
        let mix = |k: usize| {
            let top = a[k] + (b[k] - a[k]) * ax;
            let bottom = c[k] + (d[k] - c[k]) * ax;
            (top + (bottom - top) * ay).round().clamp(0.0, 255.0) as u8
        };
        image::Rgb([mix(0), mix(1), mix(2)])
    })
}

pub(crate) fn encode(img: &RgbImage) -> Result<Jpeg, String> {
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, JPEG_QUALITY)
        .encode_image(img)
        .map_err(|e| format!("The map imagery could not be prepared for the page ({e})."))?;
    Ok(Jpeg {
        bytes,
        width: img.width(),
        height: img.height(),
    })
}

/// Tiles each page of a file may fetch, so the whole file stays within `file_tiles`.
fn page_budget(pages: usize, file_tiles: usize) -> usize {
    (file_tiles / pages.max(1)).clamp(1, MAX_PAGE_TILES)
}

/// Most tiles one file may fetch from `source`.
pub fn file_tiles(source: Source) -> usize {
    match source {
        Source::Osm => OSM_FILE_TILES,
        _ => MAX_FILE_TILES,
    }
}

/// Puts the service's imagery under every page and its credit with the page's credits. `name`
/// says which service failed in a message the person can act on. Each tile and each finished
/// picture is counted on `meter`.
#[allow(clippy::too_many_arguments)]
pub fn underlay(
    scenes: &mut [Scene],
    source: &dyn TileSource,
    labels: Option<&dyn TileSource>,
    dpi: f64,
    name: &str,
    credit: &str,
    file_tiles: usize,
    meter: &Meter,
) -> Result<(), String> {
    // Every page must be able to print the credit before anything is downloaded.
    for (i, scene) in scenes.iter_mut().enumerate() {
        scene.attribution.push(credit.to_string());
        let checked = super::check_layout(scene);
        scene.attribution.pop();
        checked.map_err(|e| {
            format!(
                "Page {} cannot show the {name} credit: {e}. No imagery was downloaded.",
                i + 1
            )
        })?;
    }
    // A labels layer fetches as many tiles again, so each layer gets half the allowance.
    let layers = if labels.is_some() { 2 } else { 1 };
    let budget = (page_budget(scenes.len(), file_tiles) / layers).max(1);
    let max_zoom = labels.map_or(source.max_zoom(), |l| source.max_zoom().min(l.max_zoom()));
    let plans: Vec<Plan> = scenes
        .iter()
        .map(|scene| plan(scene, max_zoom, dpi, budget))
        .collect();
    let floor = |plan: &Plan| source.floor_zoom().filter(|&floor| plan.z > floor);
    let tiles: usize = plans
        .iter()
        .map(|p| expected_tiles(p, floor(p)) + labels.map_or(0, |_| p.tiles().len()))
        .sum();
    meter.expect(tiles * progress::TILE + plans.len() * progress::STITCH);
    meter.begin(Stage::Map);
    for (scene, plan) in scenes.iter_mut().zip(&plans) {
        let failed = |e: String| {
            format!(
                "The {name} imagery for this page could not be downloaded: {e}. Check the \
                 connection, or untick \"Include the map imagery\" and make the page again."
            )
        };
        let mut tiles = match floor(plan) {
            Some(floor) => fetch_floored(source, plan, floor, meter),
            None => fetch_all(source, plan.z, &plan.tiles(), decode, meter),
        }
        .map_err(failed)?;
        if let Some(labels) = labels {
            for (key, over) in
                fetch_all(labels, plan.z, &plan.tiles(), decode_rgba, meter).map_err(failed)?
            {
                let under = tiles
                    .entry(key)
                    .or_insert_with(|| RgbImage::from_pixel(TILE_PX, TILE_PX, image::Rgb(WHITE)));
                lay_over(under, &over);
            }
        }
        scene.backdrop = Some(encode(&stitch(plan, &tiles))?);
        scene.attribution.push(credit.to_string());
        meter.did(progress::STITCH);
    }
    Ok(())
}

/// The downloaded map under the last pages made, so that a change which leaves their maps alone (a
/// title, a logo, a photo switched off) neither fetches nor stitches them again.
#[derive(Default)]
pub struct KeptMap {
    kept: Option<(String, Vec<Jpeg>)>,
    /// How many times the cache was cleared, so pictures fetched before a clear are not kept.
    clears: u64,
}

impl KeptMap {
    /// What the pages' map pictures depend on: the map, the consent it was allowed under, and
    /// each page's area, paper and turn.
    pub fn key(map: &str, epoch: u64, dpi: f64, scenes: &[Scene]) -> String {
        let pages: Vec<_> = scenes
            .iter()
            .map(|s| (s.extent, s.page, s.bearing))
            .collect();
        format!("{map:?} {epoch} {dpi} {pages:?}")
    }

    /// Puts the pictures and their credit back under `scenes` when they are the ones kept.
    pub fn put_back(&self, key: &str, scenes: &mut [Scene], credit: &str) -> bool {
        let Some((kept, pictures)) = &self.kept else {
            return false;
        };
        if kept != key || pictures.len() != scenes.len() {
            return false;
        }
        for (scene, picture) in scenes.iter_mut().zip(pictures) {
            scene.backdrop = Some(picture.clone());
            scene.attribution.push(credit.to_string());
        }
        true
    }

    /// Read before pictures are fetched, and handed back to [`KeptMap::keep`].
    pub fn clears(&self) -> u64 {
        self.clears
    }

    /// Keeps the pictures now under `scenes`, when each page has one and nothing was cleared
    /// since `clears` was read.
    pub fn keep(&mut self, clears: u64, key: String, scenes: &[Scene]) {
        if clears != self.clears {
            return;
        }
        let pictures: Option<Vec<Jpeg>> = scenes.iter().map(|s| s.backdrop.clone()).collect();
        self.kept = pictures.map(|p| (key, p));
    }

    pub fn clear(&mut self) {
        self.kept = None;
        self.clears += 1;
    }
}

/// The name a message uses for a service.
pub fn service_name(source: Source) -> &'static str {
    match source {
        Source::Osm => "street map",
        Source::UsgsImagery => "aerial photo",
        Source::UsgsTopo => "topographic map",
        Source::Eox2016 => "satellite",
        Source::Esri
        | Source::EsriOutdoor
        | Source::EsriLabels
        | Source::EsriStreets
        | Source::EsriLightGray
        | Source::EsriDarkGray => "Esri",
        Source::MapTiler
        | Source::MapTilerHybrid
        | Source::MapTilerTopo
        | Source::MapTilerOutdoor
        | Source::MapTilerStreets
        | Source::MapTilerDataviz => "MapTiler",
        Source::Custom => "own source's",
    }
}

/// The USGS aerial layer's printed credit: the map service's own credit text, which names USDA
/// (whose aerial photos it shows). The service is public domain; the longer acknowledgement USGS
/// also asks for stays on screen and in the docs.
pub const USGS_CREDIT: &str = "USDA, USGS The National Map: Orthoimagery";

/// The credit each service asks for on a printed map, as short as its terms allow (owner rule,
/// 2026-12-25). The person's own source prints the
/// credit they entered for it.
pub fn credit(source: Source) -> &'static str {
    match source {
        // Printed works carry the full address, as OpenStreetMap's copyright page asks.
        Source::Osm => "\u{a9} OpenStreetMap contributors, openstreetmap.org/copyright",
        Source::UsgsImagery => USGS_CREDIT,
        Source::UsgsTopo => USGS_TOPO_CREDIT,
        Source::Eox2016 => {
            "EOX cloudless.eox.at, modified Copernicus Sentinel data 2016-2017, CC BY 4.0"
        }
        Source::Esri => {
            "Powered by Esri | Esri, Vantor, Earthstar Geographics, and the GIS User Community"
        }
        Source::MapTiler
        | Source::MapTilerHybrid
        | Source::MapTilerTopo
        | Source::MapTilerOutdoor
        | Source::MapTilerStreets
        | Source::MapTilerDataviz => "\u{a9} MapTiler \u{a9} OpenStreetMap contributors",
        Source::EsriOutdoor => ESRI_OUTDOOR_CREDIT,
        Source::EsriStreets | Source::EsriLightGray | Source::EsriDarkGray => ESRI_STREETS_CREDIT,
        Source::EsriLabels => ESRI_HYBRID_CREDIT,
        Source::Custom => "",
    }
}

/// The USGS Topo layer's printed credit: the service's own copyright text names many sources, and
/// the service is public domain, so the short form names the map and The National Map.
pub const USGS_TOPO_CREDIT: &str = "USGS The National Map: USGS Topo";

/// Esri's Streets, Light Gray and Dark Gray maps: "Powered by Esri" and the sources the Static
/// Basemap Tiles service names for its street styles.
pub const ESRI_STREETS_CREDIT: &str = "Powered by Esri | Esri, TomTom, Garmin, FAO, NOAA, USGS, \
     \u{a9} OpenStreetMap contributors, GIS User Community";

/// Esri's Outdoor map: "Powered by Esri" and the sources its service metadata names.
pub const ESRI_OUTDOOR_CREDIT: &str = "Powered by Esri | Esri, TomTom, Garmin, FAO, NOAA, USGS, \
     \u{a9} OpenStreetMap contributors, GIS User Community";

/// Esri World Imagery with Esri's imagery labels over it: both layers' sources, each once.
pub const ESRI_HYBRID_CREDIT: &str = "Powered by Esri | Esri, Vantor, Earthstar Geographics, \
     TomTom, Garmin, FAO, NOAA, USGS, \u{a9} OpenStreetMap contributors, GIS User Community";

/// The map a print names, as (imagery, labels over it). `esri-hybrid` is Esri World Imagery with
/// Esri's imagery labels; any other name is one service (`tiles::Source::parse`).
pub fn print_layers(name: &str) -> Option<(Source, Option<Source>)> {
    match name {
        "esri-hybrid" => Some((Source::Esri, Some(Source::EsriLabels))),
        "esri-labels" => None,
        _ => Source::parse(name).map(|s| (s, None)),
    }
}

/// MapTiler's print allowance (Cloud terms 5.3): only on a plan that includes printing, which the
/// person says theirs does, and at most A4 at 300 DPI. Letter is refused: it is 6 mm wider than
/// A4, so not within "a maximum size of A4".
pub fn maptiler_allows(scenes: &[Scene], plan_prints: bool, dpi: f64) -> Result<(), String> {
    if !plan_prints {
        return Err(
            "MapTiler's Free plan does not include printing its maps. If your MapTiler plan \
             includes map printing (Flex or Custom), tick that box and make the page again; \
             otherwise pick another map to print over."
                .into(),
        );
    }
    if dpi > MAPTILER_MAX_DPI {
        return Err("MapTiler allows printing at up to 300 DPI.".into());
    }
    let a4 = Paper::A4.size();
    let over_a4 = |p: Paper| {
        let (w, h) = p.size();
        w > a4.0 + 0.5 || h > a4.1 + 0.5
    };
    if scenes.iter().any(|s| over_a4(s.page.paper)) {
        return Err(
            "MapTiler allows printed maps up to A4 size (Letter is slightly wider). Choose A4 \
             paper, or pick another map to print over."
                .into(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::print::{Extent, Page};
    use std::sync::atomic::AtomicUsize;

    fn scene(extent: Extent, paper: Paper) -> Scene {
        Scene {
            title: String::new(),
            subtitle: String::new(),
            attribution: Vec::new(),
            page: Page {
                paper,
                landscape: true,
                margin_pt: 36.0,
            },
            extent,
            bearing: 0.0,
            photos: Vec::new(),
            drawings: Vec::new(),
            outlines: Vec::new(),
            backdrop: None,
            map_credit: None,
            items: Default::default(),
        }
    }

    fn town() -> Extent {
        Extent {
            west: -73.91,
            south: 40.69,
            east: -73.89,
            north: 40.71,
        }
    }

    /// Tiles in one colour per column, so a stitched pixel shows where it was sampled from;
    /// `missing` columns have no imagery and `fail` makes every request fail.
    struct Fake {
        max: u32,
        calls: AtomicUsize,
        seen: Mutex<Vec<(u32, u32, u32)>>,
        missing: Option<u32>,
        fail: bool,
    }

    impl Fake {
        fn new(max: u32) -> Fake {
            Fake {
                max,
                calls: AtomicUsize::new(0),
                seen: Mutex::new(Vec::new()),
                missing: None,
                fail: false,
            }
        }
    }

    fn png(colour: [u8; 4], size: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(size, size, image::Rgba(colour));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    impl TileSource for Fake {
        fn max_zoom(&self) -> u32 {
            self.max
        }
        fn fetch(&self, z: u32, x: u32, y: u32) -> Result<Fetched, String> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            self.seen.lock().unwrap().push((z, x, y));
            if self.fail {
                return Err("the map service could not be reached: offline".into());
            }
            if self.missing == Some(x) {
                return Ok(Fetched::Missing);
            }
            Ok(Fetched::Image(png(
                [(x % 251) as u8, 100, 50, 255],
                TILE_PX,
            )))
        }
    }

    #[test]
    fn progress_counts_every_tile_and_picture_whether_or_not_a_tile_was_there() {
        use crate::print::progress::tests::watched;
        for labels in [false, true] {
            let mut scenes = vec![scene(town(), Paper::Letter), scene(town(), Paper::A4)];
            let mut fake = Fake::new(15);
            // The first page's first column has no tiles.
            fake.missing = Some(plan(&scenes[0], 15, PRINT_DPI, MAX_PAGE_TILES).tiles()[0].0);
            let over = Fake::new(15);
            let seen = watched(|m| {
                m.expect(progress::LAST);
                underlay(
                    &mut scenes,
                    &fake,
                    labels.then_some(&over as &dyn TileSource),
                    PRINT_DPI,
                    "Esri",
                    "Credit",
                    MAX_FILE_TILES,
                    m,
                )
                .unwrap();
                // Whatever was held back as too soon after another report.
                m.begin(Stage::Pages);
            });
            let fetched = fake.calls.load(Ordering::Relaxed) + over.calls.load(Ordering::Relaxed);
            let work = fetched * progress::TILE + 2 * progress::STITCH;
            assert_eq!((seen[0].stage, seen[0].fraction), (Stage::Map, 0.0));
            assert_eq!(
                seen.last().unwrap().fraction,
                work as f64 / (work + progress::LAST) as f64
            );
            assert!(seen.windows(2).all(|w| w[0].fraction <= w[1].fraction));
        }
    }

    #[test]
    fn a_page_gets_the_zoom_its_paper_needs_within_the_service_and_the_budget() {
        let s = scene(town(), Paper::Letter);
        let p = plan(&s, 19, PRINT_DPI, MAX_PAGE_TILES);
        // About 1.7 km across on a map about 5 inches wide: the image has the paper's pixels,
        // from the first zoom with that much detail; the one below would not have enough.
        let (b, sw, ne) = map_placement(&s);
        assert_eq!(p.width, (b[2] / 72.0 * PRINT_DPI).round() as u32);
        assert_eq!(p.z, 17);
        let across = |z: i32| (ne[0] - sw[0]) / std::f64::consts::TAU * 256.0 * 2f64.powi(z);
        assert!(across(17) >= f64::from(p.width) && across(16) < f64::from(p.width));
        let ratio = f64::from(p.width) / f64::from(p.height);
        assert!((ratio - b[2] / b[3]).abs() < 0.01);
        // A service that stops at zoom 14 gives that zoom, and the image keeps only its detail.
        let low = plan(&s, 14, PRINT_DPI, MAX_PAGE_TILES);
        assert_eq!(low.z, 14);
        assert!(low.width < p.width / 3);
        // A small budget steps down until the tiles fit.
        let tight = plan(&s, 19, PRINT_DPI, 4);
        assert!(tight.tiles().len() <= 4 && tight.z < 17);
    }

    #[test]
    fn tiles_wrap_across_the_antimeridian_and_are_fetched_once() {
        let s = scene(
            Extent {
                west: 170.0,
                south: -20.0,
                east: 190.0,
                north: 0.0,
            },
            Paper::A4,
        );
        let p = plan(&s, 19, PRINT_DPI, MAX_PAGE_TILES);
        let tiles = p.tiles();
        let n = 1u32 << p.z;
        assert!(tiles.iter().all(|&(x, y)| x < n && y < n));
        assert!(tiles.iter().any(|&(x, _)| x == 0) && tiles.iter().any(|&(x, _)| x == n - 1));
        let mut unique = tiles.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), tiles.len());
        // The whole world at zoom 0 is a single tile, however wide the page.
        let world = scene(
            Extent {
                west: -180.0,
                south: -80.0,
                east: 180.0,
                north: 80.0,
            },
            Paper::Letter,
        );
        assert_eq!(plan(&world, 19, PRINT_DPI, 1).tiles(), vec![(0, 0)]);
    }

    /// Esri's labels: a 512-pixel tile, clear but for a half-opaque white wash.
    struct Labels {
        max: u32,
        seen: Mutex<Vec<(u32, u32, u32)>>,
    }

    impl TileSource for Labels {
        fn max_zoom(&self) -> u32 {
            self.max
        }
        fn fetch(&self, z: u32, x: u32, y: u32) -> Result<Fetched, String> {
            self.seen.lock().unwrap().push((z, x, y));
            Ok(Fetched::Image(png([255, 255, 255, 128], 512)))
        }
    }

    #[test]
    fn labels_are_laid_over_the_imagery_from_the_same_tiles_and_zoom() {
        let mut scenes = vec![scene(town(), Paper::Letter)];
        let fake = Fake::new(19);
        let labels = Labels {
            max: 16,
            seen: Mutex::new(Vec::new()),
        };
        underlay(
            &mut scenes,
            &fake,
            Some(&labels),
            PRINT_DPI,
            "Esri",
            ESRI_HYBRID_CREDIT,
            MAX_FILE_TILES,
            &Meter::silent(),
        )
        .unwrap();
        let img = scenes[0].backdrop.as_ref().unwrap();
        let decoded = image::load_from_memory(&img.bytes).unwrap().to_rgb8();
        // Green 100 under a half-white wash: about (100 + 255) / 2.
        let px = decoded.get_pixel(img.width / 2, img.height / 2).0;
        assert!((i32::from(px[1]) - 178).abs() < 12, "{px:?}");
        // Both layers come from the same tiles, no deeper than the shallower layer's last zoom.
        let mut under = fake.seen.lock().unwrap().clone();
        let mut over = labels.seen.lock().unwrap().clone();
        under.sort();
        over.sort();
        assert_eq!(under, over);
        assert!(under.iter().all(|t| t.0 <= 16));
        assert_eq!(scenes[0].attribution, vec![ESRI_HYBRID_CREDIT]);
    }

    #[test]
    fn a_print_names_one_map_or_esri_imagery_with_its_labels() {
        assert_eq!(
            print_layers("esri-hybrid"),
            Some((Source::Esri, Some(Source::EsriLabels)))
        );
        assert_eq!(
            print_layers("maptiler-topo"),
            Some((Source::MapTilerTopo, None))
        );
        assert_eq!(
            print_layers("esri-outdoor"),
            Some((Source::EsriOutdoor, None))
        );
        // The labels alone are not a map to print over.
        assert_eq!(print_layers("esri-labels"), None);
        assert_eq!(print_layers("hybrid"), None);
        assert_eq!(credit(Source::MapTilerHybrid), credit(Source::MapTiler));
        assert_eq!(credit(Source::MapTilerStreets), credit(Source::MapTiler));
        assert_eq!(credit(Source::MapTilerDataviz), credit(Source::MapTiler));
        assert_eq!(credit(Source::EsriLightGray), ESRI_STREETS_CREDIT);
        assert!(credit(Source::EsriDarkGray).starts_with("Powered by Esri"));
        assert_eq!(credit(Source::UsgsTopo), USGS_TOPO_CREDIT);
        assert_eq!(
            print_layers("maptiler-streets"),
            Some((Source::MapTilerStreets, None))
        );
        assert_eq!(print_layers("usgs-topo"), Some((Source::UsgsTopo, None)));
        assert_eq!(service_name(Source::EsriStreets), "Esri");
        assert_eq!(service_name(Source::MapTilerDataviz), "MapTiler");
        assert_eq!(service_name(Source::EsriOutdoor), "Esri");
    }

    #[test]
    fn kept_map_pictures_serve_the_same_maps_and_no_others() {
        let mut first = vec![scene(town(), Paper::Letter)];
        first[0].backdrop = Some(encode(&RgbImage::new(4, 4)).unwrap());
        let mut kept = KeptMap::default();
        let key = |s: &[Scene]| KeptMap::key("esri", 1, 200.0, s);
        kept.keep(kept.clears(), key(&first), &first);

        // Another title is the same map.
        let mut again = vec![scene(town(), Paper::Letter)];
        again[0].title = "Another".into();
        assert!(kept.put_back(&key(&again), &mut again, "Credit"));
        assert_eq!(again[0].backdrop, first[0].backdrop);
        assert_eq!(again[0].attribution, ["Credit"]);

        // Another paper, another consent or another map is not.
        let mut other = vec![scene(town(), Paper::A4)];
        assert!(!kept.put_back(&key(&other), &mut other, "Credit"));
        assert!(other[0].backdrop.is_none());
        let mut later = vec![scene(town(), Paper::Letter)];
        let other_key = KeptMap::key("esri", 2, 200.0, &later);
        assert!(!kept.put_back(&other_key, &mut later, "Credit"));
        kept.clear();
        assert!(!kept.put_back(&key(&later), &mut later, "Credit"));

        // A print that was fetching when the cache was cleared keeps nothing.
        let started = kept.clears();
        kept.clear();
        kept.keep(started, key(&first), &first);
        assert!(!kept.put_back(&key(&later), &mut later, "Credit"));
        kept.keep(kept.clears(), key(&first), &first);
        assert!(kept.put_back(&key(&later), &mut later, "Credit"));
    }

    #[test]
    fn every_page_gets_its_imagery_and_the_credit() {
        let mut scenes = vec![scene(town(), Paper::Letter), scene(town(), Paper::A4)];
        scenes[1].attribution.push("Drawing: survey".into());
        let fake = Fake::new(14);
        underlay(
            &mut scenes,
            &fake,
            None,
            PRINT_DPI,
            "aerial photo",
            "Credit line",
            MAX_FILE_TILES,
            &Meter::silent(),
        )
        .unwrap();
        for s in &scenes {
            let img = s.backdrop.as_ref().unwrap();
            assert_eq!(&img.bytes[..2], &[0xff, 0xd8]);
            let decoded = image::load_from_memory(&img.bytes).unwrap().to_rgb8();
            assert_eq!(decoded.dimensions(), (img.width, img.height));
            // Sampled from the fake tiles, not left white.
            let px = decoded.get_pixel(img.width / 2, img.height / 2).0;
            assert!((i32::from(px[1]) - 100).abs() < 12, "{px:?}");
        }
        assert_eq!(scenes[0].attribution, vec!["Credit line"]);
        assert_eq!(
            scenes[1].attribution,
            vec!["Drawing: survey", "Credit line"]
        );
        // Two identical pages, each fetched under its own plan.
        let calls = fake.calls.load(Ordering::Relaxed);
        assert!((2..=2 * MAX_PAGE_TILES).contains(&calls));
        assert!(fake.seen.lock().unwrap().iter().all(|&(z, _, _)| z <= 14));
    }

    /// A service behind a cache, as the app's tile client is: the first answer for one tile is cut
    /// short (it still starts like a PNG), and every answer is kept until forgotten.
    struct Cached {
        inner: Fake,
        bad: (u32, u32),
        served_bad: AtomicUsize,
        kept: Mutex<HashMap<(u32, u32, u32), Vec<u8>>>,
        forgot: Mutex<Vec<(u32, u32, u32)>>,
    }

    impl TileSource for Cached {
        fn max_zoom(&self) -> u32 {
            self.inner.max
        }
        fn fetch(&self, z: u32, x: u32, y: u32) -> Result<Fetched, String> {
            if let Some(b) = self.kept.lock().unwrap().get(&(z, x, y)) {
                return Ok(Fetched::Image(b.clone()));
            }
            let Fetched::Image(mut bytes) = self.inner.fetch(z, x, y)? else {
                return Ok(Fetched::Missing);
            };
            if (x, y) == self.bad && self.served_bad.fetch_add(1, Ordering::Relaxed) == 0 {
                bytes.truncate(bytes.len() / 2);
            }
            self.kept.lock().unwrap().insert((z, x, y), bytes.clone());
            Ok(Fetched::Image(bytes))
        }
        fn forget(&self, z: u32, x: u32, y: u32) {
            self.forgot.lock().unwrap().push((z, x, y));
            self.kept.lock().unwrap().remove(&(z, x, y));
        }
    }

    #[test]
    fn a_damaged_tile_is_not_served_again_and_the_others_stay_kept() {
        let s = scene(town(), Paper::Letter);
        let p = plan(&s, 16, PRINT_DPI, MAX_PAGE_TILES);
        let all = p.tiles();
        assert!(all.len() > 1);
        let src = Cached {
            inner: Fake::new(16),
            bad: all[0],
            served_bad: AtomicUsize::new(0),
            kept: Mutex::new(HashMap::new()),
            forgot: Mutex::new(Vec::new()),
        };
        let mut scenes = vec![s.clone()];
        let e = underlay(
            &mut scenes,
            &src,
            None,
            PRINT_DPI,
            "Esri",
            "Credit",
            MAX_FILE_TILES,
            &Meter::silent(),
        );
        assert!(e.is_err() && scenes[0].backdrop.is_none());
        assert_eq!(*src.forgot.lock().unwrap(), vec![(p.z, all[0].0, all[0].1)]);
        let kept_before = src.kept.lock().unwrap().len();
        // The service recovered: the retry fetches only the damaged tile again and prints.
        let calls_before = src.inner.calls.load(Ordering::Relaxed);
        underlay(
            &mut scenes,
            &src,
            None,
            PRINT_DPI,
            "Esri",
            "Credit",
            MAX_FILE_TILES,
            &Meter::silent(),
        )
        .unwrap();
        assert!(scenes[0].backdrop.is_some());
        let refetched = src.inner.calls.load(Ordering::Relaxed) - calls_before;
        assert_eq!(refetched, all.len() - kept_before);
        assert!(src.inner.seen.lock().unwrap()[calls_before..]
            .iter()
            .any(|&(_, x, y)| (x, y) == all[0]));
    }

    #[test]
    fn an_unprintable_credit_is_refused_before_any_download() {
        // Characters this PDF cannot print yet, on any sheet.
        let fake = Fake::new(16);
        let mut scenes = vec![scene(town(), Paper::Letter), scene(town(), Paper::A4)];
        let e = underlay(
            &mut scenes,
            &fake,
            None,
            PRINT_DPI,
            "own source's",
            "\u{5730}\u{56f3} credit",
            MAX_FILE_TILES,
            &Meter::silent(),
        )
        .unwrap_err();
        assert!(
            e.contains("Page 1") && e.contains("No imagery was downloaded"),
            "{e}"
        );
        assert_eq!(fake.calls.load(Ordering::Relaxed), 0);
        assert!(scenes
            .iter()
            .all(|s| s.attribution.is_empty() && s.backdrop.is_none()));
        // A credit that fits the first sheet but not a later one is refused the same way.
        let mut scenes = vec![scene(town(), Paper::Letter), scene(town(), Paper::Letter)];
        let room = super::super::MAX_ATTRIBUTION_LINES;
        scenes[1].attribution = vec!["Drawing: survey".into(); room];
        let e = underlay(
            &mut scenes,
            &fake,
            None,
            PRINT_DPI,
            "Esri",
            "Credit",
            MAX_FILE_TILES,
            &Meter::silent(),
        )
        .unwrap_err();
        assert!(
            e.contains("Page 2") && e.contains("No imagery was downloaded"),
            "{e}"
        );
        assert_eq!(fake.calls.load(Ordering::Relaxed), 0);
        assert_eq!(scenes[1].attribution.len(), room);
    }

    #[test]
    fn a_page_shows_white_where_the_service_has_no_imagery() {
        let s = scene(town(), Paper::Letter);
        let mut fake = Fake::new(16);
        let p = plan(&s, 16, PRINT_DPI, MAX_PAGE_TILES);
        let first = p.tiles()[0].0;
        fake.missing = Some(first);
        let tiles = fetch_all(&fake, p.z, &p.tiles(), decode, &Meter::silent()).unwrap();
        assert!(!tiles.keys().any(|&(x, _)| x == first));
        let img = stitch(&p, &tiles);
        assert_eq!(img.get_pixel(0, 0).0, WHITE);
        assert_ne!(img.get_pixel(img.width() - 1, img.height() - 1).0, WHITE);
    }

    #[test]
    fn a_failed_download_refuses_the_page_with_a_way_on() {
        let mut scenes = vec![scene(town(), Paper::Letter)];
        let mut fake = Fake::new(16);
        fake.fail = true;
        let e = underlay(
            &mut scenes,
            &fake,
            None,
            PRINT_DPI,
            "Esri",
            "Credit",
            MAX_FILE_TILES,
            &Meter::silent(),
        )
        .unwrap_err();
        assert!(e.contains("Esri imagery"), "{e}");
        assert!(e.contains("could not be reached"), "{e}");
        assert!(e.contains("Include the map imagery"), "{e}");
        assert!(scenes[0].backdrop.is_none() && scenes[0].attribution.is_empty());
        // Workers stop at the first failure instead of trying every tile.
        assert!(fake.calls.load(Ordering::Relaxed) <= WORKERS);
    }

    #[test]
    fn transparent_and_odd_sized_tiles_are_drawn_on_white_at_tile_size() {
        let clear = decode(&png([0, 0, 0, 0], TILE_PX)).unwrap();
        assert_eq!(clear.get_pixel(5, 5).0, WHITE);
        let half = decode(&png([0, 0, 0, 128], TILE_PX)).unwrap();
        assert_eq!(half.get_pixel(5, 5).0, [127, 127, 127]);
        let big = decode(&png([10, 20, 30, 255], 512)).unwrap();
        assert_eq!(big.dimensions(), (TILE_PX, TILE_PX));
        assert_eq!(big.get_pixel(100, 100).0, [10, 20, 30]);
        assert!(decode(b"not an image").is_err());
    }

    #[test]
    fn a_file_shares_its_tile_allowance_between_its_pages() {
        for source in Source::ALL.into_iter().chain(Source::KEYED) {
            let limit = file_tiles(source);
            for pages in 1..=crate::print::MAX_PAGES {
                let each = page_budget(pages, limit);
                assert!((1..=MAX_PAGE_TILES).contains(&each));
                assert!(pages * each <= limit, "{source:?} {pages}");
            }
        }
        assert_eq!(page_budget(1, MAX_FILE_TILES), MAX_PAGE_TILES);
        assert_eq!(file_tiles(Source::Osm), OSM_FILE_TILES);
        assert_eq!(file_tiles(Source::Esri), MAX_FILE_TILES);
    }

    #[test]
    fn maptiler_prints_only_on_a_plan_that_allows_it_up_to_a4() {
        let a4 = [scene(town(), Paper::A4), scene(town(), Paper::A4)];
        assert!(maptiler_allows(&a4, false, PRINT_DPI)
            .unwrap_err()
            .contains("Free plan"));
        assert!(maptiler_allows(&a4, true, PRINT_DPI).is_ok());
        assert!(maptiler_allows(&a4, true, 301.0).is_err());
        // Letter is 6 mm wider than A4, so it is not within "a maximum size of A4".
        let letter = [scene(town(), Paper::A4), scene(town(), Paper::Letter)];
        assert!(maptiler_allows(&letter, true, PRINT_DPI)
            .unwrap_err()
            .contains("Letter is slightly wider"));
        let big = [scene(town(), Paper::A4), scene(town(), Paper::Tabloid)];
        assert!(maptiler_allows(&big, true, PRINT_DPI)
            .unwrap_err()
            .contains("A4"));
    }

    #[test]
    fn the_window_names_a_map_and_nothing_else() {
        let c: ImageryChoice = serde_json::from_str(r#"{"source":"esri"}"#).unwrap();
        assert_eq!((c.source.as_str(), c.plan_prints), ("esri", false));
        let c: ImageryChoice =
            serde_json::from_str(r#"{"source":"maptiler","planPrints":true}"#).unwrap();
        assert!(c.plan_prints);
        for bad in [
            r#"{"source":"esri","url":"https://example.com/{z}/{x}/{y}"}"#,
            r#"{"source":"esri","key":"x"}"#,
            r#"{"planPrints":true}"#,
        ] {
            assert!(serde_json::from_str::<ImageryChoice>(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn every_built_in_service_has_a_printable_credit() {
        for s in Source::ALL.into_iter().chain(Source::KEYED) {
            assert!(!credit(s).is_empty());
            assert!(crate::print::pdf::encodable(credit(s)), "{s:?}");
            assert!(credit(s).chars().count() <= crate::print::MAX_TEXT_CHARS);
        }
    }

    #[test]
    fn the_usgs_layer_prints_its_short_service_credit() {
        // Owner rule, 2026-12-25: printed credits are short. The window's full credit (online.ts)
        // keeps the acknowledgement USGS asks for (#196).
        assert_eq!(
            credit(Source::UsgsImagery),
            "USDA, USGS The National Map: Orthoimagery"
        );
    }

    /// Like USGS off a coast: the west half of each deep tile is see-through, and one column of
    /// tiles is missing; the floor's tiles are all blue.
    struct Coast {
        asked: Mutex<Vec<(u32, u32, u32)>>,
    }

    impl TileSource for Coast {
        fn max_zoom(&self) -> u32 {
            16
        }
        fn floor_zoom(&self) -> Option<u32> {
            Some(8)
        }
        fn fetch(&self, z: u32, x: u32, y: u32) -> Result<Fetched, String> {
            self.asked.lock().unwrap().push((z, x, y));
            if z == 8 {
                return Ok(Fetched::Image(png([0, 0, 255, 255], TILE_PX)));
            }
            if x % 2 == 1 {
                return Ok(Fetched::Missing);
            }
            let tile = RgbaImage::from_fn(TILE_PX, TILE_PX, |px, _| {
                image::Rgba([0, 255, 0, if px < TILE_PX / 2 { 0 } else { 255 }])
            });
            let mut bytes = std::io::Cursor::new(Vec::new());
            tile.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
            Ok(Fetched::Image(bytes.into_inner()))
        }
    }

    #[test]
    fn see_through_and_missing_tiles_show_the_world_picture_from_the_floor() {
        let s = scene(town(), Paper::Letter);
        let p = plan(&s, 16, PRINT_DPI, MAX_PAGE_TILES);
        assert!(p.z > 8);
        let source = Coast {
            asked: Mutex::new(Vec::new()),
        };
        let tiles = fetch_floored(&source, &p, 8, &Meter::silent()).unwrap();
        for (&(x, _), tile) in &tiles {
            let west = tile.get_pixel(1, 1).0;
            let east = tile.get_pixel(TILE_PX - 2, 1).0;
            assert_eq!(west, [0, 0, 255]);
            assert_eq!(east, if x % 2 == 1 { [0, 0, 255] } else { [0, 255, 0] });
        }
        assert_eq!(tiles.len(), p.tiles().len());
        // Each parent once, however many tiles share it.
        let mut parents: Vec<_> = source.asked.lock().unwrap().clone();
        parents.retain(|k| k.0 == 8);
        let count = parents.len();
        parents.sort_unstable();
        parents.dedup();
        assert_eq!(parents.len(), count);
    }
    /// As `Coast`, with the columns `hole` names missing. While it answers for the floor it notes
    /// the share that the bar shows.
    struct Shore<'a> {
        hole: fn(u32) -> bool,
        meter: &'a Meter<'a>,
        share: &'a Mutex<f64>,
        from_floor: Mutex<Vec<f64>>,
    }

    impl TileSource for Shore<'_> {
        fn max_zoom(&self) -> u32 {
            16
        }
        fn floor_zoom(&self) -> Option<u32> {
            Some(8)
        }
        fn fetch(&self, z: u32, x: u32, _y: u32) -> Result<Fetched, String> {
            if z == 8 {
                // Sent at once, so the share noted is not an older one.
                self.meter.begin(Stage::Map);
                let share = *self.share.lock().unwrap();
                self.from_floor.lock().unwrap().push(share);
            } else if (self.hole)(x) {
                return Ok(Fetched::Missing);
            }
            Ok(Fetched::Image(png([0, 0, 255, 255], TILE_PX)))
        }
    }

    #[test]
    fn progress_waits_for_the_tiles_fetched_from_the_floor() {
        // Wide enough that the page comes from just above the floor, with many tiles under it.
        let wide = Extent {
            west: -73.0,
            south: 40.0,
            east: -69.5,
            north: 42.5,
        };
        // Half the detail of a real page, which keeps the test short.
        let dpi = PRINT_DPI / 2.0;
        let page = scene(wide, Paper::Letter);
        let p = plan(&page, 16, dpi, MAX_PAGE_TILES);
        assert_eq!(p.z, 9);
        let under = parents(&p.tiles(), 1).len();
        assert!(under > 5, "{under}");
        let work = (p.tiles().len() + under) * progress::TILE + progress::STITCH;
        let of_all = |done: usize| done as f64 / (work + progress::LAST) as f64;
        // Every column missing, some, and none.
        let holes: [fn(u32) -> bool; 3] = [|_| true, |x| x % 8 == 0, |_| false];
        for (i, hole) in holes.into_iter().enumerate() {
            let share = Mutex::new(0.0);
            let shares = Mutex::new(Vec::new());
            let meter = Meter::new(|p| {
                *share.lock().unwrap() = p.fraction;
                shares.lock().unwrap().push(p.fraction);
            });
            let source = Shore {
                hole,
                meter: &meter,
                share: &share,
                from_floor: Mutex::new(Vec::new()),
            };
            let mut scenes = vec![page.clone()];
            meter.expect(progress::LAST);
            underlay(
                &mut scenes,
                &source,
                None,
                dpi,
                "aerial photo",
                "Credit",
                MAX_FILE_TILES,
                &meter,
            )
            .unwrap();
            // Whatever was held back as too soon after another report.
            meter.begin(Stage::Pages);
            let from_floor = source.from_floor.lock().unwrap();
            match i {
                0 => assert_eq!(from_floor.len(), under),
                1 => assert!(!from_floor.is_empty() && from_floor.len() < under),
                _ => assert!(from_floor.is_empty()),
            }
            // A tile still being fetched is never counted, nor the picture made from it.
            let most = of_all(work - progress::STITCH - progress::TILE);
            assert!(from_floor.iter().all(|&s| s <= most), "{from_floor:?}");
            let shares = shares.lock().unwrap();
            assert!(shares.windows(2).all(|w| w[0] <= w[1]));
            assert_eq!(*shares.last().unwrap(), of_all(work));
        }
    }
}
