# Writing a scene spec

A scene spec is one JSON document. Animation renders it to MP4, GIF or animated SVG. This guide is everything needed to write one. The exact rules are in the JSON Schema (`animation schema`).

For a timing diagram (waveforms) or a block and arrow diagram, do not draw it by hand: use the short diagram forms under "Diagrams" at the end. They lay themselves out.

## Smallest useful example

```json
{
  "version": 0,
  "canvas": { "width": 640, "height": 360, "fps": 30, "duration": 3 },
  "elements": [
    { "type": "text", "id": "title", "x": 320, "y": 180, "text": "Hello",
      "fontSize": 48, "fontWeight": "bold", "anchor": "middle", "fill": "#1f2937" }
  ],
  "presets": [
    { "target": "title", "use": "fadeIn", "start": 0, "duration": 1 },
    { "target": "title", "use": "slideIn", "start": 0, "duration": 1, "dy": 40 }
  ]
}
```

## How to think about it

1. **Draw the finished picture first.** `elements` are drawn in order, later ones on top. The attributes you write are the static state: what a still shows, and what a viewer that cannot animate shows. Make it the most informative frame, usually the end state.
2. **Then say what moves.** `presets` cover the common cases in one line. `tracks` give full control with keyframes. Both refer to elements by `id`.
3. **Check before you trust it.** Validate, then look at a contact sheet (a grid of sampled frames). Only then render the file.

Unknown keys are errors, not ignored. Every error names the place in the document, for example `elements[2].fill`.

## Canvas

| Key | Rule |
|---|---|
| `width`, `height` | Pixels, even numbers, 16 to 1920 by 16 to 1080 |
| `fps` | 1 to 60 |
| `duration` | Seconds, above 0, at most 60 |
| `background` | `"#rgb"` or `"#rrggbb"`, default white |
| `loop` | `true` if the animation should repeat (GIF, SVG). Make the last value of each track equal its first |

All times in the document are seconds. Coordinates are pixels from the top left.

## Elements

Every element has a `type`. An `id` is needed only if something refers to it (letters, digits, `_`, `-`, starting with a letter).

| type | Own keys | Defaults |
|---|---|---|
| `rect` | `x`, `y`, `width`, `height`, `rx` (corner radius) | fill black |
| `circle` | `cx`, `cy`, `r` | fill black |
| `line` | `x1`, `y1`, `x2`, `y2` | stroke black |
| `path` | `d` (SVG path data), `drawProgress` (0 to 1, fraction of the length drawn) | stroke black, no fill |
| `text` | `x`, `y` (baseline), `text`, `fontSize`, `fontWeight` (`normal`, `bold`), `anchor` (`start`, `middle`, `end`) | fill black |
| `group` | `children` (a list of elements) | |

Keys every element accepts:

- `fill`, `stroke`: `"#rgb"`, `"#rrggbb"` or `"none"`. `strokeWidth` in pixels. Not on groups.
- `opacity`: 0 to 1. On a group it fades the group as a whole.
- `translateX`, `translateY`: offset in pixels.
- `rotate`: degrees clockwise. `scale`: uniform. Both act about (`originX`, `originY`), which default to (0, 0) in the element's own coordinates. To spin a shape about its centre, draw it centred on (0, 0) and place it with `translateX` and `translateY`.
- `alongPath`: the id of a path. The element's own (0, 0) is placed on that path at `pathProgress` (0 to 1).

Text is one line in the bundled fonts: Inter (Latin, Greek, Cyrillic, arrows and common symbols), with Noto Sans SC for Chinese and Japanese kana. A character outside those fonts, such as an emoji or Korean Hangul, is an error that names the character. There is no wrapping; use one text element per line.

## Presets

```json
{ "target": "bar", "use": "grow", "start": 0.3, "duration": 0.8 }
```

