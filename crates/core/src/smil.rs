//! Compiles a timeline to a self-contained animated SVG using SMIL.
//!
//! The file has no script, no external references and no fonts: text is
//! converted to outlines. It animates inside an `<img>` tag, and a viewer
//! that ignores SMIL shows the static state.
//!
//! Each element becomes nested groups, one per animated transform, because
//! an `animateTransform` replaces the whole `transform` of its parent.
//! Eases map straight onto `keySplines`. Values SMIL cannot interpolate the
//! way the video renderer does (Oklab colours, positions along a path) are
//! sampled into short linear steps.

use std::collections::HashMap;
use std::fmt::Write;

use resvg::{tiny_skia, usvg};

use crate::compile::Timeline;
use crate::eval::{self, Sample};
use crate::spec::{Ease, Element, FontWeight, Path, Property, Text, TextAnchor, Track, Value};
use crate::svg::{escape, num};
use crate::{Error, color, ease, fonts, geom, svg};

/// Linear sub-steps per keyframe segment for sampled colour tracks.
const COLOUR_STEPS: u32 = 12;
/// Linear sub-steps per keyframe segment for motion along a path.
const MOTION_STEPS: u32 = 24;
/// How long a step takes, as a fraction of the duration. SMIL has no
/// per-segment step mode, so a step is a hold followed by a very short ramp.
const STEP_FRACTION: f64 = 1e-5;

const LINEAR: [f64; 4] = [0.0, 0.0, 1.0, 1.0];

fn unsupported(what: &str) -> Error {
    Error::Encode(format!("animated SVG output cannot express {what}; render to mp4 or gif instead"))
}

/// The `values`, `keyTimes` and optional `keySplines` of one SMIL animation.
struct Anim {
    values: Vec<String>,
    /// Times in seconds.
    times: Vec<f64>,
    /// One spline per segment, or `None` for linear interpolation.
    splines: Option<Vec<[f64; 4]>>,
}

/// One transform step around an element.
enum Layer {
    Static(String),
    Animated { kind: &'static str, initial: String, anim: Anim },
}

struct Writer<'a> {
    timeline: &'a Timeline,
    tracks: HashMap<(&'a str, Property), &'a Track>,
    paths: HashMap<&'a str, &'a Path>,
    out: String,
}

fn collect_paths<'a>(elements: &'a [Element], out: &mut HashMap<&'a str, &'a Path>) {
    for el in elements {
        match el {
            Element::Path(p) => {
                if let Some(id) = p.id.as_deref() {
                    out.insert(id, p);
                }
            }
            Element::Group(g) => collect_paths(&g.children, out),
            _ => {}
        }
    }
}

