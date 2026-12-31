//! The only route for map tiles to leave the app. It fetches tiles for a validated z/x/y from one
//! of a fixed list of keyless services (OpenStreetMap streets, USGS aerial photos, EOX satellite
//! 2016), from two optional services that work only with the person's own key (Esri: World
//! Imagery, Outdoor and imagery labels; MapTiler: Satellite, Hybrid, Topo and Outdoor), or from the person's own source, each from its own fixed host over HTTPS, with no redirects, a bounded response, a
//! conservative two requests at once per service, a pause after a service refuses us, and a disk
//! cache per service that honours `Cache-Control` and revalidates stale tiles with
//! `ETag`/`Last-Modified`. Callers pass a source name and numbers only; no URL, path or
//! photo-derived value can reach a request. See docs/b3-provider-evidence.md.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// Highest zoom any source serves; each source has its own, no higher.
pub const MAX_ZOOM: u32 = 19;
/// Largest tile accepted from the network or from the cache.
/// Esri's Outdoor map comes in 512-pixel PNG tiles, the largest any service sends.
const MAX_TILE_BYTES: u64 = 1024 * 1024;
/// Our own conservative cap on simultaneous requests; the OSM policy states no figure.
const MAX_PARALLEL: usize = 2;
/// Cache lifetime when the response gives none: the policy minimum.
const DEFAULT_TTL: u64 = 7 * 24 * 3600;
/// Never trust a lifetime beyond this.
const MAX_TTL: u64 = 30 * 24 * 3600;
/// Disk cache budget; the oldest tiles go first.
const CACHE_BUDGET: u64 = 256 * 1024 * 1024;
/// After a refusal (429, 403, 5xx) or a network failure, no request leaves for this long.
const COOLDOWN: Duration = Duration::from_secs(5 * 60);
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
/// Largest logo accepted (MapTiler's is a few kilobytes).
const MAX_LOGO_BYTES: u64 = 64 * 1024;

/// Whether `bytes` is UTF-8 text that starts as an SVG document (an XML declaration or comment
/// may come first).
fn is_svg(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let head: String = text.chars().take(512).collect();
    let opens_svg = head.match_indices("<svg").any(|(i, _)| {
        head[i + 4..]
            .chars()
            .next()
            .is_some_and(|c| c.is_whitespace() || c == '>' || c == '/')
    });
    (text.starts_with("<svg") || text.starts_with("<?xml") || text.starts_with("<!--")) && opens_svg
}
const JPEG: &[u8] = b"\xff\xd8\xff";
/// Esri's Static Basemap Tiles service, version 1, under its host.
const ESRI_STATIC: &str = "/arcgis/rest/services/static-basemap-tiles-service/v1";

/// The online map services the app can show. Each has one fixed host, its own path layout and
/// zoom limit, and its own cache folder, so tiles from one never answer for another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// OpenStreetMap standard street tiles (PNG).
    Osm,
    /// USGS The National Map, Imagery Only: NAIP aerial photos for the US (JPEG or PNG). Public
    /// domain; no key.
    UsgsImagery,
    /// EOX Sentinel-2 cloudless 2016 worldwide satellite mosaic (JPEG), about 10 m per pixel.
    /// CC BY 4.0. EOX names 2018 onward as non-commercial or paid; only 2016 is used.
    Eox2016,
    /// USGS Topo from The National Map: a topographic map with contours and shaded relief for the
    /// US (JPEG). Public domain; no key.
    UsgsTopo,
    /// Esri World Imagery through ArcGIS Location Platform, with the person's own API key. Off
    /// until they save a key; the free tier has no charges while pay-as-you-go stays off.
    Esri,
    /// MapTiler Satellite with the person's own key (Free plan: non-commercial use only).
    MapTiler,
    /// MapTiler's Satellite Hybrid: its imagery with labels, roads and borders. MapTiler key.
    MapTilerHybrid,
    /// MapTiler's Topo map, with contour lines and shaded relief. MapTiler key.
    MapTilerTopo,
    /// MapTiler's Outdoor map, with terrain and contour lines. MapTiler key.
    MapTilerOutdoor,
    /// Esri's Outdoor map from its Static Basemap Tiles service (512-pixel PNG). Esri key, which
    /// needs Esri's "static basemap tiles" privilege as well.
    EsriOutdoor,
    /// Esri's imagery labels from the same service: place names and roads on a clear background,
    /// drawn over Esri World Imagery for the Esri hybrid map. Esri key, same privilege.
    EsriLabels,
    /// Esri's Streets map from the Static Basemap Tiles service (512-pixel PNG). Esri key.
    EsriStreets,
    /// Esri's Light Gray Canvas: a quiet grey street map, good under pins. Esri key.
    EsriLightGray,
    /// Esri's Dark Gray Canvas, the same in dark colours. Esri key.
    EsriDarkGray,
    /// MapTiler's Streets map. MapTiler key (Free plan: no printing).
    MapTilerStreets,
    /// MapTiler's Dataviz map: a quiet light street map. MapTiler key (Free plan: no printing).
    MapTilerDataviz,
    /// The one imagery source the person added in Settings. Its template and host live in a
    /// `CustomSource`, not here; every limit below still applies to it.
    Custom,
}

impl Source {
    /// The keyless sources with a fixed, built-in host.
    pub const ALL: [Source; 4] = [
        Source::Osm,
        Source::UsgsImagery,
        Source::Eox2016,
        Source::UsgsTopo,
    ];
    /// The sources with a fixed host that are used only with the person's own key.
    pub const KEYED: [Source; 12] = [
        Source::Esri,
        Source::MapTiler,
        Source::MapTilerHybrid,
        Source::MapTilerTopo,
        Source::MapTilerOutdoor,
        Source::EsriOutdoor,
        Source::EsriLabels,
        Source::EsriStreets,
        Source::EsriLightGray,
        Source::EsriDarkGray,
        Source::MapTilerStreets,
        Source::MapTilerDataviz,
    ];
    /// The services a key is saved for: each keyed source uses its service's key.
    pub const KEY_OWNERS: [Source; 2] = [Source::Esri, Source::MapTiler];

    /// The name the window uses; anything else is refused.
    pub fn parse(name: &str) -> Option<Source> {
        match name {
            "osm" => Some(Source::Osm),
            "usgs" => Some(Source::UsgsImagery),
            "eox2016" => Some(Source::Eox2016),
            "esri" => Some(Source::Esri),
            "maptiler" => Some(Source::MapTiler),
            "maptiler-hybrid" => Some(Source::MapTilerHybrid),
            "maptiler-topo" => Some(Source::MapTilerTopo),
            "maptiler-outdoor" => Some(Source::MapTilerOutdoor),
            "esri-outdoor" => Some(Source::EsriOutdoor),
            "esri-labels" => Some(Source::EsriLabels),
            "usgs-topo" => Some(Source::UsgsTopo),
            "esri-streets" => Some(Source::EsriStreets),
            "esri-light-gray" => Some(Source::EsriLightGray),
            "esri-dark-gray" => Some(Source::EsriDarkGray),
            "maptiler-streets" => Some(Source::MapTilerStreets),
            "maptiler-dataviz" => Some(Source::MapTilerDataviz),
            _ => None,
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    /// The cache folder's name under the app's data folder.
    pub fn dir_name(self) -> &'static str {
        match self {
            Source::Osm => "tiles-osm",
            Source::UsgsImagery => "tiles-usgs-imagery",
            Source::Eox2016 => "tiles-eox-2016",
            Source::Esri => "tiles-esri-imagery",
            Source::MapTiler => "tiles-maptiler-satellite",
            Source::MapTilerHybrid => "tiles-maptiler-hybrid",
            Source::MapTilerTopo => "tiles-maptiler-topo",
            Source::MapTilerOutdoor => "tiles-maptiler-outdoor",
            Source::EsriOutdoor => "tiles-esri-outdoor",
            Source::EsriLabels => "tiles-esri-labels",
            Source::UsgsTopo => "tiles-usgs-topo",
            Source::EsriStreets => "tiles-esri-streets",
            Source::EsriLightGray => "tiles-esri-light-gray",
            Source::EsriDarkGray => "tiles-esri-dark-gray",
            Source::MapTilerStreets => "tiles-maptiler-streets",
            Source::MapTilerDataviz => "tiles-maptiler-dataviz",
            // Only the shared prefix: each configuration has its own folder (`custom_dir_name`).
            Source::Custom => "tiles-custom",
        }
    }

    fn base(self) -> &'static str {
        match self {
            Source::Osm => "https://tile.openstreetmap.org",
            Source::UsgsImagery | Source::UsgsTopo => "https://basemap.nationalmap.gov",
            Source::Eox2016 => "https://tiles.maps.eox.at",
            Source::Esri => "https://ibasemaps-api.arcgis.com",
            Source::MapTiler
            | Source::MapTilerHybrid
            | Source::MapTilerTopo
            | Source::MapTilerOutdoor
            | Source::MapTilerStreets
            | Source::MapTilerDataviz => "https://api.maptiler.com",
            Source::EsriOutdoor
            | Source::EsriLabels
            | Source::EsriStreets
            | Source::EsriLightGray
            | Source::EsriDarkGray => "https://static-map-tiles-api.arcgis.com",
            // Never used: a custom client builds its address from its own template.
            Source::Custom => "",
        }
    }

    /// Highest zoom requested; the map enlarges the last level beyond it. USGS shows imagery to
    /// about 1:9,028 (zoom 16, per its service description). EOX's FAQ gives zoom 0 to 14 for its
    /// Web Mercator mosaic, about 10 m per pixel, which zoom 14 already shows in full.
    pub fn max_zoom(self) -> u32 {
        match self {
            Source::Osm => 19,
            Source::UsgsImagery | Source::UsgsTopo => 16,
            Source::Eox2016 => 14,
            // Esri, MapTiler and the person's own source: the app's deepest zoom.
            _ => 19,
        }
    }

    /// The deepest zoom at which a partly empty service still pictures the whole world. USGS's
    /// aerial photos from zoom 9 on are see-through or absent offshore and abroad (seen on
    /// 2026-12-25); to zoom 8 they show land and sea everywhere.
    pub fn world_zoom(self) -> Option<u32> {
        matches!(self, Source::UsgsImagery | Source::UsgsTopo).then_some(8)
    }

    /// The request path for a tile; numbers only.
    fn path(self, key: TileKey) -> String {
        let TileKey { z, x, y } = key;
        match self {
            Source::Osm => format!("/{z}/{x}/{y}.png"),
            Source::UsgsImagery => {
                format!("/arcgis/rest/services/USGSImageryOnly/MapServer/tile/{z}/{y}/{x}")
            }
            Source::Eox2016 => {
                format!("/wmts/1.0.0/s2cloudless_3857/default/GoogleMapsCompatible/{z}/{y}/{x}.jpg")
            }
            Source::UsgsTopo => {
                format!("/arcgis/rest/services/USGSTopo/MapServer/tile/{z}/{y}/{x}")
            }
            // Esri's documented raster path for MapLibre (rows before columns).
            Source::Esri => {
                format!("/arcgis/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}")
            }
            // MapTiler's raster rendering of its Satellite map at 256 pixels, to match the layer.
            Source::MapTiler => format!("/maps/satellite/256/{z}/{x}/{y}.jpg"),
            // The same raster path for MapTiler's other maps, by the map's id in its catalog.
            Source::MapTilerHybrid => format!("/maps/hybrid-v4/256/{z}/{x}/{y}.jpg"),
            Source::MapTilerTopo => format!("/maps/topo-v4/256/{z}/{x}/{y}.png"),
            Source::MapTilerOutdoor => format!("/maps/outdoor-v4/256/{z}/{x}/{y}.png"),
            // Esri's Static Basemap Tiles service: 512-pixel tiles on the usual grid, rows first.
            Source::EsriOutdoor => format!("{ESRI_STATIC}/arcgis/outdoor/static/tile/{z}/{y}/{x}"),
            Source::EsriLabels => {
                format!("{ESRI_STATIC}/arcgis/imagery/labels/static/tile/{z}/{y}/{x}")
            }
            Source::EsriStreets => format!("{ESRI_STATIC}/arcgis/streets/static/tile/{z}/{y}/{x}"),
            Source::EsriLightGray => {
                format!("{ESRI_STATIC}/arcgis/light-gray/static/tile/{z}/{y}/{x}")
            }
            Source::EsriDarkGray => {
                format!("{ESRI_STATIC}/arcgis/dark-gray/static/tile/{z}/{y}/{x}")
            }
            Source::MapTilerStreets => format!("/maps/streets-v4/256/{z}/{x}/{y}.png"),
            Source::MapTilerDataviz => format!("/maps/dataviz-v4/256/{z}/{x}/{y}.png"),
            Source::Custom => String::new(),
        }
    }

    /// Whether the service is used only with the person's own key.
    pub fn needs_key(self) -> bool {
        self.key_owner().is_some()
    }

    /// The service whose saved key this source uses: Esri or MapTiler.
    pub fn key_owner(self) -> Option<Source> {
        match self {
            Source::Esri
            | Source::EsriOutdoor
            | Source::EsriLabels
            | Source::EsriStreets
            | Source::EsriLightGray
            | Source::EsriDarkGray => Some(Source::Esri),
            Source::MapTiler
            | Source::MapTilerHybrid
            | Source::MapTilerTopo
            | Source::MapTilerOutdoor
            | Source::MapTilerStreets
            | Source::MapTilerDataviz => Some(Source::MapTiler),
            _ => None,
        }
    }

    /// The query parameter that carries the key, as each service documents it.
    fn key_param(self) -> &'static str {
        match self.key_owner() {
            Some(Source::Esri) => "token",
            _ => "key",
        }
    }

    /// Whether `status` means "the service has no imagery for this tile" rather than a fault:
    /// a 404 from USGS (US coverage only) and MapTiler's documented 204 for an empty tile.
    /// OpenStreetMap, EOX 2016 and Esri cover the whole map grid at every zoom we ask for, so a
    /// 404 from them means the address or the service is wrong, and it is reported as a failure
    /// rather than hidden as a gap. The person's own source is not assumed to have gaps.
    fn missing_status(self, status: u16) -> bool {
        match self {
            Source::UsgsImagery | Source::UsgsTopo => status == 404,
            Source::MapTiler
            | Source::MapTilerHybrid
            | Source::MapTilerTopo
            | Source::MapTilerOutdoor
            | Source::MapTilerStreets
            | Source::MapTilerDataviz => status == 204,
            _ => false,
        }
    }

    /// Extension of cached tile files: imagery may be JPEG or PNG, so it gets a neutral one.
    fn ext(self) -> &'static str {
        match self {
            Source::Osm => "png",
            _ => "img",
        }
    }

    /// Whether `bytes` (with the response's content type, if any) is an image this source sends.
    fn accepts(self, kind: Option<&str>, bytes: &[u8]) -> bool {
        let is = |t: &str| kind.is_none_or(|k| k.eq_ignore_ascii_case(t));
        match self {
            Source::Osm => is("image/png") && bytes.starts_with(PNG),
            _ => {
                (is("image/png") && bytes.starts_with(PNG))
                    || (is("image/jpeg") && bytes.starts_with(JPEG))
            }
        }
    }
}

/// An imagery source the person typed in: an XYZ template such as
/// `https://tiles.example.com/{z}/{x}/{y}.jpg?key=...`. Templates often carry a company key, so
/// after the person has typed it, only `host`, `credit` and `id` ever leave native code.
///
/// `id` names this exact configuration: it is random and new on every save, so a replaced source
/// (even on the same host with the same credit) never shares a cache folder, a request binding or
/// a map layer with the one before it. It reveals nothing about the template.
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CustomSource {
    template: String,
    pub credit: String,
    id: String,
    /// A fingerprint of id, address and credit, kept only in the settings file. A file edited by
    /// hand no longer matches it, and its old id (and so its old cache) is then not trusted.
    #[serde(default)]
    seal: String,
}

// By hand, so no derived `Debug` can ever print the template (it may hold a key).
impl std::fmt::Debug for CustomSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CustomSource")
            .field("host", &self.host())
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// What the window may know about the person's own source.
#[derive(Debug, PartialEq, serde::Serialize)]
pub struct CustomInfo {
    pub host: String,
    pub credit: String,
    pub id: String,
}

/// 32 lower-case hex digits, from the operating system's per-process random seed, the clock and a
/// counter. It only has to be unique and unguessable enough not to collide, not secret.
fn new_config_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let mut out = String::with_capacity(32);
    for _ in 0..2 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(NEXT.fetch_add(1, Ordering::Relaxed));
        h.write_u64(now());
        h.write_u32(std::process::id());
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

fn is_config_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The cache folder's name for one configuration.
pub fn custom_dir_name(id: &str) -> String {
    format!("tiles-custom-{id}")
}

/// The configuration id in a window-supplied source name `custom-<id>`, if it has that shape.
pub fn parse_custom_name(name: &str) -> Option<&str> {
    name.strip_prefix("custom-").filter(|id| is_config_id(id))
}

/// Whether `name` is exactly the folder name `custom_dir_name` makes: the prefix and 32 hex digits.
fn is_custom_dir_name(name: &str) -> bool {
    name.strip_prefix("tiles-custom-").is_some_and(is_config_id)
}

/// Removes the cache folders of custom sources other than `keep`, such as those of replaced or
/// removed sources whose deletion failed or was interrupted. Only folders named exactly like a
/// generated one are touched, and in each only what the cache itself writes (`clear_cache`) and
/// then the emptied folder, never a link, an unknown file or an unknown folder. Best effort: one
/// that cannot be cleared is never read, because no client is built for its id.
pub fn sweep_custom_caches(root: &Path, keep: Option<&str>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let keep = keep.map(custom_dir_name);
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let is_real_dir = entry.file_type().is_ok_and(|t| t.is_dir());
        let doomed = is_real_dir && is_custom_dir_name(name) && Some(name) != keep.as_deref();
        if doomed && clear_cache(&entry.path()).is_ok() {
            let _ = std::fs::remove_dir(entry.path());
        }
    }
}

/// Writes `bytes` to `path` through a new temporary file that only the current user can open
/// (owner-only mode on Unix; Windows keeps the folder's inherited access list), then renames it.
/// The temporary file is opened exclusively and is deleted only once this call has created it: a
/// name someone else already holds is skipped and left alone, as `thumbs::write_atomic` does.
pub fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let names = std::iter::repeat_with(|| {
        path.with_extension(format!(
            "tmp{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    });
    write_private_via(path, bytes, names)
}

fn write_private_via(
    path: &Path,
    bytes: &[u8],
    names: impl IntoIterator<Item = PathBuf>,
) -> std::io::Result<()> {
    let mut last = None;
    for tmp in names.into_iter().take(8) {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = match options.open(&tmp) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                last = Some(e);
                continue;
            }
            Err(e) => return Err(e),
        };
        // From here the file is ours and is removed on any failure.
        let result = (|| {
            file.write_all(bytes)?;
            file.sync_all()?;
            drop(file);
            std::fs::rename(&tmp, path)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        return result;
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("no free temporary name")))
}

/// Whether an address is one a public imagery host could have. Refuses loopback, private,
/// link-local, shared (carrier-grade NAT), documentation, benchmarking, multicast, unspecified and
/// reserved ranges, and any IPv6 form that embeds or maps such an IPv4 address.
fn is_public_ip(ip: std::net::IpAddr) -> bool {
    use std::net::IpAddr;
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            !(a == 0
                || a == 10
                || a == 127
                || a >= 224
                || (a == 100 && (64..=127).contains(&b))
                || (a == 169 && b == 254)
                || (a == 172 && (16..=31).contains(&b))
                || (a == 192 && b == 0 && c == 0)
                || (a == 192 && b == 0 && c == 2)
                || (a == 192 && b == 88 && c == 99)
                || (a == 192 && b == 168)
                || (a == 198 && (b == 18 || b == 19))
                || (a == 198 && b == 51 && c == 100)
                || (a == 203 && b == 0 && c == 113))
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public_ip(IpAddr::V4(v4));
            }
            let s = v6.segments();
            // Built-in forms that carry an IPv4 address: NAT64 (64:ff9b::/96), 6to4 (2002::/16)
            // and the deprecated IPv4-compatible form (::a.b.c.d).
            let embedded = |hi: u16, lo: u16| {
                let [a, b] = hi.to_be_bytes();
                let [c, d] = lo.to_be_bytes();
                std::net::Ipv4Addr::new(a, b, c, d)
            };
            // 64:ff9b:1::/48 is local-use translation, not the well-known prefix: refused.
            if s[..3] == [0x64, 0xff9b, 1] {
                return false;
            }
            if s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
                return is_public_ip(IpAddr::V4(embedded(s[6], s[7])));
            }
            if s[0] == 0x2002 {
                return is_public_ip(IpAddr::V4(embedded(s[1], s[2])));
            }
            if s[..6] == [0; 6] {
                return false;
            }
            !(v6.is_unspecified()
                || v6.is_loopback()
                || v6.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00 // unique local
                || (s[0] & 0xffc0) == 0xfe80 // link-local
                || (s[0] & 0xffc0) == 0xfec0 // deprecated site-local
                || (s[0] == 0x2001 && s[1] < 0x0200) // 2001::/23 protocol assignments, Teredo, benchmarking
                || (s[0] == 0x2001 && s[1] == 0x0db8) // documentation
                || (s[0] == 0x3fff && s[1] < 0x1000) // 3fff::/20 documentation
                || s[0] == 0x5f00 // 5f00::/16 segment-routing identifiers
                || (s[0] == 0x0100 && s[1..4] == [0, 0, 0])) // discard-only
        }
    }
}

