//! Timing and flow diagrams: they lower to valid scenes, reject bad input
//! with paths into the diagram, and animate as a reveal.

use std::path::PathBuf;

use animation_core::explain::{flow, timing};
use animation_core::{Error, Kind, Scene, compile, parse_document, schema_for, smil};
use serde_json::{Value, json};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn lower(doc: Value) -> Result<Scene, Error> {
    parse_document(&doc.to_string())
}

/// The paths and messages of a rejected document, joined for searching.
fn problems(doc: Value) -> String {
    match lower(doc.clone()) {
        Err(Error::Invalid(issues)) => {
            issues.iter().map(|i| format!("{}: {}", i.path, i.message)).collect::<Vec<_>>().join("\n")
        }
        other => panic!("{doc} should be invalid, got {other:?}"),
    }
}

fn timing_doc() -> Value {
    json!({
        "kind": "timing", "version": 0,
        "signals": [
            { "name": "clk", "wave": "p..." },
            { "name": "valid", "wave": "01.0" },
            { "name": "data", "wave": "x=.x", "data": ["A"] }
        ]
    })
}

fn flow_doc() -> Value {
    json!({
        "kind": "flow", "version": 0,
        "nodes": [ { "id": "a", "col": 0, "row": 0 }, { "id": "b", "label": "B side", "col": 1, "row": 0 } ],
        "edges": [ { "from": "a", "to": "b", "label": "go", "token": true }, { "from": "b", "to": "a" } ]
    })
}

fn pixel(frame: &animation_core::Frame, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * frame.width() + x) * 4) as usize;
    [frame.rgba()[i], frame.rgba()[i + 1], frame.rgba()[i + 2]]
}

#[test]
fn kind_selects_the_document_type() {
    lower(timing_doc()).unwrap();
    lower(flow_doc()).unwrap();
    let scene = json!({ "version": 0, "canvas": { "width": 64, "height": 64, "fps": 10, "duration": 1 }, "elements": [] });
    lower(scene.clone()).unwrap();
    let mut tagged = scene;
    tagged["kind"] = json!("scene");
    lower(tagged.clone()).unwrap();
    tagged["kind"] = json!("gantt");
    assert!(problems(tagged.clone()).contains("kind: unknown kind \"gantt\""));
    tagged["kind"] = json!(3);
    assert!(problems(tagged).contains("kind: must be a string"));
    // A diagram key in the wrong kind of document is an unknown field.
    let mut mixed = timing_doc();
    mixed["nodes"] = json!([]);
    assert!(problems(mixed).contains("unknown field `nodes`"));
}

#[test]
fn lowering_is_deterministic_and_sized_to_fit() {
    for doc in [timing_doc(), flow_doc()] {
        let a = lower(doc.clone()).unwrap();
        assert_eq!(a, lower(doc).unwrap());
        assert!(a.canvas.width.is_multiple_of(2) && a.canvas.height.is_multiple_of(2));
    }
    // More cycles make a wider canvas; more signals a taller one.
    let small = lower(timing_doc()).unwrap();
    let mut doc = timing_doc();
    doc["signals"][0]["wave"] = json!("p...............");
    doc["signals"].as_array_mut().unwrap().push(json!({ "name": "extra", "wave": "0" }));
    let big = lower(doc).unwrap();
    assert!(big.canvas.width > small.canvas.width && big.canvas.height > small.canvas.height);
    // A long title widens the canvas so it is not cut off.
    let mut doc = timing_doc();
    doc["title"] = json!("A rather long title that would not fit over four clock cycles");
    assert!(lower(doc).unwrap().canvas.width > small.canvas.width);
    // The widest wave still fits the largest canvas.
    let mut doc = timing_doc();
    doc["signals"][0]["wave"] = json!("p".repeat(timing::MAX_CYCLES));
    assert!(lower(doc).unwrap().canvas.width <= 1920);
}

