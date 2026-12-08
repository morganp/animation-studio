//! Scene spec v0: the JSON document an agent sends.
//!
//! Every type denies unknown fields, so a typo is an error and not a silently
//! ignored key. The spec stays inside what SVG can express, so one spec can
//! compile to video frames and to a self-contained animated SVG.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The only spec version this build accepts.
pub const SPEC_VERSION: u32 = 0;

/// A complete scene: a canvas, a list of elements drawn in order (later
/// elements are on top), and keyframe tracks that animate element properties.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Scene {
    /// Spec version. Must be 0.
    pub version: u32,
    pub canvas: Canvas,
    /// Elements in paint order. The attributes written on an element are its
    /// static state; make that the most informative frame, since still
    /// renders and non-animating viewers show exactly that.
    pub elements: Vec<Element>,
    /// Keyframe tracks. Tracks for the same target and property must not
    /// overlap in time.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<Track>,
    /// Named animations that expand to keyframe tracks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub presets: Vec<Preset>,
    /// Scenes shown one after another, drawn above `elements`. Their
    /// durations must add up to `canvas.duration`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<SceneBlock>,
}

/// One scene in a sequence. Times in its tracks and presets count from the
/// start of this scene, not of the whole animation.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SceneBlock {
    /// Unique name, needed only if a track animates the scene as a whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// How long the scene is shown, in seconds.
    pub duration: f64,
    /// Elements of this scene in paint order.
    pub elements: Vec<Element>,
    /// Tracks with times relative to the scene start.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<Track>,
    /// Presets with times relative to the scene start.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub presets: Vec<Preset>,
    /// How this scene replaces the previous one. Default is a cut. Not
    /// allowed on the first scene.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<Transition>,
}

/// A transition between two scenes.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Transition {
    /// Fade the previous scene out and this one in, centred on the boundary.
    Crossfade {
        /// Length of the fade in seconds.
        duration: f64,
    },
}

/// A named animation on one element. It expands to keyframe tracks.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Preset {
    /// Id of the element to animate.
    pub target: String,
    /// Which animation to apply.
    #[serde(rename = "use")]
    pub kind: PresetKind,
    /// Start time in seconds. Default 0.
    #[serde(default)]
    pub start: f64,
    /// Length in seconds.
    pub duration: f64,
    /// Easing. Default "easeInOut".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ease: Option<Ease>,
    /// Horizontal offset for slideIn and slideOut, in pixels. Default 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dx: Option<f64>,
    /// Vertical offset for slideIn and slideOut, in pixels. Default 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dy: Option<f64>,
    /// For grow on a rect: the edge that stays fixed. Default "bottom".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Edge>,
}

/// The built-in presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum PresetKind {
    /// Opacity from 0 to the element's own opacity.
    FadeIn,
    /// Opacity from the element's own opacity to 0.
    FadeOut,
    /// Move from an offset (dx, dy) to the element's own position.
    SlideIn,
    /// Move from the element's own position to an offset (dx, dy).
    SlideOut,
    /// Draw a path from its start to its end.
    DrawOn,
    /// Move an element with `alongPath` from the path start to its end.
    FollowPath,
    /// Grow from nothing: a rect from one edge, a circle from its centre,
    /// anything else by scale.
    Grow,
}

/// An edge of a rect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

/// Output size and timing.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Canvas {
    /// Width in pixels. Even, 16 to 1920.
    pub width: u32,
    /// Height in pixels. Even, 16 to 1080.
    pub height: u32,
    /// Frames per second, 1 to 60.
    pub fps: u32,
    /// Duration in seconds, above 0 and at most 60.
    pub duration: f64,
    /// Background colour, "#rgb" or "#rrggbb". Default "#ffffff".
    #[serde(default = "default_background")]
    pub background: String,
    /// Whether the animation is meant to loop (GIF and animated SVG output).
    #[serde(default, rename = "loop")]
    pub looping: bool,
}

fn default_background() -> String {
    "#ffffff".to_string()
}