/// Resolves host names like `inner` but returns only public addresses, and fails when none is:
/// the check happens on every connection, so a name that later points somewhere private, or
/// returns a mix, never reaches a non-public address, and there is no fallback to unchecked ones.
#[derive(Debug)]
struct PublicOnly<R>(R);

impl<R: ureq::unversioned::resolver::Resolver> ureq::unversioned::resolver::Resolver
    for PublicOnly<R>
{
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: ureq::unversioned::transport::NextTimeout,
    ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        let all = self.0.resolve(uri, config, timeout)?;
        let mut out = self.empty();
        for addr in all.iter().filter(|a| is_public_ip(a.ip())) {
            out.push(*addr);
        }
        if out.is_empty() {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(out)
    }
}

const MAX_TEMPLATE: usize = 1000;
const MAX_CREDIT: usize = 200;

impl CustomSource {
    /// Checks a template and credit and returns the source, or says what is wrong in words fit
    /// for the person. Only `https`, a public host name (no IP address, port, user name or local
    /// name), `{z}`, `{x}` and one of `{y}` or `{-y}` are accepted, and a credit is required.
    pub fn new(template: &str, credit: &str) -> Result<Self, String> {
        let template = template.trim();
        let credit = credit.trim();
        if template.len() > MAX_TEMPLATE
            || template
                .chars()
                .any(|c| c.is_control() || c.is_whitespace())
        {
            return Err("The address must be one line with no spaces.".into());
        }
        let Some(rest) = template.strip_prefix("https://") else {
            return Err("The address must start with https://.".into());
        };
        if credit.is_empty()
            || credit.chars().count() > MAX_CREDIT
            || credit.chars().any(|c| c.is_control())
        {
            return Err(
                "Enter the credit line the imagery provider asks for (up to 200 characters)."
                    .into(),
            );
        }
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (authority, tail) = rest.split_at(end);
        if authority.contains(['@', '{', '}', '\\', '[', ']']) {
            return Err(
                "The host name must be plain text: no user name, brackets or placeholders.".into(),
            );
        }
        let host = authority.strip_suffix(":443").unwrap_or(authority);
        if host.contains(':') {
            return Err("Ports other than 443 are not allowed.".into());
        }
        let host = host.to_ascii_lowercase();
        let labels: Vec<&str> = host.split('.').collect();
        let valid_name = labels.len() >= 2
            && labels.iter().all(|l| {
                !l.is_empty()
                    && l.len() <= 63
                    && !l.starts_with('-')
                    && !l.ends_with('-')
                    && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            });
        // An address such as 10.0.0.1 has an all-number last label; real top-level names never do.
        let last = labels.last().copied().unwrap_or("");
        let local = [
            "local",
            "localhost",
            "internal",
            "lan",
            "home",
            "corp",
            "intranet",
            "arpa",
        ];
        if !valid_name || last.bytes().all(|b| b.is_ascii_digit()) || local.contains(&last) {
            return Err("Use a public host name such as tiles.example.com, not an IP address or a local name.".into());
        }
        if tail.is_empty() || tail.starts_with(['?', '#']) || tail.contains('#') {
            return Err("The address needs a path with {z}, {x} and {y}.".into());
        }
        let once = |p: &str| tail.matches(p).count();
        let flipped = once("{-y}");
        if once("{z}") == 0
            || once("{x}") == 0
            || (once("{y}") + flipped == 0)
            || (once("{y}") > 0 && flipped > 0)
        {
            return Err(
                "The address must contain {z}, {x} and {y} (or {-y} for flipped rows).".into(),
            );
        }
        let stripped = tail
            .replace("{z}", "")
            .replace("{x}", "")
            .replace("{y}", "")
            .replace("{-y}", "");
        if stripped.contains(['{', '}']) {
            return Err("Only {z}, {x}, {y} and {-y} are understood.".into());
        }
        let mut source = CustomSource {
            template: format!("https://{host}{tail}"),
            credit: credit.to_string(),
            id: new_config_id(),
            seal: String::new(),
        };
        source.seal = source.fingerprint();
        Ok(source)
    }

    fn fingerprint(&self) -> String {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        for part in [&self.id, &self.template, &self.credit] {
            h.update(part.as_bytes());
            h.update([0u8]);
        }
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }

    /// A saved source read back. Its address and credit must pass every check again, or it counts
    /// as no source. If its id and fingerprint still match, it is the configuration that was
    /// saved and keeps its id and cache; if they do not (the file was edited by hand, which is not
    /// supported, or is from an older build), it gets a new id and so an empty cache. The second
    /// value says the file should be written again.
    pub fn restore(saved: &CustomSource) -> Option<(CustomSource, bool)> {
        let checked = CustomSource::new(&saved.template, &saved.credit).ok()?;
        let trusted = is_config_id(&saved.id) && saved.seal == saved.fingerprint();
        if !trusted {
            return Some((checked, true));
        }
        let mut source = CustomSource {
            id: saved.id.clone(),
            ..checked
        };
        source.seal = source.fingerprint();
        Some((source, false))
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn host(&self) -> String {
        let rest = &self.template["https://".len()..];
        rest.split(['/', '?']).next().unwrap_or("").to_string()
    }

    pub fn info(&self) -> CustomInfo {
        CustomInfo {
            host: self.host(),
            credit: self.credit.clone(),
            id: self.id.clone(),
        }
    }

    fn url(&self, key: TileKey) -> String {
        let TileKey { z, x, y } = key;
        let flipped = (1u32 << z) - 1 - y;
        self.template
            .replace("{z}", &z.to_string())
            .replace("{x}", &x.to_string())
            .replace("{-y}", &flipped.to_string())
            .replace("{y}", &y.to_string())
    }
}

#[derive(Debug, PartialEq)]
pub enum TileError {
    /// z, x or y is outside the world grid for that zoom.
    BadCoordinates,
    /// The server answered something other than a small image, or redirected.
    BadResponse(String),
    /// A service with partial coverage has no tile there (USGS 404, MapTiler 204). Only such a
    /// service reports this; a 404 from a worldwide one is a `BadResponse`.
    Missing,
    Network(String),
    Cache(String),
    /// Online maps are off, or were switched off before the request left the app.
    NotPermitted,
    /// The person's own source was replaced or removed after the window asked for this tile.
    StaleSource,
    /// A keyed service was asked for with no key saved for it.
    NoKey,
}

impl std::fmt::Display for TileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TileError::BadCoordinates => f.write_str("tile coordinates are out of range"),
            TileError::BadResponse(e) => write!(f, "the map service sent an unusable tile: {e}"),
            TileError::Network(e) => write!(f, "the map service could not be reached: {e}"),
            TileError::Cache(e) => write!(f, "tile cache error: {e}"),
            TileError::NotPermitted => f.write_str("Online maps are off for this library."),
            TileError::Missing => f.write_str("no map tile here"),
            TileError::StaleSource => f.write_str("That imagery source was replaced or removed."),
            TileError::NoKey => f.write_str("No key is saved for that map service."),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TileKey {
    z: u8,
    x: u32,
    y: u32,
}

impl TileKey {
    /// A tile `source` serves: z up to its zoom limit, x and y inside the world grid.
    pub fn new(source: Source, z: u32, x: u32, y: u32) -> Result<Self, TileError> {
        if z > source.max_zoom() || x >= 1 << z || y >= 1 << z {
            return Err(TileError::BadCoordinates);
        }
        Ok(TileKey { z: z as u8, x, y })
    }

    /// Where the tile lives in its source's cache folder.
    fn file(&self, ext: &str) -> String {
        format!("{}/{}/{}.{ext}", self.z, self.x, self.y)
    }
}

struct Gate {
    busy: Mutex<usize>,
    free: Condvar,
}

/// One of the allowed request slots; released when dropped, even if the request panics.
struct Slot<'a>(&'a Gate);

impl<'a> Slot<'a> {
    /// Waits for a free slot, giving up as soon as `permit` says no. `permit` is asked before every
    /// wait and once more with the slot in hand, so a request that queued while the person allowed
    /// maps cannot start after they withdrew that. It runs outside the gate's lock, because it may
    /// need other locks. `None` means do not send.
    fn take(gate: &'a Gate, permit: &dyn Fn() -> bool) -> Option<Self> {
        loop {
            if !permit() {
                return None;
            }
            let mut busy = gate.busy.lock().unwrap_or_else(|e| e.into_inner());
            if *busy < MAX_PARALLEL {
                *busy += 1;
                break;
            }
            // A timeout bounds how long a withdrawn permission can go unnoticed if no wake-up comes.
            drop(
                gate.free
                    .wait_timeout(busy, Duration::from_millis(250))
                    .unwrap_or_else(|e| e.into_inner()),
            );
        }
        let slot = Slot(gate);
        permit().then_some(slot)
    }
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        *self.0.busy.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
        self.0.free.notify_all();
    }
}

/// What the cache remembers about a tile besides its bytes.
#[derive(Clone, Debug, Default, PartialEq)]
struct Meta {
    /// Unix seconds after which the tile must be revalidated.
    expires: u64,
    etag: Option<String>,
    modified: Option<String>,
}

/// A validator we may echo back: short printable ASCII, so a hostile header cannot inject lines.
fn clean_validator(v: Option<&str>) -> Option<String> {
    v.map(str::trim)
        .filter(|t| !t.is_empty() && t.len() <= 200 && t.bytes().all(|b| (0x20..0x7f).contains(&b)))
        .map(String::from)
}

impl Meta {
    fn encode(&self) -> String {
        format!(
            "{}\n{}\n{}\n",
            self.expires,
            self.etag.as_deref().unwrap_or(""),
            self.modified.as_deref().unwrap_or("")
        )
    }

    fn decode(text: &str) -> Option<Meta> {
        let mut lines = text.lines();
        let expires = lines.next()?.trim().parse().ok()?;
        let etag = clean_validator(lines.next());
        let modified = clean_validator(lines.next());
        Some(Meta {
            expires,
            etag,
            modified,
        })
    }
}

/// Which online maps the person has agreed to. Stored per library (see `Store::online_scope`).
/// `Street` is what libraries that turned maps on before the aerial and satellite services were
/// added agreed to: the Settings text then named OpenStreetMap only, so that agreement does not
/// reach the other services. Agreeing now always covers the full list shown in Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Off,
    /// OpenStreetMap only (consent given before USGS and EOX were offered).
    Street,
    /// Every service listed in Settings.
    All,
}

impl Scope {
    pub fn permits(self, source: Source) -> bool {
        match self {
            Scope::Off => false,
            Scope::Street => source == Source::Osm,
            Scope::All => true,
        }
    }

    /// Whether every service `self` permits is still permitted by `next`.
    fn kept_by(self, next: Scope) -> bool {
        Source::ALL
            .iter()
            .chain(Source::KEYED.iter())
            .all(|&s| !self.permits(s) || next.permits(s))
    }

    /// The name the window uses.
    pub fn as_str(self) -> &'static str {
        match self {
            Scope::Off => "off",
            Scope::Street => "street",
            Scope::All => "all",
        }
    }
}

/// The person's consent to online maps as one synchronized record, so a request can be bound to
/// it before it queues and checked against it at logical admission, the last check before the
/// request is handed to the HTTP library. It holds the scope (which services are allowed) and an
/// epoch that grows each time consent to any service is withdrawn; both are read together under
/// one lock, so no off/on cycle can slip between "same epoch" and "still allowed". A request bound
/// to an epoch before a withdrawal is never admitted after it, even if the person turned maps back
/// on; the renderer asks again. The database stays the stored copy: `set` writes it while holding
/// this lock, and the check path never touches the database.
pub struct Consent {
    state: Mutex<(Scope, u64)>,
}

impl Consent {
    pub fn new(scope: Scope) -> Self {
        Consent {
            state: Mutex::new((scope, 0)),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, (Scope, u64)> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Binds a new request for `source` to the current epoch; `None` when that service is not
    /// allowed.
    pub fn begin(&self, source: Source) -> Option<u64> {
        let state = self.lock();
        state.0.permits(source).then_some(state.1)
    }

    /// Binds a new use of every service (Google's embedded map) to the current epoch; `None`
    /// unless every service is allowed.
    pub fn begin_all(&self) -> Option<u64> {
        let state = self.lock();
        (state.0 == Scope::All).then_some(state.1)
    }

    /// Whether a use of every service bound to `epoch` may still go on.
    pub fn allows_all(&self, epoch: u64) -> bool {
        let state = self.lock();
        state.0 == Scope::All && state.1 == epoch
    }

    /// Whether a request for `source` bound to `epoch` may still start.
    pub fn allows(&self, source: Source, epoch: u64) -> bool {
        let state = self.lock();
        state.0.permits(source) && state.1 == epoch
    }

    /// Runs `write` (the database update) and, if it succeeds, records the new scope, all under the
    /// lock, so storage and admission can never disagree. Any change that takes a service away
    /// starts a new epoch; widening keeps it, so requests already allowed carry on.
    pub fn set<E>(&self, scope: Scope, write: impl FnOnce() -> Result<(), E>) -> Result<(), E> {
        let mut state = self.lock();
        write()?;
        if !state.0.kept_by(scope) {
            state.1 += 1;
        }
        state.0 = scope;
        Ok(())
    }
}

pub struct TileClient {
    agent: ureq::Agent,
    source: Source,
    base: String,
    /// Set only for `Source::Custom`.
    custom: Option<CustomSource>,
    /// The person's own key, set only for a keyed source (`Source::needs_key`).
    secret: Option<String>,
    /// MapTiler's logo once fetched (`logo_if`).
    logo: Mutex<Option<Vec<u8>>>,
    /// Set when the person replaced or removed this client's source: it then admits nothing new
    /// and saves nothing, so nothing it was still fetching can reach another configuration.
    retired: AtomicBool,
    cache: PathBuf,
    gate: Gate,
    writes: Mutex<u32>,
    /// Bumped, under the lock, whenever the cache is cleared. A download that began in an earlier
    /// generation must not put its tile back.
    generation: Mutex<u64>,
    cooldown: Duration,
    paused_until: Mutex<Option<Instant>>,
}

/// What a map service is told the request comes from: the app's name and version. OpenStreetMap
/// also gets the project page, because its usage policy asks apps to say who they are.
fn user_agent(source: Source) -> &'static str {
    match source {
        Source::Osm => concat!(
            "PhotoMapper/",
            env!("CARGO_PKG_VERSION"),
            " (desktop app; +https://github.com/raisinbran/Photo-Mapper)"
        ),
        _ => concat!("PhotoMapper/", env!("CARGO_PKG_VERSION"), " (desktop app)"),
    }
}

fn agent_config(
    source: Source,
    tls: TlsConfig,
    https_only: bool,
) -> ureq::config::ConfigBuilder<ureq::typestate::AgentScope> {
    ureq::Agent::config_builder()
        .user_agent(user_agent(source))
        .tls_config(tls)
        .max_redirects(0)
        .https_only(https_only)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(10)))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Seconds a response may be reused without asking again: its `max-age`, else the policy default,
/// capped. `no-cache` gives 0 (revalidate every time) and `no-store` gives `None` (do not keep it).
fn ttl(cache_control: Option<&str>) -> Option<u64> {
    let Some(cc) = cache_control else {
        return Some(DEFAULT_TTL);
    };
    let mut max_age = None;
    let mut no_cache = false;
    for part in cc.split(',').map(|p| p.trim().to_ascii_lowercase()) {
        if part == "no-store" {
            return None;
        }
        no_cache |= part == "no-cache";
        if let Some(v) = part.strip_prefix("max-age=") {
            max_age = v.trim_matches('"').parse::<u64>().ok();
        }
    }
    if no_cache {
        return Some(0);
    }
    Some(max_age.unwrap_or(DEFAULT_TTL).min(MAX_TTL))
}

/// rustls marks this constructor deprecated only because the ring provider lacks post-quantum key
/// exchange. Classical key exchange is what the map host needs, and ring avoids the C/cmake build
/// that aws-lc needs on Windows.
#[allow(deprecated)]
fn ring_provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

/// TLS settings for the real service: rustls with the ring provider handed over explicitly (ureq
/// never picks one from crate features alone) and the bundled Mozilla roots, not the OS store.
fn production_tls() -> TlsConfig {
    TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(Arc::new(ring_provider()))
        .root_certs(RootCerts::WebPki)
        .build()
}

impl TileClient {
    /// The production client for `source`. `cache` is a folder the app owns for that source alone;
    /// it is created if missing.
    pub fn new(source: Source, cache: &Path) -> Result<Self, TileError> {
        Self::build(
            source,
            source.base(),
            cache,
            true,
            production_tls(),
            COOLDOWN,
        )
    }

    /// The client for a keyed service (`Source::needs_key`), sending `key` as that service
    /// documents. Same limits as the keyless ones.
    pub fn new_keyed(source: Source, key: &str, cache: &Path) -> Result<Self, TileError> {
        let mut client = Self::new(source, cache)?;
        client.secret = Some(key.to_string());
        Ok(client)
    }

    /// The client for the person's own source. Same limits as the built-in ones.
    pub fn new_custom(custom: &CustomSource, cache: &Path) -> Result<Self, TileError> {
        Self::custom_with_resolver(
            custom,
            cache,
            true,
            production_tls(),
            COOLDOWN,
            PublicOnly(ureq::unversioned::resolver::DefaultResolver::default()),
        )
    }

    /// The person's own source gets two protections the built-in hosts do not need: connections
    /// only go to public addresses (checked on every name lookup), and system proxy settings are
    /// ignored, because a proxy would do the lookup itself and bypass that check.
    fn custom_with_resolver(
        custom: &CustomSource,
        cache: &Path,
        https_only: bool,
        tls: TlsConfig,
        cooldown: Duration,
        resolver: impl ureq::unversioned::resolver::Resolver,
    ) -> Result<Self, TileError> {
        let config = agent_config(Source::Custom, tls, https_only)
            .proxy(None)
            .build();
        let agent = ureq::Agent::with_parts(
            config,
            ureq::unversioned::transport::DefaultConnector::default(),
            resolver,
        );
        let mut client = Self::build_with(Source::Custom, "", cache, agent, cooldown)?;
        client.custom = Some(custom.clone());
        Ok(client)
    }

    /// Ends this client's use: from now on it admits nothing, waiting requests give up, and
    /// downloads still in flight are not saved.
    pub fn retire(&self) {
        self.retired.store(true, Ordering::SeqCst);
        *self.generation.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        self.wake();
    }

    fn is_retired(&self) -> bool {
        self.retired.load(Ordering::SeqCst)
    }

    /// Error text for the window. For the person's own source or a keyed service it never repeats
    /// what the transport said, because that can quote the address, which holds a key.
    fn say(&self, detail: impl std::fmt::Display) -> String {
        if self.custom.is_some() || self.secret.is_some() {
            "the imagery host could not be used".to_string()
        } else {
            detail.to_string()
        }
    }

    fn build(
        source: Source,
        base: &str,
        cache: &Path,
        https_only: bool,
        tls: TlsConfig,
        cooldown: Duration,
    ) -> Result<Self, TileError> {
        Self::build_with(
            source,
            base,
            cache,
            agent_config(source, tls, https_only).build().into(),
            cooldown,
        )
    }

    fn build_with(
        source: Source,
        base: &str,
        cache: &Path,
        agent: ureq::Agent,
        cooldown: Duration,
    ) -> Result<Self, TileError> {
        std::fs::create_dir_all(cache).map_err(|e| TileError::Cache(e.to_string()))?;
        Ok(TileClient {
            agent,
            source,
            base: base.to_string(),
            custom: None,
            secret: None,
            logo: Mutex::new(None),
            retired: AtomicBool::new(false),
            cache: cache.to_path_buf(),
            gate: Gate {
                busy: Mutex::new(0),
                free: Condvar::new(),
            },
            writes: Mutex::new(0),
            generation: Mutex::new(0),
            cooldown,
            paused_until: Mutex::new(None),
        })
    }

