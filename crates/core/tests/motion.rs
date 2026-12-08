//! Motion checks: tracks, presets and scenes evaluate as specified, frames
//! match golden hashes, and encoded files have the right shape.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;

use animation_core::{Format, Timeline, compile, encode, parse, parse_document};
use serde_json::json;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture(name: &str) -> Timeline {
    let json = std::fs::read_to_string(root().join("fixtures").join(format!("{name}.json"))).unwrap();
    compile(&parse_document(&json).unwrap()).unwrap()
}

const FIXTURES: [&str; 9] = [
    "f1-title", "f2-bars", "f3-draw", "f4-morph", "f5-sequence", "f6-pathmorph", "f7-timing", "f8-flow",
    "f9-timing-scroll",
];

fn blank(frame: &animation_core::Frame) -> bool {
    frame.rgba().chunks(4).all(|p| p == [255, 255, 255, 255])
}

#[test]
fn presets_start_hidden_and_end_at_the_static_state() {
    // f1 to f3 are written with the end state as the static state.
    for name in ["f1-title", "f2-bars", "f3-draw"] {
        let timeline = fixture(name);
        let end = timeline.render(timeline.canvas.duration).unwrap();
        let still = timeline.render_still().unwrap();
        assert!(end.rgba() == still.rgba(), "{name}: end frame differs from the still");
    }
    assert!(blank(&fixture("f1-title").render(0.0).unwrap()), "f1 starts blank");
    assert!(blank(&fixture("f3-draw").render(0.0).unwrap()), "f3 starts blank");
    assert!(!blank(&fixture("f1-title").render(0.5).unwrap()), "f1 is fading in at 0.5 s");
}

#[test]
fn looping_fixtures_end_where_they_start() {
    for name in ["f4-morph", "f6-pathmorph"] {
        let timeline = fixture(name);
        assert!(timeline.canvas.looping);
        let first = timeline.render(0.0).unwrap();
        let wrap = timeline.render(timeline.canvas.duration).unwrap();
        assert!(first.rgba() == wrap.rgba(), "{name} does not loop");
        let mid = timeline.render(timeline.canvas.duration / 2.0).unwrap();
        assert!(first.rgba() != mid.rgba(), "{name} does not move");
    }
}

#[test]
fn scenes_cut_and_crossfade() {
    let spec = |transition: serde_json::Value| {
        let mut second = json!({
            "duration": 1,
            "elements": [ { "type": "rect", "x": 0, "y": 0, "width": 64, "height": 64, "fill": "#0000ff" } ]
        });
        if !transition.is_null() {
            second["transition"] = transition;
        }
        json!({
            "version": 0,
            "canvas": { "width": 64, "height": 64, "fps": 10, "duration": 2 },
            "elements": [],
            "scenes": [
                { "duration": 1, "elements": [ { "type": "rect", "x": 0, "y": 0, "width": 64, "height": 64, "fill": "#ff0000" } ] },
                second
            ]
        })
    };
    let pixel = |timeline: &Timeline, t: f64| {
        let f = timeline.render(t).unwrap();
        [f.rgba()[0], f.rgba()[1], f.rgba()[2]]
    };

    let cut = compile(&parse(&spec(json!(null)).to_string()).unwrap()).unwrap();
    assert_eq!(pixel(&cut, 0.0), [255, 0, 0]);
    assert_eq!(pixel(&cut, 0.95), [255, 0, 0]);
    assert_eq!(pixel(&cut, 1.0), [0, 0, 255]);
    assert_eq!(pixel(&cut, 2.0), [0, 0, 255]);

    let fade = compile(&parse(&spec(json!({ "type": "crossfade", "duration": 0.4 })).to_string()).unwrap()).unwrap();
    assert_eq!(pixel(&fade, 0.8), [255, 0, 0]);
    assert_eq!(pixel(&fade, 1.2), [0, 0, 255]);
    let mid = pixel(&fade, 1.0);
    assert!(mid[0] > 60 && mid[2] > 60, "both scenes show mid fade: {mid:?}");
}

