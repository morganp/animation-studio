//! Evaluates a timeline at a time: a pure function of (timeline, t), so any
//! frame can be produced on its own and in any order.

use crate::compile::Timeline;
use crate::spec::{Ease, Element, Keyframe, Property, Track, Value};
use crate::{color, ease, geom};

/// The value of a track at a time.
#[derive(Debug, Clone, PartialEq)]
pub enum Sample {
    Number(f64),
    Text(String),
}

/// Where a time falls in a keyframe list: on or outside the ends, or
/// between two keyframes with eased progress `u`.
enum Position<'a> {
    Hold(&'a Keyframe),
    Between(&'a Keyframe, &'a Keyframe, f64),
}

fn locate(keyframes: &[Keyframe], t: f64) -> Position<'_> {
    let first = &keyframes[0];
    let last = &keyframes[keyframes.len() - 1];
    if t <= first.t {
        return Position::Hold(first);
    }
    if t >= last.t {
        return Position::Hold(last);
    }
    // The first keyframe at or after t; its ease shapes the segment into it.
    let next = keyframes.partition_point(|k| k.t < t);
    let (a, b) = (&keyframes[next - 1], &keyframes[next]);
    let linear = (t - a.t) / (b.t - a.t);
    Position::Between(a, b, ease::apply(b.ease.unwrap_or(Ease::Linear), linear))
}

fn blend(property: Property, a: &Value, b: &Value, u: f64) -> Sample {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => Sample::Number(x + (y - x) * u),
        (Value::Text(x), Value::Text(y)) if property == Property::D => {
            match (geom::outline(x), geom::outline(y)) {
                (Ok(from), Ok(to)) => Sample::Text(from.blend(&to, u).d()),
                _ => Sample::Text(x.clone()),
            }
        }
        (Value::Text(x), Value::Text(y)) => match (color::parse(x), color::parse(y)) {
            (Some(from), Some(to)) => Sample::Text(color::format(color::mix(from, to, u))),
            _ => Sample::Text(x.clone()),
        },
        // Validation rejects mixed kinds; hold the first value if it ever happens.
        (Value::Number(x), _) => Sample::Number(*x),
        (Value::Text(x), _) => Sample::Text(x.clone()),
    }
}

fn hold(property: Property, value: &Value) -> Sample {
    match value {
        Value::Number(v) => Sample::Number(*v),
        // A morphed path is always drawn as its sampled outline, so it does
        // not change shape slightly when a keyframe is reached.
        Value::Text(d) if property == Property::D => match geom::outline(d) {
            Ok(outline) => Sample::Text(outline.d()),
            Err(_) => Sample::Text(d.clone()),
        },
        Value::Text(c) => Sample::Text(color::parse(c).map(color::format).unwrap_or_else(|| c.clone())),
    }
}

/// The value of one track at time `t`.
pub fn sample(track: &Track, t: f64) -> Sample {
    match locate(&track.keyframes, t) {
        Position::Hold(k) => hold(track.property, &k.value),
        Position::Between(a, b, u) => {
            if u <= 0.0 {
                hold(track.property, &a.value)
            } else if u >= 1.0 {
                hold(track.property, &b.value)
            } else {
                blend(track.property, &a.value, &b.value, u)
            }
        }
    }
}

fn find_mut<'a>(elements: &'a mut [Element], id: &str) -> Option<&'a mut Element> {
    for el in elements {
        if el.common().id == Some(id) {
            return Some(el);
        }
        if let Element::Group(g) = el
            && let Some(found) = find_mut(&mut g.children, id)
        {
            return Some(found);
        }
    }
    None
}

impl Timeline {
    /// The elements with every track applied at time `t` (seconds).
    pub fn at(&self, t: f64) -> Vec<Element> {
        let mut elements = self.elements.clone();
        for track in &self.tracks {
            if track.keyframes.is_empty() {
                continue;
            }
            let Some(element) = find_mut(&mut elements, &track.target) else { continue };
            match sample(track, t) {
                Sample::Number(v) => element.set_number(track.property, v),
                Sample::Text(v) => element.set_text(track.property, v),
            }
        }
        elements
    }

    /// Number of frames: fps x duration, rounded to the nearest frame.
    pub fn frame_count(&self) -> u64 {
        (f64::from(self.canvas.fps) * self.canvas.duration).round() as u64
    }

    /// The time of frame `index`.
    pub fn frame_time(&self, index: u64) -> f64 {
        index as f64 / f64::from(self.canvas.fps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(property: Property, keyframes: Vec<(f64, Value, Option<Ease>)>) -> Track {
        Track {
            target: "a".into(),
            property,
            keyframes: keyframes.into_iter().map(|(t, value, ease)| Keyframe { t, value, ease }).collect(),
        }
    }

    #[test]
    fn numbers_hold_and_interpolate() {
        let tr = track(
            Property::X,
            vec![(1.0, Value::Number(10.0), None), (2.0, Value::Number(20.0), None)],
        );
        assert_eq!(sample(&tr, 0.0), Sample::Number(10.0));
        assert_eq!(sample(&tr, 1.5), Sample::Number(15.0));
        assert_eq!(sample(&tr, 9.0), Sample::Number(20.0));
    }

    #[test]
    fn steps_jump_at_the_right_time() {
        let end = track(
            Property::Opacity,
            vec![(0.0, Value::Number(0.0), None), (1.0, Value::Number(1.0), Some(Ease::StepEnd))],
        );
        assert_eq!(sample(&end, 0.99), Sample::Number(0.0));
        assert_eq!(sample(&end, 1.0), Sample::Number(1.0));
        let start = track(
            Property::Opacity,
            vec![(0.0, Value::Number(0.0), None), (1.0, Value::Number(1.0), Some(Ease::StepStart))],
        );
        assert_eq!(sample(&start, 0.0), Sample::Number(0.0));
        assert_eq!(sample(&start, 0.01), Sample::Number(1.0));
    }

    #[test]
    fn colours_and_paths_blend() {
        let fill = track(
            Property::Fill,
            vec![(0.0, Value::Text("#000".into()), None), (1.0, Value::Text("#fff".into()), None)],
        );
        assert_eq!(sample(&fill, 0.0), Sample::Text("#000000".into()));
        assert_eq!(sample(&fill, 1.0), Sample::Text("#ffffff".into()));
        let Sample::Text(mid) = sample(&fill, 0.5) else { panic!() };
        assert!(mid != "#000000" && mid != "#ffffff");

        let d = track(
            Property::D,
            vec![
                (0.0, Value::Text("M 0 0 L 10 0".into()), None),
                (1.0, Value::Text("M 0 10 L 10 10".into()), None),
            ],
        );
        let Sample::Text(mid) = sample(&d, 0.5) else { panic!() };
        assert!(mid.starts_with("M0 5L"), "{mid}");
    }
}
