# Animation Studio

Renders short animations from a JSON scene spec. Built for AI agents to call: an agent writes the spec, checks a contact sheet, and gets back an MP4, a GIF, or a self-contained animated SVG.

- One binary. No browser, no Python, no Node at run time.
- Deterministic: the same spec gives the same frames. Fonts are bundled, so output does not depend on the machine.
- Safe on untrusted input: the spec is data only. Nothing in it runs code, reads files, or reaches the network.

Sibling of [typesetter](../typesetter), which does the same for PDFs.

## Install

```sh
cargo install --path crates/cli        # installs the `animation` binary
brew install ffmpeg                    # needed for mp4 and gif, not for svg
```

Without CJK text support the binary is 5 MB instead of 13 MB:

```sh
cargo install --path crates/cli --no-default-features
```

## Use from the command line

```sh
animation guide                                   # how to write a spec (markdown)
animation validate scene.json                     # check it, with every problem listed
animation sheet scene.json -o sheet.png           # sampled frames in one image: look before rendering
animation render scene.json -o out.mp4            # or out.gif, out.svg
animation frame scene.json --t 1.5 -o frame.png   # one frame
animation still scene.json -o still.png           # the static state, no animation applied
animation schema                                  # JSON Schema of the spec (--kind timing|flow for diagrams)
animation lower diagram.json                      # the plain scene a diagram turns into
```

Every command except `guide` prints one JSON object and exits 0 on success, 1 on failure:

```json
{ "ok": true, "path": "/abs/out.mp4", "mime": "video/mp4", "bytes": 30347,
  "width": 640, "height": 360, "fps": 30, "frames": 90, "duration": 3.0, "sha256": "9282..." }
```

```json
{ "ok": false, "errors": [ { "path": "elements[2].fill", "message": "\"teal\" is not a colour; use \"#rgb\", \"#rrggbb\" or \"none\"" } ] }
```

The spec is described in [docs/scene-spec.md](docs/scene-spec.md). Working examples are in [fixtures/](fixtures/).

## Diagrams

Two kinds of explainer have a short form that lays itself out and animates as a reveal. Both are documented in the spec guide, and every command and output format works on them.

A timing diagram, in WaveDrom-style wave strings ([fixtures/f7-timing.json](fixtures/f7-timing.json) is an AXI4-Stream handshake):

```json
{ "kind": "timing", "version": 0,
  "signals": [
    { "name": "clk",   "wave": "p....." },
    { "name": "valid", "wave": "01..0." },
    { "name": "ready", "wave": "0.1.0." },
    { "name": "data",  "wave": "x=.=x.", "data": ["A", "B"] } ],
  "markers": [ { "at": 3, "label": "A taken" } ] }
```

A block and arrow diagram ([fixtures/f8-flow.json](fixtures/f8-flow.json)):

```json
{ "kind": "flow", "version": 0,
  "nodes": [ { "id": "src", "label": "Source", "col": 0, "row": 0 },
             { "id": "sink", "label": "Sink", "col": 1, "row": 0 } ],
  "edges": [ { "from": "src", "to": "sink", "label": "TDATA", "token": true } ] }
```

The timing form covers levels, clocks, unknown, high impedance and labelled bus values. It is not a full WaveDrom: gaps, groups and edge arrows are not supported.

Add `"animation": { "scroll": true }` to a timing diagram and the waves slide left past a fixed "now" line, like a simulator running ([fixtures/f9-timing-scroll.json](fixtures/f9-timing-scroll.json)). With `"repeat": true` it scrolls forever, for periodic waves, and loops as a GIF or SVG.

## Use from an agent over MCP

`animation mcp` is a stdio MCP server. Register it with Claude Code for every project:

```sh
claude mcp add --scope user animation -- animation mcp
```

| Tool | What it does |
|---|---|
| `scene_guide` | Returns the spec guide. Read once before writing a spec |
| `validate_scene` | Checks a spec and lists every problem with its place in the document |
| `contact_sheet` | Renders sampled frames as one PNG and returns it as an image the model can see |
| `render_animation` | Renders to `mp4` (default), `gif` or `svg` and returns the file path and facts about it |

A spec goes in as `spec` (a JSON object) or `spec_path` (an absolute path). Files come back as paths, with a `file://` resource link; video is never sent inline.

Where files go:

- `output_path` if the call gives one. It must be absolute and end in the format's extension, so a call cannot overwrite a file that is not an animation.
- Otherwise beside `spec_path`, or for an inline spec in the output directory: `--output-dir`, else `$ANIMATION_OUTPUT_DIR`, else `~/Documents/animation`.
- With `animation mcp --restrict-output`, every output must be inside the output directory. Use that when the caller is not trusted with the rest of the filesystem.

## Use from an agent without MCP

[skill/SKILL.md](skill/SKILL.md) teaches an agent to drive the CLI. To make it available to Claude Code everywhere:

```sh
mkdir -p ~/.claude/skills/animation && cp skill/SKILL.md ~/.claude/skills/animation/
```

## Output formats

| Format | Good for | Notes |
|---|---|---|
| MP4 | Anything that plays video | H.264, yuv420p, BT.709, fast start |
| GIF | Chat, documents, slides | One palette for the whole animation. Loops only if `canvas.loop` is true |
| SVG | Web pages and blog posts through `<img>` | SMIL, no script, text as outlines. Shows the static state where SMIL is not supported |

The SVG export is checked against the video frames in Chrome and Firefox. Safari has not been checked.

## Limits

A spec may be up to 1 MB, 1920x1080, 60 fps, 60 seconds and 3600 frames, with up to 500 elements and 1000 tracks. Text must be in the bundled fonts (Inter, and Noto Sans SC for CJK); anything else, such as emoji, is rejected with the character named.

## Development

```sh
cargo test                    # needs ffmpeg and ffprobe
cargo clippy --all-targets
(cd tools/svg-check && npm install && node check.mjs --firefox)   # SVG export against real browsers
```

See [CLAUDE.md](CLAUDE.md) for how the code is laid out, and [docs/decisions.md](docs/decisions.md) for why it is built this way.

## Fonts

Inter and Noto Sans SC are bundled under the SIL Open Font License 1.1. The licence texts are in `crates/core/assets/fonts/`.

The project code is MIT licensed (see `LICENSE`).
