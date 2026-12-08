//! Animatio Studio core: scene spec, validation and rendering.
//!
//! This crate knows nothing about the command line or MCP. Wrappers stay thin.

pub mod color;
pub mod fonts;
pub mod geom;
pub mod spec;
pub mod svg;
pub mod validate;

use resvg::{tiny_skia, usvg};

pub use spec::Scene;
pub use validate::{Issue, limits};

/// Why a scene could not be loaded or rendered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The document is not valid JSON for the spec, or breaks its rules.
    Invalid(Vec<Issue>),
    /// Rendering failed. This is a bug if the scene passed validation.
    Render(String),
}

impl Error {
    /// The problems as a list, whatever the variant.
    pub fn issues(&self) -> Vec<Issue> {
        match self {
            Error::Invalid(issues) => issues.clone(),
            Error::Render(message) => {
                vec![Issue { path: String::new(), message: format!("render failed: {message}") }]
            }
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (i, issue) in self.issues().iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            if issue.path.is_empty() {
                write!(f, "{}", issue.message)?;
            } else {
                write!(f, "{}: {}", issue.path, issue.message)?;
            }
        }
        Ok(())
    }
}

impl std::error::Error for Error {}

/// Parses and validates a scene spec. Returns every problem found.
pub fn parse(json: &str) -> Result<Scene, Error> {
    if json.len() > limits::MAX_SPEC_BYTES {
        return Err(Error::Invalid(vec![Issue {
            path: String::new(),
            message: format!("spec is larger than {} bytes", limits::MAX_SPEC_BYTES),
        }]));
    }
    let scene: Scene = serde_json::from_str(json).map_err(|e| {
        Error::Invalid(vec![Issue {
            path: format!("line {} column {}", e.line(), e.column()),
            message: e.to_string(),
        }])
    })?;
    let issues = validate::validate(&scene);
    if issues.is_empty() { Ok(scene) } else { Err(Error::Invalid(issues)) }
}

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

/// Renders the static state of a scene: the attributes as written, with no
/// tracks applied. The scene is validated first.
pub fn render_still(scene: &Scene) -> Result<Frame, Error> {
    let issues = validate::validate(scene);
    if !issues.is_empty() {
        return Err(Error::Invalid(issues));
    }
    render_svg(&svg::to_svg(scene), scene.canvas.width, scene.canvas.height)
}

fn render_svg(svg: &str, width: u32, height: u32) -> Result<Frame, Error> {
    let resolvers = usvg::Resolvers { font: &fonts::Bundled, ..usvg::Resolvers::default() };
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default(), &resolvers)
        .map_err(|e| Error::Render(e.to_string()))?;
    let mut pixmap = tiny_skia::Pixmap::new(width, height)
        .ok_or_else(|| Error::Render(format!("cannot allocate a {width}x{height} image")))?;
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut pixmap.as_mut());
    Ok(Frame { pixmap })
}

/// The JSON Schema of the scene spec.
pub fn schema() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(Scene)).expect("schema serialises")
}
