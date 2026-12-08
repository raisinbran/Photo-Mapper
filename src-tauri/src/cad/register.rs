//! Local-grid registration: place a drawing on the map from control points the person supplies,
//! each pairing a point in the drawing with a longitude and latitude. The fit is a 2D similarity
//! (translation, rotation, uniform scale) and never rubber-sheets. Residuals are reported so a
//! bad control, a mirrored drawing or a wrong unit shows up instead of being absorbed.
//!
//! The map side is a tangent plane at the controls' centre (east, north in metres), built from the
//! WGS84 ellipsoid. Over a few kilometres its error is far below a millimetre; it is not meant for
//! drawings that span regions. A known coordinate system (State Plane, UTM) is a separate path.

use serde::{Deserialize, Serialize};

use super::Pt;

const A: f64 = 6_378_137.0;
const E2: f64 = 0.006_694_379_990_141_316;
/// Controls closer together than this, in drawing units, cannot fix rotation and scale.
const MIN_SPREAD: f64 = 1e-9;
/// Farthest from the tangent point, in metres, that the plane is trusted: its error grows with
/// the cube of distance and is about half a metre here.
const MAX_RADIUS_M: f64 = 50_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Control {
    /// Point in the drawing's own coordinates.
    pub drawing: Pt,
    pub lon: f64,
    pub lat: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegError {
    /// Fewer than two controls.
    TooFew,
    /// A coordinate was not finite, or a longitude or latitude was out of range.
    BadCoordinate,
    /// The drawing points, or their map positions, coincide, so no rotation or scale is defined.
    Degenerate,
    /// More controls than a person could place by hand.
    TooMany,
    /// The controls spread over more than the tangent plane can represent (about 50 km).
    TooLarge,
    /// The controls produce no usable placement: the fit collapsed (for example a mirrored
    /// drawing) or the numbers overflowed.
    Unusable,
    /// A drawing point falls too far from the controls to place with the stated accuracy.
    OutOfRange,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Registration {
    /// Longitude and latitude of the tangent point (the controls' centre).
    pub origin: [f64; 2],
    /// Drawing point `p` maps to tangent-plane `a * p + b`, complex multiplication.
    pub a: [f64; 2],
    pub b: [f64; 2],
    /// Metres on the ground per drawing unit.
    pub scale: f64,
    /// Anticlockwise rotation from drawing axes to east/north, degrees.
    pub rotation_deg: f64,
    /// Distance in metres between each control's map position and where the fit puts it.
    pub residuals_m: Vec<f64>,
    pub rms_m: f64,
    pub max_m: f64,
    /// Distinct controls beyond the two a fit needs. Zero means nothing independent checks the
    /// result. A control repeated at the same drawing point and place counts once.
    pub redundant: usize,
}

impl RegError {
    /// A sentence for the person, with no technical terms.
    pub fn message(self) -> &'static str {
        match self {
            RegError::TooFew => "Add at least two control points.",
            RegError::BadCoordinate => {
                "A control point has a coordinate that is not a valid number or location."
            }
            RegError::Degenerate => {
                "The control points are too close together to set direction and scale."
            }
            RegError::TooMany => "There are too many control points.",
            RegError::TooLarge => {
                "The control points are more than about 50 km apart, which is too far to place accurately."
            }
            RegError::Unusable => {
                "These control points do not give a usable placement. Check that each pair matches and that the drawing is not mirrored."
            }
            RegError::OutOfRange => {
                "Part of the drawing is too far from the control points to place accurately."
            }
        }
    }
}

fn check(c: &Control) -> Result<(), RegError> {
    let ok = c.drawing.iter().all(|v| v.is_finite())
        && c.lon.is_finite()
        && c.lat.is_finite()
        && (-180.0..=180.0).contains(&c.lon)
        && (-90.0..=90.0).contains(&c.lat);
    if ok {
        Ok(())
    } else {
        Err(RegError::BadCoordinate)
    }
}

type V3 = [f64; 3];

fn ecef(lon: f64, lat: f64, h: f64) -> V3 {
    let (sl, cl) = lat.sin_cos();
    let n = A / (1.0 - E2 * sl * sl).sqrt();
    let (so, co) = lon.sin_cos();
    [
        (n + h) * cl * co,
        (n + h) * cl * so,
        (n * (1.0 - E2) + h) * sl,
    ]
}

fn geodetic(p: V3) -> (f64, f64, f64) {
    let lon = p[1].atan2(p[0]);
    let r = p[0].hypot(p[1]);
    let mut lat = p[2].atan2(r * (1.0 - E2));
    let mut h = 0.0;
    for _ in 0..8 {
        let sl = lat.sin();
        let n = A / (1.0 - E2 * sl * sl).sqrt();
        h = r / lat.cos() - n;
        lat = p[2].atan2(r * (1.0 - E2 * n / (n + h)));
    }
    (lon, lat, h)
}

/// East, north and up unit vectors at a point.
struct Frame {
    origin: V3,
    lon: f64,
    lat: f64,
    e: V3,
    n: V3,
    u: V3,
}

impl Frame {
    fn at(lon_deg: f64, lat_deg: f64) -> Frame {
        let (lon, lat) = (lon_deg.to_radians(), lat_deg.to_radians());
        let (sl, cl) = lat.sin_cos();
        let (so, co) = lon.sin_cos();
        Frame {
            origin: ecef(lon, lat, 0.0),
            lon: lon_deg,
            lat: lat_deg,
            e: [-so, co, 0.0],
            n: [-sl * co, -sl * so, cl],
            u: [cl * co, cl * so, sl],
        }
    }

    fn dot(a: V3, b: V3) -> f64 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }

    /// Three-dimensional chord distance cannot alias the antipode like a tangent projection.
    fn chord_distance(&self, lon_deg: f64, lat_deg: f64) -> f64 {
        let p = ecef(lon_deg.to_radians(), lat_deg.to_radians(), 0.0);
        (p[0] - self.origin[0])
            .hypot(p[1] - self.origin[1])
            .hypot(p[2] - self.origin[2])
    }

    /// East and north of a surface point, metres. Longitude difference is wrapped so a site that
    /// straddles the antimeridian is still one small area.
    fn forward(&self, lon_deg: f64, lat_deg: f64) -> Pt {
        let dlon = (lon_deg - self.lon + 540.0).rem_euclid(360.0) - 180.0;
        let p = ecef((self.lon + dlon).to_radians(), lat_deg.to_radians(), 0.0);
        let d = [
            p[0] - self.origin[0],
            p[1] - self.origin[1],
            p[2] - self.origin[2],
        ];
        [Self::dot(d, self.e), Self::dot(d, self.n)]
    }

    /// The surface point whose east and north are `en`. Solved by iteration because the plane
    /// leaves the ellipsoid; the up component is found, not assumed.
    /// `None` when the answer is not finite or does not map back to `en` (not converged).
    fn inverse(&self, en: Pt) -> Option<Pt> {
        if !(en[0].is_finite() && en[1].is_finite()) || en[0].hypot(en[1]) > MAX_RADIUS_M {
            return None;
        }
        let (mut e, mut n, mut u) = (en[0], en[1], 0.0);
        let mut lonlat = [self.lon, self.lat];
        for _ in 0..6 {
            let p = [
                self.origin[0] + e * self.e[0] + n * self.n[0] + u * self.u[0],
                self.origin[1] + e * self.e[1] + n * self.n[1] + u * self.u[1],
                self.origin[2] + e * self.e[2] + n * self.n[2] + u * self.u[2],
            ];
            let (lon, lat, _) = geodetic(p);
            lonlat = [lon.to_degrees(), lat.to_degrees()];
            let back = self.forward(lonlat[0], lonlat[1]);
            e += en[0] - back[0];
            n += en[1] - back[1];
            let surface = ecef(lon, lat, 0.0);
            let d = [
                surface[0] - self.origin[0],
                surface[1] - self.origin[1],
                surface[2] - self.origin[2],
            ];
            u = Self::dot(d, self.u);
        }
        let back = self.forward(lonlat[0], lonlat[1]);
        let ok =
            lonlat.iter().all(|v| v.is_finite()) && (back[0] - en[0]).hypot(back[1] - en[1]) < 1e-3;
        ok.then_some(lonlat)
    }
}