/// Properties shared by every element, borrowed from whichever variant holds them.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Common<'a> {
    pub id: Option<&'a str>,
    pub fill: Option<&'a str>,
    pub stroke: Option<&'a str>,
    pub stroke_width: Option<f64>,
    pub opacity: Option<f64>,
    pub translate_x: Option<f64>,
    pub translate_y: Option<f64>,
    pub rotate: Option<f64>,
    pub scale: Option<f64>,
    pub origin_x: Option<f64>,
    pub origin_y: Option<f64>,
    pub along_path: Option<&'a str>,
    pub path_progress: Option<f64>,
}

/// Declares a drawable element struct: the shared fields plus its own.
/// serde cannot combine `flatten` with `deny_unknown_fields`, so the shared
/// fields are repeated in each struct by this macro.
macro_rules! drawable {
    (
        $(#[$meta:meta])*
        $name:ident { $( $(#[$fmeta:meta])* $field:ident : $ty:ty ),* $(,)? }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
        #[serde(deny_unknown_fields, rename_all = "camelCase")]
        pub struct $name {
            /// Unique name, needed only if a track or `alongPath` refers to
            /// this element. Letters, digits, "_" and "-", starting with a letter.
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub id: Option<String>,
            $( $(#[$fmeta])* pub $field: $ty, )*
            /// Fill colour, "#rgb", "#rrggbb" or "none". Default black for
            /// rect, circle and text; "none" for line and path.
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub fill: Option<String>,
            /// Stroke colour, "#rgb", "#rrggbb" or "none". Default "none",
            /// except line and path which default to black.
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub stroke: Option<String>,
            /// Stroke width in pixels. Default 1. Caps and joins are round.
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub stroke_width: Option<f64>,
            /// Opacity from 0 to 1. Default 1.
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub opacity: Option<f64>,
            /// Horizontal offset in pixels. Default 0.
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub translate_x: Option<f64>,
            /// Vertical offset in pixels. Default 0.
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub translate_y: Option<f64>,
            /// Clockwise rotation in degrees about the origin. Default 0.
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub rotate: Option<f64>,
            /// Uniform scale about the origin. Default 1.
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub scale: Option<f64>,
            /// X of the rotate and scale origin, in the element's own
            /// coordinates. Default 0.
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub origin_x: Option<f64>,
            /// Y of the rotate and scale origin. Default 0.
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub origin_y: Option<f64>,
            /// Id of a path element. This element is moved so that its own
            /// (0, 0) sits on that path at `pathProgress`.
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub along_path: Option<String>,
            /// Position along `alongPath` from 0 (start) to 1 (end). Default 0.
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub path_progress: Option<f64>,
        }

        impl $name {
            pub fn common(&self) -> Common<'_> {
                Common {
                    id: self.id.as_deref(),
                    fill: self.fill.as_deref(),
                    stroke: self.stroke.as_deref(),
                    stroke_width: self.stroke_width,
                    opacity: self.opacity,
                    translate_x: self.translate_x,
                    translate_y: self.translate_y,
                    rotate: self.rotate,
                    scale: self.scale,
                    origin_x: self.origin_x,
                    origin_y: self.origin_y,
                    along_path: self.along_path.as_deref(),
                    path_progress: self.path_progress,
                }
            }
        }
    };
}

drawable! {
    /// A rectangle, optionally with rounded corners.
    Rect {
        /// Left edge.
        x: f64,
        /// Top edge.
        y: f64,
        width: f64,
        height: f64,
        /// Corner radius. Default 0. A square with rx of half its side is a circle.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rx: Option<f64>,
    }
}

drawable! {
    /// A circle.
    Circle {
        /// Centre x.
        cx: f64,
        /// Centre y.
        cy: f64,
        /// Radius.
        r: f64,
    }
}

drawable! {
    /// A straight line.
    Line {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
    }
}

drawable! {
    /// A path in SVG path syntax.
    Path {
        /// SVG path data, for example "M 10 10 L 100 10". Must start with a
        /// move and contain at least one segment.
        d: String,
        /// Fraction of the path length that is drawn, 0 to 1. Default 1.
        /// Animate from 0 to 1 for a draw-on effect.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        draw_progress: Option<f64>,
    }
}

drawable! {
    /// A single line of text in the bundled fonts (Inter, with Noto Sans SC
    /// for CJK). Characters outside those fonts are rejected.
    Text {
        /// Anchor x.
        x: f64,
        /// Baseline y.
        y: f64,
        /// The text. One line, no control characters.
        text: String,
        /// Font size in pixels.
        font_size: f64,
        /// Default "normal".
        #[serde(default)]
        font_weight: FontWeight,
        /// Which part of the text sits at x. Default "start".
        #[serde(default)]
        anchor: TextAnchor,
    }
}

/// A group of elements that share a transform and an opacity. Group opacity
/// applies to the group as a whole, so it is the way to cross-fade scenes.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Group {
    /// Unique name, needed only if a track refers to this group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Child elements in paint order.
    pub children: Vec<Element>,
    /// Opacity from 0 to 1. Default 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translate_x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translate_y: Option<f64>,
    /// Clockwise rotation in degrees about the origin. Default 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotate: Option<f64>,
    /// Uniform scale about the origin. Default 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin_x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin_y: Option<f64>,
    /// Id of a path element to place this group on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub along_path: Option<String>,
    /// Position along `alongPath` from 0 to 1. Default 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path_progress: Option<f64>,
}

impl Group {
    pub fn common(&self) -> Common<'_> {
        Common {
            id: self.id.as_deref(),
            opacity: self.opacity,
            translate_x: self.translate_x,
            translate_y: self.translate_y,
            rotate: self.rotate,
            scale: self.scale,
            origin_x: self.origin_x,
            origin_y: self.origin_y,
            along_path: self.along_path.as_deref(),
            path_progress: self.path_progress,
            ..Common::default()
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum FontWeight {
    #[default]
    Normal,
    Bold,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum TextAnchor {
    #[default]
    Start,
    Middle,
    End,
}

/// One thing on the canvas. The `type` field selects the kind.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Element {
    Rect(Rect),
    Circle(Circle),
    Line(Line),
    Path(Path),
    Text(Text),
    Group(Group),
}

/// The kind of an element, without its data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Rect,
    Circle,
    Line,
    Path,
    Text,
    Group,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Rect => "rect",
            Kind::Circle => "circle",
            Kind::Line => "line",
            Kind::Path => "path",
            Kind::Text => "text",
            Kind::Group => "group",
        }
    }
}

impl Element {
    pub fn kind(&self) -> Kind {
        match self {
            Element::Rect(_) => Kind::Rect,
            Element::Circle(_) => Kind::Circle,
            Element::Line(_) => Kind::Line,
            Element::Path(_) => Kind::Path,
            Element::Text(_) => Kind::Text,
            Element::Group(_) => Kind::Group,
        }
    }

    pub fn common(&self) -> Common<'_> {
        match self {
            Element::Rect(e) => e.common(),
            Element::Circle(e) => e.common(),
            Element::Line(e) => e.common(),
            Element::Path(e) => e.common(),
            Element::Text(e) => e.common(),
            Element::Group(e) => e.common(),
        }
    }
}

/// Animates one property of one element through a list of keyframes.
/// Before the first keyframe the property holds the first value; after the
/// last it holds the last value.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Track {
    /// Id of the element to animate.
    pub target: String,
    pub property: Property,
    /// Keyframes in ascending time order.
    pub keyframes: Vec<Keyframe>,
}

/// A value at a time.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Keyframe {
    /// Time in seconds from the start of the scene.
    pub t: f64,
    /// A number, a colour string for `fill` and `stroke`, or SVG path data for `d`.
    pub value: Value,
    /// Easing of the segment that arrives at this keyframe. Default "linear".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ease: Option<Ease>,
}

