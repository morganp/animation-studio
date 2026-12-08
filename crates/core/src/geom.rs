//! Path measurement: total length and the point at a fraction of the length.

use kurbo::{BezPath, ParamCurve, ParamCurveArclen, PathSeg};

const ACCURACY: f64 = 1e-4;

/// A parsed path with the arc length of each segment.
pub struct Measured {
    path: BezPath,
    segments: Vec<(PathSeg, f64)>,
    length: f64,
}

/// Parses SVG path data and measures it. Fails if the data does not parse,
/// does not start with a move, or has no segments.
pub fn measure(d: &str) -> Result<Measured, String> {
    let path = BezPath::from_svg(d).map_err(|e| format!("invalid path data: {e}"))?;
    let segments: Vec<(PathSeg, f64)> =
        path.segments().map(|s| (s, s.arclen(ACCURACY))).collect();
    if segments.is_empty() {
        return Err("path has no segments".to_string());
    }
    let length: f64 = segments.iter().map(|(_, l)| l).sum();
    if !length.is_finite() {
        return Err("path length is not finite".to_string());
    }
    Ok(Measured { path, segments, length })
}

impl Measured {
    /// Total arc length.
    pub fn length(&self) -> f64 {
        self.length
    }

    /// The path data in a normalised form.
    pub fn d(&self) -> String {
        self.path.to_svg()
    }

    /// The point at `progress` (0 to 1) of the total length.
    pub fn point_at(&self, progress: f64) -> (f64, f64) {
        let mut remaining = progress.clamp(0.0, 1.0) * self.length;
        for (i, (seg, len)) in self.segments.iter().enumerate() {
            let last = i + 1 == self.segments.len();
            if remaining <= *len || last {
                let t = if *len > 0.0 {
                    seg.inv_arclen(remaining.min(*len), ACCURACY)
                } else {
                    0.0
                };
                let p = seg.eval(t);
                return (p.x, p.y);
            }
            remaining -= len;
        }
        unreachable!("measure() guarantees at least one segment")
    }
}

/// Number of points a path is sampled to for morphing.
pub const MORPH_POINTS: usize = 128;

/// An outline sampled at equal steps of arc length.
#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    pub points: Vec<(f64, f64)>,
    pub closed: bool,
}

/// Samples a single-subpath path to `MORPH_POINTS` points. A closed path
/// (one ending in Z) does not repeat its first point.
pub fn outline(d: &str) -> Result<Outline, String> {
    let measured = measure(d)?;
    let moves =
        measured.path.elements().iter().filter(|e| matches!(e, kurbo::PathEl::MoveTo(_))).count();
    if moves != 1 {
        return Err("a morphed path must be a single subpath (one M command)".to_string());
    }
    let closed = matches!(measured.path.elements().last(), Some(kurbo::PathEl::ClosePath));
    let steps = if closed { MORPH_POINTS } else { MORPH_POINTS - 1 };
    let points = (0..MORPH_POINTS).map(|i| measured.point_at(i as f64 / steps as f64)).collect();
    Ok(Outline { points, closed })
}

impl Outline {
    /// Linear blend of two outlines, point by point. The result is closed
    /// only if both are.
    pub fn blend(&self, other: &Outline, u: f64) -> Outline {
        let points = self
            .points
            .iter()
            .zip(&other.points)
            .map(|(a, b)| (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u))
            .collect();
        Outline { points, closed: self.closed && other.closed }
    }

    /// The outline as path data, with coordinates rounded to two decimals.
    pub fn d(&self) -> String {
        let mut out = String::with_capacity(self.points.len() * 14);
        for (i, (x, y)) in self.points.iter().enumerate() {
            out.push_str(if i == 0 { "M" } else { "L" });
            out.push_str(&format!("{} {}", round2(*x), round2(*y)));
        }
        if self.closed {
            out.push('Z');
        }
        out
    }
}

fn round2(v: f64) -> f64 {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 { 0.0 } else { r }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_a_polyline() {
        let m = measure("M 0 0 L 30 0 L 30 40").unwrap();
        assert!((m.length() - 70.0).abs() < 1e-6);
        let (x, y) = m.point_at(0.5);
        assert!((x - 30.0).abs() < 1e-3 && (y - 5.0).abs() < 1e-3);
        assert_eq!(m.point_at(0.0), (0.0, 0.0));
        let (x, y) = m.point_at(1.0);
        assert!((x - 30.0).abs() < 1e-3 && (y - 40.0).abs() < 1e-3);
    }

    #[test]
    fn samples_and_blends_outlines() {
        let square = outline("M 0 0 L 10 0 L 10 10 L 0 10 Z").unwrap();
        assert!(square.closed);
        assert_eq!(square.points.len(), MORPH_POINTS);
        assert_eq!(square.points[0], (0.0, 0.0));
        let big = outline("M 0 0 L 20 0 L 20 20 L 0 20 Z").unwrap();
        let mid = square.blend(&big, 0.5);
        let (x, y) = mid.points[MORPH_POINTS / 2];
        assert!((x - 15.0).abs() < 1e-3 && (y - 15.0).abs() < 1e-3);
        assert!(mid.d().starts_with("M0 0L") && mid.d().ends_with('Z'));

        let open = outline("M 0 0 L 127 0").unwrap();
        assert!(!open.closed);
        assert!((open.points[127].0 - 127.0).abs() < 1e-6);
        assert!(outline("M 0 0 L 1 1 M 5 5 L 6 6").is_err());
    }

    #[test]
    fn rejects_bad_paths() {
        assert!(measure("").is_err());
        assert!(measure("M 0 0").is_err());
        assert!(measure("hello").is_err());
    }
}
