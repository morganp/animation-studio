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
    fn rejects_bad_paths() {
        assert!(measure("").is_err());
        assert!(measure("M 0 0").is_err());
        assert!(measure("hello").is_err());
    }
}
