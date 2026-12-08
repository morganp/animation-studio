//! Block and arrow diagrams, lowered to a scene.
//!
//! Nodes sit on a grid by column and row. Edges are straight arrows between
//! node borders. The animation builds the picture in the order written:
//! nodes fade in, then each edge is drawn in turn, with an optional token
//! that travels along it.

use std::collections::HashMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{ACCENT, INK, Problems, TEAL, TINT, even, text_width};
use crate::spec::Scene;
use crate::svg::num;
use crate::{Error, color};

pub const MAX_NODES: usize = 40;
pub const MAX_EDGES: usize = 80;
pub const MAX_COL: u32 = 11;
pub const MAX_ROW: u32 = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum FlowKind {
    Flow,
}

/// A block and arrow diagram.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FlowDiagram {
    /// Must be "flow".
    pub kind: FlowKind,
    /// Must be 0.
    pub version: u32,
    /// Optional heading above the diagram.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The blocks, 1 to 40.
    pub nodes: Vec<Node>,
    /// The arrows, drawn and animated in this order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<Edge>,
    /// How the diagram animates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation: Option<FlowAnimation>,
    /// Background colour. Default white.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
}

/// One block.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Node {
    /// Name that edges refer to. Letters, digits, "_" and "-", starting with a letter.
    pub id: String,
    /// Text in the block. Default: the id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Grid column, 0 to 11, left to right.
    pub col: u32,
    /// Grid row, 0 to 7, top to bottom.
    pub row: u32,
    /// Border colour, "#rgb" or "#rrggbb". Default teal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

/// One arrow.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Edge {
    /// Id of the node the arrow leaves.
    pub from: String,
    /// Id of the node the arrow points at.
    pub to: String,
    /// Text beside the arrow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Send a dot along the arrow as it is drawn. Default false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<bool>,
    /// Arrow colour, "#rgb" or "#rrggbb". Default dark grey.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

/// Animation settings for a flow diagram.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FlowAnimation {
    /// Build the diagram step by step. Default true. If false the result is
    /// a still held for 2 seconds plus `hold`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reveal: Option<bool>,
    /// Seconds each edge takes to draw, 0.1 to 5. Default 0.7.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    /// Seconds to hold the finished diagram at the end. Default 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold: Option<f64>,
}

fn valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    id.len() <= 64
        && chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn check(diagram: &FlowDiagram) -> Result<(), Error> {
    let mut problems = Problems::default();
    let bad_colour = "not a colour; use \"#rgb\" or \"#rrggbb\"";
    if diagram.version != 0 {
        problems.add("version", format!("unsupported version {}; use 0", diagram.version));
    }
    if let Some(title) = &diagram.title {
        problems.label("title", title, 80);
    }
    if let Some(background) = &diagram.background
        && color::parse(background).is_none()
    {
        problems.add("background", bad_colour);
    }
    if diagram.nodes.is_empty() || diagram.nodes.len() > MAX_NODES {
        problems.add("nodes", format!("needs 1 to {MAX_NODES} nodes"));
    }
    if diagram.edges.len() > MAX_EDGES {
        problems.add("edges", format!("more than {MAX_EDGES} edges"));
    }

    let mut ids: HashMap<&str, usize> = HashMap::new();
    let mut cells: HashMap<(u32, u32), usize> = HashMap::new();
    for (i, node) in diagram.nodes.iter().take(MAX_NODES).enumerate() {
        let path = format!("nodes[{i}]");
        if !valid_id(&node.id) {
            problems.add(
                format!("{path}.id"),
                "must start with a letter and use only letters, digits, \"_\" and \"-\" (at most 64)",
            );
        } else if let Some(first) = ids.insert(&node.id, i) {
            problems.add(format!("{path}.id"), format!("\"{}\" is already used by nodes[{first}]", node.id));
        }
        problems.label(&format!("{path}.label"), node.label.as_deref().unwrap_or(&node.id), 40);
        if node.col > MAX_COL {
            problems.add(format!("{path}.col"), format!("must be from 0 to {MAX_COL}"));
        }
        if node.row > MAX_ROW {
            problems.add(format!("{path}.row"), format!("must be from 0 to {MAX_ROW}"));
        }
        if let Some(first) = cells.insert((node.col, node.row), i) {
            problems.add(path.clone(), format!("same col and row as nodes[{first}]"));
        }
        if let Some(c) = &node.color
            && color::parse(c).is_none()
        {
            problems.add(format!("{path}.color"), bad_colour);
        }
    }

    let mut seen: HashMap<(&str, &str), usize> = HashMap::new();
    for (i, edge) in diagram.edges.iter().take(MAX_EDGES).enumerate() {
        let path = format!("edges[{i}]");
        for (key, id) in [("from", &edge.from), ("to", &edge.to)] {
            if !ids.contains_key(id.as_str()) {
                problems.add(format!("{path}.{key}"), format!("no node has the id \"{id}\""));
            }
        }
        if edge.from == edge.to {
            problems.add(path.clone(), "an edge cannot go from a node to itself");
        } else if let Some(first) = seen.insert((&edge.from, &edge.to), i) {
            problems.add(path.clone(), format!("same from and to as edges[{first}]"));
        }
        if let Some(label) = &edge.label {
            problems.label(&format!("{path}.label"), label, 40);
        }
        if let Some(c) = &edge.color
            && color::parse(c).is_none()
        {
            problems.add(format!("{path}.color"), bad_colour);
        }
    }

    if let Some(animation) = &diagram.animation {
        if let Some(step) = animation.step
            && (!step.is_finite() || !(0.1..=5.0).contains(&step))
        {
            problems.add("animation.step", "must be from 0.1 to 5 seconds");
        }
        if let Some(hold) = animation.hold
            && (!hold.is_finite() || !(0.0..=30.0).contains(&hold))
        {
            problems.add("animation.hold", "must be from 0 to 30 seconds");
        }
    }
    problems.finish()
}