#[test]
fn timing_problems_point_into_the_diagram() {
    let with = |edit: &dyn Fn(&mut Value)| {
        let mut doc = timing_doc();
        edit(&mut doc);
        problems(doc)
    };
    assert!(with(&|d| d["signals"][1]["wave"] = json!("01q0")).contains("signals[1].wave: unknown wave character 'q'"));
    assert!(with(&|d| d["signals"][1]["wave"] = json!(".1")).contains("signals[1].wave: a wave cannot start"));
    assert!(with(&|d| d["signals"][1]["wave"] = json!("0|1")).contains("gap marker"));
    assert!(with(&|d| d["signals"][1]["wave"] = json!("")).contains("signals[1].wave: needs 1 to 64 cycles"));
    assert!(with(&|d| d["signals"][0]["wave"] = json!("p".repeat(65))).contains("signals[0].wave"));
    assert!(with(&|d| d["signals"][2]["data"] = json!(["A", "B"])).contains("signals[2].data: 2 labels but the wave has 1"));
    assert!(with(&|d| d["signals"][0]["name"] = json!("clk \u{1F600}")).contains("signals[0].name: character"));
    assert!(with(&|d| d["signals"][0]["color"] = json!("teal")).contains("signals[0].color"));
    assert!(with(&|d| d["signals"] = json!([])).contains("signals: needs 1 to 24"));
    assert!(with(&|d| d["markers"] = json!([{ "at": 9 }])).contains("markers[0].at: must be from 0 to 4"));
    assert!(with(&|d| d["version"] = json!(1)).contains("version"));
    assert!(with(&|d| d["animation"] = json!({ "duration": 0.5, "hold": 1 })).contains("animation.duration"));
    assert!(with(&|d| d["animation"] = json!({ "duration": 90 })).contains("animation.duration"));
    // Several problems are reported together.
    let both = with(&|d| {
        d["signals"][0]["wave"] = json!("?");
        d["signals"][1]["color"] = json!("red");
    });
    assert!(both.contains("signals[0].wave") && both.contains("signals[1].color"), "{both}");
}

#[test]
fn flow_problems_point_into_the_diagram() {
    let with = |edit: &dyn Fn(&mut Value)| {
        let mut doc = flow_doc();
        edit(&mut doc);
        problems(doc)
    };
    assert!(with(&|d| d["edges"][0]["to"] = json!("zed")).contains("edges[0].to: no node has the id \"zed\""));
    assert!(with(&|d| d["edges"][0]["to"] = json!("a")).contains("edges[0]: an edge cannot go from a node to itself"));
    assert!(with(&|d| d["edges"][1] = json!({ "from": "a", "to": "b" })).contains("edges[1]: same from and to as edges[0]"));
    assert!(with(&|d| d["nodes"][1]["id"] = json!("a")).contains("nodes[1].id: \"a\" is already used"));
    assert!(with(&|d| d["nodes"][1]["id"] = json!("1b")).contains("nodes[1].id: must start with a letter"));
    assert!(with(&|d| d["nodes"][1]["col"] = json!(0)).contains("nodes[1]: same col and row as nodes[0]"));
    assert!(with(&|d| d["nodes"][1]["col"] = json!(12)).contains("nodes[1].col"));
    assert!(with(&|d| d["nodes"][1]["row"] = json!(8)).contains("nodes[1].row"));
    assert!(with(&|d| d["nodes"] = json!([])).contains("nodes: needs 1 to 40"));
    assert!(with(&|d| d["animation"] = json!({ "step": 0 })).contains("animation.step"));
    assert!(with(&|d| d["animation"] = json!({ "hold": 59.5 })).contains("animation.hold"));
    // Too wide for the canvas: long labels across many columns.
    let wide = with(&|d| {
        d["nodes"][1]["col"] = json!(11);
        d["nodes"][1]["label"] = json!("a label that is quite long indeed");
    });
    assert!(wide.contains("larger than 1920 by 1080"), "{wide}");
}

#[test]
fn the_largest_diagrams_still_lower() {
    let signals: Vec<Value> = (0..timing::MAX_SIGNALS)
        .map(|i| json!({ "name": format!("bus{i}"), "wave": "=".repeat(timing::MAX_CYCLES) }))
        .collect();
    let message = problems(json!({ "kind": "timing", "version": 0, "signals": signals }));
    assert!(message.contains("too large to draw"), "{message}");
    let signals: Vec<Value> = (0..timing::MAX_SIGNALS)
        .map(|i| json!({ "name": format!("s{i}"), "wave": "01".repeat(timing::MAX_CYCLES / 2) }))
        .collect();
    lower(json!({ "kind": "timing", "version": 0, "signals": signals })).unwrap();

    let nodes: Vec<Value> = (0..flow::MAX_NODES as u32)
        .map(|i| json!({ "id": format!("n{i}"), "col": i % 8, "row": i / 8 }))
        .collect();
    let edges: Vec<Value> = (0..flow::MAX_NODES - 1)
        .map(|i| json!({ "from": format!("n{i}"), "to": format!("n{}", i + 1), "token": true }))
        .collect();
    lower(json!({ "kind": "flow", "version": 0, "nodes": nodes, "edges": edges, "animation": { "step": 0.5 } })).unwrap();
}

