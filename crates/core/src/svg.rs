//! Turns a scene's static state into an SVG document. The scene must have
//! passed validation.

use std::collections::HashMap;
use std::fmt::Write;

use crate::spec::{Canvas, Common, Element, FontWeight, Path, TextAnchor};
use crate::{color, fonts, geom};

/// Formats a number with at most four decimals and no trailing zeros.
pub(crate) fn num(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".to_string() } else { s.to_string() }
}

/// The `stroke-dasharray` and `stroke-dashoffset` that draw the first
/// `progress` (0 to 1) of a path of `length` with round caps.
///
/// The offset is linear in progress, so SMIL can animate it directly. The
/// extra stroke width in the gap and the offset keeps the round cap of the
/// hidden part out of sight: at progress 0 nothing shows, at 1 everything does.
pub(crate) fn dash(length: f64, stroke_width: f64, progress: f64) -> (String, f64) {
    let array = format!("{} {}", num(length), num(length + 2.0 * stroke_width));
    (array, (length + stroke_width) * (1.0 - progress.clamp(0.0, 1.0)))
}

pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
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

struct Writer<'a> {
    out: String,
    paths: HashMap<&'a str, &'a Path>,
}

impl Writer<'_> {
    /// The `transform` and `opacity` attributes shared by every element.
    fn common_attrs(&mut self, c: &Common) {
        let mut parts: Vec<String> = Vec::new();

        if let Some(target) = c.along_path
            && let Some(path) = self.paths.get(target)
            && let Ok(measured) = geom::measure(&path.d)
        {
            let (x, y) = measured.point_at(c.path_progress.unwrap_or(0.0));
            parts.push(format!("translate({} {})", num(x), num(y)));
        }

        let (tx, ty) = (c.translate_x.unwrap_or(0.0), c.translate_y.unwrap_or(0.0));
        if tx != 0.0 || ty != 0.0 {
            parts.push(format!("translate({} {})", num(tx), num(ty)));
        }

        let (ox, oy) = (c.origin_x.unwrap_or(0.0), c.origin_y.unwrap_or(0.0));
        let rotate = c.rotate.unwrap_or(0.0);
        if rotate != 0.0 {
            parts.push(format!("rotate({} {} {})", num(rotate), num(ox), num(oy)));
        }
        let scale = c.scale.unwrap_or(1.0);
        if scale != 1.0 {
            parts.push(format!(
                "translate({} {}) scale({}) translate({} {})",
                num(ox),
                num(oy),
                num(scale),
                num(-ox),
                num(-oy)
            ));
        }

        if !parts.is_empty() {
            write!(self.out, " transform=\"{}\"", parts.join(" ")).unwrap();
        }
        if let Some(opacity) = c.opacity
            && opacity != 1.0
        {
            write!(self.out, " opacity=\"{}\"", num(opacity)).unwrap();
        }
    }

    /// The fill and stroke attributes. `hide_stroke` drops the stroke, for a
    /// path whose draw progress is zero.
    fn paint_attrs(&mut self, c: &Common, default_fill: &str, default_stroke: &str, hide_stroke: bool) {
        let paint = |value: Option<&str>, default: &str| {
            value.and_then(color::normalise_paint).unwrap_or_else(|| default.to_string())
        };
        let fill = paint(c.fill, default_fill);
        let stroke = if hide_stroke { "none".to_string() } else { paint(c.stroke, default_stroke) };
        write!(self.out, " fill=\"{fill}\"").unwrap();
        if stroke != "none" {
            write!(
                self.out,
                " stroke=\"{stroke}\" stroke-width=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"",
                num(c.stroke_width.unwrap_or(1.0))
            )
            .unwrap();
        }
    }

    fn elements(&mut self, elements: &[Element]) {
        for el in elements {
            self.element(el);
        }
    }

    fn element(&mut self, el: &Element) {
        let c = el.common();
        match el {
            Element::Rect(e) => {
                write!(
                    self.out,
                    "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"",
                    num(e.x),
                    num(e.y),
                    num(e.width),
                    num(e.height)
                )
                .unwrap();
                if let Some(rx) = e.rx
                    && rx > 0.0
                {
                    write!(self.out, " rx=\"{}\"", num(rx)).unwrap();
                }
                self.paint_attrs(&c, "#000000", "none", false);
                self.common_attrs(&c);
                self.out.push_str("/>");
            }
            Element::Circle(e) => {
                write!(self.out, "<circle cx=\"{}\" cy=\"{}\" r=\"{}\"", num(e.cx), num(e.cy), num(e.r))
                    .unwrap();
                self.paint_attrs(&c, "#000000", "none", false);
                self.common_attrs(&c);
                self.out.push_str("/>");
            }
            Element::Line(e) => {
                write!(
                    self.out,
                    "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"",
                    num(e.x1),
                    num(e.y1),
                    num(e.x2),
                    num(e.y2)
                )
                .unwrap();
                self.paint_attrs(&c, "none", "#000000", false);
                self.common_attrs(&c);
                self.out.push_str("/>");
            }
            Element::Path(e) => {
                let Ok(measured) = geom::measure(&e.d) else { return };
                let progress = e.draw_progress.unwrap_or(1.0).clamp(0.0, 1.0);
                write!(self.out, "<path d=\"{}\"", measured.d()).unwrap();
                self.paint_attrs(&c, "none", "#000000", false);
                if progress < 1.0 {
                    let (array, offset) =
                        dash(measured.length(), c.stroke_width.unwrap_or(1.0), progress);
                    write!(
                        self.out,
                        " stroke-dasharray=\"{array}\" stroke-dashoffset=\"{}\"",
                        num(offset)
                    )
                    .unwrap();
                }
                self.common_attrs(&c);
                self.out.push_str("/>");
            }
            Element::Text(e) => {
                let Ok(runs) = fonts::runs(&e.text) else { return };
                let anchor = match e.anchor {
                    TextAnchor::Start => "start",
                    TextAnchor::Middle => "middle",
                    TextAnchor::End => "end",
                };
                let weight = match e.font_weight {
                    FontWeight::Normal => "400",
                    FontWeight::Bold => "700",
                };
                write!(
                    self.out,
                    "<text xml:space=\"preserve\" x=\"{}\" y=\"{}\" font-size=\"{}\" font-weight=\"{weight}\" text-anchor=\"{anchor}\"",
                    num(e.x),
                    num(e.y),
                    num(e.font_size)
                )
                .unwrap();
                self.paint_attrs(&c, "#000000", "none", false);
                self.common_attrs(&c);
                self.out.push('>');
                for (face, run) in runs {
                    write!(
                        self.out,
                        "<tspan font-family=\"{}\">{}</tspan>",
                        face.family(),
                        escape(&run)
                    )
                    .unwrap();
                }
                self.out.push_str("</text>");
            }
            Element::Group(e) => {
                self.out.push_str("<g");
                self.common_attrs(&c);
                self.out.push('>');
                self.elements(&e.children);
                self.out.push_str("</g>");
            }
        }
    }
}

