//! Semantic validation. serde has already rejected unknown fields and wrong
//! types; this checks ranges, references, caps and font coverage, and
//! reports every problem it finds, each with a path into the document.

use std::collections::HashMap;

use serde::Serialize;

use crate::spec::{
    Ease, Element, Kind, Preset, PresetKind, Scene, Track, Transition, Value, ValueKind,
    SPEC_VERSION,
};
use crate::{color, fonts, geom};

/// Hard caps. They bound CPU, memory and output size for untrusted input.
pub mod limits {
    pub const MAX_SPEC_BYTES: usize = 1_000_000;
    pub const MIN_SIDE: u32 = 16;
    pub const MAX_WIDTH: u32 = 1920;
    pub const MAX_HEIGHT: u32 = 1080;
    pub const MAX_FPS: u32 = 60;
    pub const MAX_DURATION: f64 = 60.0;
    pub const MAX_FRAMES: u64 = 3600;
    pub const MAX_ELEMENTS: usize = 500;
    pub const MAX_GROUP_DEPTH: usize = 8;
    pub const MAX_TRACKS: usize = 1000;
    pub const MAX_KEYFRAMES_PER_TRACK: usize = 200;
    pub const MAX_SCENES: usize = 50;
    pub const MAX_TEXT_CHARS: usize = 500;
    pub const MAX_PATH_BYTES: usize = 20_000;
    pub const MAX_COORDINATE: f64 = 1.0e6;
    pub const MAX_ID_LEN: usize = 64;
}

/// One validation problem.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Issue {
    /// Where in the document, for example `elements[2].children[0].fill`.
    pub path: String,
    pub message: String,
}

/// What validation knows about an element with an id.
#[derive(Clone, Copy)]
struct Known {
    kind: Kind,
    has_along_path: bool,
}

struct Checker<'a> {
    issues: Vec<Issue>,
    ids: HashMap<&'a str, Known>,
    elements: usize,
    tracks: usize,
}

impl<'a> Checker<'a> {
    fn issue(&mut self, path: impl Into<String>, message: impl Into<String>) {
        self.issues.push(Issue { path: path.into(), message: message.into() });
    }

    fn number(&mut self, path: &str, kind: ValueKind, v: f64) {
        if !v.is_finite() || v.abs() > limits::MAX_COORDINATE {
            self.issue(path, format!("must be a number within ±{}", limits::MAX_COORDINATE));
            return;
        }
        match kind {
            ValueKind::Size if v < 0.0 => self.issue(path, "must not be negative"),
            ValueKind::Unit if !(0.0..=1.0).contains(&v) => self.issue(path, "must be from 0 to 1"),
            _ => {}
        }
    }

    fn opt(&mut self, path: &str, name: &str, kind: ValueKind, v: Option<f64>) {
        if let Some(v) = v {
            self.number(&format!("{path}.{name}"), kind, v);
        }
    }

    fn paint(&mut self, path: &str, name: &str, v: Option<&str>) {
        if let Some(v) = v
            && color::normalise_paint(v).is_none()
        {
            self.issue(
                format!("{path}.{name}"),
                format!("\"{v}\" is not a colour; use \"#rgb\", \"#rrggbb\" or \"none\""),
            );
        }
    }

    fn ease(&mut self, path: &str, ease: Option<Ease>) {
        if let Some(Ease::CubicBezier(p)) = ease {
            let finite = p.iter().all(|v| v.is_finite() && v.abs() <= 10.0);
            if !finite || !(0.0..=1.0).contains(&p[0]) || !(0.0..=1.0).contains(&p[2]) {
                self.issue(path, "cubicBezier is [x1, y1, x2, y2] with x1 and x2 from 0 to 1");
            }
        }
    }

