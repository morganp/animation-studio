//! Spec checks: fixtures validate, bad specs are rejected with a useful path,
//! still renders are deterministic, and the checked-in schema is current.

use std::path::PathBuf;

use animation_core::{Error, parse, render_still, schema};
use serde_json::{Value, json};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixtures() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = std::fs::read_dir(root().join("fixtures"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .map(|p| {
            (p.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(&p).unwrap())
        })
        .collect();
    out.sort();
    out
}

fn minimal() -> Value {
    json!({
        "version": 0,
        "canvas": { "width": 64, "height": 64, "fps": 10, "duration": 1 },
        "elements": [
            { "type": "rect", "id": "box", "x": 8, "y": 8, "width": 48, "height": 48, "fill": "#0f766e" },
            { "type": "path", "id": "line", "d": "M 0 0 L 64 64" },
            { "type": "text", "id": "label", "x": 32, "y": 32, "text": "hi", "fontSize": 12 }
        ],
        "tracks": [
            { "target": "box", "property": "opacity", "keyframes": [ { "t": 0, "value": 0 }, { "t": 1, "value": 1 } ] }
        ]
    })
}

/// Parses `spec` and returns the issue paths and messages, or panics if it is valid.
fn issues(spec: &Value) -> Vec<(String, String)> {
    match parse(&spec.to_string()) {
        Err(Error::Invalid(issues)) => issues.into_iter().map(|i| (i.path, i.message)).collect(),
        other => panic!("expected a validation failure, got {:?}", other.map(|_| "a valid scene")),
    }
}

fn assert_rejected(spec: &Value, path: &str) {
    let found = issues(spec);
    assert!(found.iter().any(|(p, _)| p == path), "no issue at {path}; got {found:?}");
}

#[test]
fn all_fixtures_are_valid() {
    let all = fixtures();
    assert_eq!(all.len(), 9, "expected nine fixtures");
    for (name, json) in all {
        if let Err(e) = animation_core::parse_document(&json) {
            panic!("{name} is invalid:\n{e}");
        }
    }
}

#[test]
fn minimal_spec_is_valid() {
    parse(&minimal().to_string()).unwrap();
}

#[test]
fn unknown_fields_are_rejected_everywhere() {
    let mut top = minimal();
    top["extra"] = json!(1);
    let mut canvas = minimal();
    canvas["canvas"]["extra"] = json!(1);
    let mut element = minimal();
    element["elements"][0]["radius"] = json!(4);
    let mut keyframe = minimal();
    keyframe["tracks"][0]["keyframes"][0]["easing"] = json!("linear");
    let mut kind = minimal();
    kind["elements"][0]["type"] = json!("script");
    for spec in [top, canvas, element, keyframe, kind] {
        // serde reports these, so the path is a line and column.
        let found = issues(&spec);
        assert!(found[0].0.starts_with("line "), "{found:?}");
    }
}

#[test]
fn canvas_rules() {
    let cases: [(&str, Value, &str); 7] = [
        ("width", json!(65), "canvas.width"),
        ("width", json!(4000), "canvas.width"),
        ("height", json!(8), "canvas.height"),
        ("fps", json!(0), "canvas.fps"),
        ("fps", json!(120), "canvas.fps"),
        ("duration", json!(0), "canvas.duration"),
        ("background", json!("white"), "canvas.background"),
    ];
    for (field, value, path) in cases {
        let mut spec = minimal();
        spec["canvas"][field] = value;
        assert_rejected(&spec, path);
    }

    // The largest allowed fps and duration together are exactly the frame cap.
    let mut longest = minimal();
    longest["canvas"]["fps"] = json!(60);
    longest["canvas"]["duration"] = json!(60.0);
    parse(&longest.to_string()).unwrap();

    let mut version = minimal();
    version["version"] = json!(1);
    assert_rejected(&version, "version");
}

#[test]
fn element_rules() {
    let cases: [(usize, &str, Value, &str); 9] = [
        (0, "fill", json!("teal"), "elements[0].fill"),
        (0, "width", json!(-1), "elements[0].width"),
        (0, "opacity", json!(1.5), "elements[0].opacity"),
        (0, "x", json!(1.0e9), "elements[0].x"),
        (0, "id", json!("9lives"), "elements[0].id"),
        (1, "id", json!("box"), "elements[1].id"),
        (0, "pathProgress", json!(0.5), "elements[0].pathProgress"),
        (1, "d", json!("not a path"), "elements[1].d"),
        (2, "text", json!("two\nlines"), "elements[2].text"),
    ];
    for (index, field, value, path) in cases {
        let mut spec = minimal();
        spec["elements"][index][field] = value;
        assert_rejected(&spec, path);
    }
}

#[test]
fn text_outside_the_bundled_fonts_is_rejected() {
    let mut spec = minimal();
    spec["elements"][2]["text"] = json!("party 🎉");
    let found = issues(&spec);
    assert_eq!(found[0].0, "elements[2].text");
    assert!(found[0].1.contains("U+1F389"), "{found:?}");
}

#[test]
fn along_path_must_name_a_path() {
    let mut missing = minimal();
    missing["elements"][0]["alongPath"] = json!("nowhere");
    assert_rejected(&missing, "elements[0].alongPath");

    let mut wrong_kind = minimal();
    wrong_kind["elements"][0]["alongPath"] = json!("label");
    assert_rejected(&wrong_kind, "elements[0].alongPath");

    let mut ok = minimal();
    ok["elements"][0]["alongPath"] = json!("line");
    ok["elements"][0]["pathProgress"] = json!(0.5);
    parse(&ok.to_string()).unwrap();
}

#[test]
fn track_rules() {
    let cases: [(Value, &str); 9] = [
        (json!({ "target": "ghost", "property": "opacity", "keyframes": [ { "t": 0, "value": 1 } ] }), "tracks[0].target"),
        (json!({ "target": "box", "property": "r", "keyframes": [ { "t": 0, "value": 1 } ] }), "tracks[0].property"),
        (json!({ "target": "box", "property": "pathProgress", "keyframes": [ { "t": 0, "value": 1 } ] }), "tracks[0].property"),
        (json!({ "target": "box", "property": "opacity", "keyframes": [] }), "tracks[0].keyframes"),
        (json!({ "target": "box", "property": "opacity", "keyframes": [ { "t": 2, "value": 1 } ] }), "tracks[0].keyframes[0].t"),
        (json!({ "target": "box", "property": "opacity", "keyframes": [ { "t": 0.5, "value": 1 }, { "t": 0.5, "value": 0 } ] }), "tracks[0].keyframes[1].t"),
        (json!({ "target": "box", "property": "opacity", "keyframes": [ { "t": 0, "value": "#fff" } ] }), "tracks[0].keyframes[0].value"),
        (json!({ "target": "box", "property": "fill", "keyframes": [ { "t": 0, "value": "none" } ] }), "tracks[0].keyframes[0].value"),
        (json!({ "target": "box", "property": "x", "keyframes": [ { "t": 0, "value": 1, "ease": { "cubicBezier": [2, 0, 1, 1] } } ] }), "tracks[0].keyframes[0].ease"),
    ];
    for (track, path) in cases {
        let mut spec = minimal();
        spec["tracks"] = json!([track]);
        assert_rejected(&spec, path);
    }

    // Two tracks for one property may not overlap in time.
    let mut duplicate = minimal();
    let track = duplicate["tracks"][0].clone();
    duplicate["tracks"].as_array_mut().unwrap().push(track);
    assert_rejected(&duplicate, "tracks[1]");

    // But they may follow one another.
    let mut sequential = minimal();
    sequential["canvas"]["duration"] = json!(4);
    sequential["tracks"] = json!([
        { "target": "box", "property": "opacity", "keyframes": [ { "t": 0, "value": 0 }, { "t": 1, "value": 1 } ] },
        { "target": "box", "property": "opacity", "keyframes": [ { "t": 3, "value": 1 }, { "t": 4, "value": 0 } ] }
    ]);
    parse(&sequential.to_string()).unwrap();
}

#[test]
fn morph_rules() {
    let mut spec = minimal();
    spec["tracks"] = json!([
        { "target": "line", "property": "d", "keyframes": [ { "t": 0, "value": "M 0 0 L 64 64" }, { "t": 1, "value": "M 0 64 L 64 0" } ] }
    ]);
    parse(&spec.to_string()).unwrap();

    spec["tracks"][0]["keyframes"][1]["value"] = json!("M 0 0 L 1 1 M 5 5 L 6 6");
    assert_rejected(&spec, "tracks[0].keyframes[1].value");
    spec["tracks"][0]["keyframes"][1]["value"] = json!(3);
    assert_rejected(&spec, "tracks[0].keyframes[1].value");
    spec["tracks"][0]["target"] = json!("box");
    assert_rejected(&spec, "tracks[0].property");
}

#[test]
fn preset_rules() {
    let with = |preset: Value| {
        let mut spec = minimal();
        spec["tracks"] = json!([]);
        spec["presets"] = json!([preset]);
        spec
    };
    for ok in [
        json!({ "target": "box", "use": "fadeIn", "duration": 1 }),
        json!({ "target": "box", "use": "slideIn", "duration": 0.5, "dx": -20 }),
        json!({ "target": "box", "use": "grow", "duration": 0.5, "from": "left" }),
        json!({ "target": "line", "use": "drawOn", "start": 0.5, "duration": 0.5 }),
        json!({ "target": "label", "use": "grow", "duration": 0.5, "ease": "linear" }),
    ] {
        parse(&with(ok.clone()).to_string()).unwrap_or_else(|e| panic!("{ok}: {e}"));
    }
    let cases: [(Value, &str); 9] = [
        (json!({ "target": "ghost", "use": "fadeIn", "duration": 1 }), "presets[0].target"),
        (json!({ "target": "box", "use": "fadeIn", "duration": 0 }), "presets[0].duration"),
        (json!({ "target": "box", "use": "fadeIn", "start": -1, "duration": 1 }), "presets[0].start"),
        (json!({ "target": "box", "use": "fadeIn", "start": 0.5, "duration": 1 }), "presets[0]"),
        (json!({ "target": "box", "use": "drawOn", "duration": 1 }), "presets[0].use"),
        (json!({ "target": "box", "use": "followPath", "duration": 1 }), "presets[0].use"),
        (json!({ "target": "box", "use": "slideIn", "duration": 1 }), "presets[0]"),
        (json!({ "target": "box", "use": "fadeIn", "duration": 1, "dx": 5 }), "presets[0]"),
        (json!({ "target": "label", "use": "grow", "duration": 1, "from": "left" }), "presets[0].from"),
    ];
    for (preset, path) in cases {
        assert_rejected(&with(preset), path);
    }

    // A preset and a track on the same property may not overlap.
    let mut clash = minimal();
    clash["presets"] = json!([{ "target": "box", "use": "fadeIn", "duration": 1 }]);
    assert_rejected(&clash, "presets[0]");

    // fadeIn then fadeOut touch at one time with one value, which is fine.
    let mut touching = minimal();
    touching["canvas"]["duration"] = json!(2);
    touching["tracks"] = json!([]);
    touching["presets"] = json!([
        { "target": "box", "use": "fadeIn", "start": 0, "duration": 1 },
        { "target": "box", "use": "fadeOut", "start": 1, "duration": 1 }
    ]);
    parse(&touching.to_string()).unwrap();
}

#[test]
fn scene_rules() {
    let scenes = || {
        json!({
            "version": 0,
            "canvas": { "width": 64, "height": 64, "fps": 10, "duration": 3 },
            "elements": [],
            "scenes": [
                { "duration": 1, "elements": [ { "type": "rect", "id": "a", "x": 0, "y": 0, "width": 8, "height": 8 } ] },
                { "id": "second", "duration": 2, "transition": { "type": "crossfade", "duration": 0.5 },
                  "elements": [ { "type": "rect", "id": "b", "x": 0, "y": 0, "width": 8, "height": 8 } ],
                  "tracks": [ { "target": "b", "property": "x", "keyframes": [ { "t": 0, "value": 0 }, { "t": 2, "value": 40 } ] } ],
                  "presets": [ { "target": "b", "use": "fadeIn", "duration": 2 } ] }
            ]
        })
    };
    parse(&scenes().to_string()).unwrap();

    let mut sum = scenes();
    sum["canvas"]["duration"] = json!(4);
    assert_rejected(&sum, "scenes");

    let mut first = scenes();
    first["scenes"][0]["transition"] = json!({ "type": "crossfade", "duration": 0.2 });
    assert_rejected(&first, "scenes[0].transition");

    let mut long = scenes();
    long["scenes"][1]["transition"]["duration"] = json!(1.5);
    assert_rejected(&long, "scenes[1].transition.duration");

    // Times inside a scene are relative to it, so 2.5 is past the end of a 2 s scene.
    let mut local = scenes();
    local["scenes"][1]["tracks"][0]["keyframes"][1]["t"] = json!(2.5);
    assert_rejected(&local, "scenes[1].tracks[0].keyframes[1].t");

    let mut clash = scenes();
    clash["scenes"][1]["elements"][0]["id"] = json!("a");
    assert_rejected(&clash, "scenes[1].elements[0].id");

    // A scene's own opacity is taken by its transition.
    let mut opacity = scenes();
    opacity["tracks"] = json!([
        { "target": "second", "property": "opacity", "keyframes": [ { "t": 0, "value": 1 }, { "t": 3, "value": 0 } ] }
    ]);
    assert!(!issues(&opacity).is_empty());
}

#[test]
fn caps_are_enforced() {
    let mut many = minimal();
    let rect = json!({ "type": "rect", "x": 0, "y": 0, "width": 1, "height": 1 });
    many["elements"] = Value::Array(vec![rect; 501]);
    many["tracks"] = json!([]);
    assert_rejected(&many, "elements");

    let mut deep = json!({ "type": "rect", "x": 0, "y": 0, "width": 1, "height": 1 });
    for _ in 0..10 {
        deep = json!({ "type": "group", "children": [deep] });
    }
    let mut nested = minimal();
    nested["elements"] = json!([deep]);
    nested["tracks"] = json!([]);
    assert!(issues(&nested).iter().any(|(_, m)| m.contains("nested deeper")));

    let huge = format!("{{\"version\":0,\"pad\":\"{}\"}}", "x".repeat(1_000_001));
    assert!(matches!(parse(&huge), Err(Error::Invalid(i)) if i[0].message.contains("larger than")));
}

#[test]
fn stills_are_deterministic_and_sized() {
    // f7 to f9 are diagrams, which size their own canvas; tests/explain.rs covers them.
    for (name, json) in fixtures().into_iter().filter(|(name, _)| name.as_str() < "f7") {
        let scene = parse(&json).unwrap();
        let a = render_still(&scene).unwrap();
        let b = render_still(&scene).unwrap();
        assert_eq!((a.width(), a.height()), (640, 360), "{name}");
        if name.starts_with("f5") {
            // The static state of a scene sequence is its first scene, which has only text.
            assert!(a.rgba().chunks(4).all(|p| p[0] != 0xc2), "{name} shows the bar chart");
        }
        assert_eq!(a.rgba().len(), 640 * 360 * 4, "{name}");
        assert!(a.rgba() == b.rgba(), "{name} rendered differently twice");
        assert!(a.rgba().chunks(4).all(|p| p[3] == 255), "{name} has transparent pixels");
        assert!(a.rgba().chunks(4).any(|p| p[..3] != [255, 255, 255]), "{name} is blank");
        assert_eq!(&a.png().unwrap()[..8], b"\x89PNG\r\n\x1a\n", "{name}");
    }
}

#[test]
fn mixed_script_text_draws_every_run() {
    // Each of the three runs (Latin, CJK, Latin) must put ink in its own third of the line.
    let spec = json!({
        "version": 0,
        "canvas": { "width": 300, "height": 60, "fps": 1, "duration": 1 },
        "elements": [
            { "type": "text", "x": 150, "y": 40, "text": "AAAA 完成完成 ZZZZ", "fontSize": 24, "anchor": "middle" }
        ]
    });
    let frame = render_still(&parse(&spec.to_string()).unwrap()).unwrap();
    let ink = |x0: usize, x1: usize| {
        (0..60).any(|y| (x0..x1).any(|x| frame.rgba()[(y * 300 + x) * 4] < 128))
    };
    assert!(ink(40, 100), "left Latin run missing");
    assert!(ink(120, 180), "CJK run missing");
    assert!(ink(200, 260), "right Latin run missing");
}

#[test]
fn draw_progress_and_path_position_change_the_picture() {
    let spec = |progress: f64, position: f64| {
        json!({
            "version": 0,
            "canvas": { "width": 200, "height": 40, "fps": 1, "duration": 1 },
            "elements": [
                { "type": "path", "id": "p", "d": "M 10 20 L 190 20", "strokeWidth": 4, "drawProgress": progress },
                { "type": "circle", "cx": 0, "cy": 0, "r": 6, "fill": "#c2410c", "alongPath": "p", "pathProgress": position }
            ]
        })
    };
    let render = |progress, position| render_still(&parse(&spec(progress, position).to_string()).unwrap()).unwrap();
    let pixel = |f: &animation_core::Frame, x: usize, y: usize| {
        let i = (y * 200 + x) * 4;
        [f.rgba()[i], f.rgba()[i + 1], f.rgba()[i + 2]]
    };

    let half = render(0.5, 1.0);
    assert_eq!(pixel(&half, 50, 20), [0, 0, 0], "first half of the path is drawn");
    assert_eq!(pixel(&half, 150, 20), [255, 255, 255], "second half is not");
    assert_eq!(pixel(&half, 190, 20), [0xc2, 0x41, 0x0c], "dot sits at the path end");

    let none = render(0.0, 0.5);
    assert_eq!(pixel(&none, 50, 20), [255, 255, 255], "nothing drawn at progress 0");
    assert_eq!(pixel(&none, 100, 20), [0xc2, 0x41, 0x0c], "dot sits at the midpoint");
}

#[test]
fn checked_in_schema_is_current() {
    let path = root().join("schema/scene.v0.schema.json");
    let on_disk: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert!(
        on_disk == schema(),
        "schema/scene.v0.schema.json is stale; run: cargo run -p animation -- schema > schema/scene.v0.schema.json"
    );
}