impl<'a> Writer<'a> {
    fn track(&self, id: Option<&str>, property: Property) -> Option<&'a Track> {
        self.tracks.get(&(id?, property)).copied()
    }

    fn duration(&self) -> f64 {
        self.timeline.canvas.duration
    }

    /// A track as native SMIL keyframes: one value per keyframe, eases as splines.
    fn keyed(&self, track: &Track, value: impl Fn(&Value) -> String) -> Anim {
        let duration = self.duration();
        let step = STEP_FRACTION * duration;
        let k = &track.keyframes;
        let mut anim = Anim { values: Vec::new(), times: Vec::new(), splines: Some(Vec::new()) };
        let mut push = |t: f64, v: String, spline: [f64; 4]| {
            if !anim.times.is_empty() {
                anim.splines.as_mut().expect("keyed animations have splines").push(spline);
            }
            anim.times.push(t);
            anim.values.push(v);
        };

        if k[0].t > 0.0 {
            push(0.0, value(&k[0].value), LINEAR);
        }
        push(k[0].t, value(&k[0].value), LINEAR);
        for i in 1..k.len() {
            let (a, b) = (&k[i - 1], &k[i]);
            match b.ease.unwrap_or(Ease::Linear) {
                Ease::StepEnd => {
                    push((b.t - step).max(a.t), value(&a.value), LINEAR);
                    push(b.t, value(&b.value), LINEAR);
                }
                Ease::StepStart => {
                    push((a.t + step).min(b.t), value(&b.value), LINEAR);
                    push(b.t, value(&b.value), LINEAR);
                }
                other => push(b.t, value(&b.value), ease::control_points(other).unwrap_or(LINEAR)),
            }
        }
        let last = &k[k.len() - 1];
        if last.t < duration {
            push(duration, value(&last.value), LINEAR);
        }
        anim
    }

    /// A track sampled into linear steps, for values SMIL would interpolate
    /// differently from the video renderer.
    fn baked(&self, track: &Track, steps: u32, value: impl Fn(Sample) -> String) -> Anim {
        let duration = self.duration();
        let step = STEP_FRACTION * duration;
        let k = &track.keyframes;
        let mut times = vec![0.0];
        if k[0].t > 0.0 {
            times.push(k[0].t);
        }
        for i in 1..k.len() {
            let (a, b) = (&k[i - 1], &k[i]);
            match b.ease.unwrap_or(Ease::Linear) {
                Ease::StepEnd => times.push((b.t - step).max(a.t)),
                Ease::StepStart => times.push((a.t + step).min(b.t)),
                _ => {
                    for j in 1..steps {
                        times.push(a.t + (b.t - a.t) * f64::from(j) / f64::from(steps));
                    }
                }
            }
            times.push(b.t);
        }
        if k[k.len() - 1].t < duration {
            times.push(duration);
        }
        times.dedup_by(|b, a| (*b - *a).abs() < 1e-12);
        let values = times.iter().map(|t| value(eval::sample(track, *t))).collect();
        Anim { values, times, splines: None }
    }

    /// The attributes every animation element shares.
    fn timing(&self, anim: &Anim) -> String {
        let duration = self.duration();
        let last = anim.times.len() - 1;
        let key_times: Vec<String> = anim
            .times
            .iter()
            .enumerate()
            .map(|(i, t)| {
                if i == 0 {
                    "0".to_string()
                } else if i == last {
                    "1".to_string()
                } else {
                    format!("{:.6}", (t / duration).clamp(0.0, 1.0))
                }
            })
            .collect();
        let mut out = format!(
            " dur=\"{}s\" values=\"{}\" keyTimes=\"{}\"",
            num(duration),
            anim.values.join(";"),
            key_times.join(";")
        );
        if let Some(splines) = &anim.splines {
            let list: Vec<String> = splines
                .iter()
                .map(|p| format!("{} {} {} {}", num(p[0]), num(p[1]), num(p[2]), num(p[3])))
                .collect();
            write!(out, " calcMode=\"spline\" keySplines=\"{}\"", list.join(";")).unwrap();
        }
        out.push_str(if self.timeline.canvas.looping {
            " repeatCount=\"indefinite\""
        } else {
            " fill=\"freeze\""
        });
        out
    }

    fn animate(&self, attribute: &str, anim: &Anim) -> String {
        format!("<animate attributeName=\"{attribute}\"{}/>", self.timing(anim))
    }

    fn number_anim(&self, track: &Track, format: impl Fn(f64) -> String) -> Anim {
        self.keyed(track, |v| match v {
            Value::Number(n) => format(*n),
            Value::Text(_) => String::new(),
        })
    }

    /// `<animate>` for a plain numeric attribute, if it has a track.
    fn animate_number(&self, id: Option<&str>, property: Property, attribute: &str) -> String {
        match self.track(id, property) {
            Some(track) => self.animate(attribute, &self.number_anim(track, num)),
            None => String::new(),
        }
    }

    fn animate_colour(&self, id: Option<&str>, property: Property, attribute: &str) -> String {
        match self.track(id, property) {
            Some(track) => {
                let anim = self.baked(track, COLOUR_STEPS, |s| match s {
                    Sample::Text(c) => c,
                    Sample::Number(_) => String::new(),
                });
                self.animate(attribute, &anim)
            }
            None => String::new(),
        }
    }

    /// The transform layers shared by every element kind, outermost first.
    fn common_layers(&self, el: &Element) -> Result<Vec<Layer>, Error> {
        let c = el.common();
        let mut layers = Vec::new();
        let point = |p: (f64, f64)| format!("{} {}", num(p.0), num(p.1));

        if let Some(target) = c.along_path
            && let Some(path) = self.paths.get(target)
        {
            if self.track(Some(target), Property::D).is_some() {
                return Err(unsupported("an element following a path that is itself morphing"));
            }
            let measured = geom::measure(&path.d).map_err(Error::Render)?;
            let home = point(measured.point_at(c.path_progress.unwrap_or(0.0)));
            match self.track(c.id, Property::PathProgress) {
                Some(track) => {
                    let anim = self.baked(track, MOTION_STEPS, |s| match s {
                        Sample::Number(p) => point(measured.point_at(p)),
                        Sample::Text(_) => String::new(),
                    });
                    layers.push(Layer::Animated { kind: "translate", initial: home, anim });
                }
                None => layers.push(Layer::Static(format!("translate({home})"))),
            }
        }

        for (property, home, x_axis) in [
            (Property::TranslateX, c.translate_x.unwrap_or(0.0), true),
            (Property::TranslateY, c.translate_y.unwrap_or(0.0), false),
        ] {
            let pair = move |v: f64| if x_axis { format!("{} 0", num(v)) } else { format!("0 {}", num(v)) };
            match self.track(c.id, property) {
                Some(track) => layers.push(Layer::Animated {
                    kind: "translate",
                    initial: pair(home),
                    anim: self.number_anim(track, pair),
                }),
                None if home != 0.0 => layers.push(Layer::Static(format!("translate({})", pair(home)))),
                None => {}
            }
        }

        let (ox, oy) = (c.origin_x.unwrap_or(0.0), c.origin_y.unwrap_or(0.0));
        let rotate = c.rotate.unwrap_or(0.0);
        let about = move |v: f64| format!("{} {} {}", num(v), num(ox), num(oy));
        match self.track(c.id, Property::Rotate) {
            Some(track) => layers.push(Layer::Animated {
                kind: "rotate",
                initial: about(rotate),
                anim: self.number_anim(track, about),
            }),
            None if rotate != 0.0 => layers.push(Layer::Static(format!("rotate({})", about(rotate)))),
            None => {}
        }

        let scale = c.scale.unwrap_or(1.0);
        let track = self.track(c.id, Property::Scale);
        if track.is_some() || scale != 1.0 {
            let off_origin = ox != 0.0 || oy != 0.0;
            if off_origin {
                layers.push(Layer::Static(format!("translate({} {})", num(ox), num(oy))));
            }
            match track {
                Some(track) => layers.push(Layer::Animated {
                    kind: "scale",
                    initial: num(scale),
                    anim: self.number_anim(track, num),
                }),
                None => layers.push(Layer::Static(format!("scale({})", num(scale)))),
            }
            if off_origin {
                layers.push(Layer::Static(format!("translate({} {})", num(-ox), num(-oy))));
            }
        }
        Ok(layers)
    }

    /// Fill and stroke attributes, and the animations of them.
    fn paint(&self, el: &Element, default_fill: &str, default_stroke: &str) -> (String, String) {
        let c = el.common();
        let resolve = |value: Option<&str>, default: &str| {
            value.and_then(color::normalise_paint).unwrap_or_else(|| default.to_string())
        };
        let fill = resolve(c.fill, default_fill);
        let stroke = resolve(c.stroke, default_stroke);
        let stroke_animated = self.track(c.id, Property::Stroke).is_some();

        let mut attrs = format!(" fill=\"{fill}\"");
        if stroke != "none" || stroke_animated {
            write!(
                attrs,
                " stroke=\"{stroke}\" stroke-width=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"",
                num(c.stroke_width.unwrap_or(1.0))
            )
            .unwrap();
        }
        let mut anims = self.animate_colour(c.id, Property::Fill, "fill");
        anims.push_str(&self.animate_colour(c.id, Property::Stroke, "stroke"));
        anims.push_str(&self.animate_number(c.id, Property::StrokeWidth, "stroke-width"));
        (attrs, anims)
    }

    /// Writes an element: its transform layers as nested groups, then the
    /// shape itself with `attrs` and child markup `inner`.
    fn emit(&mut self, el: &Element, tag: &str, attrs: &str, inner: &str, layers: Vec<Layer>) {
        let c = el.common();
        let mut opacity = String::new();
        if let Some(v) = c.opacity
            && v != 1.0
        {
            write!(opacity, " opacity=\"{}\"", num(v)).unwrap();
        }
        let opacity_anim = self.animate_number(c.id, Property::Opacity, "opacity");

        // Fold runs of static transforms together. Each animated transform
        // needs a group of its own.
        let mut groups: Vec<(String, String)> = Vec::new();
        let mut pending: Vec<String> = Vec::new();
        for layer in layers {
            match layer {
                Layer::Static(t) => pending.push(t),
                Layer::Animated { kind, initial, anim } => {
                    if !pending.is_empty() {
                        groups.push((pending.join(" "), String::new()));
                        pending.clear();
                    }
                    groups.push((
                        format!("{kind}({initial})"),
                        format!(
                            "<animateTransform attributeName=\"transform\" type=\"{kind}\"{}/>",
                            self.timing(&anim)
                        ),
                    ));
                }
            }
        }

        let outermost_is_group = !groups.is_empty();
        for (i, (transform, anim)) in groups.iter().enumerate() {
            write!(self.out, "<g transform=\"{transform}\"").unwrap();
            if i == 0 {
                self.out.push_str(&opacity);
            }
            self.out.push('>');
            if i == 0 {
                self.out.push_str(&opacity_anim);
            }
            self.out.push_str(anim);
        }

        write!(self.out, "<{tag}{attrs}").unwrap();
        if !pending.is_empty() {
            write!(self.out, " transform=\"{}\"", pending.join(" ")).unwrap();
        }
        let mut children = String::new();
        if !outermost_is_group {
            self.out.push_str(&opacity);
            children.push_str(&opacity_anim);
        }
        children.push_str(inner);
        if children.is_empty() && tag != "g" {
            self.out.push_str("/>");
        } else {
            write!(self.out, ">{children}</{tag}>").unwrap();
        }
        for _ in &groups {
            self.out.push_str("</g>");
        }
    }

    fn elements(&mut self, elements: &[Element]) -> Result<(), Error> {
        for el in elements {
            self.element(el)?;
        }
        Ok(())
    }

    fn element(&mut self, el: &Element) -> Result<(), Error> {
        let id = el.common().id;
        let mut layers = self.common_layers(el)?;
        match el {
            Element::Rect(e) => {
                let (paint, mut anims) = self.paint(el, "#000000", "none");
                let mut attrs = format!(
                    " x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"",
                    num(e.x),
                    num(e.y),
                    num(e.width),
                    num(e.height)
                );
                let rx = e.rx.unwrap_or(0.0);
                if rx > 0.0 || self.track(id, Property::Rx).is_some() {
                    write!(attrs, " rx=\"{}\"", num(rx)).unwrap();
                }
                attrs.push_str(&paint);
                for (property, name) in [
                    (Property::X, "x"),
                    (Property::Y, "y"),
                    (Property::Width, "width"),
                    (Property::Height, "height"),
                    (Property::Rx, "rx"),
                ] {
                    anims.push_str(&self.animate_number(id, property, name));
                }
                self.emit(el, "rect", &attrs, &anims, layers);
            }
            Element::Circle(e) => {
                let (paint, mut anims) = self.paint(el, "#000000", "none");
                let attrs =
                    format!(" cx=\"{}\" cy=\"{}\" r=\"{}\"{paint}", num(e.cx), num(e.cy), num(e.r));
                for (property, name) in [(Property::Cx, "cx"), (Property::Cy, "cy"), (Property::R, "r")] {
                    anims.push_str(&self.animate_number(id, property, name));
                }
                self.emit(el, "circle", &attrs, &anims, layers);
            }
            Element::Line(e) => {
                let (paint, mut anims) = self.paint(el, "none", "#000000");
                let attrs = format!(
                    " x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"{paint}",
                    num(e.x1),
                    num(e.y1),
                    num(e.x2),
                    num(e.y2)
                );
                for (property, name) in [
                    (Property::X1, "x1"),
                    (Property::Y1, "y1"),
                    (Property::X2, "x2"),
                    (Property::Y2, "y2"),
                ] {
                    anims.push_str(&self.animate_number(id, property, name));
                }
                self.emit(el, "line", &attrs, &anims, layers);
            }
            Element::Path(e) => {
                let measured = geom::measure(&e.d).map_err(Error::Render)?;
                let (paint, mut anims) = self.paint(el, "none", "#000000");
                let mut attrs = format!(" d=\"{}\"{paint}", measured.d());

                let morph = self.track(id, Property::D);
                if let Some(track) = morph {
                    // Every value needs the same commands, so all are closed or none.
                    let outlines: Vec<Option<geom::Outline>> = track
                        .keyframes
                        .iter()
                        .map(|k| match &k.value {
                            Value::Text(d) => geom::outline(d).ok(),
                            Value::Number(_) => None,
                        })
                        .collect();
                    let closed = outlines.iter().all(|o| o.as_ref().is_some_and(|o| o.closed));
                    let anim = self.keyed(track, |v| match v {
                        Value::Text(d) => geom::outline(d)
                            .map(|o| geom::Outline { closed, ..o }.d())
                            .unwrap_or_default(),
                        Value::Number(_) => String::new(),
                    });
                    anims.push_str(&self.animate("d", &anim));
                }

                let progress = e.draw_progress.unwrap_or(1.0).clamp(0.0, 1.0);
                let draw = self.track(id, Property::DrawProgress);
                if draw.is_some() || progress < 1.0 {
                    if draw.is_some() && morph.is_some() {
                        return Err(unsupported("draw progress on a path that is also morphing"));
                    }
                    if draw.is_some() && self.track(id, Property::StrokeWidth).is_some() {
                        return Err(unsupported("draw progress together with an animated stroke width"));
                    }
                    let width = el.common().stroke_width.unwrap_or(1.0);
                    let (array, offset) = svg::dash(measured.length(), width, progress);
                    write!(attrs, " stroke-dasharray=\"{array}\" stroke-dashoffset=\"{}\"", num(offset))
                        .unwrap();
                    if let Some(track) = draw {
                        let length = measured.length();
                        let anim = self.number_anim(track, |p| num(svg::dash(length, width, p).1));
                        anims.push_str(&self.animate("stroke-dashoffset", &anim));
                    }
                }
                self.emit(el, "path", &attrs, &anims, layers);
            }
            Element::Text(e) => {
                // Outlines are made at one reference size and scaled, which
                // is how a font size animation stays a plain transform.
                let size_track = self.track(id, Property::FontSize);
                let mut reference = e.font_size;
                if let Some(track) = size_track {
                    for k in &track.keyframes {
                        if let Value::Number(v) = k.value {
                            reference = reference.max(v);
                        }
                    }
                }
                if reference <= 0.0 || e.text.is_empty() {
                    return Ok(());
                }
                let d = glyph_outline(e, reference)?;
                if d.is_empty() {
                    return Ok(());
                }

                for (property, home, x_axis) in
                    [(Property::X, e.x, true), (Property::Y, e.y, false)]
                {
                    let pair =
                        move |v: f64| if x_axis { format!("{} 0", num(v)) } else { format!("0 {}", num(v)) };
                    match self.track(id, property) {
                        Some(track) => layers.push(Layer::Animated {
                            kind: "translate",
                            initial: pair(home),
                            anim: self.number_anim(track, pair),
                        }),
                        None if home != 0.0 => {
                            layers.push(Layer::Static(format!("translate({})", pair(home))));
                        }
                        None => {}
                    }
                }
                match size_track {
                    Some(track) => layers.push(Layer::Animated {
                        kind: "scale",
                        initial: num(e.font_size / reference),
                        anim: self.number_anim(track, move |v| num(v / reference)),
                    }),
                    None if e.font_size != reference => {
                        layers.push(Layer::Static(format!("scale({})", num(e.font_size / reference))));
                    }
                    None => {}
                }

                let (paint, anims) = self.paint(el, "#000000", "none");
                self.emit(el, "path", &format!(" d=\"{d}\"{paint}"), &anims, layers);
            }
            Element::Group(e) => {
                let mut inner = Writer {
                    timeline: self.timeline,
                    tracks: self.tracks.clone(),
                    paths: self.paths.clone(),
                    out: String::new(),
                };
                inner.elements(&e.children)?;
                self.emit(el, "g", "", &inner.out, layers);
            }
        }
        Ok(())
    }
}