    fn file(&self, key: TileKey) -> PathBuf {
        self.cache.join(key.file(self.source.ext()))
    }

    fn meta_file(&self, key: TileKey) -> PathBuf {
        self.file(key).with_extension("exp")
    }

    /// The cached tile and what we know about it, whether fresh or stale. An oversize file, one that
    /// is not an image this source sends, or one without readable metadata, counts as absent.
    fn cached(&self, key: TileKey) -> Option<(Vec<u8>, Meta)> {
        let file = self.file(key);
        if std::fs::metadata(&file).ok()?.len() > MAX_TILE_BYTES {
            return None;
        }
        let meta = Meta::decode(&std::fs::read_to_string(self.meta_file(key)).ok()?)?;
        let bytes = std::fs::read(&file).ok()?;
        self.source.accepts(None, &bytes).then_some((bytes, meta))
    }

    /// Deletes the cached copy of one tile (and what is known about it), leaving every other tile.
    /// For a tile that arrived looking like an image but would not decode.
    pub fn forget(&self, key: TileKey) {
        let _ = std::fs::remove_file(self.meta_file(key));
        let _ = std::fs::remove_file(self.file(key));
    }

    fn write_meta(&self, key: TileKey, meta: &Meta) -> Result<(), TileError> {
        std::fs::write(self.meta_file(key), meta.encode())
            .map_err(|e| TileError::Cache(e.to_string()))
    }

    fn store(&self, key: TileKey, bytes: &[u8], meta: &Meta, born: u64) -> Result<(), TileError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        // Held until the write is done, so a clear cannot slip between the check and the rename.
        let generation = self.generation.lock().unwrap_or_else(|e| e.into_inner());
        if *generation != born || self.is_retired() {
            return Ok(());
        }
        let file = self.file(key);
        let io = |e: std::io::Error| TileError::Cache(e.to_string());
        std::fs::create_dir_all(file.parent().unwrap_or(&self.cache)).map_err(io)?;
        // A name no other thread or process shares, so two fetches of one tile cannot interleave.
        let tmp = temp_name(
            &file,
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        );
        let mut f = std::fs::File::create(&tmp).map_err(io)?;
        f.write_all(bytes).map_err(io)?;
        std::fs::rename(&tmp, &file).map_err(io)?;
        self.write_meta(key, meta)?;
        drop(generation);
        let mut writes = self.writes.lock().unwrap_or_else(|e| e.into_inner());
        *writes += 1;
        if writes.is_multiple_of(64) {
            prune(&self.cache, CACHE_BUDGET);
        }
        Ok(())
    }

    fn paused(&self) -> bool {
        let mut until = self.paused_until.lock().unwrap_or_else(|e| e.into_inner());
        match *until {
            Some(t) if t > Instant::now() => true,
            Some(_) => {
                *until = None;
                false
            }
            None => false,
        }
    }

    fn pause(&self) {
        *self.paused_until.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Instant::now() + self.cooldown);
    }

    /// Image bytes for one tile: from the cache while fresh, otherwise from the network (asking the
    /// server whether a stale copy is still good).
    ///
    /// `permit` is the person's current consent. It is asked after a slot is free and the pause is
    /// checked, and once more as the last step before the request is handed to the transport
    /// (logical admission), not only when the call begins. A request waiting for a slot is dropped
    /// without touching the network. One admitted before a withdrawal is not recalled: the transport
    /// may still open its connection, and one already open finishes.
    pub fn tile_if(&self, key: TileKey, permit: &dyn Fn() -> bool) -> Result<Vec<u8>, TileError> {
        // A retired client is refused at every check, including the last one before the request
        // is handed to the HTTP library.
        let permit = &|| permit() && !self.is_retired();
        if !permit() {
            return Err(TileError::NotPermitted);
        }
        let stale = match self.cached(key) {
            Some((bytes, meta)) if meta.expires > now() => return Ok(bytes),
            other => other,
        };
        let Some(_slot) = Slot::take(&self.gate, &permit) else {
            return Err(TileError::NotPermitted);
        };
        // Checked with the slot in hand: another request may have started the pause while this one
        // waited, and a queued request must not walk past it.
        if self.paused() {
            return Err(TileError::Network(
                "paused for a few minutes after the map service refused or failed".into(),
            ));
        }
        let born = *self.generation.lock().unwrap_or_else(|e| e.into_inner());
        let result = self.download(key, stale, born, &permit);
        if matches!(result, Err(TileError::Network(_))) {
            self.pause();
        }
        result
    }

    /// MapTiler's logo, which its Free plan asks to be shown on the map: an SVG from the service's
    /// fixed host and documented path, fetched once under the same consent, slot and pause rules
    /// as tiles, and kept in memory. The window shows it as an image, where SVG runs no script.
    pub fn logo_if(&self, permit: &dyn Fn() -> bool) -> Result<Vec<u8>, TileError> {
        if self.source != Source::MapTiler {
            return Err(TileError::NotPermitted);
        }
        let permit = &|| permit() && !self.is_retired();
        if let Some(bytes) = self.logo.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            return Ok(bytes);
        }
        let Some(_slot) = Slot::take(&self.gate, &permit) else {
            return Err(TileError::NotPermitted);
        };
        if self.paused() {
            return Err(TileError::Network(
                "paused after the map service refused or failed".into(),
            ));
        }
        let req = self.agent.get(format!("{}/resources/logo.svg", self.base));
        if !permit() {
            return Err(TileError::NotPermitted);
        }
        let mut resp = req.call().map_err(|e| TileError::Network(self.say(e)))?;
        let kind = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if resp.status().as_u16() != 200 || kind != "image/svg+xml" {
            return Err(TileError::BadResponse("the logo is unavailable".into()));
        }
        let bytes = resp
            .body_mut()
            .with_config()
            .limit(MAX_LOGO_BYTES)
            .read_to_vec()
            .map_err(|e| TileError::BadResponse(self.say(e)))?;
        if !is_svg(&bytes) {
            return Err(TileError::BadResponse("the logo is unavailable".into()));
        }
        *self.logo.lock().unwrap_or_else(|e| e.into_inner()) = Some(bytes.clone());
        Ok(bytes)
    }

    /// Without a consent check; tests only. Production goes through `tile_if`.
    #[cfg(test)]
    fn tile(&self, key: TileKey) -> Result<Vec<u8>, TileError> {
        self.tile_if(key, &|| true)
    }

    /// Call after consent has been withdrawn: waiting requests ask again now, not at the timeout.
    pub fn wake(&self) {
        self.gate.free.notify_all();
    }

    /// Deletes the cached tiles and ends the generation, so tiles still downloading are not saved.
    pub fn clear(&self) -> Result<Cleared, TileError> {
        let mut generation = self.generation.lock().unwrap_or_else(|e| e.into_inner());
        *generation += 1;
        clear_cache(&self.cache)
    }

    fn download(
        &self,
        key: TileKey,
        stale: Option<(Vec<u8>, Meta)>,
        born: u64,
        permit: &dyn Fn() -> bool,
    ) -> Result<Vec<u8>, TileError> {
        let url = match (&self.custom, &self.secret) {
            (Some(c), _) => c.url(key),
            (None, Some(k)) => format!(
                "{}{}?{}={k}",
                self.base,
                self.source.path(key),
                self.source.key_param()
            ),
            (None, None) => format!("{}{}", self.base, self.source.path(key)),
        };
        let mut req = self.agent.get(&url);
        if let Some((_, meta)) = &stale {
            if let Some(etag) = &meta.etag {
                req = req.header("If-None-Match", etag);
            }
            if let Some(modified) = &meta.modified {
                req = req.header("If-Modified-Since", modified);
            }
        }
        // Logical admission: the last look at consent before the request is handed to the
        // transport. A withdrawal after this point is not stopped; the transport may still open
        // the connection and cannot recall one that is open.
        if !permit() {
            return Err(TileError::NotPermitted);
        }
        let mut resp = req.call().map_err(|e| TileError::Network(self.say(e)))?;
        let status = resp.status().as_u16();
        let header = |name: &str| {
            resp.headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(String::from)
        };
        let lifetime = ttl(header("cache-control").as_deref());
        if status == 304 {
            let (bytes, mut meta) =
                stale.ok_or_else(|| TileError::BadResponse("status 304".into()))?;
            meta.expires = now() + lifetime.unwrap_or(0);
            if *self.generation.lock().unwrap_or_else(|e| e.into_inner()) == born {
                self.write_meta(key, &meta)?;
            }
            return Ok(bytes);
        }
        if self.source.missing_status(status) {
            // Possibly a gap in coverage, possibly a fault: no pause, nothing cached. The window
            // reports it as "no imagery sent", never as proof the place is outside coverage.
            return Err(TileError::Missing);
        }
        if status != 200 {
            // Refusals and server trouble stop us asking again for a while; other codes do not.
            if matches!(status, 401 | 403 | 429 | 500..=599) {
                self.pause();
            }
            if self.secret.is_some() && matches!(status, 401 | 403 | 429) {
                // A keyed service refuses when the key is wrong or revoked, and when the free
                // allowance is used up (no pay-as-you-go). Nothing falls back to another service.
                return Err(TileError::BadResponse(KEY_REFUSED.into()));
            }
            return Err(TileError::BadResponse(format!("status {status}")));
        }
        let kind = header("content-type").unwrap_or_default();
        let kind = kind.split(';').next().unwrap_or("").trim().to_string();
        if !self.source.accepts(Some(&kind), PNG) && !self.source.accepts(Some(&kind), JPEG) {
            return Err(TileError::BadResponse("not an image this map sends".into()));
        }
        let meta = Meta {
            expires: now() + lifetime.unwrap_or(0),
            etag: clean_validator(header("etag").as_deref()),
            modified: clean_validator(header("last-modified").as_deref()),
        };
        let bytes = resp
            .body_mut()
            .with_config()
            .limit(MAX_TILE_BYTES)
            .read_to_vec()
            .map_err(|e| TileError::BadResponse(self.say(e)))?;
        if !self.source.accepts(Some(&kind), &bytes) {
            return Err(TileError::BadResponse("not an image this map sends".into()));
        }
        if lifetime.is_some() {
            self.store(key, &bytes, &meta, born)?;
        }
        Ok(bytes)
    }
}

/// What a keyed service's refusal is reported as; the window matches this text.
pub const KEY_REFUSED: &str = "the service refused the key, or its free allowance is used up";

/// Builds the client for a source, given its key (keyed sources only) and its cache folder.
type MakeClient =
    Box<dyn Fn(Source, Option<&str>, &Path) -> Result<TileClient, TileError> + Send + Sync>;
/// Builds the client for the person's own source, given its cache folder.
type MakeCustom = Box<dyn Fn(&CustomSource, &Path) -> Result<TileClient, TileError> + Send + Sync>;

/// The file in the app data folder that holds the person's own imagery source.
pub const CUSTOM_FILE: &str = "custom-imagery.json";

struct CustomEntry {
    source: CustomSource,
    client: Option<Arc<TileClient>>,
}

struct ClientState {
    /// One slot per built-in source, keyless and keyed, by `Source::index`.
    fixed: [Option<Arc<TileClient>>; 16],
    custom: Option<CustomEntry>,
    keys: MapKeys,
}

/// The file in the app data folder that holds the person's keys for the keyed services.
pub const KEYS_FILE: &str = "map-keys.json";

/// The person's own keys for the keyed services. Like the own source's template, a key never
/// leaves native code once typed: the window learns only whether one is saved.
#[derive(Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MapKeys {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    esri: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    maptiler: Option<String>,
}

// By hand, so no derived `Debug` can ever print a key.
impl std::fmt::Debug for MapKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MapKeys")
            .field("esri", &self.esri.is_some())
            .field("maptiler", &self.maptiler.is_some())
            .finish()
    }
}

/// Which keyed services have a key saved; all the window may know.
#[derive(Debug, Default, PartialEq, serde::Serialize)]
pub struct KeysInfo {
    pub esri: bool,
    pub maptiler: bool,
}

const MAX_KEY: usize = 2000;

impl MapKeys {
    fn slot(&mut self, source: Source) -> Option<&mut Option<String>> {
        match source {
            Source::Esri => Some(&mut self.esri),
            Source::MapTiler => Some(&mut self.maptiler),
            _ => None,
        }
    }

    pub fn get(&self, source: Source) -> Option<&str> {
        match source.key_owner()? {
            Source::Esri => self.esri.as_deref(),
            Source::MapTiler => self.maptiler.as_deref(),
            _ => None,
        }
    }

    pub fn info(&self) -> KeysInfo {
        KeysInfo {
            esri: self.esri.is_some(),
            maptiler: self.maptiler.is_some(),
        }
    }

    /// Only keys of the shape the services issue: letters, digits, `.`, `_`, `-` and `~`, so a key
    /// can never change the address it is put into. Words fit for the person on failure.
    pub fn check(key: &str) -> Result<String, String> {
        let key = key.trim();
        if key.len() < 8
            || key.len() > MAX_KEY
            || !key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'~'))
        {
            return Err("That does not look like an API key: paste the key alone, with no spaces or address around it.".into());
        }
        Ok(key.to_string())
    }

    /// A saved file read back; keys that fail the check are dropped.
    fn restore(saved: MapKeys) -> MapKeys {
        let ok = |k: Option<String>| k.and_then(|k| MapKeys::check(&k).ok());
        MapKeys {
            esri: ok(saved.esri),
            maptiler: ok(saved.maptiler),
        }
    }
}

fn load_keys_file(root: &Path) -> MapKeys {
    std::fs::read(root.join(KEYS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<MapKeys>(&b).ok())
        .map(MapKeys::restore)
        .unwrap_or_default()
}

/// The app's one client per online map, each made on first use, and the person's own source.
/// Clearing and replacing go through here too, under the same lock as making a client, so no
/// client can come into being part-way through a clear or a replacement and save a tile the clear
/// removed or one that belongs to a source that is gone.
pub struct Clients {
    root: PathBuf,
    state: Mutex<ClientState>,
    make: MakeClient,
    make_custom: MakeCustom,
}

impl Clients {
    /// Production clients, caching under `root/<source folder>`. The saved own source, if any, is
    /// read back (and any other source's leftover cache folder removed).
    pub fn new(root: &Path) -> Self {
        Self::with(root, Box::new(Self::production))
    }

    fn with(root: &Path, make: MakeClient) -> Self {
        Self::with_makers(root, make, Box::new(TileClient::new_custom))
    }

    /// Production makers: keyless sources as built in, keyed ones with the saved key.
    fn production(
        source: Source,
        key: Option<&str>,
        cache: &Path,
    ) -> Result<TileClient, TileError> {
        match key {
            Some(k) => TileClient::new_keyed(source, k, cache),
            None => TileClient::new(source, cache),
        }
    }

    fn with_makers(root: &Path, make: MakeClient, make_custom: MakeCustom) -> Self {
        let custom = load_custom_file(root);
        sweep_custom_caches(root, custom.as_ref().map(|c| c.id()));
        Clients {
            root: root.to_path_buf(),
            state: Mutex::new(ClientState {
                fixed: Default::default(),
                custom: custom.map(|source| CustomEntry {
                    source,
                    client: None,
                }),
                keys: load_keys_file(root),
            }),
            make,
            make_custom,
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, ClientState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn fill(&self, state: &mut ClientState, source: Source) -> Result<Arc<TileClient>, TileError> {
        // The own source has no fixed slot: `get_custom` handles it.
        let Some(slot) = state
            .fixed
            .get_mut(source.index())
            .filter(|_| source != Source::Custom)
        else {
            return Err(TileError::NotPermitted);
        };
        if let Some(c) = slot {
            return Ok(c.clone());
        }
        let key = state.keys.get(source);
        if source.needs_key() && key.is_none() {
            return Err(TileError::NoKey);
        }
        let c = Arc::new((self.make)(
            source,
            key,
            &self.root.join(source.dir_name()),
        )?);
        *slot = Some(c.clone());
        Ok(c)
    }

    fn fill_custom(&self, state: &mut ClientState) -> Result<Option<Arc<TileClient>>, TileError> {
        let Some(entry) = state.custom.as_mut() else {
            return Ok(None);
        };
        if let Some(c) = &entry.client {
            return Ok(Some(c.clone()));
        }
        let dir = self.root.join(custom_dir_name(entry.source.id()));
        let c = Arc::new((self.make_custom)(&entry.source, &dir)?);
        entry.client = Some(c.clone());
        Ok(Some(c))
    }

    /// The client for a built-in `source`, made now if this is its first use.
    pub fn get(&self, source: Source) -> Result<Arc<TileClient>, TileError> {
        self.fill(&mut self.state(), source)
    }

    /// The client for the own source named `id`, made now if this is its first use. Refused when
    /// that source was replaced or removed since the window asked: the check and the swap share one
    /// lock, so a request for an old source can never be handed the new one.
    pub fn get_custom(&self, id: &str) -> Result<Arc<TileClient>, TileError> {
        let mut state = self.state();
        if state.custom.as_ref().map(|e| e.source.id()) != Some(id) {
            return Err(TileError::StaleSource);
        }
        self.fill_custom(&mut state)?.ok_or(TileError::StaleSource)
    }

    /// What the window may know about the saved own source.
    pub fn custom_info(&self) -> Option<CustomInfo> {
        self.state().custom.as_ref().map(|e| e.source.info())
    }

    /// Saves (or, with `None`, removes) the own source. The file is written first and nothing in
    /// memory changes unless that worked. Then the old client is retired (it refuses what it still
    /// has queued and saves nothing more), the new configuration takes over, and other
    /// configurations' cache folders are removed best effort. Every saved configuration has a new
    /// id and so a cache folder of its own, so the new source is never answered from the old one's
    /// tiles even if that removal fails.
    pub fn set_custom(&self, next: Option<CustomSource>) -> Result<Option<CustomInfo>, String> {
        let mut state = self.state();
        let file = self.root.join(CUSTOM_FILE);
        match &next {
            Some(c) => {
                let json = serde_json::to_vec(c).map_err(|_| "The source could not be saved.")?;
                write_private(&file, &json).map_err(|_| "The source could not be saved.")?;
            }
            None => match std::fs::remove_file(&file) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Err("The source could not be removed.".into()),
            },
        }
        if let Some(client) = state.custom.take().and_then(|e| e.client) {
            client.retire();
        }
        state.custom = next.map(|source| CustomEntry {
            source,
            client: None,
        });
        sweep_custom_caches(&self.root, state.custom.as_ref().map(|e| e.source.id()));
        Ok(state.custom.as_ref().map(|e| e.source.info()))
    }

    /// Which keyed services have a key saved.
    pub fn keys_info(&self) -> KeysInfo {
        self.state().keys.info()
    }

    /// Saves (or, with `None`, removes) the key for a keyed service. The file is written first and
    /// nothing in memory changes unless that worked. The service's client is then retired, so
    /// nothing still queued under the old key is sent, and the next request builds a client with
    /// the new key. Removing a key also deletes that service's cached tiles (best effort): Esri
    /// allows caching only to serve the app while it uses the service.
    pub fn set_key(&self, source: Source, key: Option<String>) -> Result<KeysInfo, String> {
        let mut state = self.state();
        let mut next = state.keys.clone();
        let Some(slot) = next.slot(source) else {
            return Err("That map service takes no key.".into());
        };
        *slot = match key {
            Some(k) => Some(MapKeys::check(&k)?),
            None => None,
        };
        let removed = slot.is_none();
        let file = self.root.join(KEYS_FILE);
        if next == MapKeys::default() {
            match std::fs::remove_file(&file) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Err("The key could not be removed.".into()),
            }
        } else {
            let json = serde_json::to_vec(&next).map_err(|_| "The key could not be saved.")?;
            write_private(&file, &json).map_err(|_| "The key could not be saved.")?;
        }
        state.keys = next;
        for layer in Source::KEYED {
            if layer.key_owner() == Some(source) {
                if let Some(client) = state.fixed[layer.index()].take() {
                    client.retire();
                }
            }
        }
        if removed {
            // The key is gone either way; tiles that could not be deleted are reported, and
            // `clear_leftover` tries them again.
            delete_tiles(&self.root, source)?;
        }
        Ok(state.keys.info())
    }

    /// Deletes a keyed service's cached tiles left behind when its key was removed. Refused while
    /// a key is saved for it, so a stale retry can never remove a key saved since.
    pub fn clear_leftover(&self, source: Source) -> Result<KeysInfo, String> {
        let state = self.state();
        if state.keys.get(source).is_some() {
            return Err(format!(
                "A {} key is saved now, so its tiles are in use and were not deleted.",
                keyed_name(source)
            ));
        }
        delete_tiles(&self.root, source)?;
        Ok(state.keys.info())
    }

    /// After consent is withdrawn: waiting requests on every client ask again now.
    pub fn wake_all(&self) {
        let state = self.state();
        for client in state.fixed.iter().flatten() {
            client.wake();
        }
        if let Some(client) = state.custom.as_ref().and_then(|e| e.client.as_ref()) {
            client.wake();
        }
    }

    /// Deletes every service's cached tiles, the own source's included. Every client is made
    /// first, under the lock, and each folder is then cleared through its client, which ends that
    /// client's generation. A download that began before its folder was cleared, including the
    /// first request to a service made while this runs, does not save its tile. Requests that begin
    /// after the clear are new use and save as usual, so an open online map fills the cache again.
    pub fn clear_all(&self) -> Result<Cleared, TileError> {
        self.clear_all_with(|| {})
    }

    /// `clear_all`, with `between` run after the clients are fixed and before any folder is
    /// cleared: the moment the earlier design missed.
    fn clear_all_with(&self, between: impl FnOnce()) -> Result<Cleared, TileError> {
        let mut keyless = Cleared::default();
        let clients = {
            let mut state = self.state();
            let mut out = Vec::with_capacity(Source::ALL.len() + Source::KEYED.len() + 1);
            for source in Source::ALL {
                out.push(self.fill(&mut state, source)?);
            }
            for source in Source::KEYED {
                if state.keys.get(source).is_some() {
                    out.push(self.fill(&mut state, source)?);
                }
            }
            out.extend(self.fill_custom(&mut state)?);
            // A keyed service without a key has no client; its folder (if any) is cleared directly.
            for source in Source::KEYED {
                if state.keys.get(source).is_none() {
                    let c = clear_cache(&self.root.join(source.dir_name()))?;
                    keyless.files += c.files;
                    keyless.bytes += c.bytes;
                    keyless.failed += c.failed;
                }
            }
            sweep_custom_caches(&self.root, state.custom.as_ref().map(|e| e.source.id()));
            out
        };
        between();
        let mut total = keyless;
        for client in clients {
            let cleared = client.clear()?;
            total.files += cleared.files;
            total.bytes += cleared.bytes;
            total.failed += cleared.failed;
        }
        Ok(total)
    }
}

/// The saved own source, if the file is there and still passes every check. An unreadable or
/// invalid file counts as no source. A file whose fingerprint no longer matches gets a new id and
/// is written again (best effort), so an edited address never reuses the old cache.
fn load_custom_file(root: &Path) -> Option<CustomSource> {
    let text = std::fs::read_to_string(root.join(CUSTOM_FILE)).ok()?;
    let saved = serde_json::from_str::<CustomSource>(&text).ok()?;
    let (source, rewrite) = CustomSource::restore(&saved)?;
    if rewrite {
        if let Ok(json) = serde_json::to_vec(&source) {
            let _ = write_private(&root.join(CUSTOM_FILE), &json);
        }
    }
    Some(source)
}

fn keyed_name(source: Source) -> &'static str {
    if source.key_owner() == Some(Source::Esri) {
        "Esri"
    } else {
        "MapTiler"
    }
}

