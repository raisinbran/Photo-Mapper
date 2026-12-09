//! Compact binary form of a drawing's flattened geometry, kept in the library. Little-endian,
//! versioned by its magic bytes. Decoding treats the bytes as untrusted: every count is checked
//! against the bytes that remain before anything is allocated.

use super::{Feature, Pt};

/// Bump the last byte when the layout changes; old blobs are then re-read from the source file.
const MAGIC: &[u8; 4] = b"PMG1";

/// Most layer-name bytes `decode` will copy in total (one copy per feature). Ordinary drawings use
/// a small fraction: even 500,000 features on 255-byte names need about 128 MiB.
pub const MAX_EXPANDED_LAYER_BYTES: u64 = 256 * 1024 * 1024;

/// Layers named by a stored geometry, in the order features refer to them.
pub struct Geometry {
    pub layers: Vec<String>,
    pub features: Vec<Feature>,
}

pub fn encode(features: &[Feature]) -> Vec<u8> {
    let mut layers: Vec<&str> = Vec::new();
    let mut index = std::collections::HashMap::new();
    for f in features {
        index.entry(f.layer.as_str()).or_insert_with(|| {
            layers.push(f.layer.as_str());
            layers.len() - 1
        });
    }
    let points: usize = features.iter().map(|f| f.points.len()).sum();
    let mut out = Vec::with_capacity(16 + features.len() * 9 + points * 16);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&(layers.len() as u32).to_le_bytes());
    for l in &layers {
        out.extend_from_slice(&(l.len() as u32).to_le_bytes());
        out.extend_from_slice(l.as_bytes());
    }
    out.extend_from_slice(&(features.len() as u32).to_le_bytes());
    for f in features {
        out.extend_from_slice(&(index[f.layer.as_str()] as u32).to_le_bytes());
        out.push(f.closed as u8);
        out.extend_from_slice(&(f.points.len() as u32).to_le_bytes());
        for p in &f.points {
            out.extend_from_slice(&p[0].to_le_bytes());
            out.extend_from_slice(&p[1].to_le_bytes());
        }
    }
    out
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.0.len() < n {
            return None;
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Some(head)
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn f64(&mut self) -> Option<f64> {
        Some(f64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
}

/// `None` for anything that is not exactly what `encode` writes, including non-finite numbers.
pub fn decode(bytes: &[u8]) -> Option<Geometry> {
    // Each feature owns a copy of its layer name, so a few long names can expand far beyond the
    // stored size. Refuse from the allocation-free walk, before anything is copied.
    if counts(bytes)?.layer_bytes > MAX_EXPANDED_LAYER_BYTES {
        return None;
    }
    let mut r = Reader(bytes);
    if r.take(4)? != MAGIC {
        return None;
    }
    let n_layers = r.u32()? as usize;
    // A layer needs at least its 4-byte length, so the count cannot exceed what is left.
    if n_layers > r.0.len() / 4 {
        return None;
    }
    let mut layers = Vec::with_capacity(n_layers);
    for _ in 0..n_layers {
        let len = r.u32()? as usize;
        layers.push(String::from_utf8(r.take(len)?.to_vec()).ok()?);
    }
    let n_features = r.u32()? as usize;
    if n_features > r.0.len() / 9 {
        return None;
    }
    let mut features = Vec::with_capacity(n_features);
    for _ in 0..n_features {
        let layer = layers.get(r.u32()? as usize)?.clone();
        let closed = match r.take(1)?[0] {
            0 => false,
            1 => true,
            _ => return None,
        };
        let n = r.u32()? as usize;
        if n > r.0.len() / 16 {
            return None;
        }
        let mut points: Vec<Pt> = Vec::with_capacity(n);
        for _ in 0..n {
            let (x, y) = (r.f64()?, r.f64()?);
            if !(x.is_finite() && y.is_finite()) {
                return None;
            }
            points.push([x, y]);
        }
        features.push(Feature {
            layer,
            points,
            closed,
        });
    }
    r.0.is_empty().then_some(Geometry { layers, features })
}

/// Feature and point counts of a stored geometry, found by walking the structure without
/// copying any geometry (it keeps one length per layer, at most twice the blob size). `None` under
/// the conditions `decode` refuses, except decode's `MAX_EXPANDED_LAYER_BYTES` budget (a test keeps
/// the two in step), so it validates a blob of any size without the allocation `decode` makes: `decode`
/// copies a layer name for every feature, so a small blob can expand enormously there.
pub fn count(bytes: &[u8]) -> Option<(usize, usize)> {
    let c = counts(bytes)?;
    Some((c.features, c.points))
}

/// What a stored geometry holds, from the same allocation-free walk as `count`.
#[derive(Debug, PartialEq, Eq)]
pub struct Counts {
    pub features: usize,
    pub points: usize,
    /// Layer-name bytes `decode` would copy: one copy of the name per feature.
    pub layer_bytes: u64,
}

pub fn counts(bytes: &[u8]) -> Option<Counts> {
    let mut r = Reader(bytes);
    if r.take(4)? != MAGIC {
        return None;
    }
    let n_layers = r.u32()? as usize;
    if n_layers > r.0.len() / 4 {
        return None;
    }
    let mut layer_len = Vec::with_capacity(n_layers.min(1 << 16));
    for _ in 0..n_layers {
        let len = r.u32()? as usize;
        std::str::from_utf8(r.take(len)?).ok()?;
        layer_len.push(len as u64);
    }
    let n_features = r.u32()? as usize;
    if n_features > r.0.len() / 9 {
        return None;
    }
    let mut points = 0usize;
    let mut layer_bytes = 0u64;
    for _ in 0..n_features {
        layer_bytes += *layer_len.get(r.u32()? as usize)?;
        if r.take(1)?[0] > 1 {
            return None;
        }
        let n = r.u32()? as usize;
        if n > r.0.len() / 16 {
            return None;
        }
        for _ in 0..n {
            if !(r.f64()?.is_finite() && r.f64()?.is_finite()) {
                return None;
            }
        }
        points += n;
    }
    r.0.is_empty().then_some(Counts {
        features: n_features,
        points,
        layer_bytes,
    })
}

#[cfg(test)]
/// `features` empty features that all name one layer of `name_len` bytes.
pub(crate) fn shared_layer_blob(name_len: usize, features: u32) -> Vec<u8> {
    let mut b = MAGIC.to_vec();
    b.extend_from_slice(&1u32.to_le_bytes());
    b.extend_from_slice(&(name_len as u32).to_le_bytes());
    b.resize(b.len() + name_len, b'L');
    b.extend_from_slice(&features.to_le_bytes());
    for _ in 0..features {
        b.extend_from_slice(&[0; 4]);
        b.push(0);
        b.extend_from_slice(&[0; 4]);
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<Feature> {
        vec![
            Feature {
                layer: "A".into(),
                points: vec![[0.0, 0.5], [1e9, -2.25]],
                closed: false,
            },
            Feature {
                layer: "B é".into(),
                points: vec![[1.0, 1.0], [2.0, 1.0], [2.0, 2.0]],
                closed: true,
            },
            Feature {
                layer: "A".into(),
                points: vec![],
                closed: false,
            },
        ]
    }

    #[test]
    fn count_matches_decode_and_rejects_the_same_damage() {
        let bytes = encode(&sample());
        let g = decode(&bytes).unwrap();
        let points: usize = g.features.iter().map(|f| f.points.len()).sum();
        assert_eq!(count(&bytes), Some((g.features.len(), points)));
        assert_eq!(count(&bytes[..bytes.len() - 1]), None);
        assert_eq!(count(b"nope"), None);
    }

    #[test]
    fn round_trips_exactly() {
        let g = decode(&encode(&sample())).unwrap();
        assert_eq!(g.features, sample());
        assert_eq!(g.layers, ["A", "B é"]);
        assert!(decode(&encode(&[])).unwrap().features.is_empty());
    }

    #[test]
    fn every_truncation_and_trailing_byte_is_refused() {
        let bytes = encode(&sample());
        for n in 0..bytes.len() {
            assert!(decode(&bytes[..n]).is_none(), "prefix {n}");
        }
        let mut more = bytes.clone();
        more.push(0);
        assert!(decode(&more).is_none());
    }

    #[test]
    fn hostile_counts_do_not_allocate_or_pass() {
        let mut b = MAGIC.to_vec();
        b.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode(&b).is_none());
        let mut b = encode(&[]);
        let n = b.len();
        b[n - 4..].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode(&b).is_none());
    }

    #[test]
    fn bad_flag_layer_index_and_non_finite_are_refused() {
        let good = encode(&sample());
        // First feature: layer count(4)+magic(4) + two layers (4+1)+(4+4) + feature count(4) = 25,
        // then its layer index at 25..29, the closed flag at 29, the point count at 30..34 and
        // the first x at 34..42.
        let mut b = good.clone();
        b[29] = 2;
        assert!(decode(&b).is_none());
        let mut b = good.clone();
        b[25] = 9;
        assert!(decode(&b).is_none());
        let mut b = good.clone();
        b[34..42].copy_from_slice(&f64::NAN.to_le_bytes());
        assert!(decode(&b).is_none());
        assert!(decode(b"XXXX").is_none());
    }

    #[test]
    fn count_and_decode_agree_on_every_single_byte_change() {
        let bytes = encode(&sample());
        for i in 0..bytes.len() {
            for v in [0u8, 1, 2, 0x7f, 0x80, 0xff] {
                let mut b = bytes.clone();
                b[i] = v;
                assert_eq!(count(&b).is_some(), decode(&b).is_some(), "byte {i} = {v}");
            }
        }
        // The NaN and infinity patterns, which no single byte value above produces.
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut b = bytes.clone();
            b[34..42].copy_from_slice(&bad.to_le_bytes());
            assert!(count(&b).is_none() && decode(&b).is_none());
        }
    }

    #[test]
    fn decode_refuses_a_blob_whose_layer_names_would_expand_past_the_budget() {
        // About 1.8 MB stored; decoding would copy 100 GB.
        let blob = shared_layer_blob(1 << 20, 100_000);
        let c = counts(&blob).unwrap();
        assert_eq!((c.features, c.points), (100_000, 0));
        assert_eq!(c.layer_bytes, 100_000 << 20);
        assert!(decode(&blob).is_none());
        // Just inside the budget is still decoded.
        let ok = shared_layer_blob(1024, 1000);
        assert_eq!(decode(&ok).unwrap().features.len(), 1000);
        assert_eq!(counts(&ok).unwrap().layer_bytes, 1000 * 1024);
    }
}