    fn path_data(&mut self, path: &str, d: &str, morph: bool) {
        if d.len() > limits::MAX_PATH_BYTES {
            self.issue(path, format!("longer than {} bytes", limits::MAX_PATH_BYTES));
            return;
        }
        let result = if morph { geom::outline(d).map(|_| ()) } else { geom::measure(d).map(|_| ()) };
        if let Err(message) = result {
            self.issue(path, message);
        }
    }

    fn id(&mut self, path: &str, id: &'a str, known: Known) {
        let mut chars = id.chars();
        let ok = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            && id.len() <= limits::MAX_ID_LEN;
        if !ok {
            self.issue(
                format!("{path}.id"),
                "must start with a letter and use only letters, digits, \"_\" and \"-\" (at most 64)",
            );
        }
        if self.ids.insert(id, known).is_some() {
            self.issue(format!("{path}.id"), format!("duplicate id \"{id}\""));
        }
    }

    fn elements(&mut self, path: &str, elements: &'a [Element], depth: usize) {
        for (i, el) in elements.iter().enumerate() {
            self.element(&format!("{path}[{i}]"), el, depth);
        }
    }

    fn element(&mut self, path: &str, el: &'a Element, depth: usize) {
        use ValueKind::{Number, Size, Unit};

        self.elements += 1;
        let c = el.common();
        if let Some(id) = c.id {
            self.id(path, id, Known { kind: el.kind(), has_along_path: c.along_path.is_some() });
        }
        self.paint(path, "fill", c.fill);
        self.paint(path, "stroke", c.stroke);
        self.opt(path, "strokeWidth", Size, c.stroke_width);
        self.opt(path, "opacity", Unit, c.opacity);
        self.opt(path, "translateX", Number, c.translate_x);
        self.opt(path, "translateY", Number, c.translate_y);
        self.opt(path, "rotate", Number, c.rotate);
        self.opt(path, "scale", Size, c.scale);
        self.opt(path, "originX", Number, c.origin_x);
        self.opt(path, "originY", Number, c.origin_y);
        self.opt(path, "pathProgress", Unit, c.path_progress);
        if c.path_progress.is_some() && c.along_path.is_none() {
            self.issue(format!("{path}.pathProgress"), "needs alongPath to be set");
        }

        match el {
            Element::Rect(e) => {
                self.number(&format!("{path}.x"), Number, e.x);
                self.number(&format!("{path}.y"), Number, e.y);
                self.number(&format!("{path}.width"), Size, e.width);
                self.number(&format!("{path}.height"), Size, e.height);
                self.opt(path, "rx", Size, e.rx);
            }
            Element::Circle(e) => {
                self.number(&format!("{path}.cx"), Number, e.cx);
                self.number(&format!("{path}.cy"), Number, e.cy);
                self.number(&format!("{path}.r"), Size, e.r);
            }
            Element::Line(e) => {
                self.number(&format!("{path}.x1"), Number, e.x1);
                self.number(&format!("{path}.y1"), Number, e.y1);
                self.number(&format!("{path}.x2"), Number, e.x2);
                self.number(&format!("{path}.y2"), Number, e.y2);
            }
            Element::Path(e) => {
                self.opt(path, "drawProgress", Unit, e.draw_progress);
                self.path_data(&format!("{path}.d"), &e.d, false);
            }
            Element::Text(e) => {
                self.number(&format!("{path}.x"), Number, e.x);
                self.number(&format!("{path}.y"), Number, e.y);
                self.number(&format!("{path}.fontSize"), Size, e.font_size);
                self.text(&format!("{path}.text"), &e.text);
            }
            Element::Group(e) => {
                if depth >= limits::MAX_GROUP_DEPTH {
                    self.issue(
                        path,
                        format!("groups nested deeper than {}", limits::MAX_GROUP_DEPTH),
                    );
                } else {
                    self.elements(&format!("{path}.children"), &e.children, depth + 1);
                }
            }
        }
    }