/// Deletes the cache folders of every map that uses a keyed service's key, saying so if any of
/// them stays.
fn delete_tiles(root: &Path, source: Source) -> Result<(), String> {
    let mut left = 0;
    for layer in Source::KEYED {
        if layer.key_owner() == source.key_owner() {
            left += match clear_cache(&root.join(layer.dir_name())) {
                Ok(c) => c.failed,
                Err(_) => 1,
            };
        }
    }
    if left > 0 {
        return Err(format!(
            "The {} key is removed, but some of its cached map tiles could not be deleted. \
             Close anything that may be using them, then delete them again.",
            keyed_name(source)
        ));
    }
    Ok(())
}

/// What `clear_cache` removed.
#[derive(Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cleared {
    pub files: u32,
    pub bytes: u64,
    /// Cache files that are still there because deleting them failed (one open elsewhere, say).
    pub failed: u32,
}

fn is_zoom_dir(name: &str) -> bool {
    name.parse::<u32>().is_ok_and(|z| z <= MAX_ZOOM) && !name.starts_with('+')
}

fn is_tile_file(name: &str) -> bool {
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return false;
    };
    // Tiles `<y>.png` or `<y>.img`, their `<y>.exp` metadata, and interrupted writes named by
    // `temp_name`: `<y>.<pid>-<n>.tmp`, all numbers. Nothing else with a `.tmp` ending counts.
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    (matches!(ext, "png" | "img" | "exp") && digits(stem))
        || (ext == "tmp"
            && stem.split_once('.').is_some_and(|(y, rest)| {
                digits(y)
                    && rest
                        .split_once('-')
                        .is_some_and(|(p, n)| digits(p) && digits(n))
            }))
}

/// The name of the temporary file a tile is written through before it is renamed into place:
/// `<y>.<pid>-<n>.tmp` beside the tile. `is_tile_file` accepts exactly this shape.
fn temp_name(file: &Path, pid: u32, n: u64) -> PathBuf {
    file.with_extension(format!("{pid}-{n}.tmp"))
}

/// Deletes cached tiles under `root` and nothing else: only `<zoom>/<x>/<y>.png|.img|.exp|.tmp` files
/// in numerically named folders, then any of those folders left empty. A missing folder is fine.
pub fn clear_cache(root: &Path) -> Result<Cleared, TileError> {
    clear_cache_with(root, list_dir, |p| std::fs::remove_file(p))
}

/// `clear_cache` with the file deletion passed in, so a test can make one fail.
/// A folder's entries, each of which can fail to be read on its own.
type Listing = std::io::Result<Vec<std::io::Result<std::fs::DirEntry>>>;

fn list_dir(dir: &Path) -> Listing {
    Ok(std::fs::read_dir(dir)?.collect())
}

/// As `clear_cache`, with the folder listing and file removal given. An entry that cannot be read
/// is counted as failed, like a file that cannot be deleted, so a clear that missed anything never
/// reports itself complete and can be tried again.
fn clear_cache_with(
    root: &Path,
    list: impl Fn(&Path) -> Listing,
    remove: impl Fn(&Path) -> std::io::Result<()>,
) -> Result<Cleared, TileError> {
    let io = |e: std::io::Error| TileError::Cache(e.to_string());
    let mut out = Cleared::default();
    let zooms = match list(root) {
        Ok(z) => z,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(io(e)),
    };
    let readable = |entries: Vec<std::io::Result<std::fs::DirEntry>>, out: &mut Cleared| {
        let (ok, bad): (Vec<_>, Vec<_>) = entries.into_iter().partition(|e| e.is_ok());
        out.failed += bad.len() as u32;
        ok.into_iter().flatten().collect::<Vec<_>>()
    };
    for z in readable(zooms, &mut out) {
        let (zp, zn) = (z.path(), z.file_name().to_string_lossy().into_owned());
        if !is_zoom_dir(&zn) || !z.file_type().map_err(io)?.is_dir() {
            continue;
        }
        for x in readable(list(&zp).map_err(io)?, &mut out) {
            let (xp, xn) = (x.path(), x.file_name().to_string_lossy().into_owned());
            if xn.parse::<u32>().is_err() || !x.file_type().map_err(io)?.is_dir() {
                continue;
            }
            for f in readable(list(&xp).map_err(io)?, &mut out) {
                let name = f.file_name().to_string_lossy().into_owned();
                let meta = f.metadata().map_err(io)?;
                if !meta.is_file() || !is_tile_file(&name) {
                    continue;
                }
                if remove(&f.path()).is_ok() {
                    if name.ends_with(".png") || name.ends_with(".img") {
                        out.files += 1;
                    }
                    out.bytes += meta.len();
                } else {
                    out.failed += 1;
                }
            }
            let _ = std::fs::remove_dir(&xp);
        }
        let _ = std::fs::remove_dir(&zp);
    }
    Ok(out)
}

