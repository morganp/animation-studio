//! Timing diagrams in a WaveDrom-like notation, lowered to a scene.
//!
//! Each signal has a `wave` string with one character per clock cycle:
//!
//! | char | meaning |
//! |---|---|
//! | `p`, `n` | clock cycle, high first (`p`) or low first (`n`) |
//! | `0`, `1` | low, high |
//! | `x` | unknown |
//! | `z` | high impedance |
//! | `=`, `2` to `9` | a bus value, labelled from `data` in order |
//! | `.` | same as the previous cycle |
//!
//! By default the animation is a reveal from left to right behind a cursor,
//! which is how a waveform is read. With `scroll` the waves instead slide left
//! past a fixed "now" line, like a simulator or oscilloscope running.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{ACCENT, INK, MUTED, Problems, TINT, even, text_width};
use crate::spec::Scene;
use crate::svg::num;
use crate::{Error, color};

pub const MAX_SIGNALS: usize = 24;
pub const MAX_CYCLES: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum TimingKind {
    Timing,
}

/// A timing diagram.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TimingDiagram {
    /// Must be "timing".
    pub kind: TimingKind,
    /// Must be 0.
    pub version: u32,
    /// Optional heading above the diagram.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Signals from top to bottom, 1 to 24.
    pub signals: Vec<Signal>,
    /// Vertical lines that point out a moment, such as a handshake.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<Marker>,
    /// How the diagram animates. Default: reveal left to right.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation: Option<TimingAnimation>,
    /// Background colour. Default white.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
}

/// One row of the diagram.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Signal {
    /// Label at the left.
    pub name: String,
    /// One character per cycle: p n 0 1 x z = 2-9 and "." to repeat. Up to
    /// 64 cycles. Shorter waves are extended with their last state.
    pub wave: String,
    /// Labels for the bus values in the wave, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub data: Vec<String>,
    /// Line colour, "#rgb" or "#rrggbb". Default dark grey.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

/// A vertical marker line.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Marker {
    /// Position in cycles from the left edge. 3 is the boundary before the
    /// fourth cycle; 3.5 is the middle of it.
    pub at: f64,
    /// Text under the line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// Animation settings for a timing diagram.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TimingAnimation {
    /// Reveal the waves from left to right. Default true. If false the
    /// result is a still held for `duration`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reveal: Option<bool>,
    /// Total length in seconds. Default: 0.35 s per cycle (2 to 20 s) plus `hold`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
    /// Seconds to hold the finished diagram at the end. Default 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold: Option<f64>,
    /// Scroll the waves left past a fixed "now" line at the right edge, as if
    /// a simulation were running, instead of revealing them. Names stay in
    /// place. The still frame shows the first `window` cycles. Default false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scroll: Option<bool>,
    /// With `scroll`: how many cycles are visible at once, 2 to 64. Default:
    /// the wave length, at most 12.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<u32>,
    /// With `scroll`: cycles passing the "now" line per second, 0.25 to 20.
    /// Default 2.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
    /// With `scroll`: run forever. The wave is tiled end to start, so it
    /// must end in the state it begins in, as a clock or a repeating
    /// transfer does. Makes a looping animation; `hold` is not used and
    /// `window` cannot exceed the wave length. Default false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat: Option<bool>,
}

/// The state of a signal during one cycle.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Cell {
    Low,
    High,
    ClockHighFirst,
    ClockLowFirst,
    Unknown,
    HighZ,
    /// A bus value. `first` marks the cycle where the value starts.
    Data { first: bool },
}

/// Parses a wave string into one cell per cycle.
fn cells(wave: &str) -> Result<Vec<Cell>, String> {
    let mut out: Vec<Cell> = Vec::new();
    for c in wave.chars() {
        let cell = match c {
            'p' | 'P' => Cell::ClockHighFirst,
            'n' | 'N' => Cell::ClockLowFirst,
            '0' | 'l' | 'L' => Cell::Low,
            '1' | 'h' | 'H' => Cell::High,
            'x' => Cell::Unknown,
            'z' => Cell::HighZ,
            '=' | '2'..='9' => Cell::Data { first: true },
            '.' => match out.last() {
                Some(Cell::Data { .. }) => Cell::Data { first: false },
                Some(previous) => *previous,
                None => return Err("a wave cannot start with \".\"".to_string()),
            },
            '|' => return Err("the gap marker \"|\" is not supported".to_string()),
            other => {
                return Err(format!(
                    "unknown wave character '{other}'; use p n 0 1 x z = 2-9 or \".\""
                ));
            }
        };
        out.push(cell);
    }
    Ok(out)
}

