//! Lowers a validated scene into a timeline: a flat element list and one
//! merged keyframe track per (target, property). Presets become tracks and
//! scenes become groups with opacity tracks, so everything after this point
//! only knows elements and tracks.

use std::collections::HashMap;

use crate::spec::{
    Canvas, Ease, Edge, Element, Group, Keyframe, Preset, PresetKind, Property, Scene, Track,
    Transition, Value,
};
use crate::validate::Issue;

const TIME_EPSILON: f64 = 1e-9;

/// A compiled scene, ready to evaluate at any time.
#[derive(Debug, Clone, PartialEq)]
pub struct Timeline {
    pub canvas: Canvas,
    /// Elements in paint order, in their static state.
    pub elements: Vec<Element>,
    /// One track per (target, property), keyframes strictly increasing in time.
    pub tracks: Vec<Track>,
}

/// The id of the group that holds scene `index`.
pub fn scene_id(scene: &crate::spec::SceneBlock, index: usize) -> String {
    // A colon cannot appear in a user id, so generated ids never clash.
    scene.id.clone().unwrap_or_else(|| format!("scene:{index}"))
}

/// Keyframes for one (target, property) from one source in the document.
struct Piece {
    target: String,
    property: Property,
    keyframes: Vec<Keyframe>,
    origin: String,
}

fn index_elements<'a>(elements: &'a [Element], out: &mut HashMap<&'a str, &'a Element>) {
    for el in elements {
        if let Some(id) = el.common().id {
            out.insert(id, el);
        }
        if let Element::Group(g) = el {
            index_elements(&g.children, out);
        }
    }
}

fn pair(property: Property, t0: f64, t1: f64, from: f64, to: f64, ease: Ease) -> (Property, Vec<Keyframe>) {
    (
        property,
        vec![
            Keyframe { t: t0, value: Value::Number(from), ease: None },
            Keyframe { t: t1, value: Value::Number(to), ease: Some(ease) },
        ],
    )
}

/// Expands a preset into keyframes. `offset` is the start of its scene.
fn expand(preset: &Preset, element: &Element, offset: f64) -> Vec<(Property, Vec<Keyframe>)> {
    use Property as P;
    let ease = preset.ease.unwrap_or(Ease::EaseInOut);
    let t0 = offset + preset.start;
    let t1 = t0 + preset.duration;
    let base = |p: Property| element.number(p).unwrap_or(0.0);
    let go = |p: Property, from: f64, to: f64| pair(p, t0, t1, from, to, ease);

    match preset.kind {
        PresetKind::FadeIn => vec![go(P::Opacity, 0.0, base(P::Opacity))],
        PresetKind::FadeOut => vec![go(P::Opacity, base(P::Opacity), 0.0)],
        PresetKind::SlideIn | PresetKind::SlideOut => {
            let mut out = Vec::new();
            for (property, delta) in [(P::TranslateX, preset.dx), (P::TranslateY, preset.dy)] {
                let delta = delta.unwrap_or(0.0);
                if delta != 0.0 {
                    let home = base(property);
                    out.push(if preset.kind == PresetKind::SlideIn {
                        go(property, home + delta, home)
                    } else {
                        go(property, home, home + delta)
                    });
                }
            }
            out
        }
        PresetKind::DrawOn => vec![go(P::DrawProgress, 0.0, 1.0)],
        PresetKind::FollowPath => vec![go(P::PathProgress, 0.0, 1.0)],
        PresetKind::Grow => match element {
            Element::Rect(r) => match preset.from.unwrap_or(Edge::Bottom) {
                Edge::Bottom => {
                    vec![go(P::Height, 0.0, r.height), go(P::Y, r.y + r.height, r.y)]
                }
                Edge::Top => vec![go(P::Height, 0.0, r.height)],
                Edge::Left => vec![go(P::Width, 0.0, r.width)],
                Edge::Right => vec![go(P::Width, 0.0, r.width), go(P::X, r.x + r.width, r.x)],
            },
            Element::Circle(c) => vec![go(P::R, 0.0, c.r)],
            _ => vec![go(P::Scale, 0.0, base(P::Scale))],
        },
    }
}

fn push_keyframe(keyframes: &mut Vec<Keyframe>, t: f64, value: f64, ease: Option<Ease>) {
    if keyframes.last().is_some_and(|k| (k.t - t).abs() <= TIME_EPSILON) {
        return;
    }
    keyframes.push(Keyframe { t, value: Value::Number(value), ease });
}