fn frame_for(controls: &[Control]) -> Frame {
    // Centre on the first control's longitude plus the mean wrapped offset, so the origin stays
    // inside the site even across the antimeridian.
    let lon0 = controls[0].lon;
    let mean_off = controls
        .iter()
        .map(|c| (c.lon - lon0 + 540.0).rem_euclid(360.0) - 180.0)
        .sum::<f64>()
        / controls.len() as f64;
    let lat = controls.iter().map(|c| c.lat).sum::<f64>() / controls.len() as f64;
    let lon = (lon0 + mean_off + 540.0).rem_euclid(360.0) - 180.0;
    Frame::at(lon, lat)
}

/// Controls that differ from every earlier one in drawing point or in place. The same drawing
/// point at a different place is kept: that contradiction is real and shows up as a residual.
fn distinct_controls(controls: &[Control], w: &[Pt]) -> usize {
    let mut kept: Vec<usize> = Vec::new();
    for i in 0..controls.len() {
        let same = |j: usize| {
            (controls[i].drawing[0] - controls[j].drawing[0]).abs() < 1e-9
                && (controls[i].drawing[1] - controls[j].drawing[1]).abs() < 1e-9
                && (w[i][0] - w[j][0]).hypot(w[i][1] - w[j][1]) < 1e-3
        };
        if !kept.iter().any(|&j| same(j)) {
            kept.push(i);
        }
    }
    kept.len()
}

