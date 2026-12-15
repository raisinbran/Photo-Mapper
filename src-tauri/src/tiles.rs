//! The only route for map tiles to leave the app. It fetches tiles for a validated z/x/y from one
//! of a fixed list of keyless services (OpenStreetMap streets, USGS aerial photos, EOX satellite
//! 2016), each from its own fixed host over HTTPS, with no redirects, a bounded response, a
//! conservative two requests at once per service, a pause after a service refuses us, and a disk
//! cache per service that honours `Cache-Control` and revalidates stale tiles with
//! `ETag`/`Last-Modified`. Callers pass a source name and numbers only; no URL, path or
//! photo-derived value can reach a request. See docs/b3-provider-evidence.md.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// Highest zoom any source serves; each source has its own, no higher.
pub const MAX_ZOOM: u32 = 19;
/// Largest tile accepted from the network or from the cache.
const MAX_TILE_BYTES: u64 = 512 * 1024;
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
const JPEG: &[u8] = b"\xff\xd8\xff";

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
}

impl Source {
    pub const ALL: [Source; 3] = [Source::Osm, Source::UsgsImagery, Source::Eox2016];

    /// The name the window uses; anything else is refused.
    pub fn parse(name: &str) -> Option<Source> {
        match name {
            "osm" => Some(Source::Osm),
            "usgs" => Some(Source::UsgsImagery),
            "eox2016" => Some(Source::Eox2016),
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
        }
    }