const MARGIN: f64 = 28.0;
const NODE_HEIGHT: f64 = 52.0;
const CELL_HEIGHT: f64 = 116.0;
const LABEL_SIZE: f64 = 15.0;
const EDGE_LABEL_SIZE: f64 = 12.0;
const HEAD: f64 = 10.0;
/// Seconds between one node starting to fade in and the next.
const NODE_STAGGER: f64 = 0.12;
const NODE_FADE: f64 = 0.4;

/// Lowers a flow diagram to a scene.
pub fn lower(diagram: &FlowDiagram) -> Result<Scene, Error> {
    check(diagram)?;
    let label = |node: &Node| node.label.clone().unwrap_or_else(|| node.id.clone());

    let node_width = diagram
        .nodes
        .iter()
        .map(|n| text_width(&label(n), LABEL_SIZE) + 28.0)
        .fold(110.0, f64::max);
    // The gap between columns must fit the longest label on a horizontal edge.
    let gap = diagram
        .edges
        .iter()
        .filter_map(|e| e.label.as_deref())
        .map(|l| text_width(l, EDGE_LABEL_SIZE) + 36.0)
        .fold(80.0, f64::max);
    let cell_width = node_width + gap;
    let cols = diagram.nodes.iter().map(|n| n.col).max().unwrap_or(0) + 1;
    let rows = diagram.nodes.iter().map(|n| n.row).max().unwrap_or(0) + 1;
    let top = if diagram.title.is_some() { 56.0 } else { MARGIN };
    let width = MARGIN * 2.0 + cell_width * f64::from(cols) - gap;
    let height = top + CELL_HEIGHT * f64::from(rows) - (CELL_HEIGHT - NODE_HEIGHT) + MARGIN;
    if width > 1920.0 || height > 1080.0 {
        return Err(Error::Invalid(vec![crate::Issue {
            path: String::new(),
            message: format!(
                "the diagram would be {} by {} pixels, larger than 1920 by 1080; use shorter labels or fewer columns and rows",
                width.ceil(),
                height.ceil()
            ),
        }]));
    }
    let title_width = diagram.title.as_deref().map_or(0.0, |t| text_width(t, 18.0) + MARGIN * 2.0);
    let width = even(width.max(240.0).max(title_width));
    let height = even(height);
    let background = diagram.background.clone().unwrap_or_else(|| "#ffffff".to_string());

    let centre = |node: &Node| {
        (
            MARGIN + cell_width * f64::from(node.col) + node_width / 2.0,
            top + CELL_HEIGHT * f64::from(node.row) + NODE_HEIGHT / 2.0,
        )
    };
    let by_id: HashMap<&str, &Node> = diagram.nodes.iter().map(|n| (n.id.as_str(), n)).collect();

    let animation = diagram.animation.clone().unwrap_or(FlowAnimation { reveal: None, step: None, hold: None });
    let reveal = animation.reveal.unwrap_or(true);
    let step = animation.step.unwrap_or(0.7);
    let hold = animation.hold.unwrap_or(1.0);
    let nodes_done = NODE_STAGGER * (diagram.nodes.len() - 1) as f64 + NODE_FADE + 0.2;
    let duration = if reveal { nodes_done + step * diagram.edges.len() as f64 + hold } else { 2.0 + hold };
    if duration > 60.0 {
        return Err(Error::Invalid(vec![crate::Issue {
            path: "animation".to_string(),
            message: format!("the animation would last {duration:.1} seconds, more than 60; use a shorter step or hold"),
        }]));
    }

    let mut elements: Vec<Value> = Vec::new();
    let mut presets: Vec<Value> = Vec::new();
    let mut tracks: Vec<Value> = Vec::new();
    if let Some(title) = &diagram.title {
        elements.push(json!({
            "type": "text", "x": MARGIN, "y": 34, "text": title, "fontSize": 18, "fontWeight": "bold", "fill": INK
        }));
    }

    // Edges go under the nodes so an arrow never covers a block.
    for (i, edge) in diagram.edges.iter().enumerate() {
        let (ax, ay) = centre(by_id[edge.from.as_str()]);
        let (bx, by) = centre(by_id[edge.to.as_str()]);
        let (dx, dy) = (bx - ax, by - ay);
        let length = dx.hypot(dy);
        let (ux, uy) = (dx / length, dy / length);
        // Normal to the left of travel: up for an arrow pointing right.
        let (nx, ny) = (uy, -ux);
        // Distance from a node centre to its border along the arrow, plus a gap.
        let reach = (node_width / 2.0 / ux.abs()).min(NODE_HEIGHT / 2.0 / uy.abs()) + 5.0;
        // An opposite edge shares the line, so each moves to its own side.
        let paired = diagram.edges.iter().any(|o| o.from == edge.to && o.to == edge.from);
        let shift = if paired { 9.0 } else { 0.0 };
        let (sx, sy) = (ax + ux * reach + nx * shift, ay + uy * reach + ny * shift);
        let (ex, ey) = (bx - ux * reach + nx * shift, by - uy * reach + ny * shift);
        // The line stops at the base of the head so its square end stays hidden.
        let (lx, ly) = (ex - ux * (HEAD - 2.0), ey - uy * (HEAD - 2.0));
        let (hx, hy) = (ex - ux * HEAD, ey - uy * HEAD);
        let stroke = edge.color.as_deref().unwrap_or(INK);
        let start = nodes_done + step * i as f64;

        elements.push(json!({
            "type": "path", "id": format!("edge-{i}"),
            "d": format!("M {} {} L {} {}", num(sx), num(sy), num(lx), num(ly)),
            "stroke": stroke, "strokeWidth": 2
        }));
        elements.push(json!({
            "type": "path", "id": format!("head-{i}"),
            "d": format!(
                "M {} {} L {} {} L {} {} Z",
                num(ex), num(ey),
                num(hx + nx * HEAD * 0.45), num(hy + ny * HEAD * 0.45),
                num(hx - nx * HEAD * 0.45), num(hy - ny * HEAD * 0.45)
            ),
            "fill": stroke, "stroke": "none"
        }));
        if reveal {
            presets.push(json!({ "target": format!("edge-{i}"), "use": "drawOn", "start": start, "duration": step * 0.8 }));
            presets.push(json!({ "target": format!("head-{i}"), "use": "fadeIn", "start": start + step * 0.7, "duration": step * 0.3 }));
        }
        if let Some(text) = edge.label.as_deref().filter(|t| !t.is_empty()) {
            let (mx, my) = ((sx + ex) / 2.0, (sy + ey) / 2.0);
            let half = text_width(text, EDGE_LABEL_SIZE) / 2.0;
            elements.push(json!({
                "type": "text", "id": format!("label-{i}"),
                "x": mx + nx * (10.0 + half * nx.abs()),
                "y": my + ny * 12.0 + EDGE_LABEL_SIZE * 0.35,
                "text": text, "fontSize": EDGE_LABEL_SIZE, "anchor": "middle", "fill": stroke
            }));
            if reveal {
                presets.push(json!({ "target": format!("label-{i}"), "use": "fadeIn", "start": start, "duration": step * 0.5 }));
            }
        }
        if reveal && edge.token.unwrap_or(false) {
            elements.push(json!({
                "type": "circle", "id": format!("token-{i}"), "cx": 0, "cy": 0, "r": 6, "fill": ACCENT,
                "opacity": 0, "alongPath": format!("edge-{i}"), "pathProgress": 1
            }));
            let end = start + step * 0.8;
            tracks.push(json!({ "target": format!("token-{i}"), "property": "opacity", "keyframes": [
                { "t": 0, "value": 0 },
                { "t": start, "value": 1, "ease": "stepEnd" },
                { "t": end, "value": 0, "ease": "stepEnd" } ] }));
            tracks.push(json!({ "target": format!("token-{i}"), "property": "pathProgress", "keyframes": [
                { "t": start, "value": 0 }, { "t": end, "value": 1, "ease": "easeInOut" } ] }));
        }
    }

    for (i, node) in diagram.nodes.iter().enumerate() {
        let (cx, cy) = centre(node);
        elements.push(json!({
            "type": "group", "id": format!("node-{i}"),
            "children": [
                { "type": "rect", "x": cx - node_width / 2.0, "y": cy - NODE_HEIGHT / 2.0,
                  "width": node_width, "height": NODE_HEIGHT, "rx": 8,
                  "fill": TINT, "stroke": node.color.as_deref().unwrap_or(TEAL), "strokeWidth": 2 },
                { "type": "text", "x": cx, "y": cy + LABEL_SIZE * 0.36, "text": label(node),
                  "fontSize": LABEL_SIZE, "fontWeight": "bold", "anchor": "middle", "fill": INK }
            ]
        }));
        if reveal {
            presets.push(json!({
                "target": format!("node-{i}"), "use": "fadeIn",
                "start": NODE_STAGGER * i as f64, "duration": NODE_FADE
            }));
        }
    }

    super::finish(
        "flow",
        json!({
            "version": 0,
            "canvas": { "width": width, "height": height, "fps": 30, "duration": duration, "background": background },
            "elements": elements,
            "tracks": tracks,
            "presets": presets
        }),
    )
}