/// Fits drawing coordinates to the map from `controls`.
pub fn solve(controls: &[Control]) -> Result<Registration, RegError> {
    if controls.len() < 2 {
        return Err(RegError::TooFew);
    }
    if controls.len() > 1000 {
        return Err(RegError::TooMany);
    }
    controls.iter().try_for_each(check)?;
    let frame = frame_for(controls);
    if controls
        .iter()
        .any(|c| frame.chord_distance(c.lon, c.lat) > MAX_RADIUS_M)
    {
        return Err(RegError::TooLarge);
    }
    let w: Vec<Pt> = controls
        .iter()
        .map(|c| frame.forward(c.lon, c.lat))
        .collect();
    let distinct = distinct_controls(controls, &w);
    if distinct < 2 {
        return Err(RegError::Degenerate);
    }
    let z: Vec<Pt> = controls.iter().map(|c| c.drawing).collect();
    let n = controls.len() as f64;
    let mean = |v: &[Pt]| {
        [
            v.iter().map(|p| p[0]).sum::<f64>() / n,
            v.iter().map(|p| p[1]).sum::<f64>() / n,
        ]
    };
    let (mz, mw) = (mean(&z), mean(&w));
    // Least-squares complex multiplier a = sum(conj(zc) * wc) / sum(|zc|^2).
    let (mut re, mut im, mut den, mut wspread) = (0.0, 0.0, 0.0, 0.0);
    for (zi, wi) in z.iter().zip(&w) {
        let (zx, zy) = (zi[0] - mz[0], zi[1] - mz[1]);
        let (wx, wy) = (wi[0] - mw[0], wi[1] - mw[1]);
        re += zx * wx + zy * wy;
        im += zx * wy - zy * wx;
        den += zx * zx + zy * zy;
        wspread += wx * wx + wy * wy;
    }
    // The map side must also spread by at least a millimetre or the scale is zero.
    if den.sqrt() < MIN_SPREAD || wspread.sqrt() < 1e-3 {
        return Err(RegError::Degenerate);
    }
    let a = [re / den, im / den];
    // Finite inputs can still overflow the sums; a fit that explains almost none of the map
    // spread (a mirrored drawing cancels to zero) is not a placement either.
    let scale = a[0].hypot(a[1]);
    let sums_ok = [re, im, den, wspread].iter().all(|v| v.is_finite());
    // Written so that a NaN anywhere fails the comparison and is refused.
    if !(sums_ok && scale.is_finite() && scale * den.sqrt() > 1e-9 * wspread.sqrt()) {
        return Err(RegError::Unusable);
    }
    let b = [
        mw[0] - (a[0] * mz[0] - a[1] * mz[1]),
        mw[1] - (a[0] * mz[1] + a[1] * mz[0]),
    ];
    let apply = |p: Pt| {
        [
            a[0] * p[0] - a[1] * p[1] + b[0],
            a[0] * p[1] + a[1] * p[0] + b[1],
        ]
    };
    let residuals: Vec<f64> = z
        .iter()
        .zip(&w)
        .map(|(zi, wi)| {
            let q = apply(*zi);
            (q[0] - wi[0]).hypot(q[1] - wi[1])
        })
        .collect();
    let rms = (residuals.iter().map(|r| r * r).sum::<f64>() / n).sqrt();
    let max = residuals.iter().cloned().fold(0.0, f64::max);
    if !(b.iter().all(|v| v.is_finite()) && rms.is_finite() && max.is_finite()) {
        return Err(RegError::Unusable);
    }
    Ok(Registration {
        origin: [frame.lon, frame.lat],
        a,
        b,
        scale: a[0].hypot(a[1]),
        rotation_deg: a[1].atan2(a[0]).to_degrees(),
        residuals_m: residuals,
        rms_m: rms,
        max_m: max,
        redundant: distinct - 2,
    })
}

