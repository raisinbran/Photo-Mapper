//! Turns the boundary loops of a solid fill into filled areas with holes, refusing any loop set
//! whose shape is not clear. A loop must be a simple ring (it never touches or crosses itself),
//! and no two loops may touch or cross. Nesting then decides which loops are holes; nothing is
//! guessed or repaired.

use super::{Fill, Pt};

/// Most boundary points one fill may have before it is reported instead of checked.
pub(crate) const MAX_FILL_POINTS: usize = 20_000;

/// How a fill treats loops inside loops (DXF hatch style).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Style {
    /// Alternate: the area between every second pair of nested loops is filled.
    Normal,
    /// Only the outermost area is filled; its first inner loops are holes and deeper ones ignored.
    Outer,
    /// Only the outermost loops are filled; every inner loop is ignored.
    Ignore,
}

/// Why a set of loops could not be filled.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// A loop touches or crosses itself or another loop, or encloses no area.
    BadShape,
    /// More boundary points than `MAX_FILL_POINTS`.
    TooComplex,
    /// The caller's budget of checks ran out.
    OutOfWork,
}

/// Takes `n` checks from the budget, or empties it and refuses.
fn spend(work: &mut usize, n: usize) -> Result<(), Refusal> {
    if n > *work {
        *work = 0;
        return Err(Refusal::OutOfWork);
    }
    *work -= n;
    Ok(())
}

/// Each filled area as its outer ring followed by its holes, in the order the outer rings came.
/// Repeated neighbouring points and a final point that repeats the first are dropped first.
/// Every comparison is charged to `work`, which is shared by all fills of one drawing.
pub(crate) fn areas(
    loops: Vec<Vec<Pt>>,
    style: Style,
    work: &mut usize,
) -> Result<Vec<(Vec<Pt>, Fill)>, Refusal> {
    let rings: Vec<Vec<Pt>> = loops.into_iter().map(tidy).collect();
    let points = rings.iter().map(Vec::len).sum::<usize>();
    if points > MAX_FILL_POINTS {
        return Err(Refusal::TooComplex);
    }
    spend(work, points)?;
    if rings.is_empty() || rings.iter().any(|r| r.len() < 3 || area(r) == 0.0) {
        return Err(Refusal::BadShape);
    }
    if crossings(&rings, work)? {
        return Err(Refusal::BadShape);
    }
    // With no touching, one vertex says whether a whole ring is inside another. A ring's box is
    // checked first, so only rings around the vertex cost a full test.
    let boxes: Vec<[f64; 4]> = rings.iter().map(|r| bounds(r)).collect();
    let mut inside: Vec<Vec<usize>> = Vec::with_capacity(rings.len());
    for i in 0..rings.len() {
        spend(work, rings.len())?;
        let p = rings[i][0];
        let mut around = Vec::new();
        for j in (0..rings.len()).filter(|&j| j != i) {
            let b = boxes[j];
            if p[0] > b[0] && p[0] < b[2] && p[1] > b[1] && p[1] < b[3] {
                spend(work, rings[j].len())?;
                if contains(&rings[j], p) {
                    around.push(j);
                }
            }
        }
        inside.push(around);
    }
    let depth = |i: usize| inside[i].len();
    // The ring directly around `i` is the containing ring that is itself deepest.
    let parent: Vec<Option<usize>> = (0..rings.len())
        .map(|i| inside[i].iter().copied().max_by_key(|&j| depth(j)))
        .collect();
    let role = |i: usize| match (style, depth(i)) {
        (Style::Normal, d) if d % 2 == 0 => Some(Fill::Outer),
        (Style::Normal, _) => Some(Fill::Hole),
        (_, 0) => Some(Fill::Outer),
        (Style::Outer, 1) => Some(Fill::Hole),
        _ => None,
    };
    let mut holes: Vec<Vec<usize>> = vec![Vec::new(); rings.len()];
    for hole in (0..rings.len()).filter(|&i| role(i) == Some(Fill::Hole)) {
        if let Some(p) = parent[hole] {
            holes[p].push(hole);
        }
    }
    let mut out = Vec::new();
    for outer in (0..rings.len()).filter(|&i| role(i) == Some(Fill::Outer)) {
        out.push((rings[outer].clone(), Fill::Outer));
        out.extend(holes[outer].iter().map(|&h| (rings[h].clone(), Fill::Hole)));
    }
    Ok(out)
}

fn tidy(mut ring: Vec<Pt>) -> Vec<Pt> {
    ring.dedup();
    while ring.len() > 1 && ring.first() == ring.last() {
        ring.pop();
    }
    ring
}