    fn text(&mut self, path: &str, text: &str) {
        if text.chars().count() > limits::MAX_TEXT_CHARS {
            self.issue(path, format!("longer than {} characters", limits::MAX_TEXT_CHARS));
            return;
        }
        if let Some(c) = text.chars().find(|c| c.is_control()) {
            self.issue(
                path,
                format!("contains control character U+{:04X}; text is one line", c as u32),
            );
            return;
        }
        if let Err(c) = fonts::runs(text) {
            self.issue(
                path,
                format!("character '{c}' (U+{:04X}) is not in the bundled fonts", c as u32),
            );
        }
    }

    fn along_paths(&mut self, path: &str, elements: &'a [Element]) {
        for (i, el) in elements.iter().enumerate() {
            let here = format!("{path}[{i}]");
            if let Some(target) = el.common().along_path {
                match self.ids.get(target).map(|k| k.kind) {
                    Some(Kind::Path) => {}
                    Some(kind) => self.issue(
                        format!("{here}.alongPath"),
                        format!("\"{target}\" is a {}, not a path", kind.name()),
                    ),
                    None => self.issue(
                        format!("{here}.alongPath"),
                        format!("no element has id \"{target}\""),
                    ),
                }
            }
            if let Element::Group(g) = el {
                self.along_paths(&format!("{here}.children"), &g.children);
            }
        }
    }

    /// Looks up a target id, reporting an issue if no element has it.
    fn target(&mut self, path: &str, target: &str) -> Option<Known> {
        let known = self.ids.get(target).copied();
        if known.is_none() {
            self.issue(format!("{path}.target"), format!("no element has id \"{target}\""));
        }
        known
    }

    fn tracks(&mut self, path: &str, tracks: &'a [Track], duration: f64) {
        self.tracks += tracks.len();
        for (i, track) in tracks.iter().enumerate() {
            self.track(&format!("{path}[{i}]"), track, duration);
        }
    }

    fn track(&mut self, path: &str, track: &'a Track, duration: f64) {
        let name = track.property.name();
        let value_kind = match self.target(path, &track.target) {
            None => None,
            Some(known) => match track.property.kind_on(known.kind) {
                None => {
                    self.issue(
                        format!("{path}.property"),
                        format!("a {} has no property \"{name}\"", known.kind.name()),
                    );
                    None
                }
                Some(_) if name == "pathProgress" && !known.has_along_path => {
                    self.issue(
                        format!("{path}.property"),
                        format!("\"{}\" has no alongPath, so pathProgress does nothing", track.target),
                    );
                    None
                }
                some => some,
            },
        };

        if track.keyframes.is_empty() {
            self.issue(format!("{path}.keyframes"), "needs at least one keyframe");
        }
        if track.keyframes.len() > limits::MAX_KEYFRAMES_PER_TRACK {
            self.issue(
                format!("{path}.keyframes"),
                format!("more than {} keyframes", limits::MAX_KEYFRAMES_PER_TRACK),
            );
            return;
        }

        let mut previous = f64::NEG_INFINITY;
        for (i, k) in track.keyframes.iter().enumerate() {
            let here = format!("{path}.keyframes[{i}]");
            if !k.t.is_finite() || k.t < 0.0 || k.t > duration {
                self.issue(format!("{here}.t"), format!("must be from 0 to the duration ({duration})"));
            } else if k.t <= previous {
                self.issue(format!("{here}.t"), "keyframe times must strictly increase");
            } else {
                previous = k.t;
            }

            let value_path = format!("{here}.value");
            match (value_kind, &k.value) {
                (Some(ValueKind::Color), Value::Text(s)) => {
                    // Interpolating to or from "none" has no meaning, so only colours here.
                    if color::parse(s).is_none() {
                        self.issue(
                            value_path,
                            format!("\"{s}\" is not a colour; use \"#rgb\" or \"#rrggbb\""),
                        );
                    }
                }
                (Some(ValueKind::PathData), Value::Text(d)) => self.path_data(&value_path, d, true),
                (Some(ValueKind::Color), Value::Number(_)) => {
                    self.issue(value_path, format!("\"{name}\" needs a colour string"));
                }
                (Some(ValueKind::PathData), Value::Number(_)) => {
                    self.issue(value_path, format!("\"{name}\" needs a path data string"));
                }
                (Some(_), Value::Text(_)) => {
                    self.issue(value_path, format!("\"{name}\" needs a number"));
                }
                (Some(kind), Value::Number(v)) => self.number(&value_path, kind, *v),
                (None, _) => {}
            }

            self.ease(&format!("{here}.ease"), k.ease);
        }
    }