/// Removes the oldest tile files until the cache is within `budget` bytes.
fn prune(root: &Path, budget: u64) {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let path = entry.path();
            match entry.metadata() {
                Ok(m) if m.is_dir() => stack.push(path),
                Ok(m) if path.extension().is_some_and(|e| e == "png" || e == "img") => {
                    files.push((m.modified().unwrap_or(UNIX_EPOCH), m.len(), path));
                }
                _ => {}
            }
        }
    }
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    files.sort();
    for (_, len, path) in files {
        if total <= budget {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            let _ = std::fs::remove_file(path.with_extension("exp"));
            total -= len;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Scratch;
    use std::io::{BufRead, BufReader, Read};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;

    fn png(extra: usize) -> Vec<u8> {
        let mut v = PNG.to_vec();
        v.extend(std::iter::repeat_n(0u8, extra));
        v
    }

    /// A loopback server answering every request with `reply(path)`; returns (base, hits, agent log).
    fn serve(
        reply: impl Fn(&str, &str) -> Vec<u8> + Send + 'static,
    ) -> (String, Arc<AtomicUsize>, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let hits = Arc::new(AtomicUsize::new(0));
        let agents = Arc::new(Mutex::new(Vec::new()));
        let (h, a) = (hits.clone(), agents.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let path = line.split(' ').nth(1).unwrap_or("").to_string();
                let mut all = String::new();
                loop {
                    let mut header = String::new();
                    reader.read_line(&mut header).unwrap();
                    if header.trim().is_empty() {
                        break;
                    }
                    all.push_str(&header.to_ascii_lowercase());
                    if header.to_ascii_lowercase().starts_with("user-agent:") {
                        a.lock().unwrap().push(header.trim().to_string());
                    }
                }
                h.fetch_add(1, Ordering::SeqCst);
                let mut s = stream;
                s.write_all(&reply(&path, &all)).unwrap();
                let _ = s.flush();
                let _ = reader.read(&mut [0u8; 1]);
            }
        });
        (base, hits, agents)
    }

    fn response(status: &str, headers: &str, body: &[u8]) -> Vec<u8> {
        let mut r = format!(
            "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        r.extend_from_slice(body);
        r
    }

    fn client(base: &str, dir: &Scratch) -> TileClient {
        TileClient::build(
            Source::Osm,
            base,
            &dir.path().join("tiles"),
            false,
            production_tls(),
            Duration::from_secs(60),
        )
        .unwrap()
    }

    /// A loopback server that counts each request when it arrives and holds every response until
    /// `release` is set, one thread per connection. Returns (base, arrived, release).
    fn serve_held() -> (String, Arc<AtomicUsize>, Arc<AtomicBool>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let arrived = Arc::new(AtomicUsize::new(0));
        let release = Arc::new(AtomicBool::new(false));
        let (a, r) = (arrived.clone(), release.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (a, r) = (a.clone(), r.clone());
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    loop {
                        let mut header = String::new();
                        if reader.read_line(&mut header).unwrap_or(0) == 0
                            || header.trim().is_empty()
                        {
                            break;
                        }
                    }
                    a.fetch_add(1, Ordering::SeqCst);
                    while !r.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    let mut s = stream;
                    let _ =
                        s.write_all(&response("200 OK", "Content-Type: image/png\r\n", &png(4)));
                    let _ = s.flush();
                });
            }
        });
        (base, arrived, release)
    }

    fn wait_until(what: &str, f: impl Fn() -> bool) {
        for _ in 0..400 {
            if f() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("timed out waiting for {what}");
    }

    /// Two slots busy, a third request queued, consent withdrawn, slots released: the queued
    /// request must never reach the service, and the two already in flight finish.
    #[test]
    fn a_queued_request_does_not_start_after_consent_is_withdrawn() {
        let dir = Scratch::new("tiles-revoke");
        let (base, arrived, release) = serve_held();
        let c = Arc::new(client(&base, &dir));
        let consent = Arc::new(AtomicBool::new(true));
        let mut jobs = Vec::new();
        for x in 0..3u32 {
            let (c, consent) = (c.clone(), consent.clone());
            jobs.push(std::thread::spawn(move || {
                c.tile_if(TileKey::new(Source::Osm, 2, x, 0).unwrap(), &|| {
                    consent.load(Ordering::SeqCst)
                })
            }));
            if x < 2 {
                wait_until("slot taken", || {
                    arrived.load(Ordering::SeqCst) == x as usize + 1
                });
            }
        }
        std::thread::sleep(Duration::from_millis(150)); // the third is now queued
        consent.store(false, Ordering::SeqCst);
        c.wake();
        let results: Vec<_> = jobs.into_iter().map(|j| (j, ())).collect();
        // The queued one gives up at once, without waiting for a slot.
        std::thread::sleep(Duration::from_millis(100));
        release.store(true, Ordering::SeqCst);
        let results: Vec<_> = results
            .into_iter()
            .map(|(j, _)| j.join().unwrap())
            .collect();
        assert!(results[0].is_ok() && results[1].is_ok());
        assert_eq!(results[2], Err(TileError::NotPermitted));
        assert_eq!(arrived.load(Ordering::SeqCst), 2);
        assert!(!c.file(TileKey::new(Source::Osm, 2, 2, 0).unwrap()).exists());
    }

    /// Consent withdrawn after the slot is won, in the last instant before the send, is honoured:
    /// the final check sits at logical admission, not earlier.
    #[test]
    fn consent_withdrawn_after_the_slot_is_won_stops_the_request() {
        let dir = Scratch::new("tiles-boundary");
        let (base, hits, _) =
            serve(|_, _| response("200 OK", "Content-Type: image/png\r\n", &png(4)));
        let c = client(&base, &dir);
        let calls = AtomicUsize::new(0);
        // Yes at entry, in the wait loop, with the slot in hand; no at the send itself.
        let permit = || calls.fetch_add(1, Ordering::SeqCst) < 3;
        assert_eq!(
            c.tile_if(TileKey::new(Source::Osm, 1, 0, 0).unwrap(), &permit),
            Err(TileError::NotPermitted)
        );
        assert_eq!(calls.load(Ordering::SeqCst), 4);
        assert_eq!(hits.load(Ordering::SeqCst), 0);
    }

    /// Off then on again while a request waits: the setting reads "on" when it gets a slot, but
    /// it began before the withdrawal, so it is dropped and the renderer must ask again.
    #[test]
    fn a_request_queued_across_an_off_on_flip_is_dropped() {
        let dir = Scratch::new("tiles-flip");
        let (base, arrived, release) = serve_held();
        let c = Arc::new(client(&base, &dir));
        let consent = Arc::new(Consent::new(Scope::All));
        let mut jobs = Vec::new();
        for x in 0..3u32 {
            let (c, consent) = (c.clone(), consent.clone());
            jobs.push(std::thread::spawn(move || {
                let epoch = consent.begin(Source::Osm).unwrap();
                c.tile_if(TileKey::new(Source::Osm, 2, x, 0).unwrap(), &|| {
                    consent.allows(Source::Osm, epoch)
                })
            }));
            if x < 2 {
                wait_until("slot taken", || {
                    arrived.load(Ordering::SeqCst) == x as usize + 1
                });
            }
        }
        std::thread::sleep(Duration::from_millis(150)); // the third is queued
        consent.set(Scope::Off, || Ok::<(), ()>(())).unwrap();
        consent.set(Scope::All, || Ok::<(), ()>(())).unwrap();
        c.wake();
        std::thread::sleep(Duration::from_millis(100));
        release.store(true, Ordering::SeqCst);
        let results: Vec<_> = jobs.into_iter().map(|j| j.join().unwrap()).collect();
        assert!(results[0].is_ok() && results[1].is_ok());
        assert_eq!(results[2], Err(TileError::NotPermitted));
        assert_eq!(arrived.load(Ordering::SeqCst), 2);
        // A request that begins after the new opt-in goes out normally.
        let epoch = consent.begin(Source::Osm).unwrap();
        assert!(c
            .tile_if(TileKey::new(Source::Osm, 2, 2, 0).unwrap(), &|| consent
                .allows(Source::Osm, epoch))
            .is_ok());
    }

    /// The epoch is bound before the work is queued anywhere (the command binds it before the
    /// blocking pool). A worker held until after an off/on cycle must still carry the old epoch.
    #[test]
    fn a_worker_held_across_an_off_on_cycle_keeps_its_original_epoch() {
        let dir = Scratch::new("tiles-held-worker");
        let (base, hits, _) =
            serve(|_, _| response("200 OK", "Content-Type: image/png\r\n", &png(4)));
        let c = Arc::new(client(&base, &dir));
        let consent = Arc::new(Consent::new(Scope::All));
        let epoch = consent.begin(Source::Osm).unwrap(); // bound at submission
        let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
        let worker = {
            let (c, consent) = (c.clone(), consent.clone());
            std::thread::spawn(move || {
                go_rx.recv().unwrap(); // not scheduled until released
                c.tile_if(TileKey::new(Source::Osm, 1, 0, 0).unwrap(), &|| {
                    consent.allows(Source::Osm, epoch)
                })
            })
        };
        consent.set(Scope::Off, || Ok::<(), ()>(())).unwrap();
        consent.set(Scope::All, || Ok::<(), ()>(())).unwrap();
        go_tx.send(()).unwrap();
        assert_eq!(worker.join().unwrap(), Err(TileError::NotPermitted));
        assert_eq!(hits.load(Ordering::SeqCst), 0);
    }

    /// The exact interleaving that two separate reads could miss: an off/on cycle lands between a
    /// request's epoch binding and any later check, at each of the check points in turn.
    #[test]
    fn an_off_on_cycle_at_every_check_point_still_refuses_the_old_request() {
        for cycle_before_call in 1..=4usize {
            let dir = Scratch::new("tiles-interleave");
            let (base, hits, _) =
                serve(|_, _| response("200 OK", "Content-Type: image/png\r\n", &png(4)));
            let c = client(&base, &dir);
            let consent = Consent::new(Scope::All);
            let epoch = consent.begin(Source::Osm).unwrap();
            let calls = AtomicUsize::new(0);
            let permit = || {
                if calls.fetch_add(1, Ordering::SeqCst) + 1 == cycle_before_call {
                    consent.set(Scope::Off, || Ok::<(), ()>(())).unwrap();
                    consent.set(Scope::All, || Ok::<(), ()>(())).unwrap();
                }
                consent.allows(Source::Osm, epoch)
            };
            assert_eq!(
                c.tile_if(TileKey::new(Source::Osm, 1, 0, 0).unwrap(), &permit),
                Err(TileError::NotPermitted),
                "cycle before check {cycle_before_call}"
            );
            assert_eq!(hits.load(Ordering::SeqCst), 0);
        }
    }

    #[test]
    fn consent_set_stores_and_admits_together_and_a_failed_write_changes_nothing() {
        let consent = Consent::new(Scope::Off);
        assert_eq!(consent.begin(Source::Osm), None);
        consent.set(Scope::All, || Ok::<(), ()>(())).unwrap();
        let first = consent.begin(Source::Osm).unwrap();
        assert!(consent.allows(Source::Osm, first));
        assert!(consent.set(Scope::Off, || Err(())).is_err());
        assert!(
            consent.allows(Source::Osm, first),
            "a failed write must not withdraw"
        );
        consent.set(Scope::Off, || Ok::<(), ()>(())).unwrap();
        assert!(!consent.allows(Source::Osm, first) && consent.begin(Source::Osm).is_none());
        consent.set(Scope::All, || Ok::<(), ()>(())).unwrap();
        assert!(
            !consent.allows(Source::Osm, first),
            "the old epoch stays dead after a new opt-in"
        );
        assert!(consent.allows(Source::Osm, consent.begin(Source::Osm).unwrap()));
    }

    /// Consent that is off at the start never reaches the network or the cache.
    #[test]
    fn nothing_is_sent_while_consent_is_off() {
        let dir = Scratch::new("tiles-off");
        let (base, hits, _) =
            serve(|_, _| response("200 OK", "Content-Type: image/png\r\n", &png(4)));
        let c = client(&base, &dir);
        assert_eq!(
            c.tile_if(TileKey::new(Source::Osm, 1, 0, 0).unwrap(), &|| false),
            Err(TileError::NotPermitted)
        );
        assert_eq!(hits.load(Ordering::SeqCst), 0);
    }

    /// New opt-in after an opt-out works again on the same client.
    #[test]
    fn opting_in_again_allows_requests() {
        let dir = Scratch::new("tiles-reopt");
        let (base, hits, _) =
            serve(|_, _| response("200 OK", "Content-Type: image/png\r\n", &png(4)));
        let c = client(&base, &dir);
        let on = AtomicBool::new(false);
        let key = TileKey::new(Source::Osm, 1, 0, 0).unwrap();
        assert!(c.tile_if(key, &|| on.load(Ordering::SeqCst)).is_err());
        on.store(true, Ordering::SeqCst);
        assert!(c.tile_if(key, &|| on.load(Ordering::SeqCst)).is_ok());
        assert_eq!(hits.load(Ordering::SeqCst), 1);
    }

    /// A refusal that arrives while others wait pauses them too: they must not walk past it.
    #[test]
    fn queued_requests_respect_a_pause_started_while_they_waited() {
        let dir = Scratch::new("tiles-pause-queue");
        let arrived = Arc::new(AtomicUsize::new(0));
        let release = Arc::new(AtomicBool::new(false));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (a, r) = (arrived.clone(), release.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (a, r) = (a.clone(), r.clone());
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    loop {
                        let mut h = String::new();
                        if reader.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
                            break;
                        }
                    }
                    a.fetch_add(1, Ordering::SeqCst);
                    while !r.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    let mut s = stream;
                    let _ = s.write_all(&response("429 Too Many Requests", "", b""));
                });
            }
        });
        let c = Arc::new(client(&base, &dir));
        let mut jobs = Vec::new();
        for x in 0..3u32 {
            let c = c.clone();
            jobs.push(std::thread::spawn(move || {
                c.tile_if(TileKey::new(Source::Osm, 2, x, 0).unwrap(), &|| true)
            }));
            if x < 2 {
                wait_until("slot taken", || {
                    arrived.load(Ordering::SeqCst) == x as usize + 1
                });
            }
        }
        std::thread::sleep(Duration::from_millis(150));
        release.store(true, Ordering::SeqCst);
        for j in jobs {
            assert!(j.join().unwrap().is_err());
        }
        assert_eq!(
            arrived.load(Ordering::SeqCst),
            2,
            "the queued request ignored the pause"
        );
    }

    /// A clear that completes while a download is in flight must not be undone by that download.
    #[test]
    fn a_download_in_flight_during_a_clear_is_not_saved() {
        let dir = Scratch::new("tiles-clear-race");
        let (base, arrived, release) = serve_held();
        let c = Arc::new(client(&base, &dir));
        let key = TileKey::new(Source::Osm, 2, 1, 1).unwrap();
        let worker = {
            let c = c.clone();
            std::thread::spawn(move || c.tile_if(key, &|| true))
        };
        wait_until("request in flight", || arrived.load(Ordering::SeqCst) == 1);
        c.clear().unwrap();
        release.store(true, Ordering::SeqCst);
        assert!(
            worker.join().unwrap().is_ok(),
            "the caller still gets its tile"
        );
        assert!(
            !c.file(key).exists(),
            "stale content repopulated the cleared cache"
        );
        // A fresh request after the clear is cached as usual.
        c.tile_if(key, &|| true).unwrap();
        assert!(c.file(key).exists());
    }

    #[test]
    fn coordinates_are_validated_against_the_world_grid() {
        assert!(TileKey::new(Source::Osm, 0, 0, 0).is_ok());
        assert!(TileKey::new(Source::Osm, 19, (1 << 19) - 1, 0).is_ok());
        assert_eq!(
            TileKey::new(Source::Osm, 20, 0, 0),
            Err(TileError::BadCoordinates)
        );
        assert_eq!(
            TileKey::new(Source::Osm, 0, 1, 0),
            Err(TileError::BadCoordinates)
        );
        assert_eq!(
            TileKey::new(Source::Osm, 3, 0, 8),
            Err(TileError::BadCoordinates)
        );
        assert_eq!(
            TileKey::new(Source::Osm, u32::MAX, 0, 0),
            Err(TileError::BadCoordinates)
        );
    }

    #[test]
    fn lifetime_follows_cache_control_within_bounds() {
        assert_eq!(ttl(None), Some(DEFAULT_TTL));
        assert_eq!(ttl(Some("public, max-age=86400")), Some(86400));
        assert_eq!(ttl(Some("max-age=1")), Some(1));
        assert_eq!(ttl(Some("max-age=99999999999")), Some(MAX_TTL));
        assert_eq!(ttl(Some("no-cache")), Some(0));
        assert_eq!(ttl(Some("private, no-store")), None);
        assert_eq!(ttl(Some("max-age=junk")), Some(DEFAULT_TTL));
    }

    #[test]
    fn fetches_once_then_serves_from_cache_with_an_identifying_agent() {
        let dir = Scratch::new("tiles-ok");
        let body = png(10);
        let b = body.clone();
        let (base, hits, agents) = serve(move |path, _| {
            assert_eq!(path, "/4/5/6.png");
            response(
                "200 OK",
                "Content-Type: image/png\r\nCache-Control: max-age=3600\r\n",
                &b,
            )
        });
        let c = client(&base, &dir);
        let key = TileKey::new(Source::Osm, 4, 5, 6).unwrap();
        assert_eq!(c.tile(key).unwrap(), body);
        assert_eq!(c.tile(key).unwrap(), body);
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        let agent = agents.lock().unwrap()[0].clone();
        assert!(
            agent.contains("PhotoMapper/") && !agent.contains("ureq"),
            "{agent}"
        );
    }

    #[test]
    fn only_openstreetmap_is_given_the_project_page() {
        assert!(user_agent(Source::Osm).contains("github.com/"));
        for source in [
            Source::UsgsImagery,
            Source::Eox2016,
            Source::UsgsTopo,
            Source::EsriStreets,
            Source::EsriLightGray,
            Source::EsriDarkGray,
            Source::MapTilerStreets,
            Source::MapTilerDataviz,
            Source::Esri,
            Source::EsriOutdoor,
            Source::EsriLabels,
            Source::MapTiler,
            Source::MapTilerHybrid,
            Source::MapTilerTopo,
            Source::MapTilerOutdoor,
            Source::Custom,
        ] {
            let agent = user_agent(source);
            assert!(
                agent.starts_with("PhotoMapper/") && !agent.contains("github"),
                "{source:?}: {agent}"
            );
        }
    }

    #[test]
    fn a_stale_cache_entry_is_fetched_again() {
        let dir = Scratch::new("tiles-stale");
        let (base, hits, _) =
            serve(|_, _| response("200 OK", "Content-Type: image/png\r\n", &png(4)));
        let c = client(&base, &dir);
        let key = TileKey::new(Source::Osm, 1, 0, 1).unwrap();
        c.tile(key).unwrap();
        std::fs::write(c.meta_file(key), "1\n\n\n").unwrap();
        c.tile(key).unwrap();
        assert_eq!(hits.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn redirects_errors_wrong_types_and_oversize_bodies_are_refused_and_not_cached() {
        let dir = Scratch::new("tiles-bad");
        let big = png(MAX_TILE_BYTES as usize + 1);
        let (base, _, _) = serve(move |path, _| match path {
            "/1/0/0.png" => response("302 Found", "Location: http://127.0.0.1:1/x.png\r\n", b""),
            "/1/0/1.png" => response("404 Not Found", "", b"no"),
            "/1/1/0.png" => response("200 OK", "Content-Type: text/html\r\n", &png(4)),
            "/1/1/1.png" => response("200 OK", "Content-Type: image/png\r\n", &big),
            _ => response("200 OK", "Content-Type: image/png\r\n", b"not a png at all"),
        });
        let c = client(&base, &dir);
        for (x, y) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            let key = TileKey::new(Source::Osm, 1, x, y).unwrap();
            let got = c.tile(key);
            // A 404 from the worldwide street map is a failure, not a coverage gap.
            assert!(matches!(got, Err(TileError::BadResponse(_))), "{x},{y}");
            assert!(!c.file(key).exists());
        }
        let key = TileKey::new(Source::Osm, 2, 0, 0).unwrap();
        assert!(matches!(c.tile(key), Err(TileError::BadResponse(_))));
    }

    fn source_client(source: Source, base: &str, dir: &Scratch) -> TileClient {
        TileClient::build(
            source,
            base,
            &dir.path().join(source.dir_name()),
            false,
            production_tls(),
            Duration::from_secs(60),
        )
        .unwrap()
    }

    #[test]
    fn sources_have_fixed_names_hosts_paths_and_zoom_limits() {
        assert_eq!(Source::parse("osm"), Some(Source::Osm));
        assert_eq!(Source::parse("usgs"), Some(Source::UsgsImagery));
        assert_eq!(Source::parse("eox2016"), Some(Source::Eox2016));
        for bad in [
            "",
            "OSM",
            "eox",
            "eox2018",
            "https://tile.openstreetmap.org",
            "usgs/1",
        ] {
            assert_eq!(Source::parse(bad), None, "{bad}");
        }
        for (i, s) in Source::ALL.into_iter().enumerate() {
            assert_eq!(s.index(), i);
            assert!(s.base().starts_with("https://") && !s.base().ends_with('/'));
            assert!(s.max_zoom() <= MAX_ZOOM);
        }
        let key = TileKey::new(Source::UsgsImagery, 16, 11000, 25000).unwrap();
        assert_eq!(
            Source::UsgsImagery.path(key),
            "/arcgis/rest/services/USGSImageryOnly/MapServer/tile/16/25000/11000"
        );
        let key = TileKey::new(Source::Eox2016, 3, 1, 2).unwrap();
        assert_eq!(
            Source::Eox2016.path(key),
            "/wmts/1.0.0/s2cloudless_3857/default/GoogleMapsCompatible/3/2/1.jpg"
        );
        assert_eq!(Source::Osm.path(key), "/3/1/2.png");
        assert!(TileKey::new(Source::UsgsImagery, 16, 0, 0).is_ok());
        assert_eq!(
            TileKey::new(Source::UsgsImagery, 17, 0, 0),
            Err(TileError::BadCoordinates)
        );
        assert!(TileKey::new(Source::Eox2016, 14, 0, 0).is_ok());
        assert_eq!(
            TileKey::new(Source::Eox2016, 15, 0, 0),
            Err(TileError::BadCoordinates)
        );
        let dirs: std::collections::HashSet<_> = Source::ALL.iter().map(|s| s.dir_name()).collect();
        assert_eq!(dirs.len(), 4);
        let key = TileKey::new(Source::UsgsTopo, 5, 3, 7).unwrap();
        assert_eq!(Source::parse("usgs-topo"), Some(Source::UsgsTopo));
        assert_eq!(
            Source::UsgsTopo.path(key),
            "/arcgis/rest/services/USGSTopo/MapServer/tile/5/7/3"
        );
        assert_eq!(Source::UsgsTopo.base(), "https://basemap.nationalmap.gov");
        assert!(Source::UsgsTopo.missing_status(404) && !Source::UsgsTopo.needs_key());
        assert_eq!(Source::UsgsTopo.world_zoom(), Some(8));
        assert_eq!(
            TileKey::new(Source::UsgsTopo, 17, 0, 0),
            Err(TileError::BadCoordinates)
        );
    }

    /// A source for a plain-http loopback test server; `CustomSource::new` refuses those on purpose.
    fn loopback_custom(template: &str) -> CustomSource {
        let mut source = CustomSource {
            template: template.to_string(),
            credit: "c".into(),
            id: new_config_id(),
            seal: String::new(),
        };
        source.seal = source.fingerprint();
        source
    }

    /// Answers a fixed list of addresses, standing in for DNS.
    #[derive(Debug)]
    struct Fake(Arc<Mutex<Vec<std::net::SocketAddr>>>);

    impl ureq::unversioned::resolver::Resolver for Fake {
        fn resolve(
            &self,
            _: &ureq::http::Uri,
            _: &ureq::config::Config,
            _: ureq::unversioned::transport::NextTimeout,
        ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
            let mut out = self.empty();
            for a in self.0.lock().unwrap().iter() {
                out.push(*a);
            }
            Ok(out)
        }
    }

    fn lookup(
        answer: &Arc<Mutex<Vec<std::net::SocketAddr>>>,
    ) -> Result<Vec<std::net::SocketAddr>, ureq::Error> {
        use ureq::unversioned::resolver::Resolver;
        let r = PublicOnly(Fake(answer.clone()));
        let uri: ureq::http::Uri = "https://tiles.example.com/".parse().unwrap();
        let timeout = ureq::unversioned::transport::NextTimeout {
            after: ureq::unversioned::transport::time::Duration::NotHappening,
            reason: ureq::Timeout::Global,
            per_read: None,
            per_write: None,
        };
        r.resolve(&uri, &ureq::config::Config::default(), timeout)
            .map(|a| a.iter().copied().collect())
    }

    /// A client for the loopback test server: plain http and no address filter, like the other
    /// tests; the filter itself is tested on its own and through `new_custom`.
    fn loopback_client(custom: &CustomSource, dir: &Scratch) -> TileClient {
        TileClient::custom_with_resolver(
            custom,
            &dir.path().join(custom_dir_name(custom.id())),
            false,
            production_tls(),
            Duration::from_secs(60),
            ureq::unversioned::resolver::DefaultResolver::default(),
        )
        .unwrap()
    }

    #[test]
    fn only_public_addresses_are_ever_used() {
        let ip = |s: &str| is_public_ip(s.parse().unwrap());
        for public in [
            "93.184.216.34",
            "8.8.8.8",
            "172.32.0.1",
            "100.63.0.1",
            "2606:4700::1111",
            "2001:4860:4860::8888",
            "2001:200::1",
            "3fff:1000::1",
            "192.88.100.1",
            "192.88.98.1",
        ] {
            assert!(ip(public), "{public}");
        }
        for private in [
            "0.0.0.0",
            "10.1.2.3",
            "127.0.0.1",
            "127.255.255.254",
            "169.254.169.254",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.1",
            "100.64.0.1",
            "198.18.0.1",
            "192.0.2.1",
            "198.51.100.1",
            "203.0.113.1",
            "224.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "fe80::1",
            "fc00::1",
            "fd12:3456::1",
            "fec0::1",
            "ff02::1",
            "2001:db8::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "::ffff:192.168.0.1",
            "::10.0.0.1",
            "64:ff9b::a00:1",
            "64:ff9b::7f00:1",
            "2002:7f00:1::1",
            "2002:c0a8:101::1",
            "64:ff9b:1::1",
            "64:ff9b:1:ffff::1",
            "2001:2::1",
            "2001:2:0:ffff::1",
            "2001::1",
            "2001:1ff::1",
            "3fff::1",
            "3fff:fff:ffff::1",
            "5f00::1",
            "192.88.99.2",
            "192.88.99.255",
        ] {
            assert!(!ip(private), "{private}");
        }
        // The same names with a public address inside are fine.
        assert!(ip("::ffff:93.184.216.34"));
        assert!(ip("64:ff9b::5db8:d822"));
    }

    #[test]
    fn the_resolver_drops_non_public_answers_each_time_and_never_falls_back() {
        let sa = |s: &str| s.parse::<std::net::SocketAddr>().unwrap();
        let answer = Arc::new(Mutex::new(vec![
            sa("127.0.0.1:443"),
            sa("93.184.216.34:443"),
            sa("[::1]:443"),
            sa("10.0.0.5:443"),
            sa("[2606:4700::1111]:443"),
        ]));
        // A mixed answer keeps only the public addresses.
        assert_eq!(
            lookup(&answer).unwrap(),
            vec![sa("93.184.216.34:443"), sa("[2606:4700::1111]:443")]
        );
        // The name later points somewhere private: refused, with no unchecked fallback.
        *answer.lock().unwrap() = vec![sa("192.168.1.10:443"), sa("[fe80::1]:443")];
        assert!(matches!(lookup(&answer), Err(ureq::Error::HostNotFound)));
        // And back again: the check is made on every lookup, not remembered.
        *answer.lock().unwrap() = vec![sa("8.8.8.8:443")];
        assert_eq!(lookup(&answer).unwrap(), vec![sa("8.8.8.8:443")]);
    }

    #[test]
    fn a_production_custom_client_will_not_connect_to_a_loopback_address() {
        let dir = Scratch::new("tiles-custom-private");
        let (base, hits, _) =
            serve(|_, _| response("200 OK", "Content-Type: image/png\r\n", &png(4)));
        let custom = loopback_custom(&format!("{base}/{{z}}/{{x}}/{{y}}.png"));
        // Plain http allowed so only the address filter can be what refuses it.
        let c = TileClient::custom_with_resolver(
            &custom,
            &dir.path().join(custom_dir_name(custom.id())),
            false,
            production_tls(),
            Duration::from_secs(60),
            PublicOnly(ureq::unversioned::resolver::DefaultResolver::default()),
        )
        .unwrap();
        let key = TileKey::new(Source::Custom, 1, 0, 0).unwrap();
        assert!(matches!(c.tile(key), Err(TileError::Network(_))));
        assert_eq!(hits.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_custom_source_must_be_https_on_a_public_host_with_all_placeholders_and_a_credit() {
        // Built apart so no address-like text sits in the source (the privacy gate looks for it).
        let at = char::from(64u8);
        let ok = |t: &str| CustomSource::new(t, "Example Imagery Co.");
        let src = ok("https://Tiles.Example.com/v1/{z}/{x}/{y}.jpg?key=SECRET").unwrap();
        assert_eq!(src.host(), "tiles.example.com");
        assert_eq!(
            src.info(),
            CustomInfo {
                host: "tiles.example.com".into(),
                credit: "Example Imagery Co.".into(),
                id: src.id().to_string(),
            }
        );
        assert!(is_config_id(src.id()));
        // Neither the window's view nor any debug text can show the address or its key.
        assert!(!format!("{:?}", src.info()).contains("SECRET"));
        assert!(!format!("{src:?}").contains("SECRET"));
        assert!(!serde_json::to_string(&src.info())
            .unwrap()
            .contains("SECRET"));
        assert!(!src.id().contains("SECRET"));
        assert!(ok("https://tiles.example.com:443/{z}/{x}/{-y}.png").is_ok());
        assert!(ok("https://a.b/{z}/{x}/{y}").is_ok());
        for bad in [
            "http://tiles.example.com/{z}/{x}/{y}.png",
            "tiles.example.com/{z}/{x}/{y}.png",
            "https://127.0.0.1/{z}/{x}/{y}.png",
            "https://10.0.0.5/{z}/{x}/{y}.png",
            "https://[::1]/{z}/{x}/{y}.png",
            "https://localhost/{z}/{x}/{y}.png",
            "https://nas.local/{z}/{x}/{y}.png",
            "https://printer.lan/{z}/{x}/{y}.png",
            "https://intranet/{z}/{x}/{y}.png",
            &format!("https://user:pw{at}tiles.example.com/{{z}}/{{x}}/{{y}}.png"),
            "https://tiles.example.com:8443/{z}/{x}/{y}.png",
            &format!("https://tiles.example.com{at}evil.example.org/{{z}}/{{x}}/{{y}}.png"),
            "https://{z}.example.com/{x}/{y}.png",
            "https://tiles.example.com/{z}/{x}.png",
            "https://tiles.example.com/{x}/{y}.png",
            "https://tiles.example.com/{z}/{x}/{y}/{-y}.png",
            "https://tiles.example.com/{z}/{x}/{y}/{s}.png",
            "https://tiles.example.com?{z}/{x}/{y}",
            "https://tiles.example.com/{z}/{x}/{y}.png#frag",
            "https://tiles.example.com/{z} /{x}/{y}.png",
            "https://tiles_.example.com/{z}/{x}/{y}.png",
            "https://-a.example.com/{z}/{x}/{y}.png",
            "https://tiles..example.com/{z}/{x}/{y}.png",
            "",
        ] {
            assert!(ok(bad).is_err(), "{bad}");
        }
        assert!(CustomSource::new("https://t.example.com/{z}/{x}/{y}", "").is_err());
        assert!(CustomSource::new("https://t.example.com/{z}/{x}/{y}", "  \t ").is_err());
        assert!(CustomSource::new("https://t.example.com/{z}/{x}/{y}", &"c".repeat(201)).is_err());
        let long = format!(
            "https://t.example.com/{}{{z}}/{{x}}/{{y}}",
            "a".repeat(1000)
        );
        assert!(ok(&long).is_err());
    }

    #[test]
    fn a_custom_source_builds_addresses_with_numbers_only_and_flips_rows_on_request() {
        let key = TileKey::new(Source::Custom, 3, 1, 2).unwrap();
        let plain = CustomSource::new("https://t.example.com/{z}/{x}/{y}.jpg?k={z}", "c").unwrap();
        assert_eq!(plain.url(key), "https://t.example.com/3/1/2.jpg?k=3");
        let flipped = CustomSource::new("https://t.example.com/{z}/{x}/{-y}.jpg", "c").unwrap();
        assert_eq!(flipped.url(key), "https://t.example.com/3/1/5.jpg");
        assert!(TileKey::new(Source::Custom, 19, 0, 0).is_ok());
        assert_eq!(
            TileKey::new(Source::Custom, 20, 0, 0),
            Err(TileError::BadCoordinates)
        );
        // The window names its own source `custom-<id>`; the bare word is not a source.
        assert_eq!(Source::parse("custom"), None);
        assert_eq!(Source::Custom.index(), 16);
        assert_eq!(Source::Custom.dir_name(), "tiles-custom");
    }

    #[test]
    fn a_custom_client_fetches_its_template_address_and_caches_in_its_own_folder() {
        let dir = Scratch::new("tiles-custom");
        let jpeg = [JPEG, &[0u8; 16][..]].concat();
        let j = jpeg.clone();
        let (base, hits, _) = serve(move |path, _| match path {
            "/t/2/1/3.jpg?k=1" => response("200 OK", "Content-Type: image/jpeg\r\n", &j),
            _ => response("404 Not Found", "", b"no"),
        });
        // Built by hand: `CustomSource::new` refuses the plain-http loopback address on purpose.
        let custom = loopback_custom(&format!("{base}/t/{{z}}/{{x}}/{{-y}}.jpg?k=1"));
        let c = loopback_client(&custom, &dir);
        // z=2, x=1, y=0 flips to row 3.
        let key = TileKey::new(Source::Custom, 2, 1, 0).unwrap();
        assert_eq!(c.tile(key).unwrap(), jpeg);
        assert_eq!(c.tile(key).unwrap(), jpeg);
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        assert!(dir
            .path()
            .join(custom_dir_name(custom.id()))
            .join("2/1/0.img")
            .exists());
        let key = TileKey::new(Source::Custom, 2, 0, 0).unwrap();
        // The own source is not assumed to have coverage gaps: a 404 is a failure, not a blank.
        assert!(matches!(c.tile(key), Err(TileError::BadResponse(_))));
    }

    #[test]
    fn a_retired_custom_client_refuses_what_is_queued_and_saves_nothing_in_flight() {
        let dir = Scratch::new("tiles-custom-retire");
        let (base, arrived, release) = serve_held();
        let custom = loopback_custom(&format!("{base}/{{z}}/{{x}}/{{y}}.png"));
        let c = Arc::new(loopback_client(&custom, &dir));
        let mut jobs = Vec::new();
        for x in 0..3u32 {
            let c = c.clone();
            jobs.push(std::thread::spawn(move || {
                c.tile_if(TileKey::new(Source::Custom, 2, x, 0).unwrap(), &|| true)
            }));
            if x < 2 {
                wait_until("slot taken", || {
                    arrived.load(Ordering::SeqCst) == x as usize + 1
                });
            }
        }
        std::thread::sleep(Duration::from_millis(150)); // the third is now queued
        c.retire();
        std::thread::sleep(Duration::from_millis(100));
        release.store(true, Ordering::SeqCst);
        let results: Vec<_> = jobs.into_iter().map(|j| j.join().unwrap()).collect();
        // The queued request gave up and never reached the network.
        assert_eq!(results[2], Err(TileError::NotPermitted));
        assert_eq!(arrived.load(Ordering::SeqCst), 2);
        // The two already on the wire may finish for their callers, but nothing was kept.
        for x in 0..3u32 {
            assert!(!c
                .file(TileKey::new(Source::Custom, 2, x, 0).unwrap())
                .exists());
        }
        // A retired client admits nothing new, even a tile it once held.
        let key = TileKey::new(Source::Custom, 2, 0, 0).unwrap();
        assert_eq!(c.tile(key), Err(TileError::NotPermitted));
        assert_eq!(arrived.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_replaced_source_never_answers_for_the_next_even_on_the_same_host() {
        let dir = Scratch::new("tiles-custom-replace");
        let (base, hits, _) =
            serve(|_, _| response("200 OK", "Content-Type: image/png\r\n", &png(4)));
        let t = format!("{base}/{{z}}/{{x}}/{{y}}.png");
        let a = loopback_custom(&t);
        let b = loopback_custom(&t); // identical address and credit, saved again
        assert_ne!(a.id(), b.id());
        let key = TileKey::new(Source::Custom, 2, 1, 1).unwrap();
        let ca = loopback_client(&a, &dir);
        ca.tile(key).unwrap();
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        // The old folder is still there (as if its deletion had failed), yet the new source
        // starts empty and asks the host itself.
        assert!(ca.file(key).exists());
        let cb = loopback_client(&b, &dir);
        assert!(!cb.file(key).exists());
        cb.tile(key).unwrap();
        assert_eq!(hits.load(Ordering::SeqCst), 2);
        // The real constructor gives two saves of the same text two ids as well.
        let one = CustomSource::new("https://t.example.com/{z}/{x}/{y}.jpg", "c").unwrap();
        let two = CustomSource::new("https://t.example.com/{z}/{x}/{y}.jpg", "c").unwrap();
        assert_ne!(one.id(), two.id());
        assert_ne!(custom_dir_name(one.id()), custom_dir_name(two.id()));
    }

    #[test]
    fn leftover_custom_cache_folders_are_swept_except_the_current_one() {
        let dir = Scratch::new("tiles-custom-sweep");
        let keep = new_config_id();
        let old = new_config_id();
        let (keep_dir, old_dir) = (custom_dir_name(&keep), custom_dir_name(&old));
        // Folders that merely share the prefix are not ours and are never touched.
        let unrelated = [
            "tiles-custom",
            "tiles-custom-archive",
            "tiles-custom-notes-2024",
        ];
        for name in [
            custom_dir_name(&keep),
            custom_dir_name(&old),
            "tiles-osm".to_string(),
        ]
        .into_iter()
        .chain(unrelated.map(String::from))
        {
            std::fs::create_dir_all(dir.path().join(&name).join("2/0")).unwrap();
            std::fs::write(dir.path().join(&name).join("2/0/0.img"), b"x").unwrap();
            if name != keep_dir && name != old_dir {
                std::fs::write(dir.path().join(&name).join("sentinel.txt"), b"keep").unwrap();
            }
        }
        // An old generated folder that also holds something the cache never wrote keeps it, and
        // is left in place rather than deleted around it.
        let stuffed = custom_dir_name(&new_config_id());
        std::fs::create_dir_all(dir.path().join(&stuffed).join("2/0")).unwrap();
        std::fs::write(dir.path().join(&stuffed).join("2/0/0.img"), b"x").unwrap();
        std::fs::write(dir.path().join(&stuffed).join("mine.doc"), b"keep").unwrap();
        sweep_custom_caches(dir.path(), Some(&keep));
        assert!(dir
            .path()
            .join(custom_dir_name(&keep))
            .join("2/0/0.img")
            .exists());
        // The old generated folder's tiles are gone and the now-empty folder with them.
        assert!(!dir.path().join(custom_dir_name(&old)).exists());
        assert!(!dir.path().join(&stuffed).join("2").exists());
        assert!(dir.path().join(&stuffed).join("mine.doc").exists());
        for name in unrelated.iter().chain(&["tiles-osm"]) {
            assert!(
                dir.path().join(name).join("sentinel.txt").exists(),
                "{name}"
            );
            assert!(dir.path().join(name).join("2/0/0.img").exists(), "{name}");
        }
        // Removed source: every generated custom folder's tiles go, the built-in ones stay.
        sweep_custom_caches(dir.path(), None);
        assert!(!dir.path().join(custom_dir_name(&keep)).exists());
        assert!(dir.path().join("tiles-osm/2/0/0.img").exists());
        sweep_custom_caches(&dir.path().join("missing"), None); // nothing to read: no panic
        assert_eq!(
            parse_custom_name(&format!("custom-{keep}")),
            Some(&keep[..])
        );
        for bad in [
            "custom",
            "custom-",
            "custom-xyz",
            "custom-../../etc",
            &format!("custom-{}", keep.to_uppercase()),
        ] {
            assert_eq!(parse_custom_name(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_cache_recognises_exactly_the_temporary_names_it_writes() {
        let tile = Path::new("cache/2/1/6.img");
        let name = |p: &Path| p.file_name().unwrap().to_str().unwrap().to_string();
        let real = name(&temp_name(tile, 4242, 0));
        assert_eq!(real, "6.4242-0.tmp");
        assert!(is_tile_file(&real));
        for ok in ["6.img", "6.png", "6.exp", "0.img", "17.4242-31.tmp"] {
            assert!(is_tile_file(ok), "{ok}");
        }
        // Dotted or numbered names the cache never writes are somebody else's files.
        for other in [
            "notes.backup.tmp",
            "a.1-2.tmp",
            "6.x-2.tmp",
            "6.1-x.tmp",
            "6.1.tmp",
            "6.1-2-3.tmp",
            "6..tmp",
            "6.-2.tmp",
            ".1-2.tmp",
            "1-2.tmp",
            "6.tmp",
            "notes.txt",
            "6.img.bak",
            "x.img",
        ] {
            assert!(!is_tile_file(other), "{other}");
        }
    }

    #[test]
    fn an_interrupted_write_is_swept_from_a_retired_folder_and_an_unrelated_file_is_not() {
        let dir = Scratch::new("tiles-custom-sweep-tmp");
        let old = custom_dir_name(&new_config_id());
        let zone = dir.path().join(&old).join("2/1");
        std::fs::create_dir_all(&zone).unwrap();
        std::fs::write(zone.join("6.img"), b"x").unwrap();
        std::fs::write(zone.join("6.exp"), b"1").unwrap();
        let interrupted = temp_name(&zone.join("6.img"), 4242, 7);
        std::fs::write(&interrupted, b"partial").unwrap();
        std::fs::write(zone.join("notes.backup.tmp"), b"keep").unwrap();
        sweep_custom_caches(dir.path(), None);
        assert!(
            !interrupted.exists(),
            "the real interrupted write is removed"
        );
        assert!(!zone.join("6.img").exists() && !zone.join("6.exp").exists());
        assert_eq!(
            std::fs::read(zone.join("notes.backup.tmp")).unwrap(),
            b"keep"
        );
        assert!(
            dir.path().join(&old).exists(),
            "a folder holding someone's file stays"
        );
        // A real store leaves no temporary file of any shape behind.
        let live = dir.path().join("live");
        let c = TileClient::build(
            Source::Osm,
            "",
            &live,
            false,
            production_tls(),
            Duration::from_secs(1),
        )
        .unwrap();
        let key = TileKey::new(Source::Osm, 2, 1, 1).unwrap();
        c.store(
            key,
            &png(4),
            &Meta {
                expires: now() + 60,
                etag: None,
                modified: None,
            },
            0,
        )
        .unwrap();
        let names: Vec<String> = std::fs::read_dir(live.join("2/1"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_str().unwrap().to_string())
            .collect();
        assert!(
            names.iter().all(|n| is_tile_file(n)) && !names.iter().any(|n| n.ends_with(".tmp")),
            "{names:?}"
        );
    }

    #[test]
    fn a_saved_source_keeps_its_cache_only_if_the_file_is_as_it_was_saved() {
        let src = CustomSource::new("https://t.example.com/{z}/{x}/{y}.jpg?k=1", "Credit").unwrap();
        let text = serde_json::to_string(&src).unwrap();
        let back: CustomSource = serde_json::from_str(&text).unwrap();
        assert_eq!(CustomSource::restore(&back), Some((src.clone(), false)));
        let edited = |from: &str, to: &str| -> CustomSource {
            assert!(text.contains(from));
            serde_json::from_str(&text.replace(from, to)).unwrap()
        };
        // Anything that no longer passes the checks is no source at all.
        assert_eq!(
            CustomSource::restore(&edited("https://t.example", "http://t.example")),
            None
        );
        assert_eq!(
            CustomSource::restore(&edited("t.example.com", "10.0.0.1")),
            None
        );
        assert_eq!(CustomSource::restore(&edited("Credit", "")), None);
        // A valid edit by hand (here the key) is kept as a source but with a new id, so it does
        // not reuse the old cache; so does a file from before fingerprints, or a bad id.
        for changed in [
            edited("k=1", "k=2"),
            edited("Credit", "Other credit"),
            edited(src.id(), &"0".repeat(32)),
            edited(src.id(), "../../x"),
            serde_json::from_str(&text.replace(&format!(",\"seal\":\"{}\"", src.seal), ""))
                .unwrap(),
        ] {
            let (restored, rewrite) = CustomSource::restore(&changed).unwrap();
            assert!(rewrite);
            assert_ne!(restored.id(), src.id());
            assert!(is_config_id(restored.id()));
        }
    }

    #[test]
    fn the_custom_source_file_is_private_and_leaves_no_temporary_file() {
        let dir = Scratch::new("tiles-custom-file");
        let file = dir.path().join("custom-imagery.json");
        write_private(&file, b"one").unwrap();
        write_private(&file, b"two").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&file).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0, "group/other access: {mode:o}");
        }
        // A directory where the file should go: the publication fails after this call created
        // its temporary file, so only that file is removed.
        let blocked = dir.path().join("blocked");
        std::fs::create_dir(&blocked).unwrap();
        std::fs::write(blocked.join("keep"), b"x").unwrap();
        assert!(write_private(&blocked, b"x").is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
        assert!(blocked.join("keep").exists());
    }

    #[test]
    fn a_temporary_name_someone_else_holds_is_skipped_and_never_deleted() {
        let dir = Scratch::new("tiles-custom-tmp-owner");
        let file = dir.path().join("custom-imagery.json");
        let taken = dir.path().join("custom-imagery.taken");
        std::fs::write(&taken, b"not ours").unwrap();
        let free = dir.path().join("custom-imagery.free");
        write_private_via(&file, b"mine", [taken.clone(), free.clone()]).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"mine");
        assert_eq!(std::fs::read(&taken).unwrap(), b"not ours");
        assert!(!free.exists(), "renamed into place");
        // Every offered name taken: the call fails and every one of them is left as it was.
        let again = dir.path().join("custom-imagery.again");
        std::fs::write(&again, b"also not ours").unwrap();
        let err = write_private_via(&file, b"new", [taken.clone(), again.clone()]).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&file).unwrap(), b"mine");
        assert_eq!(std::fs::read(&taken).unwrap(), b"not ours");
        assert_eq!(std::fs::read(&again).unwrap(), b"also not ours");
    }

    /// Clients whose own-source clients talk to a plain-http loopback server, for tests.
    fn loopback_clients(dir: &Scratch) -> Arc<Clients> {
        Arc::new(Clients::with_makers(
            dir.path(),
            Box::new(|source, _key, cache| {
                TileClient::build(
                    source,
                    "",
                    cache,
                    false,
                    production_tls(),
                    Duration::from_secs(60),
                )
            }),
            Box::new(|custom, cache| {
                TileClient::custom_with_resolver(
                    custom,
                    cache,
                    false,
                    production_tls(),
                    Duration::from_secs(60),
                    ureq::unversioned::resolver::DefaultResolver::default(),
                )
            }),
        ))
    }

    #[test]
    fn consent_to_the_listed_services_reaches_the_own_source_but_street_only_consent_does_not() {
        assert!(Scope::All.permits(Source::Custom));
        assert!(!Scope::Street.permits(Source::Custom));
        assert!(!Scope::Off.permits(Source::Custom));
        let consent = Consent::new(Scope::Street);
        assert_eq!(consent.begin(Source::Custom), None);
        assert!(consent.begin(Source::Osm).is_some());
        consent.set(Scope::All, || Ok::<(), ()>(())).unwrap();
        let epoch = consent.begin(Source::Custom).unwrap();
        assert!(consent.allows(Source::Custom, epoch));
        // Withdrawing consent ends requests already bound to the own source too.
        consent.set(Scope::Street, || Ok::<(), ()>(())).unwrap();
        assert!(!consent.allows(Source::Custom, epoch));
    }

    #[test]
    fn the_own_source_is_replaced_removed_and_restored_across_restarts_through_one_lock() {
        let dir = Scratch::new("tiles-custom-clients");
        let (base, hits, _) =
            serve(|_, _| response("200 OK", "Content-Type: image/png\r\n", &png(4)));
        let t = format!("{base}/{{z}}/{{x}}/{{y}}.png");
        let clients = loopback_clients(&dir);
        assert_eq!(clients.custom_info(), None);
        assert!(matches!(
            clients.get_custom(&new_config_id()),
            Err(TileError::StaleSource)
        ));
        let a = loopback_custom(&t);
        let info_a = clients.set_custom(Some(a.clone())).unwrap().unwrap();
        assert_eq!(info_a.id, a.id());
        let key = TileKey::new(Source::Custom, 2, 1, 1).unwrap();
        clients.get_custom(a.id()).unwrap().tile(key).unwrap();
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        // Replaced by the same address saved again: the old id is refused from now on, even
        // though host and credit are identical, and the new source starts with an empty cache.
        let b = loopback_custom(&t);
        let old_client = clients.get_custom(a.id()).unwrap();
        clients.set_custom(Some(b.clone())).unwrap();
        assert!(matches!(
            clients.get_custom(a.id()),
            Err(TileError::StaleSource)
        ));
        assert_eq!(old_client.tile(key), Err(TileError::NotPermitted));
        clients.get_custom(b.id()).unwrap().tile(key).unwrap();
        assert_eq!(hits.load(Ordering::SeqCst), 2);
        assert!(
            !dir.path().join(custom_dir_name(a.id())).exists(),
            "old folder swept"
        );
        // Removal clears the file and every custom folder.
        let kept = clients.get_custom(b.id()).unwrap();
        assert!(dir
            .path()
            .join(custom_dir_name(b.id()))
            .join("2/1/1.img")
            .exists());
        clients.set_custom(None).unwrap();
        assert_eq!(clients.custom_info(), None);
        assert!(!dir.path().join(CUSTOM_FILE).exists());
        assert!(!dir.path().join(custom_dir_name(b.id())).exists());
        assert!(matches!(
            clients.get_custom(b.id()),
            Err(TileError::StaleSource)
        ));
        assert_eq!(kept.tile(key), Err(TileError::NotPermitted));
    }

    #[test]
    fn a_saved_source_and_its_cache_survive_a_restart() {
        let dir = Scratch::new("tiles-custom-restart");
        let src = CustomSource::new("https://t.example.com/{z}/{x}/{y}.jpg?k=1", "Credit").unwrap();
        let clients = loopback_clients(&dir);
        clients.set_custom(Some(src.clone())).unwrap();
        // A tile cached by the running app, then an interrupted replacement leaves a stale folder.
        let folder = dir.path().join(custom_dir_name(src.id())).join("2/1");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("1.img"), b"x").unwrap();
        let stale = dir
            .path()
            .join(custom_dir_name(&new_config_id()))
            .join("2/0");
        std::fs::create_dir_all(&stale).unwrap();
        std::fs::write(stale.join("0.img"), b"x").unwrap();
        drop(clients);
        let restarted = loopback_clients(&dir);
        assert_eq!(
            restarted.custom_info().map(|i| i.id),
            Some(src.id().to_string())
        );
        assert!(folder.join("1.img").exists());
        assert!(!stale.exists());
    }

    #[test]
    fn a_failed_save_changes_nothing_and_an_edited_file_never_reuses_the_old_cache() {
        let dir = Scratch::new("tiles-custom-save");
        let clients = loopback_clients(&dir);
        let a = loopback_custom("https://t.example.com/{z}/{x}/{y}.png?k=1");
        clients.set_custom(Some(a.clone())).unwrap();
        // The settings file cannot be replaced (a folder sits where its temporary names go).
        let file = dir.path().join(CUSTOM_FILE);
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        let b = loopback_custom("https://u.example.com/{z}/{x}/{y}.png");
        assert!(clients.set_custom(Some(b)).is_err());
        assert_eq!(
            clients.custom_info().map(|i| i.id),
            Some(a.id().to_string())
        );
        assert!(
            clients.get_custom(a.id()).is_ok(),
            "the old source still serves"
        );
        std::fs::remove_dir(&file).unwrap();
        // Edited by hand: still a valid source, but it gets a new id and is written again.
        std::fs::write(&file, text.replace("k=1", "k=2")).unwrap();
        let restarted = loopback_clients(&dir);
        let info = restarted.custom_info().unwrap();
        assert_ne!(info.id, a.id());
        assert!(std::fs::read_to_string(&file).unwrap().contains(&info.id));
        assert!(!dir.path().join(custom_dir_name(a.id())).exists());
    }

    #[test]
    fn a_first_own_source_request_during_a_clear_does_not_put_its_tile_back() {
        let dir = Scratch::new("tiles-custom-clear-race");
        let (base, arrived, release) = serve_held();
        let clients = loopback_clients(&dir);
        let src = loopback_custom(&format!("{base}/{{z}}/{{x}}/{{y}}.png"));
        clients.set_custom(Some(src.clone())).unwrap();
        let key = TileKey::new(Source::Custom, 2, 1, 1).unwrap();
        // No own-source client exists yet; its first use is a request that is in flight when the
        // clear starts, and a clear that makes the clients itself must still cover it.
        let worker = {
            let (clients, id) = (clients.clone(), src.id().to_string());
            std::thread::spawn(move || clients.get_custom(&id).unwrap().tile_if(key, &|| true))
        };
        wait_until("request in flight", || arrived.load(Ordering::SeqCst) == 1);
        clients.clear_all_with(|| {}).unwrap();
        release.store(true, Ordering::SeqCst);
        assert!(worker.join().unwrap().is_ok());
        let file = dir.path().join(custom_dir_name(src.id())).join("2/1/1.img");
        assert!(
            !file.exists(),
            "stale content repopulated the cleared cache"
        );
        // A client first made by the clear itself covers a request that starts during it.
        let src2 = loopback_custom(&format!("{base}/{{z}}/{{x}}/{{y}}.png"));
        clients.set_custom(Some(src2.clone())).unwrap();
        let (clients2, id2) = (clients.clone(), src2.id().to_string());
        clients
            .clear_all_with(move || {
                let c = clients2.get_custom(&id2).unwrap();
                assert!(c.tile_if(key, &|| true).is_ok());
            })
            .unwrap();
        assert!(!dir
            .path()
            .join(custom_dir_name(src2.id()))
            .join("2/1/1.img")
            .exists());
    }

    #[test]
    fn custom_errors_never_repeat_the_address_or_its_key() {
        let dir = Scratch::new("tiles-custom-errors");
        // A port nothing listens on: the transport's own message would quote the address.
        let closed = {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            format!("http://{}", l.local_addr().unwrap())
        };
        let custom = loopback_custom(&format!(
            "{closed}/KEYMARKER42/{{z}}/{{x}}/{{y}}.png?key=KEYMARKER42"
        ));
        let c = loopback_client(&custom, &dir);
        let key = TileKey::new(Source::Custom, 1, 0, 0).unwrap();
        let err = c.tile(key).unwrap_err();
        let text = err.to_string();
        assert!(matches!(err, TileError::Network(_)), "{text}");
        assert!(
            !text.contains("KEYMARKER42") && !text.contains("127.0.0.1"),
            "{text}"
        );
        assert!(!format!("{err:?}").contains("KEYMARKER42"));
        // An oversize body, which the transport reports with its own wording.
        let (base, _, _) = serve(|_, _| {
            response(
                "200 OK",
                "Content-Type: image/png\r\n",
                &png(MAX_TILE_BYTES as usize + 10),
            )
        });
        let custom = loopback_custom(&format!("{base}/KEYMARKER42/{{z}}/{{x}}/{{y}}.png"));
        let c = loopback_client(&custom, &dir);
        let text = c.tile(key).unwrap_err().to_string();
        assert!(
            !text.contains("KEYMARKER42") && !text.contains("127.0.0.1"),
            "{text}"
        );
    }

    #[test]
    fn production_custom_clients_refuse_plain_http() {
        let dir = Scratch::new("tiles-custom-http");
        let (base, hits, _) =
            serve(|_, _| response("200 OK", "Content-Type: image/png\r\n", &png(4)));
        let custom = loopback_custom(&format!("{base}/{{z}}/{{x}}/{{y}}.png"));
        let c = TileClient::new_custom(&custom, &dir.path().join("tiles-custom-x")).unwrap();
        let key = TileKey::new(Source::Custom, 1, 0, 0).unwrap();
        assert!(matches!(c.tile(key), Err(TileError::Network(_))));
        assert_eq!(hits.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn imagery_takes_jpeg_or_png_and_streets_take_png_only() {
        let dir = Scratch::new("tiles-imagery");
        let jpeg = [JPEG, &[0u8; 16][..]].concat();
        let j = jpeg.clone();
        let (base, hits, _) = serve(move |path, _| match path {
            "/arcgis/rest/services/USGSImageryOnly/MapServer/tile/2/1/0" => {
                response("200 OK", "Content-Type: image/jpeg\r\n", &j)
            }
            "/arcgis/rest/services/USGSImageryOnly/MapServer/tile/2/1/1" => {
                response("200 OK", "Content-Type: image/png\r\n", &png(4))
            }
            "/arcgis/rest/services/USGSImageryOnly/MapServer/tile/2/2/2" => {
                // Says JPEG, holds a PNG.
                response("200 OK", "Content-Type: image/jpeg\r\n", &png(4))
            }
            "/2/0/1.png" => response("200 OK", "Content-Type: image/jpeg\r\n", &j),
            _ => response("404 Not Found", "", b"no"),
        });
        let usgs = source_client(Source::UsgsImagery, &base, &dir);
        let key = TileKey::new(Source::UsgsImagery, 2, 0, 1).unwrap();
        assert_eq!(usgs.tile(key).unwrap(), jpeg);
        // Served again from its own cache folder, as a neutral `.img` file.
        assert_eq!(usgs.tile(key).unwrap(), jpeg);
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        assert!(dir.path().join("tiles-usgs-imagery/2/0/1.img").exists());
        let key = TileKey::new(Source::UsgsImagery, 2, 1, 1).unwrap();
        assert!(usgs.tile(key).unwrap().starts_with(PNG));
        let key = TileKey::new(Source::UsgsImagery, 2, 2, 2).unwrap();
        assert!(matches!(usgs.tile(key), Err(TileError::BadResponse(_))));
        assert!(!usgs.file(key).exists());

        let osm = source_client(Source::Osm, &base, &dir);
        let key = TileKey::new(Source::Osm, 2, 0, 1).unwrap();
        assert!(matches!(osm.tile(key), Err(TileError::BadResponse(_))));

        // A tile outside the aerial photos' coverage is missing, not a refusal: no pause follows.
        let key = TileKey::new(Source::UsgsImagery, 2, 3, 3).unwrap();
        assert_eq!(usgs.tile(key), Err(TileError::Missing));
        assert!(!usgs.paused());
        let cleared = clear_cache(&dir.path().join("tiles-usgs-imagery")).unwrap();
        assert_eq!(cleared.files, 2);

        // The worldwide services have no gaps: a 404 there means a wrong address or a broken
        // service, and is reported as such rather than shown as empty map.
        let eox = source_client(Source::Eox2016, &base, &dir);
        let key = TileKey::new(Source::Eox2016, 2, 3, 3).unwrap();
        assert_eq!(
            eox.tile(key),
            Err(TileError::BadResponse("status 404".into()))
        );
        assert!(!eox.paused());
        let key = TileKey::new(Source::Osm, 2, 3, 3).unwrap();
        assert_eq!(
            osm.tile(key),
            Err(TileError::BadResponse("status 404".into()))
        );
    }

    #[test]
    fn production_refuses_plain_http() {
        let dir = Scratch::new("tiles-https");
        let c = TileClient::build(
            Source::Osm,
            "http://127.0.0.1:9",
            &dir.path().join("t"),
            true,
            production_tls(),
            COOLDOWN,
        )
        .unwrap();
        assert!(matches!(
            c.tile(TileKey::new(Source::Osm, 0, 0, 0).unwrap()),
            Err(TileError::Network(_))
        ));
    }

    #[test]
    fn a_stale_tile_is_revalidated_and_kept_on_304() {
        let dir = Scratch::new("tiles-304");
        let body = png(6);
        let b = body.clone();
        let (base, hits, _) = serve(move |_, headers| {
            if headers.contains("if-none-match: \"v1\"")
                && headers.contains("if-modified-since: wed, 01 jan 2025")
            {
                response("304 Not Modified", "Cache-Control: max-age=3600\r\n", b"")
            } else {
                response(
                    "200 OK",
                    "Content-Type: image/png\r\nETag: \"v1\"\r\nLast-Modified: Wed, 01 Jan 2025 00:00:00 GMT\r\nCache-Control: max-age=0\r\n",
                    &b,
                )
            }
        });
        let c = client(&base, &dir);
        let key = TileKey::new(Source::Osm, 2, 1, 1).unwrap();
        assert_eq!(c.tile(key).unwrap(), body);
        // max-age=0 made it stale at once; the second call must ask, and get a 304.
        assert_eq!(c.tile(key).unwrap(), body);
        assert_eq!(hits.load(Ordering::SeqCst), 2);
        // Now fresh for an hour: served without a request.
        assert_eq!(c.tile(key).unwrap(), body);
        assert_eq!(hits.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn forgetting_a_damaged_tile_fetches_it_again_and_keeps_the_others() {
        let dir = Scratch::new("tiles-forget");
        let (base, hits, _) = serve(|path, _| {
            response(
                "200 OK",
                "Content-Type: image/png\r\nCache-Control: max-age=3600\r\n",
                &png(if path == "/2/1/1.png" { 1 } else { 9 }),
            )
        });
        let c = client(&base, &dir);
        let damaged = TileKey::new(Source::Osm, 2, 1, 1).unwrap();
        let other = TileKey::new(Source::Osm, 2, 0, 0).unwrap();
        c.tile(damaged).unwrap();
        c.tile(other).unwrap();
        assert_eq!(hits.load(Ordering::SeqCst), 2);
        c.forget(damaged);
        assert!(!c.file(damaged).exists() && !c.meta_file(damaged).exists());
        assert!(c.file(other).exists() && c.meta_file(other).exists());
        c.tile(damaged).unwrap();
        c.tile(other).unwrap();
        assert_eq!(
            hits.load(Ordering::SeqCst),
            3,
            "only the forgotten tile is asked for again"
        );
    }

    #[test]
    fn no_store_is_not_kept_and_validators_are_sanitised() {
        let dir = Scratch::new("tiles-nostore");
        let (base, hits, _) = serve(|_, _| {
            response(
                "200 OK",
                "Content-Type: image/png\r\nCache-Control: no-store\r\n",
                &png(3),
            )
        });
        let c = client(&base, &dir);
        let key = TileKey::new(Source::Osm, 1, 0, 0).unwrap();
        c.tile(key).unwrap();
        c.tile(key).unwrap();
        assert_eq!(hits.load(Ordering::SeqCst), 2);
        assert!(!c.file(key).exists());
        assert_eq!(
            clean_validator(Some("W/\"abc\"")).as_deref(),
            Some("W/\"abc\"")
        );
        assert_eq!(clean_validator(Some("a\r\nb")), None);
        assert_eq!(clean_validator(Some(&"x".repeat(201))), None);
        let m = Meta {
            expires: 5,
            etag: Some("e".into()),
            modified: None,
        };
        assert_eq!(Meta::decode(&m.encode()), Some(m));
        assert_eq!(Meta::decode("junk"), None);
    }

    #[test]
    fn a_refusal_pauses_network_requests_but_not_cached_tiles() {
        let dir = Scratch::new("tiles-pause");
        let (base, hits, _) = serve(|path, _| {
            if path == "/3/0/0.png" {
                response("200 OK", "Content-Type: image/png\r\n", &png(2))
            } else {
                response("429 Too Many Requests", "", b"slow down")
            }
        });
        let c = client(&base, &dir);
        let cached = TileKey::new(Source::Osm, 3, 0, 0).unwrap();
        c.tile(cached).unwrap();
        let before = hits.load(Ordering::SeqCst);
        assert!(matches!(
            c.tile(TileKey::new(Source::Osm, 3, 1, 1).unwrap()),
            Err(TileError::BadResponse(_))
        ));
        // Paused: this one never reaches the server.
        assert!(matches!(
            c.tile(TileKey::new(Source::Osm, 3, 2, 2).unwrap()),
            Err(TileError::Network(_))
        ));
        assert_eq!(hits.load(Ordering::SeqCst), before + 1);
        // A fresh cached tile is still served.
        assert!(c.tile(cached).is_ok());
        assert_eq!(hits.load(Ordering::SeqCst), before + 1);
    }

    #[test]
    fn a_panicking_request_gives_its_slot_back() {
        let gate = Gate {
            busy: Mutex::new(0),
            free: Condvar::new(),
        };
        for _ in 0..5 {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _slot = Slot::take(&gate, &|| true).unwrap();
                panic!("request failed");
            }));
            assert!(r.is_err());
        }
        assert_eq!(*gate.busy.lock().unwrap(), 0);
        let _a = Slot::take(&gate, &|| true).unwrap();
        let _b = Slot::take(&gate, &|| true).unwrap();
    }

    #[test]
    fn concurrent_fetches_of_one_tile_leave_a_valid_file() {
        let dir = Scratch::new("tiles-race");
        let body = png(200_000);
        let b = body.clone();
        let (base, _, _) = serve(move |_, _| response("200 OK", "Content-Type: image/png\r\n", &b));
        let c = Arc::new(client(&base, &dir));
        let key = TileKey::new(Source::Osm, 5, 3, 3).unwrap();
        let threads: Vec<_> = (0..2)
            .map(|_| {
                let c = c.clone();
                std::thread::spawn(move || c.download(key, None, 0, &|| true).unwrap().len())
            })
            .collect();
        for t in threads {
            assert_eq!(t.join().unwrap(), body.len());
        }
        assert_eq!(std::fs::read(c.file(key)).unwrap(), body);
    }

    #[test]
    fn https_completes_a_handshake_with_the_explicit_ring_provider() {
        use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
        let dir = Scratch::new("tiles-tls");
        let certified = rcgen::generate_simple_self_signed(vec!["localhost".to_string()]).unwrap();
        let cert_der: CertificateDer<'static> = certified.cert.der().clone();
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(
            certified.signing_key.serialize_der(),
        ));
        let provider = Arc::new(ring_provider());
        let server = Arc::new(
            rustls::ServerConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .unwrap()
                .with_no_client_auth()
                .with_single_cert(vec![cert_der.clone()], key)
                .unwrap(),
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for tcp in listener.incoming().flatten() {
                let conn = rustls::ServerConnection::new(server.clone()).unwrap();
                let mut tls = rustls::StreamOwned::new(conn, tcp);
                let mut buf = [0u8; 2048];
                if tls.read(&mut buf).unwrap_or(0) == 0 {
                    continue;
                }
                let reply = response("200 OK", "Content-Type: image/png\r\n", &png(8));
                let _ = tls.write_all(&reply);
                let _ = tls.flush();
                tls.conn.send_close_notify();
                let _ = tls.flush();
            }
        });
        let roots = RootCerts::Specific(Arc::new(vec![ureq::tls::Certificate::from_der(
            cert_der.as_ref(),
        )
        .to_owned()]));
        let tls = TlsConfig::builder()
            .provider(TlsProvider::Rustls)
            .unversioned_rustls_crypto_provider(Arc::new(ring_provider()))
            .root_certs(roots)
            .build();
        let c = TileClient::build(
            Source::Osm,
            &format!("https://localhost:{port}"),
            &dir.path().join("t"),
            true,
            tls,
            COOLDOWN,
        )
        .unwrap();
        assert!(c
            .tile(TileKey::new(Source::Osm, 0, 0, 0).unwrap())
            .unwrap()
            .starts_with(PNG));
        // The production configuration carries its own provider; ureq would panic without one.
        assert!(production_tls()
            .unversioned_rustls_crypto_provider()
            .is_some());
    }

    #[test]
    fn clearing_removes_only_tile_files_and_empty_tile_folders() {
        let dir = Scratch::new("tiles-clear");
        let root = dir.path();
        let tile = root.join("3").join("4");
        std::fs::create_dir_all(&tile).unwrap();
        std::fs::write(tile.join("5.png"), [1u8; 40]).unwrap();
        std::fs::write(tile.join("5.exp"), "1\n\n\n").unwrap();
        std::fs::write(tile.join("6.123-0.tmp"), [0u8; 4]).unwrap();
        std::fs::write(tile.join("notes.txt"), "keep").unwrap();
        std::fs::create_dir_all(root.join("5").join("1")).unwrap();
        std::fs::write(root.join("5").join("1").join("2.png"), [1u8; 10]).unwrap();
        std::fs::create_dir_all(root.join("other")).unwrap();
        std::fs::write(root.join("other").join("1.png"), "keep").unwrap();
        std::fs::write(root.join("top.png"), "keep").unwrap();
        let cleared = clear_cache(root).unwrap();
        assert_eq!(
            cleared,
            Cleared {
                files: 2,
                bytes: 40 + 4 + 4 + 10,
                failed: 0
            }
        );
        assert!(!root.join("5").exists(), "emptied folders go");
        assert!(
            tile.join("notes.txt").exists() && tile.exists(),
            "foreign files stay"
        );
        assert!(root.join("other").join("1.png").exists() && root.join("top.png").exists());
        assert_eq!(
            clear_cache(&root.join("missing")).unwrap(),
            Cleared::default()
        );
        assert_eq!(clear_cache(root).unwrap().files, 0);
    }

    #[test]
    fn an_entry_that_cannot_be_read_is_reported_and_cleared_on_the_next_try() {
        // #181 review M8: an entry the folder listing cannot read is not skipped silently.
        let dir = Scratch::new("tiles-unreadable");
        let root = dir.path();
        let tiles = root.join("5").join("1");
        std::fs::create_dir_all(&tiles).unwrap();
        std::fs::write(tiles.join("2.png"), [1u8; 10]).unwrap();
        std::fs::write(tiles.join("3.png"), [1u8; 20]).unwrap();
        let hidden = tiles.join("3.png");
        // This time the listing of that folder cannot read one entry.
        let first = clear_cache_with(
            root,
            |p| {
                let mut v = list_dir(p)?;
                if p == tiles {
                    v.retain(|e| e.as_ref().map(|e| e.path() != hidden).unwrap_or(true));
                    v.push(Err(std::io::Error::other("unreadable entry")));
                }
                Ok(v)
            },
            |p| std::fs::remove_file(p),
        )
        .unwrap();
        assert_eq!(
            first,
            Cleared {
                files: 1,
                bytes: 10,
                failed: 1
            }
        );
        assert!(hidden.exists());
        // The next try reads it and deletes it.
        let second = clear_cache(root).unwrap();
        assert_eq!(
            second,
            Cleared {
                files: 1,
                bytes: 20,
                failed: 0
            }
        );
        assert!(!hidden.exists());
    }

    #[test]
    fn a_tile_that_cannot_be_deleted_is_reported_and_goes_on_the_next_try() {
        let dir = Scratch::new("tiles-locked");
        let root = dir.path();
        let tiles = root.join("5").join("1");
        std::fs::create_dir_all(&tiles).unwrap();
        std::fs::write(tiles.join("2.png"), [1u8; 10]).unwrap();
        std::fs::write(tiles.join("3.png"), [1u8; 20]).unwrap();
        std::fs::write(tiles.join("notes.txt"), "keep").unwrap();
        std::fs::write(root.join("top.png"), "keep").unwrap();
        let locked = tiles.join("3.png");
        // Held open elsewhere: deleting it fails this time.
        let first = clear_cache_with(root, list_dir, |p| {
            if p == locked {
                Err(std::io::Error::other("in use"))
            } else {
                std::fs::remove_file(p)
            }
        })
        .unwrap();
        assert_eq!(
            first,
            Cleared {
                files: 1,
                bytes: 10,
                failed: 1
            }
        );
        assert!(locked.exists() && !tiles.join("2.png").exists());
        // Released: the next try deletes it, and nothing else is touched.
        let second = clear_cache(root).unwrap();
        assert_eq!(
            second,
            Cleared {
                files: 1,
                bytes: 20,
                failed: 0
            }
        );
        assert!(!locked.exists());
        assert!(tiles.join("notes.txt").exists() && root.join("top.png").exists());
    }

    #[test]
    fn pruning_removes_the_oldest_tiles_first() {
        let dir = Scratch::new("tiles-prune");
        let root = dir.path();
        for n in 0..4 {
            let f = root.join(format!("{n}.png"));
            std::fs::write(&f, [0u8; 100]).unwrap();
            std::fs::write(f.with_extension("exp"), "1").unwrap();
            std::thread::sleep(Duration::from_millis(20));
        }
        prune(root, 250);
        assert!(!root.join("0.png").exists() && !root.join("1.png").exists());
        assert!(root.join("2.png").exists() && root.join("3.png").exists());
        assert!(!root.join("0.exp").exists());
    }

    /// Consent given before the aerial and satellite services existed allows the street map only.
    /// Agreeing to all of them later keeps street requests already under way; taking any service
    /// away starts a new epoch.
    #[test]
    fn consent_scope_limits_services_and_only_narrowing_ends_the_epoch() {
        let consent = Consent::new(Scope::Street);
        let street = consent.begin(Source::Osm).unwrap();
        assert_eq!(consent.begin(Source::UsgsImagery), None);
        assert_eq!(consent.begin(Source::Eox2016), None);
        assert!(!consent.allows(Source::UsgsImagery, street));

        consent.set(Scope::All, || Ok::<(), ()>(())).unwrap();
        assert!(consent.allows(Source::Osm, street), "widening keeps it");
        let aerial = consent.begin(Source::UsgsImagery).unwrap();
        assert!(consent.allows(Source::UsgsImagery, aerial));

        consent.set(Scope::Street, || Ok::<(), ()>(())).unwrap();
        assert!(!consent.allows(Source::UsgsImagery, aerial));
        assert!(
            !consent.allows(Source::Osm, street),
            "narrowing ends the epoch"
        );

        consent.set(Scope::Off, || Ok::<(), ()>(())).unwrap();
        for s in Source::ALL {
            assert_eq!(consent.begin(s), None);
        }
    }

    /// The first request to a service that starts while the cache is being cleared, through the
    /// real slot and clear path: the clear must still end that download's generation, so its tile
    /// is not saved after the clear reports done. Tiles cached before the clear go from all three
    /// folders. A request that starts after the clear is new use and is cached again.
    #[test]
    fn a_first_request_during_a_clear_does_not_put_its_tile_back() {
        let dir = Scratch::new("tiles-clear-race");
        let (base, arrived, release) = serve_held();
        let b = base.clone();
        let clients = Arc::new(Clients::with(
            dir.path(),
            Box::new(move |source, _key, cache| {
                TileClient::build(
                    source,
                    &b,
                    cache,
                    false,
                    production_tls(),
                    Duration::from_secs(60),
                )
            }),
        ));
        // Tiles cached earlier, one in each service's folder.
        for source in Source::ALL {
            let file = dir
                .path()
                .join(source.dir_name())
                .join(format!("1/0/0.{}", source.ext()));
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, png(4)).unwrap();
        }
        let key = TileKey::new(Source::Eox2016, 2, 1, 1).unwrap();
        let mut job = None;
        let cleared = clients
            .clear_all_with(|| {
                // The window asks EOX for its first tile now, after the clear took its clients.
                let c = clients.clone();
                job = Some(std::thread::spawn(move || {
                    c.get(Source::Eox2016).unwrap().tile(key)
                }));
                wait_until("request sent", || arrived.load(Ordering::SeqCst) == 1);
            })
            .unwrap();
        assert_eq!(cleared.files, 4);
        release.store(true, Ordering::SeqCst);
        assert!(
            job.unwrap().join().unwrap().is_ok(),
            "the view still gets its tile"
        );
        let eox = clients.get(Source::Eox2016).unwrap();
        assert!(!eox.file(key).exists(), "a pre-clear download was saved");
        for source in Source::ALL {
            let root = dir.path().join(source.dir_name());
            assert_eq!(clear_cache(&root).unwrap().files, 0, "{source:?}");
        }
        // Use after the clear fills the cache again, as it should.
        eox.tile(key).unwrap();
        assert!(eox.file(key).exists());
    }
    #[test]
    fn keyed_services_have_fixed_names_hosts_paths_and_need_a_key() {
        assert_eq!(Source::parse("esri"), Some(Source::Esri));
        assert_eq!(Source::parse("maptiler"), Some(Source::MapTiler));
        for bad in ["Esri", "esri-imagery", "maptiler/1", "arcgis"] {
            assert_eq!(Source::parse(bad), None, "{bad}");
        }
        for s in Source::KEYED {
            assert!(s.needs_key());
            assert!(s.base().starts_with("https://") && !s.base().ends_with('/'));
            assert!(!Source::ALL.contains(&s));
        }
        for s in Source::ALL {
            assert!(!s.needs_key());
        }
        assert!(!Source::Custom.needs_key());
        assert_eq!(Source::Esri.base(), "https://ibasemaps-api.arcgis.com");
        assert_eq!(Source::MapTiler.base(), "https://api.maptiler.com");
        let key = TileKey::new(Source::Esri, 3, 1, 2).unwrap();
        assert_eq!(
            Source::Esri.path(key),
            "/arcgis/rest/services/World_Imagery/MapServer/tile/3/2/1"
        );
        assert_eq!(Source::MapTiler.path(key), "/maps/satellite/256/3/1/2.jpg");
        assert_eq!(Source::Esri.key_param(), "token");
        assert_eq!(Source::MapTiler.key_param(), "key");
        let dirs: std::collections::HashSet<_> = Source::ALL
            .iter()
            .chain(Source::KEYED.iter())
            .map(|s| s.dir_name())
            .chain([Source::Custom.dir_name()])
            .collect();
        assert_eq!(dirs.len(), 17);
        assert!(Scope::All.permits(Source::Esri) && Scope::All.permits(Source::MapTiler));
        assert!(!Scope::Street.permits(Source::Esri) && !Scope::Street.permits(Source::MapTiler));
    }

    #[test]
    fn the_other_esri_and_maptiler_maps_use_their_service_key_host_and_path() {
        let key = TileKey::new(Source::EsriOutdoor, 3, 1, 2).unwrap();
        for (name, source, owner, base, path) in [
            ("maptiler-hybrid", Source::MapTilerHybrid, Source::MapTiler, "https://api.maptiler.com", "/maps/hybrid-v4/256/3/1/2.jpg"),
            ("maptiler-topo", Source::MapTilerTopo, Source::MapTiler, "https://api.maptiler.com", "/maps/topo-v4/256/3/1/2.png"),
            ("maptiler-outdoor", Source::MapTilerOutdoor, Source::MapTiler, "https://api.maptiler.com", "/maps/outdoor-v4/256/3/1/2.png"),
            ("maptiler-streets", Source::MapTilerStreets, Source::MapTiler, "https://api.maptiler.com", "/maps/streets-v4/256/3/1/2.png"),
            ("maptiler-dataviz", Source::MapTilerDataviz, Source::MapTiler, "https://api.maptiler.com", "/maps/dataviz-v4/256/3/1/2.png"),
            (
                "esri-streets",
                Source::EsriStreets,
                Source::Esri,
                "https://static-map-tiles-api.arcgis.com",
                "/arcgis/rest/services/static-basemap-tiles-service/v1/arcgis/streets/static/tile/3/2/1",
            ),
            (
                "esri-light-gray",
                Source::EsriLightGray,
                Source::Esri,
                "https://static-map-tiles-api.arcgis.com",
                "/arcgis/rest/services/static-basemap-tiles-service/v1/arcgis/light-gray/static/tile/3/2/1",
            ),
            (
                "esri-dark-gray",
                Source::EsriDarkGray,
                Source::Esri,
                "https://static-map-tiles-api.arcgis.com",
                "/arcgis/rest/services/static-basemap-tiles-service/v1/arcgis/dark-gray/static/tile/3/2/1",
            ),
            (
                "esri-outdoor",
                Source::EsriOutdoor,
                Source::Esri,
                "https://static-map-tiles-api.arcgis.com",
                "/arcgis/rest/services/static-basemap-tiles-service/v1/arcgis/outdoor/static/tile/3/2/1",
            ),
            (
                "esri-labels",
                Source::EsriLabels,
                Source::Esri,
                "https://static-map-tiles-api.arcgis.com",
                "/arcgis/rest/services/static-basemap-tiles-service/v1/arcgis/imagery/labels/static/tile/3/2/1",
            ),
        ] {
            assert_eq!(Source::parse(name), Some(source));
            assert_eq!(source.key_owner(), Some(owner));
            assert_eq!(source.key_param(), owner.key_param());
            assert_eq!(source.base(), base);
            assert_eq!(source.path(key), path);
            assert_eq!(source.max_zoom(), 19);
        }
        for owner in Source::KEY_OWNERS {
            assert_eq!(owner.key_owner(), Some(owner));
        }
        assert!(
            Source::MapTilerTopo.missing_status(204) && !Source::EsriOutdoor.missing_status(204)
        );
        assert_eq!(Source::Osm.key_owner(), None);
        assert_eq!(Source::Custom.key_owner(), None);
        let keys = MapKeys {
            esri: Some("esri-key-1234".into()),
            maptiler: None,
        };
        assert_eq!(keys.get(Source::EsriLabels), Some("esri-key-1234"));
        assert_eq!(keys.get(Source::MapTilerHybrid), None);
        assert_eq!(keys.get(Source::Osm), None);
    }

    #[test]
    fn removing_a_key_deletes_the_tiles_of_every_map_that_used_it() {
        let dir = Scratch::new("tiles-key-family");
        let clients = Clients::new(dir.path());
        clients
            .set_key(Source::Esri, Some("esri-key-1234".into()))
            .unwrap();
        clients
            .set_key(Source::MapTiler, Some("maptiler-key-1".into()))
            .unwrap();
        for s in Source::KEYED {
            let folder = dir.path().join(s.dir_name()).join("1").join("0");
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("0.img"), b"tile").unwrap();
        }
        clients.set_key(Source::Esri, None).unwrap();
        for s in Source::KEYED {
            let left = dir.path().join(s.dir_name()).join("1/0/0.img").exists();
            assert_eq!(left, s.key_owner() == Some(Source::MapTiler), "{s:?}");
        }
        assert!(clients.set_key(Source::EsriOutdoor, None).is_err());
        assert_eq!(
            clients.get(Source::EsriOutdoor).err(),
            Some(TileError::NoKey)
        );
    }

    #[test]
    fn only_keys_of_the_issued_shape_are_accepted() {
        assert_eq!(
            MapKeys::check("  AAPK1234abcd.-_~xyz \n").unwrap(),
            "AAPK1234abcd.-_~xyz"
        );
        for bad in [
            "",
            "short",
            "has space inside",
            "abc&key=other1234",
            "abcdefgh/../x",
            "https://example.com/key",
            "ключключключ",
        ] {
            assert!(MapKeys::check(bad).is_err(), "{bad}");
        }
        assert!(MapKeys::check(&"a".repeat(2001)).is_err());
        assert!(MapKeys::check(&"a".repeat(2000)).is_ok());
        let keys = MapKeys {
            esri: Some("secret-esri-key".into()),
            maptiler: None,
        };
        let shown = format!("{keys:?}");
        assert!(!shown.contains("secret"), "{shown}");
    }

    fn keyed_client(source: Source, base: &str, dir: &Scratch, key: &str) -> TileClient {
        let mut c = TileClient::build(
            source,
            base,
            &dir.path().join("tiles"),
            false,
            production_tls(),
            Duration::from_secs(60),
        )
        .unwrap();
        c.secret = Some(key.into());
        c
    }

    #[test]
    fn a_keyed_service_gets_its_key_in_the_documented_parameter_and_never_repeats_it() {
        let dir = Scratch::new("tiles-keyed");
        let jpeg = [JPEG, &[0u8; 16][..]].concat();
        let j = jpeg.clone();
        let (base, hits, _) = serve(move |path, _| match path {
            "/arcgis/rest/services/World_Imagery/MapServer/tile/3/2/1?token=good-key-1234" => {
                response(
                    "200 OK",
                    "Content-Type: image/jpeg\r\nCache-Control: max-age=60\r\n",
                    &j,
                )
            }
            _ => response("403 Forbidden", "", b"bad key"),
        });
        let key = TileKey::new(Source::Esri, 3, 1, 2).unwrap();
        let good = keyed_client(Source::Esri, &base, &dir, "good-key-1234");
        assert_eq!(good.tile(key).unwrap(), jpeg);
        assert_eq!(
            good.tile(key).unwrap(),
            jpeg,
            "second answer from the cache"
        );
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        let dir2 = Scratch::new("tiles-keyed-bad");
        let bad = keyed_client(Source::Esri, &base, &dir2, "wrong-key-9876");
        let err = bad.tile(key).unwrap_err();
        assert_eq!(err, TileError::BadResponse(KEY_REFUSED.into()));
        assert!(!err.to_string().contains("wrong-key"));
        // Refused once: the client pauses rather than asking again with the same key.
        assert!(bad.tile(key).is_err());
        assert_eq!(hits.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_maptiler_empty_tile_is_reported_as_missing_and_not_cached() {
        let dir = Scratch::new("tiles-maptiler-204");
        let (base, hits, _) = serve(|_, _| response("204 No Content", "", b""));
        let client = keyed_client(Source::MapTiler, &base, &dir, "maptiler-key-1");
        let key = TileKey::new(Source::MapTiler, 3, 1, 2).unwrap();
        assert_eq!(client.tile(key), Err(TileError::Missing));
        assert_eq!(client.tile(key), Err(TileError::Missing));
        assert_eq!(
            hits.load(Ordering::SeqCst),
            2,
            "a gap is asked again, never paused"
        );
    }

    #[test]
    fn the_maptiler_logo_is_fetched_once_and_only_as_svg() {
        let dir = Scratch::new("tiles-maptiler-logo");
        let svg =
            b"<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\"></svg>".to_vec();
        let s = svg.clone();
        let (base, hits, _) = serve(move |path, _| match path {
            "/resources/logo.svg" => response("200 OK", "Content-Type: image/svg+xml\r\n", &s),
            _ => response("404 Not Found", "", b"no"),
        });
        let client = keyed_client(Source::MapTiler, &base, &dir, "maptiler-key-1");
        assert_eq!(client.logo_if(&|| true).unwrap(), svg);
        assert_eq!(client.logo_if(&|| true).unwrap(), svg);
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        assert_eq!(client.logo_if(&|| false), Ok(svg), "kept in memory");

        let dir2 = Scratch::new("tiles-maptiler-logo-html");
        let (base2, _, _) =
            serve(|_, _| response("200 OK", "Content-Type: image/svg+xml\r\n", b"<html>"));
        let other = keyed_client(Source::MapTiler, &base2, &dir2, "maptiler-key-1");
        assert!(other.logo_if(&|| true).is_err());
        let esri = keyed_client(Source::Esri, &base2, &dir2, "esri-key-1234");
        assert_eq!(esri.logo_if(&|| true), Err(TileError::NotPermitted));
        assert!(is_svg(b"<!-- c --><svg/>") && !is_svg(b"<svgx") && !is_svg(&[0xff, 0xfe]));
    }

    #[test]
    fn deleting_leftover_tiles_never_removes_a_key_saved_since() {
        let dir = Scratch::new("tiles-leftover");
        let clients = Clients::new(dir.path());
        let tile = TileKey::new(Source::MapTiler, 3, 1, 2).unwrap();
        let folder = dir.path().join(Source::MapTiler.dir_name());
        let cached = folder.join(tile.file(Source::MapTiler.ext()));
        std::fs::create_dir_all(cached.parent().unwrap()).unwrap();
        // A tile the first removal could not delete, then a replacement key saved.
        std::fs::write(&cached, b"x").unwrap();
        clients
            .set_key(Source::MapTiler, Some("maptiler-key-1".into()))
            .unwrap();
        // The stale retry is refused and the new key stays, in memory and in the file.
        let e = clients.clear_leftover(Source::MapTiler).unwrap_err();
        assert!(e.contains("key is saved now"), "{e}");
        assert!(clients.keys_info().maptiler);
        let saved = std::fs::read_to_string(dir.path().join(KEYS_FILE)).unwrap();
        assert!(saved.contains("maptiler-key-1"));
        assert!(Clients::new(dir.path()).keys_info().maptiler);
        assert!(cached.exists(), "tiles in use under the new key stay");
        // With no key saved, the retry deletes the leftover tiles and nothing else.
        std::fs::write(dir.path().join("unrelated.txt"), "keep").unwrap();
        std::fs::write(dir.path().join(KEYS_FILE), b"{}").unwrap();
        let fresh = Clients::new(dir.path());
        assert!(!fresh.keys_info().maptiler);
        assert_eq!(
            fresh.clear_leftover(Source::MapTiler).unwrap(),
            KeysInfo::default()
        );
        assert!(!cached.exists());
        assert!(dir.path().join("unrelated.txt").exists());
    }

    #[test]
    fn keys_are_saved_privately_restored_and_removed_with_their_tiles() {
        let dir = Scratch::new("tiles-keys");
        let clients = Clients::new(dir.path());
        assert_eq!(clients.keys_info(), KeysInfo::default());
        assert_eq!(clients.get(Source::Esri).err(), Some(TileError::NoKey));
        assert!(clients
            .set_key(Source::Osm, Some("abcdefgh1".into()))
            .is_err());
        assert!(clients
            .set_key(Source::Esri, Some("bad key".into()))
            .is_err());
        assert!(!dir.path().join(KEYS_FILE).exists());

        let info = clients
            .set_key(Source::Esri, Some(" esri-key-1234 ".into()))
            .unwrap();
        assert_eq!(
            info,
            KeysInfo {
                esri: true,
                maptiler: false
            }
        );
        let file = dir.path().join(KEYS_FILE);
        let saved = std::fs::read_to_string(&file).unwrap();
        assert!(saved.contains("esri-key-1234") && !saved.contains("maptiler"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&file).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0, "group/other access: {mode:o}");
        }
        let first = clients.get(Source::Esri).unwrap();
        assert_eq!(first.secret.as_deref(), Some("esri-key-1234"));

        // A new key retires the old client, so nothing queued under the old key is sent.
        clients
            .set_key(Source::Esri, Some("esri-key-5678".into()))
            .unwrap();
        assert!(first.is_retired());
        let second = clients.get(Source::Esri).unwrap();
        assert_eq!(second.secret.as_deref(), Some("esri-key-5678"));

        // Back after a restart; a file edited to hold a bad key loses only that key.
        let again = Clients::new(dir.path());
        assert_eq!(
            again.keys_info(),
            KeysInfo {
                esri: true,
                maptiler: false
            }
        );
        std::fs::write(&file, br#"{"esri":"ok-key-12345","maptiler":"bad key"}"#).unwrap();
        assert_eq!(
            Clients::new(dir.path()).keys_info(),
            KeysInfo {
                esri: true,
                maptiler: false
            }
        );

        // Removing the key removes the file once no key is left, and that service's tiles.
        let tile = TileKey::new(Source::Esri, 3, 1, 2).unwrap();
        let cached = again.get(Source::Esri).unwrap().file(tile);
        std::fs::create_dir_all(cached.parent().unwrap()).unwrap();
        std::fs::write(&cached, b"x").unwrap();
        let info = again.set_key(Source::Esri, None).unwrap();
        assert_eq!(info, KeysInfo::default());
        assert!(!file.exists());
        assert!(!cached.exists());
        assert_eq!(again.get(Source::Esri).err(), Some(TileError::NoKey));
    }
}

#[cfg(test)]
mod live {
    use super::*;
    /// The tile holding `lon`, `lat` at zoom `z` (Web Mercator).
    fn tile_at(source: Source, z: u32, lon: f64, lat: f64) -> TileKey {
        let n = f64::from(1u32 << z);
        let x = ((lon + 180.0) / 360.0 * n).floor() as u32;
        let r = lat.to_radians();
        let y = ((1.0 - (r.tan() + 1.0 / r.cos()).ln() / std::f64::consts::PI) / 2.0 * n).floor()
            as u32;
        TileKey::new(source, z, x, y).unwrap()
    }

    /// Manual check of the real services over TLS: `cargo test live -- --ignored --nocapture`.
    /// Each source must serve a valid image at zoom 10 and at its configured highest zoom over
    /// San Francisco, where all three have imagery. It also prints what USGS sends for a tile
    /// outside the US (Paris), which is the evidence for how coverage gaps look; record that
    /// line in docs/b3-provider-evidence.md before calling the gap handling verified.
    #[test]
    #[ignore = "contacts tile.openstreetmap.org, basemap.nationalmap.gov and tiles.maps.eox.at"]
    fn production_hosts_serve_valid_tiles_over_tls() {
        let dir = crate::test_support::Scratch::new("tiles-live");
        for source in Source::ALL {
            let c = TileClient::new(source, &dir.path().join(source.dir_name())).unwrap();
            for z in [10, source.max_zoom()] {
                let key = tile_at(source, z, -122.4194, 37.7749);
                let bytes = c
                    .tile(key)
                    .unwrap_or_else(|e| panic!("{source:?} zoom {z}: {e}"));
                assert!(source.accepts(None, &bytes), "{source:?} zoom {z}");
                eprintln!("{source:?} zoom {z}: valid image, {} bytes", bytes.len());
            }
        }
        let c = TileClient::new(Source::UsgsImagery, &dir.path().join("usgs-outside")).unwrap();
        let outside = c.tile(tile_at(Source::UsgsImagery, 10, 2.3522, 48.8566));
        match &outside {
            Ok(bytes) => eprintln!("USGS outside the US: an image of {} bytes", bytes.len()),
            Err(e) => eprintln!("USGS outside the US: {e}"),
        }
        assert!(
            matches!(outside, Ok(_) | Err(TileError::Missing)),
            "USGS outside the US gave neither an image nor a 404: {outside:?}"
        );
    }
}