| use | Effect | Extra keys |
|---|---|---|
| `fadeIn`, `fadeOut` | Opacity from 0 to the element's own opacity, or back | |
| `slideIn`, `slideOut` | Move from or to an offset | `dx`, `dy` (at least one non-zero) |
| `drawOn` | Draw a path from start to end | target must be a path |
| `followPath` | Move along `alongPath` from start to end | target must have `alongPath` |
| `grow` | A rect grows from one edge, a circle from its centre, anything else by scale | `from`: `bottom` (default), `top`, `left`, `right`, rect only |

`start` defaults to 0. `ease` defaults to `easeInOut`. Before a preset starts, the property already holds the preset's first value, so a `fadeIn` that starts at 2 s keeps the element hidden until then.

## Tracks

```json
{ "target": "dot", "property": "cx",
  "keyframes": [ { "t": 0, "value": 40 }, { "t": 2, "value": 600, "ease": "easeOut" } ] }
```

- Keyframe times strictly increase. Before the first keyframe the property holds the first value; after the last it holds the last.
- `ease` shapes the segment that arrives at its keyframe. Default `linear`.
- Eases: `linear`, `easeIn`, `easeOut`, `easeInOut`, `stepStart`, `stepEnd`, or `{ "cubicBezier": [x1, y1, x2, y2] }`. Use `stepEnd` to make something appear at an exact time: `[ { "t": 0, "value": 0 }, { "t": 1.5, "value": 1, "ease": "stepEnd" } ]`.
- Several tracks or presets may drive the same property of one element as long as they do not overlap in time.

Properties by element type:

| Property | Applies to | Value |
|---|---|---|
| `opacity`, `translateX`, `translateY`, `rotate`, `scale`, `pathProgress` | all | number |
| `fill`, `stroke` | all but group | colour string (not `"none"`) |
| `strokeWidth` | all but group | number |
| `x`, `y` | rect, text | number |
| `width`, `height`, `rx` | rect | number |
| `cx`, `cy`, `r` | circle | number |
| `x1`, `y1`, `x2`, `y2` | line | number |
| `fontSize` | text | number |
| `drawProgress` | path | 0 to 1 |
| `d` | path | SVG path data; shapes are morphed, each must be a single subpath |

Morphing matches the first point of one path to the first point of the next and goes round in the same direction, so start both paths at a similar place (for example the top) to avoid a twist.

## Scenes

For a sequence of screens, use `scenes` instead of managing opacity by hand:

```json
"scenes": [
  { "duration": 2, "elements": [ ... ] },
  { "duration": 3, "transition": { "type": "crossfade", "duration": 0.4 },
    "elements": [ ... ], "tracks": [ ... ], "presets": [ ... ] }
]
```

- Scenes play in order. Their durations must add up to `canvas.duration`.
- Times inside a scene count from that scene's start.
- Without a `transition`, a scene cuts in. A crossfade is centred on the boundary.
- Top-level `elements` are drawn under every scene, so they suit a shared background. `elements` is required; use `[]` if there are none.
- Ids are shared across the whole document.

## Output formats

| Format | Use it for | Notes |
|---|---|---|
| `mp4` | Default. Plays everywhere | H.264, needs ffmpeg |
| `gif` | Chat, docs, slides | Larger files, 256 colours, needs ffmpeg |
| `svg` | Web pages and blog posts through an `<img>` tag | Self-contained, no script, sharp at any size, tiny files |

Animated SVG cannot express three combinations, and says so: draw progress on a path that is also morphing, draw progress with an animated stroke width, and following a path that is itself morphing. Use `mp4` or `gif` for those.

## Limits

500 elements, 1000 tracks and presets, 200 keyframes per track, 50 scenes, groups 8 deep, 500 characters per text, 20 000 bytes per path, 1 MB per spec, 3600 frames.

## Diagrams

A document with a top-level `kind` is a diagram. It is laid out for you: the canvas size, positions and animation are worked out from the content, and every command and output format works on it as on a scene. There is no `canvas`, and scene keys such as `elements` are not accepted.

### Timing diagram: `"kind": "timing"`