fn check(diagram: &TimingDiagram) -> Result<Vec<Vec<Cell>>, Error> {
    let mut problems = Problems::default();
    if diagram.version != 0 {
        problems.add("version", format!("unsupported version {}; use 0", diagram.version));
    }
    if let Some(title) = &diagram.title {
        problems.label("title", title, 80);
    }
    if let Some(background) = &diagram.background
        && color::parse(background).is_none()
    {
        problems.add("background", "not a colour; use \"#rgb\" or \"#rrggbb\"");
    }
    if diagram.signals.is_empty() || diagram.signals.len() > MAX_SIGNALS {
        problems.add("signals", format!("needs 1 to {MAX_SIGNALS} signals"));
    }

    let mut rows = Vec::new();
    for (i, signal) in diagram.signals.iter().take(MAX_SIGNALS).enumerate() {
        let path = format!("signals[{i}]");
        problems.label(&format!("{path}.name"), &signal.name, 32);
        if let Some(c) = &signal.color
            && color::parse(c).is_none()
        {
            problems.add(format!("{path}.color"), "not a colour; use \"#rgb\" or \"#rrggbb\"");
        }
        let count = signal.wave.chars().count();
        if count == 0 || count > MAX_CYCLES {
            problems.add(format!("{path}.wave"), format!("needs 1 to {MAX_CYCLES} cycles"));
            continue;
        }
        match cells(&signal.wave) {
            Err(message) => problems.add(format!("{path}.wave"), message),
            Ok(row) => {
                let values = row.iter().filter(|c| matches!(c, Cell::Data { first: true })).count();
                if signal.data.len() > values {
                    problems.add(
                        format!("{path}.data"),
                        format!("{} labels but the wave has {values} bus values", signal.data.len()),
                    );
                }
                for (j, label) in signal.data.iter().enumerate() {
                    problems.label(&format!("{path}.data[{j}]"), label, 24);
                }
                rows.push(row);
            }
        }
    }

    let cycles = rows.iter().map(Vec::len).max().unwrap_or(1);
    for (i, marker) in diagram.markers.iter().enumerate() {
        if !marker.at.is_finite() || marker.at < 0.0 || marker.at > cycles as f64 {
            problems.add(format!("markers[{i}].at"), format!("must be from 0 to {cycles} (the number of cycles)"));
        }
        if let Some(label) = &marker.label {
            problems.label(&format!("markers[{i}].label"), label, 32);
        }
    }
    if diagram.markers.len() > 16 {
        problems.add("markers", "more than 16 markers");
    }
    if let Some(animation) = &diagram.animation {
        let hold = animation.hold.unwrap_or(1.0);
        if !hold.is_finite() || !(0.0..=30.0).contains(&hold) {
            problems.add("animation.hold", "must be from 0 to 30 seconds");
        }
        if let Some(duration) = animation.duration
            && (!duration.is_finite() || duration <= hold || duration > 60.0)
        {
            problems.add("animation.duration", "must be longer than hold and at most 60 seconds");
        }
        if animation.scroll.unwrap_or(false) {
            if animation.reveal.is_some() {
                problems.add("animation.reveal", "cannot be combined with scroll");
            }
            if animation.duration.is_some() {
                problems.add("animation.duration", "not used with scroll; set speed (cycles per second) instead");
            }
            if let Some(speed) = animation.speed
                && (!speed.is_finite() || !(0.25..=20.0).contains(&speed))
            {
                problems.add("animation.speed", "must be from 0.25 to 20 cycles per second");
            }
            let repeat = animation.repeat.unwrap_or(false);
            if let Some(window) = animation.window {
                if !(2..=64).contains(&window) {
                    problems.add("animation.window", "must be from 2 to 64 cycles");
                } else if repeat && window as usize > cycles {
                    problems.add(
                        "animation.window",
                        format!("cannot exceed the wave length ({cycles} cycles) when repeat is true"),
                    );
                }
            }
        } else {
            for (key, given) in [
                ("window", animation.window.is_some()),
                ("speed", animation.speed.is_some()),
                ("repeat", animation.repeat.is_some()),
            ] {
                if given {
                    problems.add(format!("animation.{key}"), "only used with scroll: true");
                }
            }
        }
    }
    problems.finish()?;

    // Extend shorter waves with their last state.
    for row in &mut rows {
        while row.len() < cycles {
            let last = match row[row.len() - 1] {
                Cell::Data { .. } => Cell::Data { first: false },
                other => other,
            };
            row.push(last);
        }
    }
    Ok(rows)
}