/// Smallest x, smallest y, largest x, largest y.
fn bounds(ring: &[Pt]) -> [f64; 4] {
    ring.iter().fold(
        [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        |b, p| {
            [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ]
        },
    )
}

/// Twice the signed area (shoelace).
fn area(ring: &[Pt]) -> f64 {
    (0..ring.len())
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum()
}

/// Even-odd test; `p` is never on the edge, because the rings were checked not to touch.
fn contains(ring: &[Pt], p: Pt) -> bool {
    let mut inside = false;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if p[0] < x {
                inside = !inside;
            }
        }
    }
    inside
}

fn orient(a: Pt, b: Pt, c: Pt) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn on_segment(a: Pt, b: Pt, p: Pt) -> bool {
    p[0] >= a[0].min(b[0])
        && p[0] <= a[0].max(b[0])
        && p[1] >= a[1].min(b[1])
        && p[1] <= a[1].max(b[1])
}

/// Whether two closed segments share any point, touching included.
fn meet(a: Pt, b: Pt, c: Pt, d: Pt) -> bool {
    let (o1, o2, o3, o4) = (
        orient(a, b, c),
        orient(a, b, d),
        orient(c, d, a),
        orient(c, d, b),
    );
    if o1 * o2 < 0.0 && o3 * o4 < 0.0 {
        return true;
    }
    (o1 == 0.0 && on_segment(a, b, c))
        || (o2 == 0.0 && on_segment(a, b, d))
        || (o3 == 0.0 && on_segment(c, d, a))
        || (o4 == 0.0 && on_segment(c, d, b))
}

/// Whether any two segments that are not neighbours on the same ring meet. Segments are swept
/// left to right by their x range, so only pairs that overlap in x are tested; each one is charged
/// to `work`.
fn crossings(rings: &[Vec<Pt>], work: &mut usize) -> Result<bool, Refusal> {
    struct Seg {
        ring: usize,
        index: usize,
        a: Pt,
        b: Pt,
    }
    let mut segs: Vec<Seg> = rings
        .iter()
        .enumerate()
        .flat_map(|(ring, pts)| {
            (0..pts.len()).map(move |index| Seg {
                ring,
                index,
                a: pts[index],
                b: pts[(index + 1) % pts.len()],
            })
        })
        .collect();
    segs.sort_by(|s, t| s.a[0].min(s.b[0]).total_cmp(&t.a[0].min(t.b[0])));
    let neighbours = |s: &Seg, t: &Seg| {
        let n = rings[s.ring].len();
        s.ring == t.ring && (s.index.abs_diff(t.index) == 1 || s.index.abs_diff(t.index) == n - 1)
    };
    let mut active: Vec<usize> = Vec::new();
    for i in 0..segs.len() {
        let s = &segs[i];
        let left = s.a[0].min(s.b[0]);
        spend(work, active.len() + 1)?;
        active.retain(|&j| segs[j].a[0].max(segs[j].b[0]) >= left);
        for &j in &active {
            let t = &segs[j];
            let y_overlap = s.a[1].min(s.b[1]) <= t.a[1].max(t.b[1])
                && t.a[1].min(t.b[1]) <= s.a[1].max(s.b[1]);
            if y_overlap && !neighbours(s, t) && meet(s.a, s.b, t.a, t.b) {
                return Ok(true);
            }
            // Neighbours always share their joint; they still must not fold back over each other.
            if neighbours(s, t) && rings[s.ring].len() > 3 && overlap(s.a, s.b, t.a, t.b) {
                return Ok(true);
            }
        }
        active.push(i);
    }
    Ok(false)
}

