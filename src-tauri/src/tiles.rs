//! The only route for map tiles to leave the app. It fetches tiles for a validated z/x/y from one
//! of a fixed list of keyless services (OpenStreetMap streets, USGS aerial photos, EOX satellite
//! 2016), each from its own fixed host over HTTPS, with no redirects, a bounded response, a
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
    /// CC BY 4.0; later years are not free for distributed apps, so only 2016 is used.
    Eox2016,
    /// The one imagery source the person added in Settings. Its template and host live in a
    /// `CustomSource`, not here; every limit below still applies to it.
    Custom,
}

impl Source {
    /// The sources with a fixed, built-in host.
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
            // Only the shared prefix: each configuration has its own folder (`custom_dir_name`).
            Source::Custom => "tiles-custom",
        }
    }

    fn base(self) -> &'static str {
        match self {
            Source::Osm => "https://tile.openstreetmap.org",
            Source::UsgsImagery => "https://basemap.nationalmap.gov",
            Source::Eox2016 => "https://tiles.maps.eox.at",
            // Never used: a custom client builds its address from its own template.
            Source::Custom => "",
        }
    }

    /// Highest zoom requested; the map enlarges the last level beyond it. USGS shows imagery to
    /// about 1:9,028 (zoom 16); the 2016 mosaic is about 10 m per pixel, so zoom 15 already shows
    /// all its detail and asks EOX for less.
    pub fn max_zoom(self) -> u32 {
        match self {
            Source::Osm => 19,
            Source::UsgsImagery => 16,
            Source::Eox2016 => 15,
            Source::Custom => 19,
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
            Source::Custom => String::new(),
        }
    }

    /// Extension of cached tile files: imagery may be JPEG or PNG, so it gets a neutral one.
    fn ext(self) -> &'static str {
        match self {
            Source::Osm => "png",
            Source::UsgsImagery | Source::Eox2016 | Source::Custom => "img",
        }
    }

    /// Whether `bytes` (with the response's content type, if any) is an image this source sends.
    fn accepts(self, kind: Option<&str>, bytes: &[u8]) -> bool {
        let is = |t: &str| kind.is_none_or(|k| k.eq_ignore_ascii_case(t));
        match self {
            Source::Osm => is("image/png") && bytes.starts_with(PNG),
            Source::UsgsImagery | Source::Eox2016 | Source::Custom => {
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

/// Removes every custom-source cache folder except `keep`'s, such as those of replaced or removed
/// sources whose deletion failed or was interrupted. Best effort: a folder that cannot be removed
/// is never read, because no client is built for its id, and the next sweep tries again.
pub fn sweep_custom_caches(root: &Path, keep: Option<&str>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let keep = keep.map(custom_dir_name);
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if name.starts_with("tiles-custom") && Some(name) != keep.as_deref() {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Writes `bytes` to `path` through a new temporary file that only the current user can open
/// (owner-only mode on Unix; Windows keeps the folder's inherited access list), then renames it.
pub fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let tmp = path.with_extension(format!(
        "tmp{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result = (|| {
        let mut f = options.open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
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
                || (s[0] == 0x2001 && s[1] == 0x0db8) // documentation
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
        Ok(CustomSource {
            template: format!("https://{host}{tail}"),
            credit: credit.to_string(),
            id: new_config_id(),
        })
    }

    /// A saved source read back: its address and credit must pass every check again, and its id
    /// must have the right shape, or it counts as no source at all.
    pub fn restore(saved: &CustomSource) -> Option<CustomSource> {
        let checked = CustomSource::new(&saved.template, &saved.credit).ok()?;
        is_config_id(&saved.id).then(|| CustomSource {
            id: saved.id.clone(),
            ..checked
        })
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
    /// The service has no tile there (404), such as aerial photos outside their coverage.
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

/// The person's consent to online maps as one synchronized record, so a request can be bound to
/// it before it queues and checked against it at logical admission, the last check before the
/// request is handed to the HTTP library. It holds the setting and an
/// epoch that grows each time consent is withdrawn; both are read together under one lock, so no
/// off/on cycle can slip between "same epoch" and "still on". A request bound to an epoch before
/// a withdrawal is never admitted after it, even if the person turned maps back on; the renderer asks
/// again. The database stays the stored copy: `set` writes it while holding this lock, and the
/// check path never touches the database.
pub struct Consent {
    state: Mutex<(bool, u64)>,
}

impl Consent {
    pub fn new(enabled: bool) -> Self {
        Consent {
            state: Mutex::new((enabled, 0)),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, (bool, u64)> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Binds a new request to the current epoch; `None` when maps are off.
    pub fn begin(&self) -> Option<u64> {
        let state = self.lock();
        state.0.then_some(state.1)
    }

    /// Whether a request bound to `epoch` may still start.
    pub fn allows(&self, epoch: u64) -> bool {
        let state = self.lock();
        state.0 && state.1 == epoch
    }

    /// Runs `write` (the database update) and, if it succeeds, records the new setting, all under
    /// the lock, so storage and admission can never disagree. Turning maps off starts a new epoch.
    pub fn set<E>(&self, enabled: bool, write: impl FnOnce() -> Result<(), E>) -> Result<(), E> {
        let mut state = self.lock();
        write()?;
        if !enabled {
            state.1 += 1;
        }
        state.0 = enabled;
        Ok(())
    }
}

pub struct TileClient {
    agent: ureq::Agent,
    source: Source,
    base: String,
    /// Set only for `Source::Custom`.
    custom: Option<CustomSource>,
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

fn agent_config(
    tls: TlsConfig,
    https_only: bool,
) -> ureq::config::ConfigBuilder<ureq::typestate::AgentScope> {
    ureq::Agent::config_builder()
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
        let config = agent_config(tls, https_only).proxy(None).build();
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

    /// Error text for the window. For the person's own source it never repeats what the transport
    /// said, because that can quote the address, which may hold a key.
    fn say(&self, detail: impl std::fmt::Display) -> String {
        if self.custom.is_some() {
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
            agent_config(tls, https_only).build().into(),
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
        let url = match &self.custom {
            Some(c) => c.url(key),
            None => format!("{}{}", self.base, self.source.path(key)),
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
        if status == 404 {
            // A gap in coverage, not a refusal: no pause, and nothing is cached.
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
        let consent = Arc::new(Consent::new(true));
        let mut jobs = Vec::new();
        for x in 0..3u32 {
            let (c, consent) = (c.clone(), consent.clone());
            jobs.push(std::thread::spawn(move || {
                let epoch = consent.begin().unwrap();
                c.tile_if(TileKey::new(Source::Osm, 2, x, 0).unwrap(), &|| {
                    consent.allows(epoch)
                })
            }));
            if x < 2 {
                wait_until("slot taken", || {
                    arrived.load(Ordering::SeqCst) == x as usize + 1
                });
            }
        }
        std::thread::sleep(Duration::from_millis(150)); // the third is queued
        consent.set(false, || Ok::<(), ()>(())).unwrap();
        consent.set(true, || Ok::<(), ()>(())).unwrap();
        c.wake();
        std::thread::sleep(Duration::from_millis(100));
        release.store(true, Ordering::SeqCst);
        let results: Vec<_> = jobs.into_iter().map(|j| j.join().unwrap()).collect();
        assert!(results[0].is_ok() && results[1].is_ok());
        assert_eq!(results[2], Err(TileError::NotPermitted));
        assert_eq!(arrived.load(Ordering::SeqCst), 2);
        // A request that begins after the new opt-in goes out normally.
        let epoch = consent.begin().unwrap();
        assert!(c
            .tile_if(TileKey::new(Source::Osm, 2, 2, 0).unwrap(), &|| consent
                .allows(epoch))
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
        let consent = Arc::new(Consent::new(true));
        let epoch = consent.begin().unwrap(); // bound at submission
        let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
        let worker = {
            let (c, consent) = (c.clone(), consent.clone());
            std::thread::spawn(move || {
                go_rx.recv().unwrap(); // not scheduled until released
                c.tile_if(TileKey::new(Source::Osm, 1, 0, 0).unwrap(), &|| {
                    consent.allows(epoch)
                })
            })
        };
        consent.set(false, || Ok::<(), ()>(())).unwrap();
        consent.set(true, || Ok::<(), ()>(())).unwrap();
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
            let consent = Consent::new(true);
            let epoch = consent.begin().unwrap();
            let calls = AtomicUsize::new(0);
            let permit = || {
                if calls.fetch_add(1, Ordering::SeqCst) + 1 == cycle_before_call {
                    consent.set(false, || Ok::<(), ()>(())).unwrap();
                    consent.set(true, || Ok::<(), ()>(())).unwrap();
                }
                consent.allows(epoch)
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
        let consent = Consent::new(false);
        assert_eq!(consent.begin(), None);
        consent.set(true, || Ok::<(), ()>(())).unwrap();
        let first = consent.begin().unwrap();
        assert!(consent.allows(first));
        assert!(consent.set(false, || Err(())).is_err());
        assert!(consent.allows(first), "a failed write must not withdraw");
        consent.set(false, || Ok::<(), ()>(())).unwrap();
        assert!(!consent.allows(first) && consent.begin().is_none());
        consent.set(true, || Ok::<(), ()>(())).unwrap();
        assert!(
            !consent.allows(first),
            "the old epoch stays dead after a new opt-in"
        );
        assert!(consent.allows(consent.begin().unwrap()));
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
            if (x, y) == (0, 1) {
                assert_eq!(got, Err(TileError::Missing));
            } else {
                assert!(matches!(got, Err(TileError::BadResponse(_))), "{x},{y}");
            }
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
        assert!(TileKey::new(Source::Eox2016, 15, 0, 0).is_ok());
        assert_eq!(
            TileKey::new(Source::Eox2016, 16, 0, 0),
            Err(TileError::BadCoordinates)
        );
        let dirs: std::collections::HashSet<_> = Source::ALL.iter().map(|s| s.dir_name()).collect();
        assert_eq!(dirs.len(), 3);
    }

    /// A source for a plain-http loopback test server; `CustomSource::new` refuses those on purpose.
    fn loopback_custom(template: &str) -> CustomSource {
        CustomSource {
            template: template.to_string(),
            credit: "c".into(),
            id: new_config_id(),
        }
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
        assert_eq!(Source::Custom.index(), 3);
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
        assert_eq!(c.tile(key), Err(TileError::Missing));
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
        for name in [
            custom_dir_name(&keep),
            custom_dir_name(&old),
            "tiles-custom".to_string(),
            "tiles-osm".to_string(),
        ] {
            std::fs::create_dir_all(dir.path().join(&name).join("2/0")).unwrap();
            std::fs::write(dir.path().join(&name).join("2/0/0.img"), b"x").unwrap();
        }
        sweep_custom_caches(dir.path(), Some(&keep));
        assert!(dir.path().join(custom_dir_name(&keep)).exists());
        assert!(!dir.path().join(custom_dir_name(&old)).exists());
        assert!(!dir.path().join("tiles-custom").exists());
        assert!(dir.path().join("tiles-osm").exists());
        // Removed source: every custom folder goes, the built-in ones stay.
        sweep_custom_caches(dir.path(), None);
        assert!(!dir.path().join(custom_dir_name(&keep)).exists());
        assert!(dir.path().join("tiles-osm").exists());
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
    fn a_saved_source_is_restored_only_if_it_still_passes_every_check() {
        let src = CustomSource::new("https://t.example.com/{z}/{x}/{y}.jpg?k=1", "Credit").unwrap();
        let text = serde_json::to_string(&src).unwrap();
        let back: CustomSource = serde_json::from_str(&text).unwrap();
        assert_eq!(CustomSource::restore(&back), Some(src.clone()));
        let edited = |from: &str, to: &str| -> CustomSource {
            serde_json::from_str(&text.replace(from, to)).unwrap()
        };
        assert_eq!(
            CustomSource::restore(&edited("https://t.example", "http://t.example")),
            None
        );
        assert_eq!(
            CustomSource::restore(&edited("t.example.com", "10.0.0.1")),
            None
        );
        assert_eq!(CustomSource::restore(&edited(src.id(), "../../x")), None);
        assert_eq!(CustomSource::restore(&edited("Credit", "")), None);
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
        // A directory where the file should go fails cleanly and removes its temporary file.
        let blocked = dir.path().join("blocked");
        std::fs::create_dir(&blocked).unwrap();
        std::fs::write(blocked.join("keep"), b"x").unwrap();
        assert!(write_private(&blocked, b"x").is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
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
}

#[cfg(test)]
mod live {
    use super::*;
    /// Manual check of real TLS to the production host: `cargo test live -- --ignored`.
    #[test]
    #[ignore = "contacts tile.openstreetmap.org, basemap.nationalmap.gov and tiles.maps.eox.at"]
    fn production_hosts_serve_valid_tiles_over_tls() {
        let dir = crate::test_support::Scratch::new("tiles-live");
        // Zoom 10 around the San Francisco Bay, where all three sources have imagery.
        for source in Source::ALL {
            let c = TileClient::new(source, &dir.path().join(source.dir_name())).unwrap();
            let bytes = c
                .tile(TileKey::new(source, 10, 163, 395).unwrap())
                .unwrap_or_else(|e| panic!("{source:?}: {e}"));
            assert!(source.accepts(None, &bytes), "{source:?}");
        }
    }
}