/// Compiles a scene that has already passed `validate`. Fails only when
/// animations of the same property overlap in time.
pub fn compile(scene: &Scene) -> Result<Timeline, Vec<Issue>> {
    let mut by_id = HashMap::new();
    index_elements(&scene.elements, &mut by_id);
    for block in &scene.scenes {
        index_elements(&block.elements, &mut by_id);
    }

    let mut pieces: Vec<Piece> = Vec::new();
    let add_tracks = |pieces: &mut Vec<Piece>, path: &str, tracks: &[Track], offset: f64| {
        for (i, track) in tracks.iter().enumerate() {
            pieces.push(Piece {
                target: track.target.clone(),
                property: track.property,
                keyframes: track
                    .keyframes
                    .iter()
                    .map(|k| Keyframe { t: k.t + offset, ..k.clone() })
                    .collect(),
                origin: format!("{path}[{i}]"),
            });
        }
    };
    let add_presets = |pieces: &mut Vec<Piece>, path: &str, presets: &[Preset], offset: f64| {
        for (i, preset) in presets.iter().enumerate() {
            let Some(element) = by_id.get(preset.target.as_str()) else { continue };
            for (property, keyframes) in expand(preset, element, offset) {
                pieces.push(Piece {
                    target: preset.target.clone(),
                    property,
                    keyframes,
                    origin: format!("{path}[{i}]"),
                });
            }
        }
    };

    add_tracks(&mut pieces, "tracks", &scene.tracks, 0.0);
    add_presets(&mut pieces, "presets", &scene.presets, 0.0);

    let mut elements = scene.elements.clone();
    let count = scene.scenes.len();
    let mut starts = Vec::with_capacity(count);
    let mut clock = 0.0;
    for block in &scene.scenes {
        starts.push(clock);
        clock += block.duration;
    }
    let half_fade = |index: usize| match scene.scenes[index].transition {
        Some(Transition::Crossfade { duration }) => duration / 2.0,
        None => 0.0,
    };

    for (i, block) in scene.scenes.iter().enumerate() {
        let id = scene_id(block, i);
        let path = format!("scenes[{i}]");
        add_tracks(&mut pieces, &format!("{path}.tracks"), &block.tracks, starts[i]);
        add_presets(&mut pieces, &format!("{path}.presets"), &block.presets, starts[i]);

        if count > 1 {
            let mut keyframes = Vec::new();
            if i == 0 {
                push_keyframe(&mut keyframes, 0.0, 1.0, None);
            } else {
                let (boundary, half) = (starts[i], half_fade(i));
                if half > 0.0 {
                    push_keyframe(&mut keyframes, boundary - half, 0.0, None);
                    push_keyframe(&mut keyframes, boundary + half, 1.0, None);
                } else {
                    push_keyframe(&mut keyframes, 0.0, 0.0, None);
                    push_keyframe(&mut keyframes, boundary, 1.0, Some(Ease::StepEnd));
                }
            }
            if i + 1 < count {
                let (boundary, half) = (starts[i + 1], half_fade(i + 1));
                if half > 0.0 {
                    push_keyframe(&mut keyframes, boundary - half, 1.0, None);
                    push_keyframe(&mut keyframes, boundary + half, 0.0, None);
                } else {
                    push_keyframe(&mut keyframes, boundary, 0.0, Some(Ease::StepEnd));
                }
            }
            pieces.push(Piece {
                target: id.clone(),
                property: Property::Opacity,
                keyframes,
                origin: path.clone(),
            });
        }

        elements.push(Element::Group(Group {
            id: Some(id),
            children: block.elements.clone(),
            // The static state shows the first scene only.
            opacity: (i > 0).then_some(0.0),
            translate_x: None,
            translate_y: None,
            rotate: None,
            scale: None,
            origin_x: None,
            origin_y: None,
            along_path: None,
            path_progress: None,
        }));
    }

    // Merge the pieces of each (target, property) into one track.
    let mut order: Vec<(String, Property)> = Vec::new();
    let mut grouped: HashMap<(String, Property), Vec<Piece>> = HashMap::new();
    for piece in pieces {
        let key = (piece.target.clone(), piece.property);
        if !grouped.contains_key(&key) {
            order.push(key.clone());
        }
        grouped.entry(key).or_default().push(piece);
    }

    let mut issues = Vec::new();
    let mut tracks = Vec::with_capacity(order.len());
    for key in order {
        let mut parts = grouped.remove(&key).unwrap_or_default();
        parts.sort_by(|a, b| a.keyframes[0].t.total_cmp(&b.keyframes[0].t));
        let mut merged: Vec<Keyframe> = Vec::new();
        let mut previous_origin = String::new();
        for part in parts {
            let mut keyframes = part.keyframes;
            if let Some(last) = merged.last() {
                let first = &keyframes[0];
                let touching = (first.t - last.t).abs() <= TIME_EPSILON;
                if first.t < last.t - TIME_EPSILON || (touching && first.value != last.value) {
                    issues.push(Issue {
                        path: part.origin.clone(),
                        message: format!(
                            "overlaps {previous_origin}: both animate \"{}\" {} at {}s",
                            key.0,
                            key.1.name(),
                            first.t
                        ),
                    });
                    continue;
                }
                if touching {
                    keyframes.remove(0);
                } else {
                    // Hold the earlier value until this piece starts.
                    keyframes[0].ease = Some(Ease::StepEnd);
                }
            }
            merged.extend(keyframes);
            previous_origin = part.origin;
        }
        tracks.push(Track { target: key.0, property: key.1, keyframes: merged });
    }

    if issues.is_empty() {
        Ok(Timeline { canvas: scene.canvas.clone(), elements, tracks })
    } else {
        Err(issues)
    }
}
