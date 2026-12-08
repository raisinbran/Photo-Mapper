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
    /// Controls beyond the two a fit needs. Zero means nothing independent checks the result.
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
    fn inverse(&self, en: Pt) -> Pt {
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
        lonlat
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
    let w: Vec<Pt> = controls
        .iter()
        .map(|c| frame.forward(c.lon, c.lat))
        .collect();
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
    Ok(Registration {
        origin: [frame.lon, frame.lat],
        a,
        b,
        scale: a[0].hypot(a[1]),
        rotation_deg: a[1].atan2(a[0]).to_degrees(),
        residuals_m: residuals,
        rms_m: rms,
        max_m: max,
        redundant: controls.len() - 2,
    })
}

impl Registration {
    /// Longitude and latitude of a drawing point.
    pub fn to_lonlat(&self, p: Pt) -> Pt {
        self.to_lonlat_all(&[p])[0]
    }

    /// Longitude and latitude of each drawing point; the tangent frame is built once.
    pub fn to_lonlat_all(&self, pts: &[Pt]) -> Vec<Pt> {
        let frame = Frame::at(self.origin[0], self.origin[1]);
        pts.iter()
            .map(|p| {
                let en = [
                    self.a[0] * p[0] - self.a[1] * p[1] + self.b[0],
                    self.a[0] * p[1] + self.a[1] * p[0] + self.b[1],
                ];
                frame.inverse(en)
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
                let ll = f.inverse(en);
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
        let north = f.inverse([0.0, 1000.0]);
        let east = f.inverse([1000.0, 0.0]);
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
                let ll = f.inverse(en);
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
        let got = r.to_lonlat(probe.drawing);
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