#[test]
fn scene_times_are_local() {
    let spec = json!({
        "version": 0,
        "canvas": { "width": 100, "height": 20, "fps": 10, "duration": 2 },
        "elements": [],
        "scenes": [
            { "duration": 1, "elements": [] },
            { "duration": 1,
              "elements": [ { "type": "rect", "id": "r", "x": 0, "y": 0, "width": 10, "height": 20, "fill": "#000" } ],
              "tracks": [ { "target": "r", "property": "x", "keyframes": [ { "t": 0, "value": 0 }, { "t": 1, "value": 90 } ] } ] }
        ]
    });
    let timeline = compile(&parse(&spec.to_string()).unwrap()).unwrap();
    let dark = |t: f64, x: usize| timeline.render(t).unwrap().rgba()[(10 * 100 + x) * 4] == 0;
    assert!(dark(1.0, 5), "rect is at x 0 when its scene starts");
    assert!(dark(1.5, 50), "and halfway across halfway through its scene");
    assert!(dark(2.0, 95));
}

#[test]
fn frames_match_golden_hashes() {
    // Guards against accidental changes to rendering. If a change is meant,
    // regenerate with: ANIMATION_BLESS=1 cargo test -p animation-core --test motion
    let path = root().join("crates/core/tests/golden/frames.json");
    let mut actual: BTreeMap<String, String> = BTreeMap::new();
    for name in FIXTURES {
        let timeline = fixture(name);
        let frames = timeline.frame_count();
        for index in [0, frames / 3, frames / 2, frames - 1] {
            let frame = timeline.render(timeline.frame_time(index)).unwrap();
            actual.insert(format!("{name}@{index}"), encode::sha256_hex(frame.rgba()));
        }
    }
    if std::env::var_os("ANIMATION_BLESS").is_some() {
        std::fs::write(&path, serde_json::to_string_pretty(&actual).unwrap() + "\n").unwrap();
        return;
    }
    let expected: BTreeMap<String, String> =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let changed: Vec<&String> = actual.iter().filter(|(k, v)| expected.get(*k) != Some(v)).map(|(k, _)| k).collect();
    assert!(changed.is_empty() && actual.len() == expected.len(), "frames changed: {changed:?}");
}

#[test]
fn contact_sheet_has_the_expected_size() {
    let sheet = fixture("f4-morph").contact_sheet(6, 3).unwrap();
    // Three 320 px tiles and four 8 px gaps wide; two rows of 180 + 18 + 8, plus the top gap.
    assert_eq!((sheet.width(), sheet.height()), (992, 420));
    let one = fixture("f4-morph").contact_sheet(1, 4).unwrap();
    assert_eq!((one.width(), one.height()), (336, 214));
}

/// Reads stream facts with ffprobe: frame count, width, height, pixel format.
fn probe(path: &std::path::Path) -> Vec<String> {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-count_frames", "-select_streams", "v:0"])
        .args(["-show_entries", "stream=width,height,pix_fmt,nb_read_frames", "-of", "csv=p=0"])
        .arg(path)
        .output()
        .expect("ffprobe is needed for the encode tests");
    String::from_utf8_lossy(&out.stdout).trim().split(',').map(str::to_string).collect()
}

#[test]
fn encodes_mp4_and_gif() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("encode");
    let timeline = fixture("f4-morph");

    let mp4 = encode::encode(&timeline, Format::Mp4, &dir.join("f4.mp4")).unwrap();
    assert_eq!((mp4.frames, mp4.width, mp4.height, mp4.fps), (60, 640, 360, 30));
    assert_eq!(mp4.mime, "video/mp4");
    assert_eq!(probe(&mp4.path), ["640", "360", "yuv420p", "60"]);
    assert_eq!(mp4.sha256, encode::sha256_hex(&std::fs::read(&mp4.path).unwrap()));

    // Same frames, same ffmpeg, same bytes.
    let again = encode::encode(&timeline, Format::Mp4, &dir.join("f4-again.mp4")).unwrap();
    assert_eq!(mp4.sha256, again.sha256);

    let gif = encode::encode(&timeline, Format::Gif, &dir.join("f4.gif")).unwrap();
    assert_eq!(gif.mime, "image/gif");
    let facts = probe(&gif.path);
    assert_eq!((&facts[0], &facts[1], &facts[3]), (&"640".to_string(), &"360".to_string(), &"60".to_string()));

    // No temporary files are left behind.
    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with('.'))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}