/// The background colour of a canvas as "#rrggbb".
pub fn background(canvas: &Canvas) -> String {
    color::parse(&canvas.background).map(color::format).unwrap_or_else(|| "#ffffff".into())
}

/// The markup of one frame without the outer `<svg>`: a background rect and
/// the elements. The elements must come from a validated scene.
pub fn body(canvas: &Canvas, elements: &[Element]) -> String {
    let mut paths = HashMap::new();
    collect_paths(elements, &mut paths);
    let mut w = Writer { out: String::new(), paths };
    write!(
        w.out,
        "<rect width=\"{}\" height=\"{}\" fill=\"{}\"/>",
        canvas.width,
        canvas.height,
        background(canvas)
    )
    .unwrap();
    w.elements(elements);
    w.out
}

/// One frame as a complete SVG document.
pub fn document(canvas: &Canvas, elements: &[Element]) -> String {
    let (width, height) = (canvas.width, canvas.height);
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">{}</svg>",
        body(canvas, elements)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_numbers() {
        assert_eq!(num(1.0), "1");
        assert_eq!(num(1.50), "1.5");
        assert_eq!(num(-0.00001), "0");
        assert_eq!(num(100.0), "100");
        assert_eq!(num(0.12345), "0.1235");
    }

    #[test]
    fn escapes_markup() {
        assert_eq!(escape("a<b>&\"'"), "a&lt;b&gt;&amp;&quot;&apos;");
    }
}
