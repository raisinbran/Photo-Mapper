//! Read-only CAD overlay support (phase 4A). Readers turn a drawing into plain 2D geometry in the
//! drawing's own coordinates. Nothing here writes a drawing, opens a network connection or decides
//! a coordinate system; registration and display come in later steps.

pub mod codec;
pub mod crs;
pub mod dxf;
pub(crate) mod fill;
pub mod landxml;
pub mod register;
pub mod suggest;

use serde::{Deserialize, Serialize};

/// A point in drawing coordinates, in the drawing's own units.
pub type Pt = [f64; 2];

/// Hard upper bound on the points one curve is split into, so a hostile radius cannot exhaust memory.
const MAX_CURVE_SEGMENTS: usize = 4096;

/// Linear unit declared by the drawing. `Unitless` means the file did not say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Units {
    Unitless,
    Inches,
    Feet,
    UsSurveyFeet,
    Miles,
    Millimeters,
    Centimeters,
    Meters,
    Kilometers,
    Yards,
    Other,
}

impl Units {
    /// Metres per unit, or `None` when the unit is unknown. International units only; a US survey
    /// foot differs from a foot by 2 ppm, which is 2 mm over a kilometre, so it is kept separate.
    pub fn meters_per_unit(self) -> Option<f64> {
        match self {
            Units::Inches => Some(0.0254),
            Units::Feet => Some(0.3048),
            Units::UsSurveyFeet => Some(1200.0 / 3937.0),
            Units::Miles => Some(1609.344),
            Units::Millimeters => Some(0.001),
            Units::Centimeters => Some(0.01),
            Units::Meters => Some(1.0),
            Units::Kilometers => Some(1000.0),
            Units::Yards => Some(0.9144),
            Units::Unitless | Units::Other => None,
        }
    }
}

/// One drawn line or ring. Curves are already split into straight segments.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Feature {
    pub layer: String,
    pub points: Vec<Pt>,
    /// True when the last point connects back to the first (the points do not repeat it).
    pub closed: bool,
    /// Whether the ring is the edge of a filled area. Filled rings are always closed.
    pub fill: Fill,
}

/// How a closed ring takes part in a filled area. A filled area is one `Outer` ring followed
/// directly by the `Hole` rings cut out of it, so the order of features matters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fill {
    /// A plain line or outline.
    #[default]
    None,
    /// The outer edge of a filled area.
    Outer,
    /// A hole (island) in the filled area started by the nearest `Outer` before it.
    Hole,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Layer {
    pub name: String,
    /// False when the drawing froze or switched off the layer. Features are still read.
    pub visible: bool,
}

