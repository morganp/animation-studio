//! Animated SVG export checks: the file is self-contained, every SMIL
//! animation is well formed, and a renderer that ignores SMIL shows the
//! static state. Playback in real browsers is checked by tools/svg-check.

use std::path::PathBuf;

use animation_core::{Error, compile, parse, parse_document, smil};
use resvg::usvg::roxmltree;
use serde_json::json;

const FIXTURES: [&str; 9] = [
    "f1-title", "f2-bars", "f3-draw", "f4-morph", "f5-sequence", "f6-pathmorph", "f7-timing", "f8-flow",
    "f9-timing-scroll",
];

fn fixture(name: &str) -> animation_core::Timeline {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(format!("{name}.json"));
    compile(&parse_document(&std::fs::read_to_string(path).unwrap()).unwrap()).unwrap()
}

#[test]
fn export_is_self_contained() {
    for name in FIXTURES {
        let svg = smil::to_svg(&fixture(name)).unwrap();
        let doc = roxmltree::Document::parse(&svg).unwrap_or_else(|e| panic!("{name}: {e}"));
        for node in doc.descendants().filter(|n| n.is_element()) {
            let tag = node.tag_name().name();
            assert!(
                matches!(tag, "svg" | "g" | "rect" | "circle" | "line" | "path" | "animate" | "animateTransform"),
                "{name}: unexpected <{tag}>"
            );
            for attr in node.attributes() {
                let attr_name = attr.name();
                assert!(!attr_name.contains("href") && !attr_name.starts_with("on"), "{name}: {attr_name}");
                assert!(attr_name != "font-family" && attr_name != "style", "{name}: {attr_name}");
                assert!(!attr.value().contains("url("), "{name}: {attr_name} refers to something");
            }
        }
    }
}

#[test]
fn every_animation_is_well_formed() {
    for name in FIXTURES {
        let timeline = fixture(name);
        let svg = smil::to_svg(&timeline).unwrap();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let mut count = 0;
        for node in doc.descendants().filter(|n| matches!(n.tag_name().name(), "animate" | "animateTransform")) {
            count += 1;
            let get = |a: &str| node.attribute(a).unwrap_or_else(|| panic!("{name}: animation without {a}"));
            let values: Vec<&str> = get("values").split(';').collect();
            let times: Vec<f64> = get("keyTimes").split(';').map(|t| t.parse().unwrap()).collect();
            assert!(values.len() >= 2, "{name}");
            assert!(values.iter().all(|v| !v.is_empty()), "{name}: empty value");
            // A count mismatch makes browsers drop the animation without any error.
            assert_eq!(values.len(), times.len(), "{name}: values and keyTimes differ");
            assert_eq!((times[0], times[times.len() - 1]), (0.0, 1.0), "{name}");
            assert!(times.windows(2).all(|w| w[0] <= w[1]), "{name}: keyTimes go backwards");
            if let Some(splines) = node.attribute("keySplines") {
                assert_eq!(node.attribute("calcMode"), Some("spline"), "{name}");
                assert_eq!(splines.split(';').count(), values.len() - 1, "{name}: keySplines count");
            }
            assert_eq!(get("dur"), format!("{}s", timeline.canvas.duration), "{name}");
            if timeline.canvas.looping {
                assert_eq!(node.attribute("repeatCount"), Some("indefinite"), "{name}");
            } else {
                assert_eq!(node.attribute("fill"), Some("freeze"), "{name}");
            }
            if node.tag_name().name() == "animateTransform" {
                // It replaces the parent's whole transform, so the parent must be a
                // group holding exactly that transform type.
                let parent = node.parent().unwrap();
                assert_eq!(parent.tag_name().name(), "g", "{name}");
                let kind = get("type");
                assert!(parent.attribute("transform").unwrap().starts_with(&format!("{kind}(")), "{name}");
            }
        }
        assert!(count > 0, "{name} has no animations");
    }
}

