//! Animation Studio core: scene spec, validation and rendering.
//!
//! This crate knows nothing about the command line or MCP. Wrappers stay thin.
//!
//! The pipeline is: JSON, to a [`Scene`] (`parse`, or `parse_document` which
//! also accepts timing and flow diagrams), to a [`Timeline`]
//! (`compile`), to frames (`Timeline::render`) or a file (`encode::encode`).

pub mod color;
pub mod compile;
pub mod ease;
pub mod encode;
pub mod eval;
pub mod explain;
pub mod fonts;
pub mod geom;
pub mod render;
pub mod smil;
pub mod spec;
pub mod svg;
pub mod validate;

pub use compile::Timeline;
pub use encode::{Format, Output};
pub use explain::{Kind, parse_document};
pub use render::Frame;
pub use spec::Scene;
pub use validate::{Issue, limits};

/// Why a scene could not be loaded, rendered or encoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The document is not valid JSON for the spec, or breaks its rules.
    Invalid(Vec<Issue>),
    /// Rendering failed. This is a bug if the scene passed validation.
    Render(String),
    /// Encoding or writing the output failed, for example ffmpeg is missing.
    Encode(String),
}

impl Error {
    /// The problems as a list, whatever the variant.
    pub fn issues(&self) -> Vec<Issue> {
        match self {
            Error::Invalid(issues) => issues.clone(),
            Error::Render(message) => {
                vec![Issue { path: String::new(), message: format!("render failed: {message}") }]
            }
            Error::Encode(message) => vec![Issue { path: String::new(), message: message.clone() }],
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

/// Validates a scene and lowers it to a timeline.
pub fn compile(scene: &Scene) -> Result<Timeline, Error> {
    let issues = validate::validate(scene);
    if !issues.is_empty() {
        return Err(Error::Invalid(issues));
    }
    compile::compile(scene).map_err(Error::Invalid)
}

/// Parses and fully checks a scene spec. Returns every problem found.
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
    compile(&scene)?;
    Ok(scene)
}

/// Renders the static state of a scene: the attributes as written, with no
/// tracks applied.
pub fn render_still(scene: &Scene) -> Result<Frame, Error> {
    compile(scene)?.render_still()
}

/// The JSON Schema of the scene spec.
pub fn schema() -> serde_json::Value {
    schema_for(Kind::Scene)
}

/// The JSON Schema of one kind of document.
pub fn schema_for(kind: Kind) -> serde_json::Value {
    let schema = match kind {
        Kind::Scene => schemars::schema_for!(Scene),
        Kind::Timing => schemars::schema_for!(explain::timing::TimingDiagram),
        Kind::Flow => schemars::schema_for!(explain::flow::FlowDiagram),
    };
    serde_json::to_value(schema).expect("schema serialises")
}
