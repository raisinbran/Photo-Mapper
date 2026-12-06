//! The only route for map tiles to leave the app. It fetches OpenStreetMap standard tiles for a
//! validated z/x/y, from one fixed host over HTTPS, with no redirects, a bounded response, at most
//! two requests at once, and a disk cache that honours `Cache-Control`. Callers pass numbers only;
//! no URL, path or photo-derived value can reach a request. See docs/b3-provider-evidence.md.

#![allow(dead_code)] // Reached from a command in the next B3 slice; this one lands the boundary and its tests.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Highest zoom the OSM standard layer serves.
pub const MAX_ZOOM: u32 = 19;
/// Largest tile accepted from the network or from the cache.
const MAX_TILE_BYTES: u64 = 512 * 1024;
/// OSM allows at most two simultaneous connections.
const MAX_PARALLEL: usize = 2;
/// Cache lifetime when the response gives none: the policy minimum.
const DEFAULT_TTL: u64 = 7 * 24 * 3600;
/// Never trust a lifetime beyond this.
const MAX_TTL: u64 = 30 * 24 * 3600;
/// Disk cache budget; the oldest tiles go first.
const CACHE_BUDGET: u64 = 256 * 1024 * 1024;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
const PRODUCTION_BASE: &str = "https://tile.openstreetmap.org";

#[derive(Debug, PartialEq)]
pub enum TileError {
    /// z, x or y is outside the world grid for that zoom.
    BadCoordinates,
    /// The server answered something other than a small PNG, or redirected.
    BadResponse(String),
    Network(String),
    Cache(String),
}

impl std::fmt::Display for TileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TileError::BadCoordinates => f.write_str("tile coordinates are out of range"),
            TileError::BadResponse(e) => write!(f, "the map service sent an unusable tile: {e}"),
            TileError::Network(e) => write!(f, "the map service could not be reached: {e}"),
            TileError::Cache(e) => write!(f, "tile cache error: {e}"),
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
    pub fn new(z: u32, x: u32, y: u32) -> Result<Self, TileError> {
        if z > MAX_ZOOM || x >= 1 << z || y >= 1 << z {
            return Err(TileError::BadCoordinates);
        }
        Ok(TileKey { z: z as u8, x, y })
    }

    fn path(&self) -> String {
        format!("{}/{}/{}.png", self.z, self.x, self.y)
    }
}

struct Gate {
    busy: Mutex<usize>,
    free: Condvar,
}

pub struct TileClient {
    agent: ureq::Agent,
    base: String,
    cache: PathBuf,
    gate: Gate,
    writes: Mutex<u32>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Seconds a response may be reused: its `max-age`, else the policy default, never below the
/// default's floor of one hour or above the cap. `no-store` and `no-cache` keep it at the floor.
fn ttl(cache_control: Option<&str>) -> u64 {
    let Some(cc) = cache_control else {
        return DEFAULT_TTL;
    };
    let mut max_age = None;
    for part in cc.split(',').map(|p| p.trim().to_ascii_lowercase()) {
        if part == "no-store" || part == "no-cache" {
            return 3600;
        }
        if let Some(v) = part.strip_prefix("max-age=") {
            max_age = v.trim_matches('"').parse::<u64>().ok();
        }
    }
    max_age.unwrap_or(DEFAULT_TTL).clamp(3600, MAX_TTL)
}

impl TileClient {
    /// The production client. `cache` is a folder the app owns; it is created if missing.
    pub fn new(cache: &Path) -> Result<Self, TileError> {
        Self::build(PRODUCTION_BASE, cache, true)
    }