#[test]
fn without_smil_the_export_shows_the_static_state() {
    // resvg ignores SMIL, like rsvg-convert and some feed readers.
    for name in FIXTURES {
        let timeline = fixture(name);
        let svg = smil::to_svg(&timeline).unwrap();
        let tree = resvg::usvg::Tree::from_str(&svg, &Default::default(), &Default::default()).unwrap();
        let (w, h) = (timeline.canvas.width, timeline.canvas.height);
        let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h).unwrap();
        resvg::render(&tree, Default::default(), &mut pixmap.as_mut());

        let still = timeline.render_still().unwrap();
        let differing = still
            .rgba()
            .chunks(4)
            .zip(pixmap.data().chunks(4))
            .filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 24))
            .count();
        // Text is outlines here and real text there, so edges may differ a little.
        assert!(differing < (w * h / 500) as usize, "{name}: {differing} pixels differ from the still");
    }
}

#[test]
fn combinations_smil_cannot_express_are_refused() {
    let base = |tracks: serde_json::Value, extra: serde_json::Value| {
        let mut elements = vec![json!({ "type": "path", "id": "p", "d": "M 0 0 L 60 60", "strokeWidth": 2 })];
        if !extra.is_null() {
            elements.push(extra);
        }
        json!({
            "version": 0,
            "canvas": { "width": 64, "height": 64, "fps": 10, "duration": 1 },
            "elements": elements,
            "tracks": tracks
        })
    };
    let morph = json!({ "target": "p", "property": "d", "keyframes": [ { "t": 0, "value": "M 0 0 L 60 60" }, { "t": 1, "value": "M 0 60 L 60 0" } ] });
    let draw = json!({ "target": "p", "property": "drawProgress", "keyframes": [ { "t": 0, "value": 0 }, { "t": 1, "value": 1 } ] });
    let width = json!({ "target": "p", "property": "strokeWidth", "keyframes": [ { "t": 0, "value": 1 }, { "t": 1, "value": 5 } ] });
    let follower = json!({ "type": "circle", "cx": 0, "cy": 0, "r": 3, "alongPath": "p" });

    for (spec, phrase) in [
        (base(json!([morph, draw]), json!(null)), "morphing"),
        (base(json!([draw, width]), json!(null)), "stroke width"),
        (base(json!([morph]), follower.clone()), "following"),
    ] {
        let timeline = compile(&parse(&spec.to_string()).unwrap()).unwrap();
        // The video renderer handles all of these.
        timeline.render(0.5).unwrap();
        match smil::to_svg(&timeline) {
            Err(Error::Encode(message)) => assert!(message.contains(phrase), "{message}"),
            other => panic!("expected a refusal, got {:?}", other.map(|s| s.len())),
        }
    }

    // Each on its own is fine.
    for spec in [base(json!([morph]), json!(null)), base(json!([draw]), follower)] {
        smil::to_svg(&compile(&parse(&spec.to_string()).unwrap()).unwrap()).unwrap();
    }
}

#[test]
fn steps_and_font_size_have_a_smil_form() {
    let spec = json!({
        "version": 0,
        "canvas": { "width": 200, "height": 60, "fps": 10, "duration": 2, "loop": true },
        "elements": [
            { "type": "text", "id": "t", "x": 100, "y": 40, "text": "Hi & <bye>", "fontSize": 20, "anchor": "middle" }
        ],
        "tracks": [
            { "target": "t", "property": "fontSize", "keyframes": [ { "t": 0, "value": 10 }, { "t": 2, "value": 40 } ] },
            { "target": "t", "property": "opacity", "keyframes": [ { "t": 0, "value": 0 }, { "t": 1, "value": 1, "ease": "stepEnd" } ] }
        ]
    });
    let svg = smil::to_svg(&compile(&parse(&spec.to_string()).unwrap()).unwrap()).unwrap();
    let doc = roxmltree::Document::parse(&svg).unwrap();
    // Font size is a scale of outlines made at the largest size: 10/40 to 40/40.
    let scale = doc.descendants().find(|n| n.attribute("type") == Some("scale")).unwrap();
    assert_eq!(scale.attribute("values"), Some("0.25;1"));
    // The step holds 0 until just before 1 s, then jumps.
    let opacity = doc.descendants().find(|n| n.attribute("attributeName") == Some("opacity")).unwrap();
    assert_eq!(opacity.attribute("values"), Some("0;0;1;1"));
    assert_eq!(opacity.attribute("keyTimes"), Some("0;0.499990;0.500000;1"));
    assert!(!svg.contains("<text"));
}