    fn presets(&mut self, path: &str, presets: &'a [Preset], duration: f64) {
        self.tracks += presets.len();
        for (i, preset) in presets.iter().enumerate() {
            self.preset(&format!("{path}[{i}]"), preset, duration);
        }
    }

    fn preset(&mut self, path: &str, preset: &'a Preset, duration: f64) {
        let start_ok = preset.start.is_finite() && preset.start >= 0.0;
        if !start_ok {
            self.issue(format!("{path}.start"), "must be 0 or more");
        }
        if !preset.duration.is_finite() || preset.duration <= 0.0 {
            self.issue(format!("{path}.duration"), "must be above 0");
        } else if start_ok && preset.start + preset.duration > duration + 1e-9 {
            self.issue(path, format!("ends after the duration ({duration})"));
        }
        self.ease(&format!("{path}.ease"), preset.ease);

        let slide = matches!(preset.kind, PresetKind::SlideIn | PresetKind::SlideOut);
        if slide {
            self.opt(path, "dx", ValueKind::Number, preset.dx);
            self.opt(path, "dy", ValueKind::Number, preset.dy);
            if preset.dx.unwrap_or(0.0) == 0.0 && preset.dy.unwrap_or(0.0) == 0.0 {
                self.issue(path, "a slide needs a non-zero dx or dy");
            }
        } else if preset.dx.is_some() || preset.dy.is_some() {
            self.issue(path, "dx and dy only apply to slideIn and slideOut");
        }

        let Some(known) = self.target(path, &preset.target) else { return };
        match preset.kind {
            PresetKind::DrawOn if known.kind != Kind::Path => self.issue(
                format!("{path}.use"),
                format!("drawOn needs a path, but \"{}\" is a {}", preset.target, known.kind.name()),
            ),
            PresetKind::FollowPath if !known.has_along_path => self.issue(
                format!("{path}.use"),
                format!("followPath needs alongPath on \"{}\"", preset.target),
            ),
            _ => {}
        }
        if preset.from.is_some() && !(preset.kind == PresetKind::Grow && known.kind == Kind::Rect) {
            self.issue(format!("{path}.from"), "only applies to grow on a rect");
        }
    }
}