    fn base(self) -> &'static str {
        match self {
            Source::Osm => "https://tile.openstreetmap.org",
            Source::UsgsImagery => "https://basemap.nationalmap.gov",
            Source::Eox2016 => "https://tiles.maps.eox.at",
        }
    }

    /// Highest zoom requested; the map enlarges the last level beyond it. USGS shows imagery to
    /// about 1:9,028 (zoom 16, per its service description). EOX's FAQ gives zoom 0 to 14 for its
    /// Web Mercator mosaic, about 10 m per pixel, which zoom 14 already shows in full.
    pub fn max_zoom(self) -> u32 {
        match self {
            Source::Osm => 19,
            Source::UsgsImagery => 16,
            Source::Eox2016 => 14,
        }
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
        }
    }

    /// Whether the service covers only part of the world, so a 404 can mean "no imagery here".
    /// USGS aerial photos cover the US only. OpenStreetMap and the EOX 2016 mosaic cover the whole
    /// map grid at every zoom we ask for, so a 404 from them means the address or the service is
    /// wrong, and it is reported as a failure rather than hidden as a gap.
    fn has_gaps(self) -> bool {
        matches!(self, Source::UsgsImagery)
    }

    /// Extension of cached tile files: imagery may be JPEG or PNG, so it gets a neutral one.
    fn ext(self) -> &'static str {
        match self {
            Source::Osm => "png",
            Source::UsgsImagery | Source::Eox2016 => "img",
        }
    }

    /// Whether `bytes` (with the response's content type, if any) is an image this source sends.
    fn accepts(self, kind: Option<&str>, bytes: &[u8]) -> bool {
        let is = |t: &str| kind.is_none_or(|k| k.eq_ignore_ascii_case(t));
        match self {
            Source::Osm => is("image/png") && bytes.starts_with(PNG),
            Source::UsgsImagery | Source::Eox2016 => {
                (is("image/png") && bytes.starts_with(PNG))
                    || (is("image/jpeg") && bytes.starts_with(JPEG))
            }
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum TileError {
    /// z, x or y is outside the world grid for that zoom.
    BadCoordinates,
    /// The server answered something other than a small image, or redirected.
    BadResponse(String),
    /// A service with partial coverage (USGS aerial photos) has no tile there (404). Only such a
    /// service reports this; a 404 from a worldwide one is a `BadResponse`.
    Missing,
    Network(String),
    Cache(String),
    /// Online maps are off, or were switched off before the request left the app.
    NotPermitted,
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
    cache: PathBuf,
    gate: Gate,
    writes: Mutex<u32>,
    /// Bumped, under the lock, whenever the cache is cleared. A download that began in an earlier
    /// generation must not put its tile back.
    generation: Mutex<u64>,
    cooldown: Duration,
    paused_until: Mutex<Option<Instant>>,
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

    fn build(
        source: Source,
        base: &str,
        cache: &Path,
        https_only: bool,
        tls: TlsConfig,
        cooldown: Duration,
    ) -> Result<Self, TileError> {
        std::fs::create_dir_all(cache).map_err(|e| TileError::Cache(e.to_string()))?;
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .user_agent(concat!(
                "PhotoMapper/",
                env!("CARGO_PKG_VERSION"),
                " (desktop app; +https://github.com/raisinbran/Photo-Mapper)"
            ))
            .tls_config(tls)
            .max_redirects(0)
            .https_only(https_only)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(10)))
            .build()
            .into();
        Ok(TileClient {
            agent,
            source,
            base: base.to_string(),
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

    fn write_meta(&self, key: TileKey, meta: &Meta) -> Result<(), TileError> {
        std::fs::write(self.meta_file(key), meta.encode())
            .map_err(|e| TileError::Cache(e.to_string()))
    }

    fn store(&self, key: TileKey, bytes: &[u8], meta: &Meta, born: u64) -> Result<(), TileError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        // Held until the write is done, so a clear cannot slip between the check and the rename.
        let generation = self.generation.lock().unwrap_or_else(|e| e.into_inner());
        if *generation != born {
            return Ok(());
        }
        let file = self.file(key);
        let io = |e: std::io::Error| TileError::Cache(e.to_string());
        std::fs::create_dir_all(file.parent().unwrap_or(&self.cache)).map_err(io)?;
        // A name no other thread or process shares, so two fetches of one tile cannot interleave.
        let tmp = file.with_extension(format!(
            "{}-{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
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
        let url = format!("{}{}", self.base, self.source.path(key));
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
        let mut resp = req.call().map_err(|e| TileError::Network(e.to_string()))?;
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
        if status == 404 && self.source.has_gaps() {
            // Possibly a gap in coverage, possibly a fault: no pause, nothing cached. The window
            // reports it as "no imagery sent", never as proof the place is outside coverage.
            return Err(TileError::Missing);
        }
        if status != 200 {
            // Refusals and server trouble stop us asking again for a while; other codes do not.
            if matches!(status, 403 | 429 | 500..=599) {
                self.pause();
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
            .map_err(|e| TileError::BadResponse(e.to_string()))?;
        if !self.source.accepts(Some(&kind), &bytes) {
            return Err(TileError::BadResponse("not an image this map sends".into()));
        }
        if lifetime.is_some() {
            self.store(key, &bytes, &meta, born)?;
        }
        Ok(bytes)
    }
}

/// Builds the client for a source, given its cache folder.
type MakeClient = Box<dyn Fn(Source, &Path) -> Result<TileClient, TileError> + Send + Sync>;

/// The app's one client per online map, each made on first use. Clearing goes through here too,
/// so no client can come into being part-way through a clear and save a tile the clear removed.
pub struct Clients {
    root: PathBuf,
    slots: Mutex<[Option<Arc<TileClient>>; 3]>,
    make: MakeClient,
}

impl Clients {
    /// Production clients, caching under `root/<source folder>`.
    pub fn new(root: &Path) -> Self {
        Self::with(root, Box::new(TileClient::new))
    }

    fn with(root: &Path, make: MakeClient) -> Self {
        Clients {
            root: root.to_path_buf(),
            slots: Mutex::new([None, None, None]),
            make,
        }
    }

    fn slots(&self) -> std::sync::MutexGuard<'_, [Option<Arc<TileClient>>; 3]> {
        self.slots.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn fill(
        &self,
        slots: &mut [Option<Arc<TileClient>>; 3],
        source: Source,
    ) -> Result<Arc<TileClient>, TileError> {
        let slot = &mut slots[source.index()];
        if let Some(c) = slot {
            return Ok(c.clone());
        }
        let c = Arc::new((self.make)(source, &self.root.join(source.dir_name()))?);
        *slot = Some(c.clone());
        Ok(c)
    }

    /// The client for `source`, made now if this is its first use.
    pub fn get(&self, source: Source) -> Result<Arc<TileClient>, TileError> {
        self.fill(&mut self.slots(), source)
    }

    /// After consent is withdrawn: waiting requests on every client ask again now.
    pub fn wake_all(&self) {
        for client in self.slots().iter().flatten() {
            client.wake();
        }
    }

    /// Deletes every service's cached tiles. Every service's client is made first, under the slot
    /// lock, and each folder is then cleared through its client, which ends that client's
    /// generation. A download that began before its folder was cleared, including the first
    /// request to a service made while this runs, does not save its tile. Requests that begin
    /// after the clear are new use and save as usual, so an open online map fills the cache again.
    pub fn clear_all(&self) -> Result<Cleared, TileError> {
        self.clear_all_with(|| {})
    }

    /// `clear_all`, with `between` run after the clients are fixed and before any folder is
    /// cleared: the moment the earlier design missed.
    fn clear_all_with(&self, between: impl FnOnce()) -> Result<Cleared, TileError> {
        let clients = {
            let mut slots = self.slots();
            let mut out = Vec::with_capacity(Source::ALL.len());
            for source in Source::ALL {
                out.push(self.fill(&mut slots, source)?);
            }
            out
        };
        between();
        let mut total = Cleared::default();
        for client in clients {
            let cleared = client.clear()?;
            total.files += cleared.files;
            total.bytes += cleared.bytes;
        }
        Ok(total)
    }
}

/// What `clear_cache` removed.
#[derive(Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cleared {
    pub files: u32,
    pub bytes: u64,
}

fn is_zoom_dir(name: &str) -> bool {
    name.parse::<u32>().is_ok_and(|z| z <= MAX_ZOOM) && !name.starts_with('+')
}

fn is_tile_file(name: &str) -> bool {
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return false;
    };
    // Tiles `<y>.png` or `<y>.img`, their `<y>.exp` metadata, and interrupted writes
    // `<y>.<pid>-<n>.tmp`.
    (matches!(ext, "png" | "img" | "exp")
        && stem.bytes().all(|b| b.is_ascii_digit())
        && !stem.is_empty())
        || (ext == "tmp" && stem.contains('.'))
}

/// Deletes cached tiles under `root` and nothing else: only `<zoom>/<x>/<y>.png|.img|.exp|.tmp` files
/// in numerically named folders, then any of those folders left empty. A missing folder is fine.
pub fn clear_cache(root: &Path) -> Result<Cleared, TileError> {
    let io = |e: std::io::Error| TileError::Cache(e.to_string());
    let mut out = Cleared::default();
    let Ok(zooms) = std::fs::read_dir(root) else {
        return Ok(out);
    };
    for z in zooms.flatten() {
        let (zp, zn) = (z.path(), z.file_name().to_string_lossy().into_owned());
        if !is_zoom_dir(&zn) || !z.file_type().map_err(io)?.is_dir() {
            continue;
        }
        for x in std::fs::read_dir(&zp).map_err(io)?.flatten() {
            let (xp, xn) = (x.path(), x.file_name().to_string_lossy().into_owned());
            if xn.parse::<u32>().is_err() || !x.file_type().map_err(io)?.is_dir() {
                continue;
            }
            for f in std::fs::read_dir(&xp).map_err(io)?.flatten() {
                let name = f.file_name().to_string_lossy().into_owned();
                let meta = f.metadata().map_err(io)?;
                if meta.is_file() && is_tile_file(&name) && std::fs::remove_file(f.path()).is_ok() {
                    if name.ends_with(".png") || name.ends_with(".img") {
                        out.files += 1;
                    }
                    out.bytes += meta.len();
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
        assert_eq!(dirs.len(), 3);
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
                bytes: 40 + 4 + 4 + 10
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
            Box::new(move |source, cache| {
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
        assert_eq!(cleared.files, 3);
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
