//! MCP server over stdio, on top of the same core as the CLI.
//!
//! This is the local form: client and server share a filesystem, so a spec
//! can come in as a path and the animation goes back as a path. Video is
//! never returned inline.

use std::path::{Path, PathBuf};

use animation_core::{Format, Timeline, encode};
use base64::Engine;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    CallToolResult, ContentBlock, Implementation, Resource, ServerCapabilities, ServerConfig,
};
use rmcp::{ErrorData, ServerHandler, ServiceExt, schemars, tool, tool_handler, tool_router};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::GUIDE;

const INSTRUCTIONS: &str = "\
animation renders short animations (MP4, GIF, or self-contained animated SVG) from a JSON scene \
spec. A timing diagram (waveforms) or a block and arrow diagram has a much shorter form that \
lays itself out; the guide covers both. Workflow: call scene_guide once to learn the spec, write the spec, call contact_sheet to \
see sampled frames, fix what looks wrong, then call render_animation and give the user the \
returned `path`. Errors name the place in the spec to fix, for example `elements[2].fill`.";

/// A contact sheet PNG larger than this is returned as a path only.
const MAX_INLINE_IMAGE_BYTES: usize = 700_000;

/// How the server was started.
#[derive(Debug, Clone)]
pub struct Config {
    /// Where files go when a call gives no `output_path`.
    pub output_dir: PathBuf,
    /// If true, every output must be inside `output_dir`.
    pub restrict_output: bool,
}

impl Config {
    /// The default output directory: `ANIMATION_OUTPUT_DIR`, else `~/Documents/animation`.
    pub fn default_output_dir() -> Result<PathBuf, String> {
        let var = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        var("ANIMATION_OUTPUT_DIR")
            .or_else(|| var("HOME").map(|h| h.join("Documents/animation")))
            .ok_or_else(|| "no home directory; set ANIMATION_OUTPUT_DIR or pass --output-dir".to_string())
    }
}