#[test]
fn timing_reveals_from_left_to_right() {
    let timeline = compile(&lower(timing_doc()).unwrap()).unwrap();
    let (w, h) = (timeline.canvas.width, timeline.canvas.height);
    let ink = |frame: &animation_core::Frame, from: u32, to: u32| {
        (from..to).any(|x| (0..h).any(|y| pixel(frame, x, y) == [0x1f, 0x29, 0x37]))
    };
    let start = timeline.render(0.0).unwrap();
    let end = timeline.render(timeline.canvas.duration).unwrap();
    let still = timeline.render_still().unwrap();
    assert_eq!(end.rgba(), still.rgba(), "the finished diagram is the static state");
    // Names are always visible; waves in the right half are hidden at the start.
    assert!(ink(&start, 0, 60), "signal names show from the first frame");
    assert!(!ink(&start, w / 2, w), "waves are hidden at the start");
    assert!(ink(&end, w / 2, w), "waves show at the end");
    let sweep = timeline.canvas.duration - 1.0;
    let half = timeline.render(sweep / 2.0).unwrap();
    assert!(ink(&half, 70, w / 2) && !ink(&half, w * 3 / 4, w), "half way, only the left part shows");

    let mut doc = timing_doc();
    doc["animation"] = json!({ "reveal": false, "duration": 2 });
    let fixed = compile(&lower(doc).unwrap()).unwrap();
    assert_eq!(fixed.render(0.0).unwrap().rgba(), fixed.render_still().unwrap().rgba());
    assert_eq!(fixed.canvas.duration, 2.0);
}

#[test]
fn flow_builds_up_and_ends_at_the_static_state() {
    let timeline = compile(&lower(flow_doc()).unwrap()).unwrap();
    let count = |frame: &animation_core::Frame| frame.rgba().chunks(4).filter(|p| p[..3] != [255, 255, 255]).count();
    let frames: Vec<usize> = [0.0, 0.4, 1.0, 1.6, timeline.canvas.duration]
        .iter()
        .map(|t| count(&timeline.render(*t).unwrap()))
        .collect();
    assert_eq!(frames[0], 0, "nothing shows at the start");
    assert!(frames.windows(2).take(2).all(|w| w[0] < w[1]), "the picture builds up: {frames:?}");
    let end = timeline.render(timeline.canvas.duration).unwrap();
    assert_eq!(end.rgba(), timeline.render_still().unwrap().rgba());
    // The token is orange and only shows while its edge is drawn.
    let orange = |t: f64| timeline.render(t).unwrap().rgba().chunks(4).any(|p| p[..3] == [0xc2, 0x41, 0x0c]);
    assert!(orange(1.0) && !orange(0.3) && !orange(timeline.canvas.duration));
}

#[test]
fn diagrams_export_to_animated_svg() {
    for name in ["f7-timing", "f8-flow", "f9-timing-scroll"] {
        let json = std::fs::read_to_string(root().join("fixtures").join(format!("{name}.json"))).unwrap();
        let timeline = compile(&parse_document(&json).unwrap()).unwrap();
        let svg = smil::to_svg(&timeline).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(svg.contains("<animate"), "{name} has no animation");
    }
}

#[test]
fn checked_in_diagram_schemas_are_current() {
    for (kind, name) in [(Kind::Timing, "timing"), (Kind::Flow, "flow")] {
        let path = root().join(format!("schema/{name}.v0.schema.json"));
        let on_disk: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(
            on_disk == schema_for(kind),
            "schema/{name}.v0.schema.json is stale; run: cargo run -p animation -- schema --kind {name} > schema/{name}.v0.schema.json"
        );
    }
}

fn scrolling(animation: Value) -> Value {
    let mut doc = timing_doc();
    doc["signals"][0]["wave"] = json!("p.......");
    doc["signals"][1]["wave"] = json!("01010100");
    doc["signals"][2]["wave"] = json!("00110010");
    doc["signals"][2]["data"] = json!([]);
    doc["animation"] = animation;
    doc
}