/// A keyframe value.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Value {
    Number(f64),
    Text(String),
}

/// Easing functions. Each is a cubic bezier or a step, so video frames and
/// SMIL animation agree exactly.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Ease {
    Linear,
    /// cubic-bezier(0.32, 0, 0.67, 0).
    EaseIn,
    /// cubic-bezier(0.33, 1, 0.68, 1).
    EaseOut,
    /// cubic-bezier(0.65, 0, 0.35, 1).
    EaseInOut,
    /// Jump to the new value at the start of the segment.
    StepStart,
    /// Hold the old value, then jump at this keyframe.
    StepEnd,
    /// CSS style cubic-bezier control points [x1, y1, x2, y2], x in 0 to 1.
    CubicBezier([f64; 4]),
}

/// Properties a track can animate. Which ones apply depends on the element type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Property {
    X,
    Y,
    Width,
    Height,
    Rx,
    Cx,
    Cy,
    R,
    X1,
    Y1,
    X2,
    Y2,
    FontSize,
    Opacity,
    Fill,
    Stroke,
    StrokeWidth,
    TranslateX,
    TranslateY,
    Rotate,
    Scale,
    DrawProgress,
    PathProgress,
    /// Path data of a path element. Keyframes are morphed by sampling each
    /// outline at matching points, so each must be a single subpath.
    D,
}