#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
enum FormatArg {
    /// H.264 video. Plays everywhere. The default.
    Mp4,
    /// Animated GIF, for chat, docs and slides.
    Gif,
    /// Self-contained animated SVG, for web pages through an img tag.
    Svg,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct ValidateArgs {
    /// The scene spec (or timing or flow diagram) as a JSON object. Give
    /// this or `spec_path`, not both.
    spec: Option<Value>,
    /// Absolute path of a scene spec JSON file. Give this or `spec`, not both.
    spec_path: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RenderArgs {
    /// The scene spec (or timing or flow diagram) as a JSON object. Give
    /// this or `spec_path`, not both.
    spec: Option<Value>,
    /// Absolute path of a scene spec JSON file. Give this or `spec`, not both.
    spec_path: Option<String>,
    /// Output format. Default: mp4.
    format: Option<FormatArg>,
    /// Absolute path for the output file. Its extension must match the
    /// format. Default: beside `spec_path` with the format's extension, or
    /// in the animation output directory for an inline spec.
    output_path: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct SheetArgs {
    /// The scene spec (or timing or flow diagram) as a JSON object. Give
    /// this or `spec_path`, not both.
    spec: Option<Value>,
    /// Absolute path of a scene spec JSON file. Give this or `spec`, not both.
    spec_path: Option<String>,
    /// Number of frames to show, 1 to 64. Default: 8.
    count: Option<u32>,
    /// Tiles per row, 1 to 8. Default: 4.
    columns: Option<u32>,
    /// Absolute path for the PNG. Default: as for render_animation.
    output_path: Option<String>,
}

#[derive(Clone)]
struct Server {
    config: Config,
}

type ToolOutcome = Result<(Value, Vec<ContentBlock>), String>;

/// Turns a tool outcome into a result. A failure is a tool result the model
/// can read and act on, not a protocol error.
fn finish(outcome: ToolOutcome) -> CallToolResult {
    match outcome {
        Ok((value, extra)) => {
            let mut content = vec![ContentBlock::text(value.to_string())];
            content.extend(extra);
            let mut result = CallToolResult::success(content);
            result.structured_content = Some(value);
            result
        }
        Err(message) => CallToolResult::error(vec![ContentBlock::text(message)]),
    }
}

async fn blocking(work: impl FnOnce() -> ToolOutcome + Send + 'static) -> Result<CallToolResult, ErrorData> {
    let outcome = tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|e| Err(format!("task failed: {e}")));
    Ok(finish(outcome))
}

#[tool_router]
impl Server {
    /// Return the guide to writing a scene spec: elements, presets, tracks,
    /// scenes, easing, limits, and the short forms for timing diagrams and
    /// flow diagrams, with examples. Read it once before writing a spec.
    #[tool(name = "scene_guide")]
    async fn scene_guide(&self) -> Result<CallToolResult, ErrorData> {
        Ok(CallToolResult::success(vec![ContentBlock::text(GUIDE)]))
    }

    /// Check a scene spec without rendering it. Returns `ok: true` with the
    /// size, fps, duration and frame count, or an error listing every
    /// problem with its place in the spec.
    #[tool(name = "validate_scene")]
    async fn validate_scene(&self, args: Parameters<ValidateArgs>) -> Result<CallToolResult, ErrorData> {
        blocking(move || {
            let (timeline, _) = load(args.0.spec, args.0.spec_path.as_deref())?;
            Ok((
                json!({
                    "ok": true,
                    "width": timeline.canvas.width,
                    "height": timeline.canvas.height,
                    "fps": timeline.canvas.fps,
                    "duration": timeline.canvas.duration,
                    "frames": timeline.frame_count(),
                }),
                Vec::new(),
            ))
        })
        .await
    }

    /// Render evenly spaced frames of a scene as one labelled PNG and return
    /// it as an image, so you can see the animation before rendering it.
    /// Use this to check layout, timing and overlaps.
    #[tool(name = "contact_sheet")]
    async fn contact_sheet(&self, args: Parameters<SheetArgs>) -> Result<CallToolResult, ErrorData> {
        let config = self.config.clone();
        blocking(move || {
            let args = args.0;
            let (timeline, source) = load(args.spec, args.spec_path.as_deref())?;
            let output = output_path(&config, args.output_path.as_deref(), &source, "sheet.png")?;
            let frame = timeline
                .contact_sheet(args.count.unwrap_or(8), args.columns.unwrap_or(4))
                .map_err(|e| e.to_string())?;
            let png = frame.png().map_err(|e| e.to_string())?;
            let (output, temp) = encode::prepare(&output, ".tmp").map_err(|e| e.to_string())?;
            std::fs::write(&temp, &png)
                .and_then(|()| std::fs::rename(&temp, &output))
                .map_err(|e| format!("cannot write {}: {e}", output.display()))?;
            let path = std::fs::canonicalize(&output).unwrap_or(output);

            let mut extra = vec![link(&path, "image/png", png.len() as u64)];
            if png.len() <= MAX_INLINE_IMAGE_BYTES {
                let data = base64::engine::general_purpose::STANDARD.encode(&png);
                extra.push(ContentBlock::image(data, "image/png"));
            }
            Ok((
                json!({
                    "path": path,
                    "mime": "image/png",
                    "bytes": png.len(),
                    "width": frame.width(),
                    "height": frame.height(),
                    "sha256": encode::sha256_hex(&png),
                }),
                extra,
            ))
        })
        .await
    }

    /// Render a scene to an animation file and return where it was written.
    ///
    /// Returns JSON: `path` (absolute), `mime`, `bytes`, `width`, `height`,
    /// `fps`, `frames`, `duration` and `sha256`. The file is never returned
    /// inline; give the user the path. mp4 and gif need ffmpeg installed;
    /// svg does not.
    #[tool(name = "render_animation")]
    async fn render_animation(&self, args: Parameters<RenderArgs>) -> Result<CallToolResult, ErrorData> {
        let config = self.config.clone();
        blocking(move || {
            let args = args.0;
            let (format, extension) = match args.format {
                Some(FormatArg::Gif) => (Format::Gif, "gif"),
                Some(FormatArg::Svg) => (Format::Svg, "svg"),
                Some(FormatArg::Mp4) | None => (Format::Mp4, "mp4"),
            };
            let (timeline, source) = load(args.spec, args.spec_path.as_deref())?;
            let output = output_path(&config, args.output_path.as_deref(), &source, extension)?;
            let out = encode::encode(&timeline, format, &output).map_err(|e| e.to_string())?;
            let extra = vec![link(&out.path, &out.mime, out.bytes)];
            Ok((serde_json::to_value(&out).map_err(|e| e.to_string())?, extra))
        })
        .await
    }
}

#[tool_handler]
impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("animation", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }
}

/// Where a spec came from, which decides the default output name.
enum Source {
    File(PathBuf),
    /// An inline spec, with a short hash of its content.
    Inline(String),
}

fn absolute(name: &str, value: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(value);
    if path.is_absolute() { Ok(path) } else { Err(format!("{name} must be an absolute path, got {value:?}")) }
}

fn load(spec: Option<Value>, spec_path: Option<&str>) -> Result<(Timeline, Source), String> {
    let (json, source) = match (spec, spec_path) {
        (Some(_), Some(_)) => return Err("give spec or spec_path, not both".to_string()),
        (None, None) => return Err("give spec or spec_path".to_string()),
        (None, Some(path)) => {
            let path = absolute("spec_path", path)?;
            let limit = animation_core::limits::MAX_SPEC_BYTES as u64;
            let size = std::fs::metadata(&path)
                .map_err(|e| format!("reading {}: {e}", path.display()))?
                .len();
            if size > limit {
                return Err(format!("spec is larger than {limit} bytes"));
            }
            let json = std::fs::read_to_string(&path)
                .map_err(|e| format!("reading {}: {e}", path.display()))?;
            (json, Source::File(path))
        }
        // Some clients send the object as a JSON string; accept both.
        (Some(Value::String(text)), None) => {
            let hash = encode::sha256_hex(text.as_bytes());
            (text, Source::Inline(hash[..8].to_string()))
        }
        (Some(value), None) => {
            let text = value.to_string();
            let hash = encode::sha256_hex(text.as_bytes());
            (text, Source::Inline(hash[..8].to_string()))
        }
    };
    let scene = animation_core::parse_document(&json).map_err(|e| format!("the spec is not valid:\n{e}"))?;
    let timeline = animation_core::compile(&scene).map_err(|e| format!("the spec is not valid:\n{e}"))?;
    Ok((timeline, source))
}

/// Decides and checks the output path. `suffix` is the extension the file
/// must have, such as `mp4` or `sheet.png`.
fn output_path(config: &Config, given: Option<&str>, source: &Source, suffix: &str) -> Result<PathBuf, String> {
    let extension = suffix.rsplit('.').next().unwrap_or(suffix);
    let path = match (given, source) {
        (Some(path), _) => {
            let path = absolute("output_path", path)?;
            // The extension rule stops a call from overwriting a file that is
            // not an animation, such as a shell profile.
            let matches = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case(extension));
            if !matches {
                return Err(format!("output_path must end in .{extension}"));
            }
            path
        }
        (None, Source::File(spec)) if !config.restrict_output => spec.with_extension(suffix),
        (None, Source::File(spec)) => {
            let stem = spec.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            config.output_dir.join(format!("{stem}.{suffix}"))
        }
        (None, Source::Inline(hash)) => config.output_dir.join(format!("animation-{hash}.{suffix}")),
    };

