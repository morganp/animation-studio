//! Thin command line wrapper over animation-core. Every command prints one
//! JSON object on stdout and exits 0 on success, 1 on failure. The two
//! exceptions are `guide`, which prints markdown, and `mcp`, which speaks the
//! MCP protocol on stdout.

mod mcp;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use animation_core::{Format, Timeline, encode};
use clap::{Parser, Subcommand, ValueEnum};
use serde_json::{Value, json};

/// The guide to writing a scene spec, shared by `guide` and the MCP server.
pub(crate) const GUIDE: &str = include_str!("../../../docs/scene-spec.md");

#[derive(Parser)]
#[command(name = "animation", version, about = "Render animations from a JSON scene spec")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, ValueEnum)]
enum OutputFormat {
    Mp4,
    Gif,
    Svg,
}

#[derive(Clone, Copy, ValueEnum)]
enum KindArg {
    Scene,
    Timing,
    Flow,
}

#[derive(Subcommand)]
enum Command {
    /// Check a scene spec and report every problem.
    Validate {
        /// Path to the scene spec JSON.
        spec: PathBuf,
    },
    /// Render the animation to a file. The format comes from --format or
    /// the output extension (.mp4, .gif, .svg).
    Render {
        /// Path to the scene spec JSON.
        spec: PathBuf,
        /// Where to write the animation.
        #[arg(short, long)]
        output: PathBuf,
        /// Output format. Default: from the output extension.
        #[arg(short, long, value_enum)]
        format: Option<OutputFormat>,
    },
    /// Render one frame to a PNG.
    Frame {
        /// Path to the scene spec JSON.
        spec: PathBuf,
        /// Time of the frame in seconds.
        #[arg(short, long)]
        t: f64,
        /// Where to write the PNG.
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Render the static state of a scene (no tracks applied) to a PNG.
    Still {
        /// Path to the scene spec JSON.
        spec: PathBuf,
        /// Where to write the PNG.
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Render evenly spaced frames as one labelled PNG, for a quick check.
    Sheet {
        /// Path to the scene spec JSON.
        spec: PathBuf,
        /// Where to write the PNG.
        #[arg(short, long)]
        output: PathBuf,
        /// Number of frames to show (1 to 64).
        #[arg(short, long, default_value_t = 12)]
        count: u32,
        /// Tiles per row (1 to 8).
        #[arg(long, default_value_t = 4)]
        columns: u32,
    },
    /// Print the JSON Schema of the scene spec, or of a diagram kind.
    Schema {
        /// Which kind of document. Default: scene.
        #[arg(long, value_enum)]
        kind: Option<KindArg>,
    },
    /// Print the plain scene spec that a timing or flow diagram turns into,
    /// as a starting point for hand editing.
    Lower {
        /// Path to the diagram JSON.
        spec: PathBuf,
    },
    /// Print the guide to writing a scene spec (markdown).
    Guide,
    /// Serve the Model Context Protocol on stdin and stdout.
    Mcp {
        /// Where files go when a call gives no output path.
        /// Default: $ANIMATION_OUTPUT_DIR, else ~/Documents/animation.
        #[arg(long)]
        output_dir: Option<PathBuf>,
        /// Refuse to write anywhere outside the output directory.
        #[arg(long)]
        restrict_output: bool,
    },
}

fn failure(error: &animation_core::Error) -> Value {
    json!({ "ok": false, "errors": error.issues() })
}

fn message(text: String) -> Value {
    json!({ "ok": false, "errors": [{ "path": "", "message": text }] })
}

fn read(spec: &Path) -> Result<String, Value> {
    let limit = animation_core::limits::MAX_SPEC_BYTES as u64;
    let size = std::fs::metadata(spec)
        .map_err(|e| message(format!("cannot read {}: {e}", spec.display())))?
        .len();
    if size > limit {
        return Err(message(format!("spec is larger than {limit} bytes")));
    }
    std::fs::read_to_string(spec).map_err(|e| message(format!("cannot read {}: {e}", spec.display())))
}

fn load(spec: &Path) -> Result<Timeline, Value> {
    let scene = animation_core::parse_document(&read(spec)?).map_err(|e| failure(&e))?;
    animation_core::compile(&scene).map_err(|e| failure(&e))
}

fn write_png(frame: &animation_core::Frame, output: &Path) -> Result<Value, Value> {
    let png = frame.png().map_err(|e| failure(&e))?;
    let (output, temp) = encode::prepare(output, ".tmp").map_err(|e| failure(&e))?;
    std::fs::write(&temp, &png)
        .and_then(|()| std::fs::rename(&temp, &output))
        .map_err(|e| message(format!("cannot write {}: {e}", output.display())))?;
    Ok(json!({
        "ok": true,
        "path": std::fs::canonicalize(&output).unwrap_or(output),
        "mime": "image/png",
        "bytes": png.len(),
        "width": frame.width(),
        "height": frame.height(),
        "sha256": encode::sha256_hex(&png),
    }))
}

fn format_for(format: Option<OutputFormat>, output: &Path) -> Result<Format, Value> {
    if let Some(format) = format {
        return Ok(match format {
            OutputFormat::Mp4 => Format::Mp4,
            OutputFormat::Gif => Format::Gif,
            OutputFormat::Svg => Format::Svg,
        });
    }
    match output.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("mp4") => Ok(Format::Mp4),
        Some("gif") => Ok(Format::Gif),
        Some("svg") => Ok(Format::Svg),
        _ => Err(message(format!(
            "cannot tell the format from {}; use an .mp4, .gif or .svg extension, or --format",
            output.display()
        ))),
    }
}

fn run(cli: Cli) -> Result<Value, Value> {
    match cli.command {
        Command::Validate { spec } => {
            let timeline = load(&spec)?;
            Ok(json!({
                "ok": true,
                "width": timeline.canvas.width,
                "height": timeline.canvas.height,
                "fps": timeline.canvas.fps,
                "duration": timeline.canvas.duration,
                "frames": timeline.frame_count(),
            }))
        }
        Command::Render { spec, output, format } => {
            let format = format_for(format, &output)?;
            let timeline = load(&spec)?;
            let out = encode::encode(&timeline, format, &output).map_err(|e| failure(&e))?;
            let mut value = serde_json::to_value(out).expect("output serialises");
            value["ok"] = json!(true);
            Ok(value)
        }
        Command::Frame { spec, t, output } => {
            let timeline = load(&spec)?;
            if !t.is_finite() || t < 0.0 || t > timeline.canvas.duration {
                return Err(message(format!(
                    "--t must be from 0 to the duration ({})",
                    timeline.canvas.duration
                )));
            }
            let frame = timeline.render(t).map_err(|e| failure(&e))?;
            write_png(&frame, &output)
        }
        Command::Still { spec, output } => {
            let timeline = load(&spec)?;
            let frame = timeline.render_still().map_err(|e| failure(&e))?;
            write_png(&frame, &output)
        }
        Command::Sheet { spec, output, count, columns } => {
            let timeline = load(&spec)?;
            let frame = timeline.contact_sheet(count, columns).map_err(|e| failure(&e))?;
            write_png(&frame, &output)
        }
        Command::Schema { kind } => Ok(animation_core::schema_for(match kind {
            Some(KindArg::Timing) => animation_core::Kind::Timing,
            Some(KindArg::Flow) => animation_core::Kind::Flow,
            Some(KindArg::Scene) | None => animation_core::Kind::Scene,
        })),
        Command::Lower { spec } => {
            let scene = animation_core::parse_document(&read(&spec)?).map_err(|e| failure(&e))?;
            Ok(serde_json::to_value(scene).expect("scene serialises"))
        }
        Command::Guide | Command::Mcp { .. } => unreachable!("handled in main"),
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Guide => {
            print!("{GUIDE}");
            return ExitCode::SUCCESS;
        }
        Command::Mcp { output_dir, restrict_output } => {
            // stdout belongs to the protocol here, so problems go to stderr.
            let served = output_dir
                .map(Ok)
                .unwrap_or_else(mcp::Config::default_output_dir)
                .and_then(|output_dir| mcp::serve(mcp::Config { output_dir, restrict_output }));
            return match served {
                Ok(()) => ExitCode::SUCCESS,
                Err(message) => {
                    eprintln!("animation mcp: {message}");
                    ExitCode::FAILURE
                }
            };
        }
        _ => {}
    }
    let (value, code) = match run(cli) {
        Ok(v) => (v, ExitCode::SUCCESS),
        Err(v) => (v, ExitCode::FAILURE),
    };
    println!("{}", serde_json::to_string_pretty(&value).expect("JSON serialises"));
    code
}