#[test]
fn scroll_slides_the_waves_past_a_fixed_now_line() {
    let timeline = compile(&lower(scrolling(json!({ "scroll": true, "window": 4, "speed": 2 }))).unwrap()).unwrap();
    let (w, h) = (timeline.canvas.width, timeline.canvas.height);
    // Eight cycles at two a second, then the default one second hold.
    assert_eq!(timeline.canvas.duration, 5.0);
    let ink = |frame: &animation_core::Frame, from: u32, to: u32| {
        (from..to).any(|x| (0..h).any(|y| pixel(frame, x, y) == [0x1f, 0x29, 0x37]))
    };
    let names = 60;
    let start = timeline.render(0.0).unwrap();
    assert!(ink(&start, 0, names), "names show from the first frame");
    assert!(!ink(&start, names, w), "nothing is in the window yet");
    let mid = timeline.render(2.0).unwrap();
    assert!(ink(&mid, names, w), "waves are flowing");
    // Names stay where they are and nothing leaks into the name column.
    for t in [0.0, 1.0, 2.5, 4.0, 5.0] {
        let frame = timeline.render(t).unwrap();
        let background = [255, 255, 255];
        let right_margin = (w - 10..w).all(|x| (0..h).all(|y| pixel(&frame, x, y) == background));
        assert!(right_margin, "waves are hidden right of the now line at {t}");
    }
    // Waves move: two frames a second apart differ inside the window.
    assert_ne!(timeline.render(2.0).unwrap().rgba(), timeline.render(2.5).unwrap().rgba());
    // The still shows the first window of cycles, which has waves in it.
    assert!(ink(&timeline.render_still().unwrap(), names, w));
    // After the sweep the picture holds.
    assert_eq!(timeline.render(4.5).unwrap().rgba(), timeline.render(5.0).unwrap().rgba());
}

#[test]
fn repeat_scrolls_forever_and_closes_the_loop() {
    let scene = lower(scrolling(json!({ "scroll": true, "repeat": true, "window": 4, "speed": 2 }))).unwrap();
    assert!(scene.canvas.looping);
    let timeline = compile(&scene).unwrap();
    assert_eq!(timeline.canvas.duration, 4.0, "eight cycles at two a second");
    let first = timeline.render(0.0).unwrap();
    // The window is full from the first frame: no empty start in a loop.
    let (w, h) = (timeline.canvas.width, timeline.canvas.height);
    assert!((60..w).any(|x| (0..h).any(|y| pixel(&first, x, y) == [0x1f, 0x29, 0x37])));
    // The frame after the last is the first one again.
    // Equal up to a pixel or two where the round end cap of the first copy's
    // lines overlaps the round start cap of the second copy's.
    let last = timeline.render(timeline.canvas.duration).unwrap();
    let off = first.rgba().iter().zip(last.rgba()).filter(|(a, b)| a.abs_diff(**b) > 0).count();
    let worst = first.rgba().iter().zip(last.rgba()).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    assert!(off <= 12 && worst <= 100, "{off} values differ by up to {worst}");
    assert_ne!(timeline.render(1.0).unwrap().rgba(), first.rgba());
    // The speed is adjusted to a whole number of frames.
    let odd = compile(&lower(scrolling(json!({ "scroll": true, "repeat": true, "speed": 1.7 }))).unwrap()).unwrap();
    assert_eq!((odd.canvas.duration * 30.0).fract(), 0.0);
    // The SVG export loops forever.
    assert!(smil::to_svg(&timeline).unwrap().contains("repeatCount=\"indefinite\""));
}

#[test]
fn scroll_options_are_checked() {
    let with = |animation: Value| problems(scrolling(animation));
    assert!(with(json!({ "window": 4 })).contains("animation.window: only used with scroll"));
    assert!(with(json!({ "speed": 2 })).contains("animation.speed: only used with scroll"));
    assert!(with(json!({ "repeat": true })).contains("animation.repeat: only used with scroll"));
    assert!(with(json!({ "scroll": true, "reveal": true })).contains("animation.reveal"));
    assert!(with(json!({ "scroll": true, "duration": 5 })).contains("animation.duration: not used with scroll"));
    assert!(with(json!({ "scroll": true, "window": 1 })).contains("animation.window: must be from 2 to 64"));
    assert!(with(json!({ "scroll": true, "speed": 0.1 })).contains("animation.speed"));
    assert!(with(json!({ "scroll": true, "speed": 21 })).contains("animation.speed"));
    assert!(with(json!({ "scroll": true, "repeat": true, "window": 9 })).contains("cannot exceed the wave length (8"));
    // Slow enough to pass the 60 second limit.
    let mut long = scrolling(json!({ "scroll": true, "speed": 0.25 }));
    long["signals"][0]["wave"] = json!("p".repeat(40));
    assert!(problems(long).contains("more than 60"));
    // A window wider than the wave still lowers: the wave flows in and stops.
    lower(scrolling(json!({ "scroll": true, "window": 20 }))).unwrap();
}