    fn build(base: &str, cache: &Path, https_only: bool) -> Result<Self, TileError> {
        std::fs::create_dir_all(cache).map_err(|e| TileError::Cache(e.to_string()))?;
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .user_agent(concat!(
                "PhotoMapper/",
                env!("CARGO_PKG_VERSION"),
                " (desktop app; +https://github.com/raisinbran/Photo-Mapper)"
            ))
            .max_redirects(0)
            .https_only(https_only)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(10)))
            .build()
            .into();
        Ok(TileClient {
            agent,
            base: base.to_string(),
            cache: cache.to_path_buf(),
            gate: Gate {
                busy: Mutex::new(0),
                free: Condvar::new(),
            },
            writes: Mutex::new(0),
        })
    }

    fn file(&self, key: TileKey) -> PathBuf {
        self.cache.join(key.path())
    }

    /// A fresh cached tile, if any. A stale, oversize or non-PNG file is ignored.
    fn cached(&self, key: TileKey) -> Option<Vec<u8>> {
        let file = self.file(key);
        let meta = std::fs::metadata(&file).ok()?;
        let expires: u64 = std::fs::read_to_string(file.with_extension("exp"))
            .ok()?
            .trim()
            .parse()
            .ok()?;
        if meta.len() > MAX_TILE_BYTES || expires <= now() {
            return None;
        }
        let bytes = std::fs::read(&file).ok()?;
        bytes.starts_with(PNG).then_some(bytes)
    }

    fn store(&self, key: TileKey, bytes: &[u8], lifetime: u64) -> Result<(), TileError> {
        let file = self.file(key);
        let io = |e: std::io::Error| TileError::Cache(e.to_string());
        std::fs::create_dir_all(file.parent().unwrap_or(&self.cache)).map_err(io)?;
        let tmp = file.with_extension("tmp");
        let mut f = std::fs::File::create(&tmp).map_err(io)?;
        f.write_all(bytes).map_err(io)?;
        std::fs::rename(&tmp, &file).map_err(io)?;
        std::fs::write(file.with_extension("exp"), (now() + lifetime).to_string()).map_err(io)?;
        let mut writes = self.writes.lock().unwrap_or_else(|e| e.into_inner());
        *writes += 1;
        if *writes % 64 == 0 {
            prune(&self.cache, CACHE_BUDGET);
        }
        Ok(())
    }

    fn acquire(&self) {
        let mut busy = self.gate.busy.lock().unwrap_or_else(|e| e.into_inner());
        while *busy >= MAX_PARALLEL {
            busy = self.gate.free.wait(busy).unwrap_or_else(|e| e.into_inner());
        }
        *busy += 1;
    }

    fn release(&self) {
        *self.gate.busy.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
        self.gate.free.notify_one();
    }

    /// PNG bytes for one tile: from the cache while fresh, otherwise from the network.
    pub fn tile(&self, key: TileKey) -> Result<Vec<u8>, TileError> {
        if let Some(bytes) = self.cached(key) {
            return Ok(bytes);
        }
        self.acquire();
        let result = self.download(key);
        self.release();
        result
    }

    fn download(&self, key: TileKey) -> Result<Vec<u8>, TileError> {
        let url = format!("{}/{}", self.base, key.path());
        let mut resp = self
            .agent
            .get(&url)
            .call()
            .map_err(|e| TileError::Network(e.to_string()))?;
        let status = resp.status().as_u16();
        if status != 200 {
            return Err(TileError::BadResponse(format!("status {status}")));
        }
        let kind = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if !kind.eq_ignore_ascii_case("image/png") {
            return Err(TileError::BadResponse("not a PNG".into()));
        }
        let lifetime = ttl(resp
            .headers()
            .get("cache-control")
            .and_then(|v| v.to_str().ok()));
        let bytes = resp
            .body_mut()
            .with_config()
            .limit(MAX_TILE_BYTES)
            .read_to_vec()
            .map_err(|e| TileError::BadResponse(e.to_string()))?;
        if !bytes.starts_with(PNG) {
            return Err(TileError::BadResponse("not a PNG".into()));
        }
        self.store(key, &bytes, lifetime)?;
        Ok(bytes)
    }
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
                Ok(m) if path.extension().is_some_and(|e| e == "png") => {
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
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    fn png(extra: usize) -> Vec<u8> {
        let mut v = PNG.to_vec();
        v.extend(std::iter::repeat_n(0u8, extra));
        v
    }

    /// A loopback server answering every request with `reply(path)`; returns (base, hits, agent log).
    fn serve(
        reply: impl Fn(&str) -> Vec<u8> + Send + 'static,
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
                loop {
                    let mut header = String::new();
                    reader.read_line(&mut header).unwrap();
                    if header.trim().is_empty() {
                        break;
                    }
                    if header.to_ascii_lowercase().starts_with("user-agent:") {
                        a.lock().unwrap().push(header.trim().to_string());
                    }
                }
                h.fetch_add(1, Ordering::SeqCst);
                let mut s = stream;
                s.write_all(&reply(&path)).unwrap();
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
        TileClient::build(base, &dir.path().join("tiles"), false).unwrap()
    }

    #[test]
    fn coordinates_are_validated_against_the_world_grid() {
        assert!(TileKey::new(0, 0, 0).is_ok());
        assert!(TileKey::new(19, (1 << 19) - 1, 0).is_ok());
        assert_eq!(TileKey::new(20, 0, 0), Err(TileError::BadCoordinates));
        assert_eq!(TileKey::new(0, 1, 0), Err(TileError::BadCoordinates));
        assert_eq!(TileKey::new(3, 0, 8), Err(TileError::BadCoordinates));
        assert_eq!(TileKey::new(u32::MAX, 0, 0), Err(TileError::BadCoordinates));
    }

    #[test]
    fn lifetime_follows_cache_control_within_bounds() {
        assert_eq!(ttl(None), DEFAULT_TTL);
        assert_eq!(ttl(Some("public, max-age=86400")), 86400);
        assert_eq!(ttl(Some("max-age=1")), 3600);
        assert_eq!(ttl(Some("max-age=99999999999")), MAX_TTL);
        assert_eq!(ttl(Some("no-cache")), 3600);
        assert_eq!(ttl(Some("max-age=junk")), DEFAULT_TTL);
    }

    #[test]
    fn fetches_once_then_serves_from_cache_with_an_identifying_agent() {
        let dir = Scratch::new("tiles-ok");
        let body = png(10);
        let b = body.clone();
        let (base, hits, agents) = serve(move |path| {
            assert_eq!(path, "/4/5/6.png");
            response(
                "200 OK",
                "Content-Type: image/png\r\nCache-Control: max-age=3600\r\n",
                &b,
            )
        });
        let c = client(&base, &dir);
        let key = TileKey::new(4, 5, 6).unwrap();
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
        let (base, hits, _) = serve(|_| response("200 OK", "Content-Type: image/png\r\n", &png(4)));
        let c = client(&base, &dir);
        let key = TileKey::new(1, 0, 1).unwrap();
        c.tile(key).unwrap();
        std::fs::write(c.file(key).with_extension("exp"), "1").unwrap();
        c.tile(key).unwrap();
        assert_eq!(hits.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn redirects_errors_wrong_types_and_oversize_bodies_are_refused_and_not_cached() {
        let dir = Scratch::new("tiles-bad");
        let big = png(MAX_TILE_BYTES as usize + 1);
        let (base, _, _) = serve(move |path| match path {
            "/1/0/0.png" => response("302 Found", "Location: http://127.0.0.1:1/x.png\r\n", b""),
            "/1/0/1.png" => response("404 Not Found", "", b"no"),
            "/1/1/0.png" => response("200 OK", "Content-Type: text/html\r\n", &png(4)),
            "/1/1/1.png" => response("200 OK", "Content-Type: image/png\r\n", &big),
            _ => response("200 OK", "Content-Type: image/png\r\n", b"not a png at all"),
        });
        let c = client(&base, &dir);
        for (x, y) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            let key = TileKey::new(1, x, y).unwrap();
            assert!(
                matches!(c.tile(key), Err(TileError::BadResponse(_))),
                "{x},{y}"
            );
            assert!(!c.file(key).exists());
        }
        let key = TileKey::new(2, 0, 0).unwrap();
        assert!(matches!(c.tile(key), Err(TileError::BadResponse(_))));
    }

    #[test]
    fn production_refuses_plain_http() {
        let dir = Scratch::new("tiles-https");
        let c = TileClient::build("http://127.0.0.1:9", &dir.path().join("t"), true).unwrap();
        assert!(matches!(
            c.tile(TileKey::new(0, 0, 0).unwrap()),
            Err(TileError::Network(_))
        ));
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
    #[ignore = "contacts tile.openstreetmap.org"]
    fn production_host_serves_a_valid_tile_over_tls() {
        let dir = crate::test_support::Scratch::new("tiles-live");
        let c = TileClient::new(&dir.path().join("t")).unwrap();
        let bytes = c.tile(TileKey::new(0, 0, 0).unwrap()).unwrap();
        assert!(bytes.starts_with(PNG));
    }
}
