//! End to end checks of the animatio binary: one JSON object on stdout,
//! exit code 0 or 1.

use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn tmp(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli").join(name)
}

fn run(args: &[&str], env: &[(&str, &str)]) -> (bool, Value) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_animatio"));
    command.args(args).current_dir(root());
    for (key, value) in env {
        command.env(key, value);
    }
    let out = command.output().unwrap();
    let json = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("stdout is not JSON ({e}): {}", String::from_utf8_lossy(&out.stdout)));
    (out.status.success(), json)
}

#[test]
fn validate_reports_shape() {
    let (ok, json) = run(&["validate", "fixtures/f5-sequence.json"], &[]);
    assert!(ok);
    assert_eq!(json["ok"], true);
    assert_eq!(json["frames"], 180);
}

#[test]
fn bad_spec_fails_with_paths() {
    let spec = tmp("bad.json");
    std::fs::create_dir_all(spec.parent().unwrap()).unwrap();
    std::fs::write(
        &spec,
        r##"{"version":0,"canvas":{"width":64,"height":64,"fps":10,"duration":1},
            "elements":[{"type":"rect","x":0,"y":0,"width":-4,"height":4,"fill":"blue"}]}"##,
    )
    .unwrap();
    let (ok, json) = run(&["validate", spec.to_str().unwrap()], &[]);
    assert!(!ok);
    assert_eq!(json["ok"], false);
    let paths: Vec<&str> = json["errors"].as_array().unwrap().iter().map(|e| e["path"].as_str().unwrap()).collect();
    assert_eq!(paths, ["elements[0].fill", "elements[0].width"]);

    let (ok, json) = run(&["validate", "does-not-exist.json"], &[]);
    assert!(!ok);
    assert!(json["errors"][0]["message"].as_str().unwrap().contains("cannot read"));
}

#[test]
fn renders_frame_sheet_and_video() {
    let frame = tmp("frame.png");
    let (ok, json) = run(&["frame", "fixtures/f2-bars.json", "--t", "1.0", "-o", frame.to_str().unwrap()], &[]);
    assert!(ok, "{json}");
    assert_eq!((json["width"].as_u64(), json["mime"].as_str()), (Some(640), Some("image/png")));
    assert!(frame.exists());

    let (ok, json) = run(&["frame", "fixtures/f2-bars.json", "--t", "9", "-o", frame.to_str().unwrap()], &[]);
    assert!(!ok && json["errors"][0]["message"].as_str().unwrap().contains("--t"));

    let sheet = tmp("sheet.png");
    let (ok, json) = run(&["sheet", "fixtures/f2-bars.json", "-o", sheet.to_str().unwrap(), "--count", "4", "--columns", "2"], &[]);
    assert!(ok, "{json}");
    assert_eq!(json["width"], 664);

    let video = tmp("bars.mp4");
    let (ok, json) = run(&["render", "fixtures/f2-bars.json", "-o", video.to_str().unwrap()], &[]);
    assert!(ok, "{json}");
    assert_eq!((json["frames"].as_u64(), json["mime"].as_str()), (Some(90), Some("video/mp4")));
    assert_eq!(json["sha256"].as_str().unwrap().len(), 64);
    assert_eq!(std::fs::metadata(&video).unwrap().len(), json["bytes"].as_u64().unwrap());

    // Animated SVG needs no ffmpeg at all.
    let svg = tmp("bars.svg");
    let (ok, json) = run(
        &["render", "fixtures/f2-bars.json", "-o", svg.to_str().unwrap()],
        &[("ANIMATIO_FFMPEG", "/nonexistent/ffmpeg")],
    );
    assert!(ok, "{json}");
    assert_eq!(json["mime"], "image/svg+xml");
    assert!(std::fs::read_to_string(&svg).unwrap().contains("<animate "));
}

#[test]
fn render_needs_a_known_format_and_ffmpeg() {
    let (ok, json) = run(&["render", "fixtures/f4-morph.json", "-o", tmp("x.webm").to_str().unwrap()], &[]);
    assert!(!ok && json["errors"][0]["message"].as_str().unwrap().contains("format"));

    let out = tmp("noffmpeg.mp4");
    let (ok, json) = run(
        &["render", "fixtures/f4-morph.json", "-o", out.to_str().unwrap()],
        &[("ANIMATIO_FFMPEG", "/nonexistent/ffmpeg")],
    );
    assert!(!ok);
    assert!(json["errors"][0]["message"].as_str().unwrap().contains("ANIMATIO_FFMPEG"), "{json}");
    assert!(!out.exists());
}

#[test]
fn schema_is_json_schema() {
    let (ok, json) = run(&["schema"], &[]);
    assert!(ok);
    assert_eq!(json["title"], "Scene");
    assert!(json["properties"]["scenes"].is_object());
}
