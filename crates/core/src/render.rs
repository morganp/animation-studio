//! Rasterises frames with resvg, and builds contact sheets.

use resvg::{tiny_skia, usvg};

use crate::compile::Timeline;
use crate::spec::Element;
use crate::{Error, fonts, svg};

/// A rendered image.
pub struct Frame {
    pixmap: tiny_skia::Pixmap,
}

impl Frame {
    pub fn width(&self) -> u32 {
        self.pixmap.width()
    }

    pub fn height(&self) -> u32 {
        self.pixmap.height()
    }

    /// Raw RGBA bytes, row by row. The background is opaque, so alpha is 255.
    pub fn rgba(&self) -> &[u8] {
        self.pixmap.data()
    }

    /// The image encoded as PNG.
    pub fn png(&self) -> Result<Vec<u8>, Error> {
        self.pixmap.encode_png().map_err(|e| Error::Render(e.to_string()))
    }
}

fn rasterise(svg: &str, width: u32, height: u32) -> Result<Frame, Error> {
    let resolvers = usvg::Resolvers { font: &fonts::Bundled, ..usvg::Resolvers::default() };
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default(), &resolvers)
        .map_err(|e| Error::Render(e.to_string()))?;
    let mut pixmap = tiny_skia::Pixmap::new(width, height)
        .ok_or_else(|| Error::Render(format!("cannot allocate a {width}x{height} image")))?;
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut pixmap.as_mut());
    Ok(Frame { pixmap })
}

/// Most tiles a contact sheet may have.
pub const MAX_SHEET_TILES: u32 = 64;

const TILE_WIDTH: f64 = 320.0;
const GAP: f64 = 8.0;
const LABEL: f64 = 18.0;

impl Timeline {
    fn draw(&self, elements: &[Element]) -> Result<Frame, Error> {
        rasterise(&svg::document(&self.canvas, elements), self.canvas.width, self.canvas.height)
    }

    /// Renders the frame at time `t` (seconds).
    pub fn render(&self, t: f64) -> Result<Frame, Error> {
        self.draw(&self.at(t))
    }

    /// Renders the static state: the attributes as written, no tracks applied.
    pub fn render_still(&self) -> Result<Frame, Error> {
        self.draw(&self.elements)
    }

    /// Renders `count` evenly spaced frames as one labelled image, so a
    /// caller can check an animation without encoding or playing it.
    pub fn contact_sheet(&self, count: u32, columns: u32) -> Result<Frame, Error> {
        let frames = self.frame_count().max(1);
        let count = u64::from(count.clamp(1, MAX_SHEET_TILES)).min(frames);
        let columns = u64::from(columns.clamp(1, 8)).min(count);
        let rows = count.div_ceil(columns);

        let (w, h) = (f64::from(self.canvas.width), f64::from(self.canvas.height));
        let tile_w = TILE_WIDTH.min(w);
        let tile_h = (h * tile_w / w).round();
        let sheet_w = (GAP + columns as f64 * (tile_w + GAP)).ceil() as u32;
        let sheet_h = (GAP + rows as f64 * (tile_h + LABEL + GAP)).ceil() as u32;

        let mut out = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{sheet_w}\" height=\"{sheet_h}\">\
             <rect width=\"{sheet_w}\" height=\"{sheet_h}\" fill=\"#e5e7eb\"/>"
        );
        for i in 0..count {
            let index = if count == 1 { 0 } else { (i * (frames - 1) + (count - 1) / 2) / (count - 1) };
            let t = self.frame_time(index);
            let x = GAP + (i % columns) as f64 * (tile_w + GAP);
            let y = GAP + (i / columns) as f64 * (tile_h + LABEL + GAP);
            out.push_str(&format!(
                "<svg x=\"{x}\" y=\"{y}\" width=\"{tile_w}\" height=\"{tile_h}\" viewBox=\"0 0 {w} {h}\">{}</svg>\
                 <text x=\"{x}\" y=\"{}\" font-family=\"Inter\" font-size=\"12\" fill=\"#374151\">frame {index} · {}s</text>",
                svg::body(&self.canvas, &self.at(t)),
                y + tile_h + 13.0,
                svg::num((t * 1000.0).round() / 1000.0),
            ));
        }
        out.push_str("</svg>");
        rasterise(&out, sheet_w, sheet_h)
    }
}
