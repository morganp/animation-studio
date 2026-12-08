//! Explainer layers: small domain documents that lower into a plain scene.
//!
//! A document says what it is with a top-level `kind`: `"timing"` for a
//! timing diagram, `"flow"` for a block and arrow diagram. Without a `kind`
//! (or with `"scene"`) it is a scene spec. Lowering only ever produces
//! ordinary elements, tracks and presets, so everything downstream (video,
//! GIF, animated SVG) works unchanged.

pub mod flow;
pub mod timing;

use serde_json::Value;

use crate::spec::Scene;
use crate::validate::{Issue, limits};
use crate::{Error, fonts};

/// The kinds of document `parse_document` accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Scene,
    Timing,
    Flow,
}

impl Kind {
    pub fn parse(name: &str) -> Option<Kind> {
        match name {
            "scene" => Some(Kind::Scene),
            "timing" => Some(Kind::Timing),
            "flow" => Some(Kind::Flow),
            _ => None,
        }
    }
}

pub(crate) const INK: &str = "#1f2937";
pub(crate) const TEAL: &str = "#0f766e";
pub(crate) const ACCENT: &str = "#c2410c";
pub(crate) const TINT: &str = "#ccfbf1";
pub(crate) const MUTED: &str = "#e5e7eb";

fn invalid(path: impl Into<String>, message: impl Into<String>) -> Error {
    Error::Invalid(vec![Issue { path: path.into(), message: message.into() }])
}

/// Collects problems in a diagram document.
#[derive(Default)]
pub(crate) struct Problems(pub Vec<Issue>);

impl Problems {
    pub fn add(&mut self, path: impl Into<String>, message: impl Into<String>) {
        self.0.push(Issue { path: path.into(), message: message.into() });
    }

    /// Checks a label: length, one line, and covered by the bundled fonts.
    pub fn label(&mut self, path: &str, text: &str, max_chars: usize) {
        if text.chars().count() > max_chars {
            self.add(path, format!("longer than {max_chars} characters"));
        } else if text.chars().any(char::is_control) {
            self.add(path, "contains a control character; labels are one line");
        } else if let Err(c) = fonts::runs(text) {
            self.add(path, format!("character '{c}' (U+{:04X}) is not in the bundled fonts", c as u32));
        }
    }

    pub fn finish(self) -> Result<(), Error> {
        if self.0.is_empty() { Ok(()) } else { Err(Error::Invalid(self.0)) }
    }
}

/// Rounds a size up to the next even whole pixel.
pub(crate) fn even(v: f64) -> u32 {
    let n = v.ceil() as u32;
    n + n % 2
}

/// Rough width of text in the bundled sans at `size` pixels. Text cannot be
/// measured without shaping it, so layouts use this generous estimate.
pub(crate) fn text_width(text: &str, size: f64) -> f64 {
    text.chars().map(|c| if c.is_ascii() { 0.62 } else { 1.05 }).sum::<f64>() * size
}

/// Turns a lowered document into a scene, mapping any failure to a message
/// about the diagram, since paths into generated elements mean nothing to
/// the author.
pub(crate) fn finish(kind: &str, scene: Value) -> Result<Scene, Error> {
    let scene: Scene = serde_json::from_value(scene)
        .map_err(|e| Error::Render(format!("{kind} diagram lowered to a bad scene: {e}")))?;
    match crate::compile(&scene) {
        Ok(_) => Ok(scene),
        Err(Error::Invalid(issues)) => {
            let too_big = issues.iter().any(|i| i.message.starts_with("more than"));
            Err(if too_big {
                invalid("", format!("the {kind} diagram is too large to draw; {}", issues[0].message))
            } else {
                Error::Render(format!("{kind} diagram lowered to an invalid scene: {}", issues[0].message))
            })
        }
        Err(other) => Err(other),
    }
}

/// Parses any supported document and lowers it to a scene. The scene has
/// already passed validation.
pub fn parse_document(json: &str) -> Result<Scene, Error> {
    if json.len() > limits::MAX_SPEC_BYTES {
        return Err(invalid("", format!("spec is larger than {} bytes", limits::MAX_SPEC_BYTES)));
    }
    let syntax = |e: serde_json::Error| invalid(format!("line {} column {}", e.line(), e.column()), e.to_string());
    let mut value: Value = serde_json::from_str(json).map_err(syntax)?;
    let kind = match value.get("kind") {
        None => Kind::Scene,
        Some(Value::String(name)) => Kind::parse(name).ok_or_else(|| {
            invalid("kind", format!("unknown kind \"{name}\"; use \"scene\", \"timing\" or \"flow\""))
        })?,
        Some(_) => return Err(invalid("kind", "must be a string")),
    };
    let shape = |e: serde_json::Error| invalid("", e.to_string());
    match kind {
        Kind::Scene => {
            if let Some(object) = value.as_object_mut()
                && object.remove("kind").is_none()
            {
                // No `kind` key: parse the text itself to keep line numbers.
                return crate::parse(json);
            }
            let scene: Scene = serde_json::from_value(value).map_err(shape)?;
            crate::compile(&scene)?;
            Ok(scene)
        }
        Kind::Timing => timing::lower(&serde_json::from_value(value).map_err(shape)?),
        Kind::Flow => flow::lower(&serde_json::from_value(value).map_err(shape)?),
    }
}