/// What kind of value a property takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueKind {
    /// Any finite number.
    Number,
    /// A number that is zero or more.
    Size,
    /// A number from 0 to 1.
    Unit,
    /// A colour string.
    Color,
    /// SVG path data with a single subpath.
    PathData,
}

impl Property {
    /// The JSON name of the property.
    pub fn name(self) -> String {
        serde_json::to_value(self)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default()
    }

    /// The value kind of this property on an element of `kind`, or `None`
    /// if that element type does not have the property.
    pub fn kind_on(self, kind: Kind) -> Option<ValueKind> {
        use Property as P;
        use ValueKind as V;
        match self {
            P::Opacity | P::PathProgress => Some(V::Unit),
            P::TranslateX | P::TranslateY | P::Rotate => Some(V::Number),
            P::Scale => Some(V::Size),
            P::Fill | P::Stroke => (kind != Kind::Group).then_some(V::Color),
            P::StrokeWidth => (kind != Kind::Group).then_some(V::Size),
            P::X | P::Y => matches!(kind, Kind::Rect | Kind::Text).then_some(V::Number),
            P::Width | P::Height | P::Rx => (kind == Kind::Rect).then_some(V::Size),
            P::Cx | P::Cy => (kind == Kind::Circle).then_some(V::Number),
            P::R => (kind == Kind::Circle).then_some(V::Size),
            P::X1 | P::Y1 | P::X2 | P::Y2 => (kind == Kind::Line).then_some(V::Number),
            P::FontSize => (kind == Kind::Text).then_some(V::Size),
            P::DrawProgress => (kind == Kind::Path).then_some(V::Unit),
            P::D => (kind == Kind::Path).then_some(V::PathData),
        }
    }
}

/// Runs `$body` on the inner struct of whichever variant `$el` is.
macro_rules! each_variant {
    ($el:expr, $e:ident => $body:expr) => {
        match $el {
            Element::Rect($e) => $body,
            Element::Circle($e) => $body,
            Element::Line($e) => $body,
            Element::Path($e) => $body,
            Element::Text($e) => $body,
            Element::Group($e) => $body,
        }
    };
}

/// Like `each_variant`, but only for elements that are drawn (not groups).
macro_rules! each_drawable {
    ($el:expr, $e:ident => $body:expr) => {
        match $el {
            Element::Rect($e) => $body,
            Element::Circle($e) => $body,
            Element::Line($e) => $body,
            Element::Path($e) => $body,
            Element::Text($e) => $body,
            Element::Group(_) => {}
        }
    };
}