impl Registration {
    /// Longitude and latitude of a drawing point, or an error when it is outside what the fit can
    /// place (too far from the controls, not finite, or not converged).
    pub fn to_lonlat(&self, p: Pt) -> Result<Pt, RegError> {
        Ok(self.to_lonlat_all(&[p])?[0])
    }

    /// Longitude and latitude of each drawing point; the tangent frame is built once. One point
    /// that cannot be placed fails the whole drawing, so it is never shown partly in the wrong place.
    pub fn to_lonlat_all(&self, pts: &[Pt]) -> Result<Vec<Pt>, RegError> {
        let frame = Frame::at(self.origin[0], self.origin[1]);
        pts.iter()
            .map(|p| {
                let en = [
                    self.a[0] * p[0] - self.a[1] * p[1] + self.b[0],
                    self.a[0] * p[1] + self.a[1] * p[0] + self.b[1],
                ];
                frame.inverse(en).ok_or(RegError::OutOfRange)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Controls from a known placement: drawing units are feet, the grid is rotated 30 degrees
    /// anticlockwise from east, and the origin sits at the given longitude and latitude.
    fn truth(lon0: f64, lat0: f64, pts: &[Pt]) -> Vec<Control> {
        let f = Frame::at(lon0, lat0);
        let (s, c) = (0.3048_f64, 30.0_f64.to_radians());
        pts.iter()
            .map(|p| {
                let en = [
                    s * (c.cos() * p[0] - c.sin() * p[1]),
                    s * (c.sin() * p[0] + c.cos() * p[1]),
                ];
                let ll = f.inverse(en).unwrap();
                Control {
                    drawing: *p,
                    lon: ll[0],
                    lat: ll[1],
                }
            })
            .collect()
    }

    const GRID: [Pt; 4] = [[0.0, 0.0], [3000.0, 0.0], [3000.0, 2000.0], [0.0, 2500.0]];

    #[test]
    fn tangent_plane_matches_independent_geodesy() {
        // At 45 degrees north, one metre of latitude is 1 / 6_367_381.9 rad (meridian radius) and
        // one metre of longitude is 1 / (6_388_838.3 * cos 45) rad (prime-vertical radius).
        let f = Frame::at(10.0, 45.0);
        let north = f.inverse([0.0, 1000.0]).unwrap();
        let east = f.inverse([1000.0, 0.0]).unwrap();
        let dlat = (north[1] - 45.0).to_radians();
        let dlon = (east[0] - 10.0).to_radians();
        assert!(
            (dlat * 6_367_381.9 - 1000.0).abs() < 0.01,
            "{}",
            dlat * 6_367_381.9
        );
        assert!((dlon * 6_388_838.3 * 45.0_f64.to_radians().cos() - 1000.0).abs() < 0.01);
    }

    #[test]
    fn forward_and_inverse_round_trip_over_several_kilometres() {
        for (lon, lat) in [(-73.9, 40.7), (151.2, -33.9), (10.0, 78.0), (-0.1, 0.0)] {
            let f = Frame::at(lon, lat);
            for en in [[0.0, 0.0], [5000.0, -4000.0], [-8000.0, 8000.0]] {
                let ll = f.inverse(en).unwrap();
                let back = f.forward(ll[0], ll[1]);
                assert!(
                    (back[0] - en[0]).hypot(back[1] - en[1]) < 1e-6,
                    "{lon} {lat} {en:?}"
                );
            }
        }
    }

    #[test]
    fn recovers_scale_rotation_and_places_an_independent_point() {
        let controls = truth(-73.9, 40.7, &GRID);
        let r = solve(&controls).unwrap();
        assert!((r.scale - 0.3048).abs() < 1e-9);
        // Rotation is measured from the local north at the controls' centre, which differs from the
        // north at the test's origin by the meridian convergence between them (a few thousandths of a degree).
        assert!((r.rotation_deg - 30.0).abs() < 0.005, "{}", r.rotation_deg);
        assert!(r.max_m < 1e-4, "{}", r.max_m);
        assert_eq!(r.redundant, 2);
        // A point that was not a control lands where the true placement puts it.
        let probe = truth(-73.9, 40.7, &[[1234.0, 777.0]])[0];
        let got = r.to_lonlat(probe.drawing).unwrap();
        let f = Frame::at(r.origin[0], r.origin[1]);
        let (g, w) = (f.forward(got[0], got[1]), f.forward(probe.lon, probe.lat));
        assert!((g[0] - w[0]).hypot(g[1] - w[1]) < 1e-4);
    }

    #[test]
    fn two_controls_fit_exactly_but_are_flagged_as_unchecked() {
        let r = solve(&truth(2.35, 48.85, &GRID[..2])).unwrap();
        assert_eq!(r.redundant, 0);
        assert!(r.max_m < 1e-4);
    }

    #[test]
    fn a_moved_control_shows_up_in_the_residuals() {
        let mut controls = truth(2.35, 48.85, &GRID);
        controls[2].lat += 0.0001; // about 11 m
        let r = solve(&controls).unwrap();
        assert!(r.max_m > 2.0, "{}", r.max_m);
        assert!(r.rms_m > 1.0);
        assert_eq!(r.residuals_m.len(), 4);
    }

    #[test]
    fn a_mirrored_drawing_is_not_absorbed() {
        // Mirror the drawing's y axis: a similarity cannot reproduce that, so residuals are large.
        let mut controls = truth(-73.9, 40.7, &GRID);
        for c in &mut controls {
            c.drawing[1] = -c.drawing[1];
        }
        let r = solve(&controls).unwrap();
        assert!(r.max_m > 100.0, "{}", r.max_m);
    }

    #[test]
    fn works_across_the_antimeridian() {
        let controls = truth(179.9995, -17.0, &GRID);
        assert!(
            controls.iter().any(|c| c.lon < 0.0),
            "controls should straddle 180"
        );
        let r = solve(&controls).unwrap();
        assert!(r.max_m < 1e-5, "{}", r.max_m);
        assert!((r.scale - 0.3048).abs() < 1e-9);
    }

    /// Controls at the given east/north offsets in metres from (lon0, lat0), paired with drawing points.
    fn at_offsets(lon0: f64, lat0: f64, pairs: &[(Pt, Pt)]) -> Vec<Control> {
        let f = Frame::at(lon0, lat0);
        pairs
            .iter()
            .map(|(z, en)| {
                let ll = f.inverse(*en).unwrap();
                Control {
                    drawing: *z,
                    lon: ll[0],
                    lat: ll[1],
                }
            })
            .collect()
    }

    #[test]
    fn four_symmetric_corners_mapped_to_their_mirror_are_unusable_not_zero_scale() {
        // Drawing corners (+-1, +-1); each is paired with the mirror image about the x axis, 100 m
        // per unit. The least-squares multiplier cancels to exactly zero.
        let corners = [[1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]];
        let pairs: Vec<(Pt, Pt)> = corners
            .iter()
            .map(|z| (*z, [100.0 * z[0], -100.0 * z[1]]))
            .collect();
        let controls = at_offsets(-73.9, 40.7, &pairs);
        assert_eq!(solve(&controls), Err(RegError::Unusable));
    }

    #[test]
    fn extreme_finite_inputs_that_overflow_are_unusable_not_nan() {
        let controls = at_offsets(
            10.0,
            45.0,
            &[
                ([0.0, 0.0], [0.0, 0.0]),
                ([1e200, 0.0], [100.0, 0.0]),
                ([0.0, 1e200], [0.0, 100.0]),
            ],
        );
        assert_eq!(solve(&controls), Err(RegError::Unusable));
        let tiny = at_offsets(
            10.0,
            45.0,
            &[([0.0, 0.0], [0.0, 0.0]), ([1e-200, 0.0], [100.0, 0.0])],
        );
        // Spread below the drawing-coordinate floor counts as coincident points.
        assert_eq!(solve(&tiny), Err(RegError::Degenerate));
    }

    #[test]
    fn a_repeated_control_is_not_an_independent_check() {
        let base = truth(2.35, 48.85, &GRID[..2]);
        let mut three = base.clone();
        three.push(base[0]);
        let r = solve(&three).unwrap();
        assert_eq!(r.redundant, 0, "the copy adds no evidence");
        assert_eq!(r.residuals_m.len(), 3);
        // Only copies of one control: nothing to fit.
        assert_eq!(
            solve(&[base[0], base[0], base[0]]),
            Err(RegError::Degenerate)
        );
        // The same drawing point at a different place is a contradiction, not a duplicate.
        let mut clash = base.clone();
        clash.push(Control {
            lat: base[0].lat + 0.0001,
            ..base[0]
        });
        let r = solve(&clash).unwrap();
        assert_eq!(r.redundant, 1);
        assert!(r.max_m > 1.0);
        // A genuinely third control still counts.
        assert_eq!(solve(&truth(2.35, 48.85, &GRID[..3])).unwrap().redundant, 1);
    }

    #[test]
    fn antipodal_controls_are_not_a_local_site() {
        let controls = [
            Control {
                drawing: [0.0, 0.0],
                lon: 0.0,
                lat: 0.0,
            },
            Control {
                drawing: [1.0, 0.0],
                lon: 179.9,
                lat: 0.0,
            },
            Control {
                drawing: [-1.0, 0.0],
                lon: -179.9,
                lat: 0.0,
            },
        ];
        assert_eq!(solve(&controls), Err(RegError::TooLarge));
    }

    #[test]
    fn controls_and_placements_beyond_site_scale_are_refused() {
        // Controls 200 km apart (about 1.8 degrees of latitude).
        let wide = [
            Control {
                drawing: [0.0, 0.0],
                lon: 10.0,
                lat: 45.0,
            },
            Control {
                drawing: [1000.0, 0.0],
                lon: 10.0,
                lat: 46.8,
            },
        ];
        assert_eq!(solve(&wide), Err(RegError::TooLarge));
        // Controls about 1 km apart; a point 10 km out is placed, one 100 km out is not.
        let r = solve(&truth(10.0, 45.0, &GRID[..3])).unwrap();
        assert!(r.to_lonlat([10_000.0 / 0.3048, 0.0]).is_ok());
        assert_eq!(
            r.to_lonlat([100_000.0 / 0.3048, 0.0]),
            Err(RegError::OutOfRange)
        );
        assert_eq!(r.to_lonlat([f64::NAN, 0.0]), Err(RegError::OutOfRange));
        assert_eq!(r.to_lonlat([f64::INFINITY, 0.0]), Err(RegError::OutOfRange));
        // Right at the edge of the domain the answer still maps back to the request.
        let f = Frame::at(10.0, 45.0);
        assert!(f.inverse([49_999.0, 0.0]).is_some());
        assert!(f.inverse([50_001.0, 0.0]).is_none());
        assert!(f.inverse([f64::NAN, 0.0]).is_none());
    }

    #[test]
    fn rejects_bad_input() {
        let ok = truth(0.0, 10.0, &GRID);
        assert_eq!(solve(&ok[..1]), Err(RegError::TooFew));
        assert_eq!(solve(&[]), Err(RegError::TooFew));
        let mut c = ok.clone();
        c[0].lat = 91.0;
        assert_eq!(solve(&c), Err(RegError::BadCoordinate));
        let mut c = ok.clone();
        c[1].drawing[0] = f64::NAN;
        assert_eq!(solve(&c), Err(RegError::BadCoordinate));
        let mut c = ok.clone();
        c[1].lon = f64::INFINITY;
        assert_eq!(solve(&c), Err(RegError::BadCoordinate));
        // Same drawing point twice: no rotation or scale.
        let same = [
            Control {
                drawing: [5.0, 5.0],
                ..ok[0]
            },
            Control {
                drawing: [5.0, 5.0],
                ..ok[1]
            },
        ];
        assert_eq!(solve(&same), Err(RegError::Degenerate));
        // Same map point twice: zero scale.
        let stacked = [
            ok[0],
            Control {
                drawing: [50.0, 5.0],
                ..ok[0]
            },
        ];
        assert_eq!(solve(&stacked), Err(RegError::Degenerate));
        assert_eq!(solve(&vec![ok[0]; 1001]), Err(RegError::TooMany));
    }
}