    if config.restrict_output {
        std::fs::create_dir_all(&config.output_dir)
            .map_err(|e| format!("cannot create {}: {e}", config.output_dir.display()))?;
        let root = std::fs::canonicalize(&config.output_dir)
            .map_err(|e| format!("cannot resolve {}: {e}", config.output_dir.display()))?;
        // Resolve the parent, which must already exist inside the root, so a
        // symlink or `..` cannot lead outside it.
        let parent = path.parent().unwrap_or(Path::new("/"));
        let inside = std::fs::canonicalize(parent).is_ok_and(|p| p.starts_with(&root));
        if !inside {
            return Err(format!(
                "output_path must be inside {} (this server restricts output)",
                root.display()
            ));
        }
    }
    Ok(path)
}

/// A `file://` resource link for a written file.
fn link(path: &Path, mime: &str, bytes: u64) -> ContentBlock {
    let mut uri = String::from("file://");
    for byte in path.to_string_lossy().bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'_' | b'.' | b'~') {
            uri.push(byte as char);
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    ContentBlock::resource_link(Resource::new(uri, name).with_mime_type(mime).with_size(bytes))
}

/// Serve MCP on stdin and stdout until the client disconnects.
pub fn serve(config: Config) -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("starting async runtime: {e}"))?;
    runtime.block_on(async {
        let service = Server { config }
            .serve(rmcp::transport::stdio())
            .await
            .map_err(|e| format!("starting MCP server: {e}"))?;
        service.waiting().await.map_err(|e| format!("MCP server stopped: {e}"))?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_percent_encoded() {
        let block = link(Path::new("/tmp/my file/a.mp4"), "video/mp4", 3);
        let json = serde_json::to_value(&block).unwrap();
        assert_eq!(json["uri"], "file:///tmp/my%20file/a.mp4");
        assert_eq!(json["mimeType"], "video/mp4");
    }

    #[test]
    fn output_paths_follow_the_rules() {
        let dir = std::env::temp_dir().join(format!("animation-mcp-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let open = Config { output_dir: dir.clone(), restrict_output: false };
        let strict = Config { output_dir: dir.clone(), restrict_output: true };
        let inline = Source::Inline("abcd1234".into());
        let file = Source::File(PathBuf::from("/somewhere/scene.json"));

        assert_eq!(output_path(&open, None, &inline, "mp4").unwrap(), dir.join("animation-abcd1234.mp4"));
        assert_eq!(output_path(&open, None, &file, "gif").unwrap(), PathBuf::from("/somewhere/scene.gif"));
        assert_eq!(output_path(&strict, None, &file, "sheet.png").unwrap(), dir.join("scene.sheet.png"));

        assert!(output_path(&open, Some("relative.mp4"), &inline, "mp4").unwrap_err().contains("absolute"));
        assert!(output_path(&open, Some("/tmp/.zshrc"), &inline, "mp4").unwrap_err().contains(".mp4"));
        assert!(output_path(&open, Some("/tmp/x.gif"), &inline, "mp4").unwrap_err().contains(".mp4"));
        assert!(output_path(&open, Some("/tmp/X.MP4"), &inline, "mp4").is_ok());

        assert!(output_path(&strict, Some("/tmp/x.mp4"), &inline, "mp4").unwrap_err().contains("inside"));
        let escape = dir.join("../x.mp4");
        assert!(output_path(&strict, Some(escape.to_str().unwrap()), &inline, "mp4").is_err());
        let inside = dir.join("ok.mp4");
        assert!(output_path(&strict, Some(inside.to_str().unwrap()), &inline, "mp4").is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