impl Element {
    /// Sets a numeric property. Does nothing if this element type does not
    /// have it; validation has already ruled that out.
    pub fn set_number(&mut self, property: Property, v: f64) {
        use Property as P;
        match property {
            P::Opacity => each_variant!(self, e => e.opacity = Some(v)),
            P::TranslateX => each_variant!(self, e => e.translate_x = Some(v)),
            P::TranslateY => each_variant!(self, e => e.translate_y = Some(v)),
            P::Rotate => each_variant!(self, e => e.rotate = Some(v)),
            P::Scale => each_variant!(self, e => e.scale = Some(v)),
            P::PathProgress => each_variant!(self, e => e.path_progress = Some(v)),
            P::StrokeWidth => each_drawable!(self, e => e.stroke_width = Some(v)),
            _ => match (self, property) {
                (Element::Rect(e), P::X) => e.x = v,
                (Element::Rect(e), P::Y) => e.y = v,
                (Element::Rect(e), P::Width) => e.width = v,
                (Element::Rect(e), P::Height) => e.height = v,
                (Element::Rect(e), P::Rx) => e.rx = Some(v),
                (Element::Circle(e), P::Cx) => e.cx = v,
                (Element::Circle(e), P::Cy) => e.cy = v,
                (Element::Circle(e), P::R) => e.r = v,
                (Element::Line(e), P::X1) => e.x1 = v,
                (Element::Line(e), P::Y1) => e.y1 = v,
                (Element::Line(e), P::X2) => e.x2 = v,
                (Element::Line(e), P::Y2) => e.y2 = v,
                (Element::Path(e), P::DrawProgress) => e.draw_progress = Some(v),
                (Element::Text(e), P::X) => e.x = v,
                (Element::Text(e), P::Y) => e.y = v,
                (Element::Text(e), P::FontSize) => e.font_size = v,
                _ => {}
            },
        }
    }

    /// Sets a colour or path data property.
    pub fn set_text(&mut self, property: Property, v: String) {
        match property {
            Property::Fill => each_drawable!(self, e => e.fill = Some(v)),
            Property::Stroke => each_drawable!(self, e => e.stroke = Some(v)),
            Property::D => {
                if let Element::Path(e) = self {
                    e.d = v;
                }
            }
            _ => {}
        }
    }

    /// The static value of a numeric property, with defaults applied.
    pub fn number(&self, property: Property) -> Option<f64> {
        use Property as P;
        let c = self.common();
        match property {
            P::Opacity => Some(c.opacity.unwrap_or(1.0)),
            P::TranslateX => Some(c.translate_x.unwrap_or(0.0)),
            P::TranslateY => Some(c.translate_y.unwrap_or(0.0)),
            P::Rotate => Some(c.rotate.unwrap_or(0.0)),
            P::Scale => Some(c.scale.unwrap_or(1.0)),
            P::PathProgress => Some(c.path_progress.unwrap_or(0.0)),
            P::StrokeWidth => Some(c.stroke_width.unwrap_or(1.0)),
            _ => match (self, property) {
                (Element::Rect(e), P::X) => Some(e.x),
                (Element::Rect(e), P::Y) => Some(e.y),
                (Element::Rect(e), P::Width) => Some(e.width),
                (Element::Rect(e), P::Height) => Some(e.height),
                (Element::Rect(e), P::Rx) => Some(e.rx.unwrap_or(0.0)),
                (Element::Circle(e), P::Cx) => Some(e.cx),
                (Element::Circle(e), P::Cy) => Some(e.cy),
                (Element::Circle(e), P::R) => Some(e.r),
                (Element::Line(e), P::X1) => Some(e.x1),
                (Element::Line(e), P::Y1) => Some(e.y1),
                (Element::Line(e), P::X2) => Some(e.x2),
                (Element::Line(e), P::Y2) => Some(e.y2),
                (Element::Path(e), P::DrawProgress) => Some(e.draw_progress.unwrap_or(1.0)),
                (Element::Text(e), P::X) => Some(e.x),
                (Element::Text(e), P::Y) => Some(e.y),
                (Element::Text(e), P::FontSize) => Some(e.font_size),
                _ => None,
            },
        }
    }
}
