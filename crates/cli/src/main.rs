//! Thin command line wrapper over animatio-core. Every command prints one
//! JSON object on stdout and exits 0 on success, 1 on failure.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use serde_json::{Value, json};

#[derive(Parser)]
#[command(name = "animatio", version, about = "Render animations from a JSON scene spec")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check a scene spec and report every problem.
    Validate {
        /// Path to the scene spec JSON.
        spec: PathBuf,
    },
    /// Render the static state of a scene to a PNG.
    Still {
        /// Path to the scene spec JSON.
        spec: PathBuf,
        /// Where to write the PNG.
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Print the JSON Schema of the scene spec.
    Schema,
}

fn failure(issues: Vec<animatio_core::Issue>) -> Value {
    json!({ "ok": false, "errors": issues })
}

fn message(text: String) -> Value {
    json!({ "ok": false, "errors": [{ "path": "", "message": text }] })
}

fn load(spec: &PathBuf) -> Result<animatio_core::Scene, Value> {
    let limit = animatio_core::limits::MAX_SPEC_BYTES as u64;
    let size = std::fs::metadata(spec)
        .map_err(|e| message(format!("cannot read {}: {e}", spec.display())))?
        .len();
    if size > limit {
        return Err(message(format!("spec is larger than {limit} bytes")));
    }
    let json = std::fs::read_to_string(spec)
        .map_err(|e| message(format!("cannot read {}: {e}", spec.display())))?;
    animatio_core::parse(&json).map_err(|e| failure(e.issues()))
}

fn run(cli: Cli) -> Result<Value, Value> {
    match cli.command {
        Command::Validate { spec } => {
            let scene = load(&spec)?;
            Ok(json!({
                "ok": true,
                "width": scene.canvas.width,
                "height": scene.canvas.height,
                "fps": scene.canvas.fps,
                "duration": scene.canvas.duration,
                "frames": animatio_core::validate::frame_count(&scene),
            }))
        }
        Command::Still { spec, output } => {
            let scene = load(&spec)?;
            let frame = animatio_core::render_still(&scene).map_err(|e| failure(e.issues()))?;
            let png = frame.png().map_err(|e| failure(e.issues()))?;
            std::fs::write(&output, &png)
                .map_err(|e| message(format!("cannot write {}: {e}", output.display())))?;
            let path = std::fs::canonicalize(&output).unwrap_or(output);
            Ok(json!({
                "ok": true,
                "path": path,
                "mime": "image/png",
                "bytes": png.len(),
                "width": frame.width(),
                "height": frame.height(),
            }))
        }
        Command::Schema => Ok(animatio_core::schema()),
    }
}

fn main() -> ExitCode {
    let (value, code) = match run(Cli::parse()) {
        Ok(v) => (v, ExitCode::SUCCESS),
        Err(v) => (v, ExitCode::FAILURE),
    };
    println!("{}", serde_json::to_string_pretty(&value).expect("JSON serialises"));
    code
}