```json
{
  "kind": "timing",
  "version": 0,
  "title": "Valid/ready handshake",
  "signals": [
    { "name": "clk",   "wave": "p....." },
    { "name": "valid", "wave": "01..0." },
    { "name": "ready", "wave": "0.1.0." },
    { "name": "data",  "wave": "x=.=x.", "data": ["A", "B"] }
  ],
  "markers": [ { "at": 3, "label": "A taken" } ]
}
```

Each `wave` has one character per clock cycle, in the WaveDrom style:

| Character | Meaning |
|---|---|
| `p`, `n` | One clock cycle, high first (`p`) or low first (`n`) |
| `0`, `1` | Low, high |
| `x` | Unknown (grey box) |
| `z` | High impedance (middle line) |
| `=`, `2` to `9` | A bus value, labelled from `data` in order. All draw the same |
| `.` | Same as the cycle before |

- Up to 24 signals and 64 cycles. A shorter wave is extended with its last state. Other WaveDrom features (the `|` gap, groups, `edge` arrows, `period`, `phase`) are not supported.
- A signal may set `color`. Names are at most 32 characters, bus labels 24.
- `markers`: vertical lines at `at`, counted in cycles from the left edge (3 is the boundary before the fourth cycle, 3.5 its middle), with an optional `label` below.
- The diagram is revealed from left to right behind a cursor, then held. `animation`: `reveal` (default true), `duration` in seconds (default 0.35 per cycle, between 2 and 20, plus the hold), `hold` (default 1).
- **Scrolling, as if a simulation were running.** `"animation": { "scroll": true }` keeps the names in place and slides the waves left past a fixed red "now" line at the right edge, so the picture builds from the right like a scope trace. `window` is how many cycles are on screen at once (2 to 64, default the wave length but at most 12) and `speed` is cycles per second (0.25 to 20, default 2). The animation lasts as long as the wave needs to pass at that speed, plus `hold`. The still frame shows the first window of cycles. `scroll` cannot be combined with `reveal` or `duration`.
- **Endless scrolling.** Add `"repeat": true` to scroll forever: the wave is tiled end to start, the window is full from the first frame, and the animation loops (GIF and SVG repeat). The wave must end in the state it begins in, as a clock or a repeating transfer does (for example `"01010100"` and not `"01010101"`), or a step shows at the seam. `window` cannot exceed the wave length, and `hold` is not used. The speed is adjusted slightly so the loop is a whole number of frames.
- Each cycle is 40 pixels wide, less if the wave is long. Many bus values on many signals can exceed the element limit; the error says so.

### Flow diagram: `"kind": "flow"`

```json
{
  "kind": "flow",
  "version": 0,
  "title": "Request path",
  "nodes": [
    { "id": "client", "label": "Client", "col": 0, "row": 0 },
    { "id": "api",    "label": "API",    "col": 1, "row": 0 },
    { "id": "db",     "label": "Database", "col": 1, "row": 1 }
  ],
  "edges": [
    { "from": "client", "to": "api", "label": "request", "token": true },
    { "from": "api", "to": "db", "label": "query" },
    { "from": "api", "to": "client", "label": "response", "color": "#c2410c" }
  ]
}
```

- Nodes sit on a grid: `col` 0 to 11 from the left, `row` 0 to 7 from the top, one node per cell. `label` defaults to the `id`. `color` sets the border. Up to 40 nodes.
- Edges are straight arrows between node borders, up to 80, one per direction between two nodes. Two edges in opposite directions are drawn side by side. An arrow does not route around a node that lies between its ends, so place nodes to keep arrows clear.
- `label` is drawn beside the arrow. `token: true` sends a dot along the arrow as it is drawn, which reads as data moving.
- Animation: nodes fade in, then each edge is drawn in the order written. `animation`: `reveal` (default true), `step` seconds per edge (default 0.7), `hold` (default 1).
- All boxes are the same size, set by the longest label; the column gap is set by the longest edge label. Long labels with many columns can exceed 1920 pixels; the error says so.

### Going further than a diagram allows

`animation lower diagram.json` prints the plain scene spec a diagram turns into. Save it, then edit it as any scene: add a caption, recolour one element, change the timing.