fn round3(v: f32) -> String {
    num((f64::from(v) * 1000.0).round() / 1000.0)
}

fn collect_outlines(group: &usvg::Group, out: &mut String) {
    for node in group.children() {
        match node {
            usvg::Node::Group(g) => collect_outlines(g, out),
            usvg::Node::Text(t) => collect_outlines(t.flattened(), out),
            usvg::Node::Path(p) => {
                let Some(path) = p.data().clone().transform(p.abs_transform()) else { continue };
                for segment in path.segments() {
                    use tiny_skia::PathSegment as S;
                    let xy = |p: tiny_skia::Point| format!("{} {}", round3(p.x), round3(p.y));
                    match segment {
                        S::MoveTo(p) => write!(out, "M{}", xy(p)),
                        S::LineTo(p) => write!(out, "L{}", xy(p)),
                        S::QuadTo(a, p) => write!(out, "Q{} {}", xy(a), xy(p)),
                        S::CubicTo(a, b, p) => write!(out, "C{} {} {}", xy(a), xy(b), xy(p)),
                        S::Close => write!(out, "Z"),
                    }
                    .unwrap();
                }
            }
            usvg::Node::Image(_) => {}
        }
    }
}

/// The outlines of a text element as path data, laid out at `size` with the
/// text anchor at (0, 0).
fn glyph_outline(text: &Text, size: f64) -> Result<String, Error> {
    let runs = fonts::runs(&text.text)
        .map_err(|c| Error::Render(format!("character '{c}' is not in the bundled fonts")))?;
    let anchor = match text.anchor {
        TextAnchor::Start => "start",
        TextAnchor::Middle => "middle",
        TextAnchor::End => "end",
    };
    let weight = match text.font_weight {
        FontWeight::Normal => "400",
        FontWeight::Bold => "700",
    };
    let mut markup = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"16\" height=\"16\">\
         <text xml:space=\"preserve\" x=\"0\" y=\"0\" font-size=\"{}\" font-weight=\"{weight}\" text-anchor=\"{anchor}\">",
        num(size)
    );
    for (face, run) in runs {
        write!(markup, "<tspan font-family=\"{}\">{}</tspan>", face.family(), escape(&run)).unwrap();
    }
    markup.push_str("</text></svg>");

    let resolvers = usvg::Resolvers { font: &fonts::Bundled, ..usvg::Resolvers::default() };
    let tree = usvg::Tree::from_str(&markup, &usvg::Options::default(), &resolvers)
        .map_err(|e| Error::Render(e.to_string()))?;
    let mut d = String::new();
    collect_outlines(tree.root(), &mut d);
    Ok(d)
}

/// Compiles the timeline to an animated SVG document.
pub fn to_svg(timeline: &Timeline) -> Result<String, Error> {
    let mut paths = HashMap::new();
    collect_paths(&timeline.elements, &mut paths);
    let tracks = timeline
        .tracks
        .iter()
        .filter(|t| !t.keyframes.is_empty())
        .map(|t| ((t.target.as_str(), t.property), t))
        .collect();
    let mut writer = Writer { timeline, tracks, paths, out: String::new() };

    let canvas = &timeline.canvas;
    let (width, height) = (canvas.width, canvas.height);
    write!(
        writer.out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">\
         <rect width=\"{width}\" height=\"{height}\" fill=\"{}\"/>",
        svg::background(canvas)
    )
    .unwrap();
    writer.elements(&timeline.elements)?;
    writer.out.push_str("</svg>\n");
    Ok(writer.out)
}