/// Checks a parsed scene. An empty result means the scene is valid.
pub fn validate(scene: &Scene) -> Vec<Issue> {
    let mut c = Checker { issues: Vec::new(), ids: HashMap::new(), elements: 0, tracks: 0 };

    if scene.version != SPEC_VERSION {
        c.issue("version", format!("unsupported version {}; use {SPEC_VERSION}", scene.version));
    }

    let canvas = &scene.canvas;
    for (name, v, max) in [
        ("width", canvas.width, limits::MAX_WIDTH),
        ("height", canvas.height, limits::MAX_HEIGHT),
    ] {
        if v < limits::MIN_SIDE || v > max {
            c.issue(format!("canvas.{name}"), format!("must be from {} to {max}", limits::MIN_SIDE));
        } else if v % 2 != 0 {
            c.issue(format!("canvas.{name}"), "must be even (H.264 needs even dimensions)");
        }
    }
    if canvas.fps < 1 || canvas.fps > limits::MAX_FPS {
        c.issue("canvas.fps", format!("must be from 1 to {}", limits::MAX_FPS));
    }
    let duration_ok =
        canvas.duration.is_finite() && canvas.duration > 0.0 && canvas.duration <= limits::MAX_DURATION;
    if !duration_ok {
        c.issue(
            "canvas.duration",
            format!("must be above 0 and at most {} seconds", limits::MAX_DURATION),
        );
    } else if frame_count(scene) > limits::MAX_FRAMES {
        c.issue(
            "canvas",
            format!("fps x duration is more than {} frames", limits::MAX_FRAMES),
        );
    } else if frame_count(scene) == 0 {
        c.issue("canvas", "fps x duration is less than one frame");
    }
    if color::parse(&canvas.background).is_none() {
        c.issue(
            "canvas.background",
            format!("\"{}\" is not a colour; use \"#rgb\" or \"#rrggbb\"", canvas.background),
        );
    }
    let duration = if duration_ok { canvas.duration } else { limits::MAX_DURATION };

    // Elements first, everywhere, so tracks and presets can refer to any id.
    c.elements("elements", &scene.elements, 0);
    if scene.scenes.len() > limits::MAX_SCENES {
        c.issue("scenes", format!("more than {} scenes", limits::MAX_SCENES));
        return c.issues;
    }
    for (i, block) in scene.scenes.iter().enumerate() {
        let path = format!("scenes[{i}]");
        // A scene becomes a group, so its elements sit one level down.
        c.elements(&format!("{path}.elements"), &block.elements, 1);
        if let Some(id) = block.id.as_deref() {
            c.id(&path, id, Known { kind: Kind::Group, has_along_path: false });
        }
    }
    if c.elements > limits::MAX_ELEMENTS {
        c.issue("elements", format!("more than {} elements", limits::MAX_ELEMENTS));
    }
    c.along_paths("elements", &scene.elements);
    for (i, block) in scene.scenes.iter().enumerate() {
        c.along_paths(&format!("scenes[{i}].elements"), &block.elements);
    }

    c.tracks("tracks", &scene.tracks, duration);
    c.presets("presets", &scene.presets, duration);

    let mut total = 0.0;
    let mut scene_durations_ok = true;
    for (i, block) in scene.scenes.iter().enumerate() {
        let path = format!("scenes[{i}]");
        let ok = block.duration.is_finite() && block.duration > 0.0 && block.duration <= limits::MAX_DURATION;
        if !ok {
            c.issue(format!("{path}.duration"), "must be above 0 and within the canvas duration");
            scene_durations_ok = false;
            continue;
        }
        total += block.duration;
        c.tracks(&format!("{path}.tracks"), &block.tracks, block.duration);
        c.presets(&format!("{path}.presets"), &block.presets, block.duration);

        if let Some(Transition::Crossfade { duration: fade }) = block.transition {
            let previous = if i > 0 { scene.scenes[i - 1].duration } else { 0.0 };
            if i == 0 {
                c.issue(format!("{path}.transition"), "the first scene has nothing to transition from");
            } else if !fade.is_finite() || fade <= 0.0 {
                c.issue(format!("{path}.transition.duration"), "must be above 0");
            } else if fade > block.duration.min(previous) {
                c.issue(
                    format!("{path}.transition.duration"),
                    "must not be longer than this scene or the one before it",
                );
            }
        }
    }
    if !scene.scenes.is_empty() && scene_durations_ok && duration_ok && (total - canvas.duration).abs() > 1e-6 {
        c.issue(
            "scenes",
            format!(
                "scene durations add up to {total}, but canvas.duration is {}",
                canvas.duration
            ),
        );
    }

    if c.tracks > limits::MAX_TRACKS {
        c.issue("tracks", format!("more than {} tracks and presets", limits::MAX_TRACKS));
    }

    c.issues
}

/// Number of frames in the scene: fps x duration, rounded to the nearest frame.
pub fn frame_count(scene: &Scene) -> u64 {
    (f64::from(scene.canvas.fps) * scene.canvas.duration).round() as u64
}
