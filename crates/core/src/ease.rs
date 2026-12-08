//! Easing. Every non-step ease is a cubic bezier, the same model SMIL
//! `keySplines` and CSS `cubic-bezier()` use.

use crate::spec::Ease;

/// The bezier control points [x1, y1, x2, y2] of an ease, or `None` for steps.
pub fn control_points(ease: Ease) -> Option<[f64; 4]> {
    match ease {
        Ease::Linear => Some([0.0, 0.0, 1.0, 1.0]),
        Ease::EaseIn => Some([0.32, 0.0, 0.67, 0.0]),
        Ease::EaseOut => Some([0.33, 1.0, 0.68, 1.0]),
        Ease::EaseInOut => Some([0.65, 0.0, 0.35, 1.0]),
        Ease::CubicBezier(p) => Some(p),
        Ease::StepStart | Ease::StepEnd => None,
    }
}

/// Maps linear progress `u` (0 to 1) through an ease.
pub fn apply(ease: Ease, u: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    match ease {
        Ease::Linear => u,
        Ease::StepStart => {
            if u > 0.0 { 1.0 } else { 0.0 }
        }
        Ease::StepEnd => {
            if u >= 1.0 { 1.0 } else { 0.0 }
        }
        other => bezier(control_points(other).expect("not a step"), u),
    }
}

/// One coordinate of a cubic bezier from 0 to 1 with inner control values a and b.
fn axis(a: f64, b: f64, s: f64) -> f64 {
    let inv = 1.0 - s;
    3.0 * inv * inv * s * a + 3.0 * inv * s * s * b + s * s * s
}

/// Solves the bezier for y at a given x by bisection. x is monotonic because
/// x1 and x2 are within 0 to 1.
fn bezier(p: [f64; 4], x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    for _ in 0..48 {
        let mid = (lo + hi) / 2.0;
        if axis(p[0], p[2], mid) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    axis(p[1], p[3], (lo + hi) / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints_and_midpoints() {
        for ease in [Ease::Linear, Ease::EaseIn, Ease::EaseOut, Ease::EaseInOut] {
            assert_eq!(apply(ease, 0.0), 0.0);
            assert_eq!(apply(ease, 1.0), 1.0);
        }
        assert!((apply(Ease::EaseInOut, 0.5) - 0.5).abs() < 1e-9);
        assert!(apply(Ease::EaseIn, 0.5) < 0.2);
        assert!(apply(Ease::EaseOut, 0.5) > 0.8);
        assert!((apply(Ease::CubicBezier([0.0, 0.0, 1.0, 1.0]), 0.3) - 0.3).abs() < 1e-9);
    }

    #[test]
    fn steps() {
        assert_eq!(apply(Ease::StepEnd, 0.999), 0.0);
        assert_eq!(apply(Ease::StepEnd, 1.0), 1.0);
        assert_eq!(apply(Ease::StepStart, 0.0), 0.0);
        assert_eq!(apply(Ease::StepStart, 0.001), 1.0);
    }
}