/// Whether two segments that share an end point also run along each other (a fold back).
fn overlap(a: Pt, b: Pt, c: Pt, d: Pt) -> bool {
    let shared = if a == c || a == d { a } else { b };
    let (p, q) = (
        if a == shared { b } else { a },
        if c == shared { d } else { c },
    );
    orient(shared, p, q) == 0.0
        && (p[0] - shared[0]) * (q[0] - shared[0]) + (p[1] - shared[1]) * (q[1] - shared[1]) > 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f64, y: f64, s: f64) -> Vec<Pt> {
        vec![[x, y], [x + s, y], [x + s, y + s], [x, y + s]]
    }

    fn fill(loops: Vec<Vec<Pt>>, style: Style) -> Result<Vec<(Vec<Pt>, Fill)>, Refusal> {
        let mut work = usize::MAX;
        areas(loops, style, &mut work)
    }

    fn roles(out: &[(Vec<Pt>, Fill)]) -> Vec<(f64, Fill)> {
        out.iter().map(|(r, f)| (r[0][0], *f)).collect()
    }

    #[test]
    fn nested_loops_alternate_by_style() {
        // Squares at 0 (size 10), 1 (size 8), 2 (size 6), plus a separate square at 20.
        let loops = || {
            vec![
                square(1.0, 1.0, 8.0),
                square(0.0, 0.0, 10.0),
                square(2.0, 2.0, 6.0),
                square(20.0, 0.0, 1.0),
            ]
        };
        let normal = fill(loops(), Style::Normal).unwrap();
        assert_eq!(
            roles(&normal),
            [
                (0.0, Fill::Outer),
                (1.0, Fill::Hole),
                (2.0, Fill::Outer),
                (20.0, Fill::Outer)
            ]
        );
        let outer = fill(loops(), Style::Outer).unwrap();
        assert_eq!(
            roles(&outer),
            [(0.0, Fill::Outer), (1.0, Fill::Hole), (20.0, Fill::Outer)]
        );
        let ignore = fill(loops(), Style::Ignore).unwrap();
        assert_eq!(roles(&ignore), [(0.0, Fill::Outer), (20.0, Fill::Outer)]);
    }

    #[test]
    fn two_holes_follow_their_own_outer_ring() {
        let out = fill(
            vec![
                square(1.0, 1.0, 2.0),
                square(0.0, 0.0, 10.0),
                square(5.0, 5.0, 2.0),
            ],
            Style::Normal,
        )
        .unwrap();
        assert_eq!(
            roles(&out),
            [(0.0, Fill::Outer), (1.0, Fill::Hole), (5.0, Fill::Hole)]
        );
    }

    #[test]
    fn repeated_points_and_a_closing_point_are_dropped() {
        let mut ring = square(0.0, 0.0, 1.0);
        ring.insert(1, [0.0, 0.0]);
        ring.push([0.0, 0.0]);
        let out = fill(vec![ring], Style::Normal).unwrap();
        assert_eq!(out[0].0, square(0.0, 0.0, 1.0));
    }

    #[test]
    fn unclear_shapes_are_refused() {
        let bowtie = vec![[0.0, 0.0], [1.0, 1.0], [1.0, 0.0], [0.0, 1.0]];
        let flat = vec![[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]];
        let fold = vec![[0.0, 0.0], [2.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
        let touching = vec![square(0.0, 0.0, 2.0), square(2.0, 0.0, 2.0)];
        let crossing = vec![square(0.0, 0.0, 2.0), square(1.0, 1.0, 2.0)];
        let inner_touch = vec![square(0.0, 0.0, 4.0), square(0.0, 1.0, 1.0)];
        for loops in [
            vec![bowtie],
            vec![flat],
            vec![fold],
            touching,
            crossing,
            inner_touch,
            vec![],
        ] {
            assert_eq!(
                fill(loops.clone(), Style::Normal),
                Err(Refusal::BadShape),
                "{loops:?}"
            );
        }
        let big: Vec<Pt> = (0..=MAX_FILL_POINTS)
            .map(|i| [i as f64, (i % 2) as f64])
            .collect();
        assert_eq!(fill(vec![big], Style::Normal), Err(Refusal::TooComplex));
    }

    #[test]
    fn checks_are_charged_to_a_shared_budget_refused_fills_included() {
        let loops = || vec![square(0.0, 0.0, 10.0), square(1.0, 1.0, 2.0)];
        let mut work = usize::MAX;
        areas(loops(), Style::Normal, &mut work).unwrap();
        let cost = usize::MAX - work;
        assert!(cost > 0);
        // Exactly enough for one fill: the second runs out and leaves nothing.
        let mut work = cost;
        assert!(areas(loops(), Style::Normal, &mut work).is_ok());
        assert_eq!(work, 0);
        let mut work = cost - 1;
        assert_eq!(
            areas(loops(), Style::Normal, &mut work),
            Err(Refusal::OutOfWork)
        );
        assert_eq!(work, 0);
        // A fill refused for its shape still spends what its checks cost.
        let mut work = usize::MAX;
        let crossing = vec![square(0.0, 0.0, 2.0), square(1.0, 1.0, 2.0)];
        assert_eq!(
            areas(crossing, Style::Normal, &mut work),
            Err(Refusal::BadShape)
        );
        assert!(work < usize::MAX);
    }

    #[test]
    fn rings_far_apart_skip_the_full_containment_test() {
        // Ten squares in a column: each vertex is outside every other ring's box, so the
        // containment pass costs one check per pair, not one per edge.
        let column: Vec<Vec<Pt>> = (0..10)
            .map(|i| square(0.0, 3.0 * f64::from(i), 1.0))
            .collect();
        let mut work = usize::MAX;
        assert_eq!(
            areas(column.clone(), Style::Normal, &mut work)
                .unwrap()
                .len(),
            10
        );
        let spent = usize::MAX - work;
        let mut sweep = usize::MAX;
        assert_eq!(crossings(&column, &mut sweep), Ok(false));
        assert_eq!(spent, 40 + (usize::MAX - sweep) + 10 * 10);
    }
}