const ROW: f64 = 38.0;
const WAVE: f64 = 22.0;
const NAME_SIZE: f64 = 13.0;

/// Lowers a timing diagram to a scene.
pub fn lower(diagram: &TimingDiagram) -> Result<Scene, Error> {
    let rows = check(diagram)?;
    let cycles = rows[0].len();

    let name_width = diagram
        .signals
        .iter()
        .map(|s| text_width(&s.name, NAME_SIZE))
        .fold(40.0, f64::max)
        + 28.0;
    let right = 20.0;
    let animation = diagram.animation.clone().unwrap_or(TimingAnimation {
        reveal: None,
        duration: None,
        hold: None,
        scroll: None,
        window: None,
        speed: None,
        repeat: None,
    });
    let scroll = animation.scroll.unwrap_or(false);
    let repeat = scroll && animation.repeat.unwrap_or(false);
    // Cycles on screen at once: all of them, unless scrolling.
    let view_cycles = if scroll {
        animation.window.map_or(cycles.min(12), |w| w as usize)
    } else {
        cycles
    };
    // The masks that hide the waves must end on a whole pixel, or a sliver of
    // wave shows through their antialiased edge.
    let name_width = if scroll { name_width.ceil() } else { name_width };
    let period = (40.0_f64).min(((1920.0 - name_width - right) / view_cycles as f64).floor());
    let view_width = period * view_cycles as f64;
    let title_width = diagram.title.as_deref().map_or(0.0, |t| text_width(t, 18.0) + 32.0);
    let width = even((name_width + view_width + right).max(320.0).max(title_width));
    let top = if diagram.title.is_some() { 52.0 } else { 18.0 };
    let rows_height = ROW * rows.len() as f64;
    let labelled = diagram.markers.iter().any(|m| m.label.is_some());
    let height = even(top + rows_height + if labelled { 30.0 } else { 12.0 });
    let x0 = name_width;
    let background = diagram.background.clone().unwrap_or_else(|| "#ffffff".to_string());

    let mut elements: Vec<Value> = Vec::new();
    if let Some(title) = &diagram.title {
        elements.push(json!({
            "type": "text", "x": 16, "y": 32, "text": title, "fontSize": 18, "fontWeight": "bold", "fill": INK
        }));
    }
    // The part that is revealed: grid, waves, markers.
    let mut revealed: Vec<Value> = Vec::new();
    let mut names: Vec<Value> = Vec::new();
    for c in 0..=cycles {
        let x = x0 + period * c as f64;
        revealed.push(json!({
            "type": "line", "x1": x, "y1": top - 4.0, "x2": x, "y2": top + rows_height - 6.0,
            "stroke": MUTED, "strokeWidth": 1
        }));
    }

    for (i, (signal, row)) in diagram.signals.iter().zip(&rows).enumerate() {
        let y_top = top + ROW * i as f64 + 4.0;
        let (hi, lo) = (y_top, y_top + WAVE);
        let mid = (hi + lo) / 2.0;
        let stroke = signal.color.as_deref().unwrap_or(INK);
        names.push(json!({
            "type": "text", "x": x0 - 14.0, "y": mid + 4.5, "text": signal.name,
            "fontSize": NAME_SIZE, "anchor": "end", "fill": INK
        }));

        // Levels and clocks are one polyline; unknown and bus cycles break it.
        let mut d = String::new();
        let mut pen: Option<f64> = None;
        let move_or_line = |d: &mut String, pen: &mut Option<f64>, x: f64, y: f64| {
            match *pen {
                None => d.push_str(&format!("M {} {} ", num(x), num(y))),
                Some(previous) if previous != y => d.push_str(&format!("L {} {} ", num(x), num(y))),
                Some(_) => {}
            }
            *pen = Some(y);
        };
        let mut data_index = 0;
        let mut c = 0;
        while c < cycles {
            let (xs, xe) = (x0 + period * c as f64, x0 + period * (c + 1) as f64);
            match row[c] {
                Cell::Low | Cell::High | Cell::HighZ => {
                    let y = match row[c] {
                        Cell::Low => lo,
                        Cell::High => hi,
                        _ => mid,
                    };
                    move_or_line(&mut d, &mut pen, xs, y);
                    d.push_str(&format!("L {} {} ", num(xe), num(y)));
                    c += 1;
                }
                Cell::ClockHighFirst | Cell::ClockLowFirst => {
                    let (first, second) =
                        if row[c] == Cell::ClockHighFirst { (hi, lo) } else { (lo, hi) };
                    let half = xs + period / 2.0;
                    move_or_line(&mut d, &mut pen, xs, first);
                    d.push_str(&format!(
                        "L {} {} L {} {} L {} {} ",
                        num(half), num(first), num(half), num(second), num(xe), num(second)
                    ));
                    pen = Some(second);
                    c += 1;
                }
                Cell::Unknown => {
                    let start = c;
                    while c < cycles && row[c] == Cell::Unknown {
                        c += 1;
                    }
                    revealed.push(json!({
                        "type": "rect", "x": xs, "y": hi, "width": period * (c - start) as f64, "height": WAVE,
                        "fill": MUTED, "stroke": stroke, "strokeWidth": 1.5
                    }));
                    pen = None;
                }
                Cell::Data { .. } => {
                    c += 1;
                    while c < cycles && row[c] == (Cell::Data { first: false }) {
                        c += 1;
                    }
                    let end = x0 + period * c as f64;
                    let slant = (period / 4.0).min(5.0);
                    revealed.push(json!({
                        "type": "path",
                        "d": format!(
                            "M {} {} L {} {} L {} {} L {} {} L {} {} L {} {} Z",
                            num(xs), num(mid), num(xs + slant), num(hi), num(end - slant), num(hi),
                            num(end), num(mid), num(end - slant), num(lo), num(xs + slant), num(lo)
                        ),
                        "fill": TINT, "stroke": stroke, "strokeWidth": 1.5
                    }));
                    if let Some(label) = signal.data.get(data_index)
                        && !label.is_empty()
                    {
                        revealed.push(json!({
                            "type": "text", "x": (xs + end) / 2.0, "y": mid + 4.0, "text": label,
                            "fontSize": 12, "anchor": "middle", "fill": INK
                        }));
                    }
                    data_index += 1;
                    pen = None;
                }
            }
        }
        if !d.is_empty() {
            revealed.push(json!({
                "type": "path", "d": d.trim_end(), "stroke": stroke, "strokeWidth": 2
            }));
        }
    }

    for marker in &diagram.markers {
        let x = x0 + period * marker.at;
        revealed.push(json!({
            "type": "line", "x1": x, "y1": top - 6.0, "x2": x, "y2": top + rows_height - 2.0,
            "stroke": ACCENT, "strokeWidth": 1.5
        }));
        if let Some(label) = &marker.label {
            revealed.push(json!({
                "type": "text", "x": x, "y": top + rows_height + 14.0, "text": label,
                "fontSize": 12, "anchor": "middle", "fill": ACCENT
            }));
        }
    }
    let hold = animation.hold.unwrap_or(1.0);
    let reveal = animation.reveal.unwrap_or(true) && !scroll;
    let mut tracks: Vec<Value> = Vec::new();
    let duration;
    let mut sweep = 0.0;

    if scroll {
        let speed = animation.speed.unwrap_or(2.0);
        let now = x0 + view_width;
        let (cycles_f, window_f) = (cycles as f64, view_cycles as f64);
        let fixed_top = top - 8.0;
        let mask_height = f64::from(height) - fixed_top;

        // The waves live in a group that slides left. In repeat mode a second
        // copy follows the first, so the view is never empty.
        let travel_cycles;
        let (start, end);
        if repeat {
            // A whole number of frames, so the last frame leads into the first.
            duration = ((cycles_f / speed) * 30.0).round().max(1.0) / 30.0;
            travel_cycles = cycles_f;
            (start, end) = (0.0, -period * cycles_f);
            elements.push(json!({ "type": "group", "id": "wave-b", "translateX": period * cycles_f, "children": revealed.clone() }));
            tracks.push(json!({ "target": "wave-b", "property": "translateX", "keyframes": [
                { "t": 0, "value": period * cycles_f }, { "t": duration, "value": 0 } ] }));
        } else {
            // From fully off screen to the last cycle at the "now" line.
            travel_cycles = cycles_f.max(window_f);
            (start, end) = (view_width, (window_f - cycles_f).min(0.0) * period);
            duration = travel_cycles / speed + hold;
        }
        if duration > 60.0 {
            return Err(Error::Invalid(vec![crate::Issue {
                path: "animation.speed".to_string(),
                message: format!("the animation would last {duration:.1} seconds, more than 60; raise speed"),
            }]));
        }
        let travel = if repeat { duration } else { travel_cycles / speed };
        if repeat {
            // The first copy's last grid line is the second copy's first; two
            // overlapping lines would draw darker than the rest.
            revealed.remove(cycles);
        }
        elements.insert(
            elements.len() - usize::from(repeat),
            json!({ "type": "group", "id": "wave", "children": revealed }),
        );
        tracks.push(json!({ "target": "wave", "property": "translateX", "keyframes": [
            { "t": 0, "value": start }, { "t": travel, "value": end } ] }));

        // Masks hide the waves left of the names and right of "now"; the
        // names and the "now" line are drawn over them.
        elements.push(json!({
            "type": "rect", "x": 0, "y": fixed_top, "width": x0, "height": mask_height, "fill": background
        }));
        elements.push(json!({
            "type": "rect", "x": now, "y": fixed_top, "width": f64::from(width) - now, "height": mask_height,
            "fill": background
        }));
        elements.extend(names);
        elements.push(json!({
            "type": "line", "x1": now, "y1": top - 6.0, "x2": now, "y2": top + rows_height - 2.0,
            "stroke": ACCENT, "strokeWidth": 1.5
        }));
    } else {
        elements.extend(names);
        elements.extend(revealed);
        duration = animation
            .duration
            .unwrap_or_else(|| (cycles as f64 * 0.35).clamp(2.0, 20.0) + hold);
        sweep = duration - hold;
    }

    if reveal {
        // A curtain in the background colour slides off to the right, and a
        // cursor line rides its edge. Both are SVG-expressible, unlike a clip.
        let curtain_left = x0 - 2.0;
        let curtain_width = f64::from(width) - curtain_left;
        elements.push(json!({
            "type": "rect", "id": "curtain", "x": f64::from(width), "y": top - 8.0, "width": 0,
            "height": f64::from(height) - top + 8.0, "fill": background
        }));
        elements.push(json!({
            "type": "line", "id": "cursor", "x1": 0, "y1": top - 6.0, "x2": 0, "y2": top + rows_height - 2.0,
            "stroke": ACCENT, "strokeWidth": 1.5, "opacity": 0, "translateX": x0 + view_width
        }));
        tracks.push(json!({ "target": "curtain", "property": "x", "keyframes": [
            { "t": 0, "value": curtain_left }, { "t": sweep, "value": f64::from(width) } ] }));
        tracks.push(json!({ "target": "curtain", "property": "width", "keyframes": [
            { "t": 0, "value": curtain_width }, { "t": sweep, "value": 0 } ] }));
        tracks.push(json!({ "target": "cursor", "property": "translateX", "keyframes": [
            { "t": 0, "value": x0 }, { "t": sweep, "value": x0 + view_width } ] }));
        tracks.push(json!({ "target": "cursor", "property": "opacity", "keyframes": [
            { "t": 0, "value": 1 }, { "t": sweep, "value": 0, "ease": "stepEnd" } ] }));
    }

    super::finish(
        "timing",
        json!({
            "version": 0,
            "canvas": {
                "width": width, "height": height, "fps": 30, "duration": duration,
                "background": background, "loop": repeat
            },
            "elements": elements,
            "tracks": tracks
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_waves() {
        use Cell::*;
        assert_eq!(cells("p.").unwrap(), [ClockHighFirst, ClockHighFirst]);
        assert_eq!(cells("01.x").unwrap(), [Low, High, High, Unknown]);
        assert_eq!(
            cells("=.3z").unwrap(),
            [Data { first: true }, Data { first: false }, Data { first: true }, HighZ]
        );
        assert!(cells(".1").unwrap_err().contains("start"));
        assert!(cells("0|1").unwrap_err().contains("gap"));
        assert!(cells("0q").unwrap_err().contains("'q'"));
    }
}