/// Something the reader left out or changed, so the user is told instead of shown a silent gap.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Warning {
    pub code: WarningCode,
    /// Entity type or other subject, such as `SPLINE`.
    pub subject: String,
    pub count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WarningCode {
    /// The entity type is not drawn.
    Unsupported,
    /// Entity lives in paper space (a sheet layout) and is not placed on the map.
    PaperSpace,
    /// Entity uses an extrusion direction other than straight up or down.
    TiltedPlane,
    /// A block reference was missing, too deeply nested or recursive.
    BadBlockReference,
    /// Entity had missing or non-numeric coordinates.
    Malformed,
    /// Reading stopped at the feature limit; the drawing is incomplete.
    Truncated,
    /// Two neighbouring segments of one alignment do not meet, so it is drawn as separate pieces.
    Discontinuous,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Drawing {
    pub units: Units,
    pub layers: Vec<Layer>,
    pub features: Vec<Feature>,
    pub warnings: Vec<Warning>,
    /// `[min_x, min_y, max_x, max_y]`, or `None` for an empty drawing.
    pub bounds: Option<[f64; 4]>,
}

/// How many straight pieces an arc is split into: enough that no chord strays more than
/// `tolerance`, never fewer than one per quarter turn (so a circle smaller than the tolerance is
/// still a ring, not a point), and never more than the segment cap.
pub(crate) fn arc_steps(radius: f64, sweep: f64, tolerance: f64) -> usize {
    let r = radius.abs();
    let quarter_turns = (sweep.abs() / std::f64::consts::FRAC_PI_2).ceil();
    let floor = if quarter_turns.is_finite() {
        (quarter_turns as usize).max(1)
    } else {
        1
    };
    let by_tolerance = if r <= tolerance || !r.is_finite() {
        1
    } else {
        // Chord sagitta r(1 - cos(d/2)) <= tolerance gives the largest allowed step angle d.
        let step = 2.0 * (1.0 - tolerance / r).clamp(-1.0, 1.0).acos();
        if step <= 0.0 || !step.is_finite() {
            MAX_CURVE_SEGMENTS
        } else {
            (sweep.abs() / step).ceil() as usize
        }
    };
    by_tolerance.max(floor).clamp(1, MAX_CURVE_SEGMENTS)
}

/// Points along a circular arc, both ends included. `sweep` is signed (positive is counter-clockwise).
/// The result never strays further than `tolerance` from the true arc, within the segment cap.
pub(crate) fn arc_points(
    center: Pt,
    radius: f64,
    start: f64,
    sweep: f64,
    tolerance: f64,
) -> Vec<Pt> {
    let r = radius.abs();
    let steps = arc_steps(radius, sweep, tolerance);
    (0..=steps)
        .map(|i| {
            let a = start + sweep * (i as f64) / (steps as f64);
            [center[0] + r * a.cos(), center[1] + r * a.sin()]
        })
        .collect()
}

/// Centre, radius, start angle and signed sweep of the arc a DXF bulge describes (bulge =
/// tan(sweep / 4); positive is counter-clockwise), or `None` when the segment is straight: a
/// zero or non-finite bulge, or coincident ends.
fn bulge_arc(p0: Pt, p1: Pt, bulge: f64) -> Option<(Pt, f64, f64, f64)> {
    let (dx, dy) = (p1[0] - p0[0], p1[1] - p0[1]);
    let chord = dx.hypot(dy);
    if !bulge.is_finite() || bulge.abs() < 1e-12 || chord < 1e-12 || !chord.is_finite() {
        return None;
    }
    let sweep = 4.0 * bulge.atan();
    let sagitta = bulge.abs() * chord / 2.0;
    let radius = (chord * chord / 4.0 + sagitta * sagitta) / (2.0 * sagitta);
    // Left-hand normal of the chord; the centre lies on it, past the midpoint for a minor arc.
    let (nx, ny) = (-dy / chord, dx / chord);
    let offset = (radius - sagitta) * bulge.signum();
    let center = [
        (p0[0] + p1[0]) / 2.0 + nx * offset,
        (p0[1] + p1[1]) / 2.0 + ny * offset,
    ];
    let start = (p0[1] - center[1]).atan2(p0[0] - center[0]);
    Some((center, radius, start, sweep))
}

/// How many points `bulge_points` returns, without building them.
pub(crate) fn bulge_point_count(p0: Pt, p1: Pt, bulge: f64, tolerance: f64) -> usize {
    match bulge_arc(p0, p1, bulge) {
        None => 2,
        Some((_, radius, _, sweep)) => arc_steps(radius, sweep, tolerance) + 1,
    }
}

/// Points from `p0` to `p1` along the arc a DXF bulge describes. A straight segment gives just the
/// two ends.
pub(crate) fn bulge_points(p0: Pt, p1: Pt, bulge: f64, tolerance: f64) -> Vec<Pt> {
    let Some((center, radius, start, sweep)) = bulge_arc(p0, p1, bulge) else {
        return vec![p0, p1];
    };
    let mut pts = arc_points(center, radius, start, sweep, tolerance);
    // Land exactly on the stored vertices rather than on rounded trigonometry.
    if let Some(first) = pts.first_mut() {
        *first = p0;
    }
    if let Some(last) = pts.last_mut() {
        *last = p1;
    }
    pts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dist(a: Pt, b: Pt) -> f64 {
        (a[0] - b[0]).hypot(a[1] - b[1])
    }

    #[test]
    fn arc_stays_within_tolerance_of_the_circle() {
        let pts = arc_points([10.0, -5.0], 20.0, 0.0, std::f64::consts::PI, 0.01);
        for p in &pts {
            assert!((dist(*p, [10.0, -5.0]) - 20.0).abs() < 1e-9);
        }
        for w in pts.windows(2) {
            let mid = [(w[0][0] + w[1][0]) / 2.0, (w[0][1] + w[1][1]) / 2.0];
            let err = 20.0 - dist(mid, [10.0, -5.0]);
            assert!((0.0..=0.01 + 1e-9).contains(&err), "chord error {err}");
        }
        assert!(pts.len() > 10);
    }

    #[test]
    fn segment_count_is_capped_for_absurd_radius() {
        let pts = arc_points([0.0, 0.0], 1e300, 0.0, 6.0, 1e-9);
        assert!(pts.len() <= MAX_CURVE_SEGMENTS + 1);
    }

    #[test]
    fn bulge_one_is_a_counter_clockwise_semicircle() {
        // (0,0) to (10,0), bulge 1: half circle centred (5,0) bulging to the right (below, y < 0).
        let pts = bulge_points([0.0, 0.0], [10.0, 0.0], 1.0, 0.005);
        assert_eq!(pts[0], [0.0, 0.0]);
        assert_eq!(*pts.last().unwrap(), [10.0, 0.0]);
        for p in &pts {
            assert!((dist(*p, [5.0, 0.0]) - 5.0).abs() < 1e-9);
            assert!(p[1] <= 1e-9);
        }
        let lowest = pts.iter().map(|p| p[1]).fold(0.0, f64::min);
        assert!((lowest + 5.0).abs() < 0.01);
    }

    #[test]
    fn negative_bulge_goes_the_other_way_and_major_arcs_work() {
        let pts = bulge_points([0.0, 0.0], [10.0, 0.0], -1.0, 0.005);
        assert!(pts.iter().all(|p| p[1] >= -1e-9));
        // Bulge 2 sweeps 4 atan 2 = 253 degrees: a major arc whose centre is on the bulge side of the chord.
        let pts = bulge_points([0.0, 0.0], [10.0, 0.0], 2.0, 0.005);
        let r = 6.25;
        let centre = [5.0, -3.75];
        for p in &pts {
            assert!((dist(*p, centre) - r).abs() < 1e-9);
        }
        assert!(pts.iter().any(|p| p[1] < -9.99));
    }

    #[test]
    fn a_circle_smaller_than_the_tolerance_is_still_a_ring() {
        let ring = arc_points([5.0, 5.0], 0.001, 0.0, std::f64::consts::TAU, 0.01);
        // At least a quarter turn per piece: four pieces, five points, last equals first.
        assert_eq!(ring.len(), 5);
        let area: f64 = ring[..4]
            .iter()
            .zip(ring[1..5].iter())
            .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
            .sum::<f64>()
            / 2.0;
        assert!(area > 0.0);
        assert_eq!(arc_steps(0.0, 1.0, 0.01), 1);
        assert_eq!(arc_steps(1.0, f64::NAN, 0.01), 1);
    }

    #[test]
    fn point_count_matches_the_points_built() {
        for (b, tol) in [
            (0.0, 0.01),
            (1.0, 0.005),
            (-2.0, 0.001),
            (0.3, 5.0),
            (1e-14, 0.01),
        ] {
            let p = bulge_points([0.0, 0.0], [10.0, 3.0], b, tol);
            assert_eq!(
                p.len(),
                bulge_point_count([0.0, 0.0], [10.0, 3.0], b, tol),
                "{b} {tol}"
            );
        }
    }

    #[test]
    fn degenerate_bulge_is_a_plain_segment() {
        assert_eq!(bulge_points([0.0, 0.0], [1.0, 0.0], 0.0, 0.01).len(), 2);
        assert_eq!(bulge_points([1.0, 1.0], [1.0, 1.0], 1.0, 0.01).len(), 2);
        assert_eq!(
            bulge_points([0.0, 0.0], [1.0, 0.0], f64::NAN, 0.01).len(),
            2
        );
    }

    #[test]
    fn units_convert_exactly() {
        assert_eq!(Units::Feet.meters_per_unit(), Some(0.3048));
        assert!(Units::UsSurveyFeet.meters_per_unit().unwrap() > 0.3048);
        assert_eq!(Units::Unitless.meters_per_unit(), None);
    }
}
