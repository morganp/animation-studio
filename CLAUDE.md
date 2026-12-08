# Animation Studio

Animation generation utility for other agents. An agent sends a JSON scene spec and gets an animation file back (MP4, GIF, animated SVG). Sibling of `../typesetter`: same shape of tool, but the output is motion instead of a PDF.

## Status

See `todo.md` for the milestone list and what is done. Releases are tagged per milestone (`v0.1.0` = M0, `v0.2.0` = M1, and so on).

- Research: `docs/research.md`.
- Decisions and their reasons: `docs/decisions.md`. Read it before changing the spec, the engine, or output formats.

## Commands

```sh
cargo test                       # all tests; the encode tests need ffmpeg and ffprobe
cargo clippy --all-targets       # keep it clean
cargo run -p animation -- validate fixtures/f1-title.json
cargo run -p animation -- render fixtures/f1-title.json -o out/f1.mp4     # or .gif, .svg
cargo run -p animation -- sheet fixtures/f1-title.json -o out/f1-sheet.png  # contact sheet, the quick visual check
cargo run -p animation -- frame fixtures/f1-title.json --t 1.0 -o out/f1.png
cargo run -p animation -- schema > schema/scene.v0.schema.json            # after any spec.rs change
cargo run -p animation -- schema --kind timing > schema/timing.v0.schema.json   # and --kind flow, after any explain/ change
cargo run -p animation -- lower fixtures/f7-timing.json                   # the scene a diagram turns into
cargo run -p animation -- mcp --output-dir out/mcp                        # stdio MCP server
ANIMATION_BLESS=1 cargo test -p animation-core --test motion               # after a deliberate rendering change
```

- A test fails if `schema/scene.v0.schema.json` (or the timing or flow schema) is stale.
- A test fails if any golden frame hash in `crates/core/tests/golden/frames.json` changes. Bless only when the change is meant, and look at a contact sheet first.
- Every CLI command prints one JSON object and exits 0 or 1, except `guide` (markdown) and `mcp` (the protocol).
- `ANIMATION_FFMPEG` overrides the ffmpeg binary.
- After touching `smil.rs`, `svg.rs`, `eval.rs` or `ease.rs`, run the browser comparison. It is not part of `cargo test` because it needs Chrome:

```sh
cargo build --release && (cd tools/svg-check && npm install && node check.mjs --firefox)
```

It seeks each exported SVG to several times in headless Chrome (and Firefox), and compares against `animation frame` with SSIM. Look at `out/svg-check/*.png` if a score drops.

## How it works

JSON, to `Scene` (`parse`: serde, then `validate`; or `parse_document`, which also lowers timing and flow diagrams to a `Scene`), to `Timeline` (`compile`: presets and scenes lowered to plain elements and merged keyframe tracks), to frames (`Timeline::at(t)` gives elements, `svg::document` gives an SVG string, resvg rasterises it), to a file (`encode`: raw frames piped to ffmpeg).

Rules that hold the design together:

- A frame is a pure function of (timeline, t). No state carries between frames, so frames render in parallel and in any order.
- The spec stays inside what SVG can express, so the same spec can compile to video and to animated SVG. Do not add a property or easing that SMIL cannot represent or that cannot be baked into keyframes.
- Every ease is a cubic bezier or a step (`ease.rs`). Named eases are fixed control points, not formulas.
- The attributes written on an element are its static state. `still` renders exactly that, and it should be the most informative frame.
- Only the bundled fonts are used. Host fonts are never read. A character outside them is a validation error.
- Input is untrusted: every struct denies unknown fields, `validate::limits` caps everything, nothing from the spec reaches a shell or ffmpeg's arguments, and no file or network access comes from the spec.

## Code map

- `crates/core/src/spec.rs`: the spec types. The `drawable!` macro repeats the shared element fields because serde cannot mix `flatten` with `deny_unknown_fields`. A new property needs: the enum variant, `kind_on`, `set_number` or `set_text`, `number`, and the SVG writer.
- `validate.rs`: ranges, references, caps, font coverage. Reports every issue with a document path such as `scenes[1].tracks[0].keyframes[1].t`.
- `compile.rs`: presets to keyframes, scenes to groups with opacity tracks, then one merged track per (target, property). Overlapping animations of one property are an error here.
- `eval.rs`: value of a track at a time. Numbers lerp, colours mix in Oklab, paths morph by sampled outlines.
- `ease.rs`, `color.rs`, `geom.rs`: easing, colour parsing and mixing, path length and sampling (kurbo).
- `svg.rs`: elements to SVG markup for one frame. `render.rs`: rasterise, contact sheet. `encode.rs`: ffmpeg, and the dispatch for all output formats.
- `smil.rs`: timeline to animated SVG. Anything it cannot express natively must be sampled into linear steps or refused with a clear error, never approximated silently.
- `explain/`: diagram documents (`kind: timing`, `kind: flow`) lowered to a plain `Scene` by building scene JSON. `parse_document` is the entry point that accepts all kinds; the CLI and MCP server use it. Diagram errors must point into the diagram, never into generated elements.
- `fonts.rs`: bundled fonts, per-run face choice, a `FontResolver` with no fallback. The `cjk` cargo feature (default on) bundles Noto Sans SC; without it the binary is 5 MB instead of 13 MB.
- `crates/cli/src/main.rs`: thin clap wrapper. Keep logic out of it.
- `crates/cli/src/mcp.rs`: the MCP server (`animation mcp`). It follows `../typesetter/src/mcp.rs`; keep the two alike. Tests in `crates/cli/tests/mcp.rs` speak raw JSON-RPC to the built binary.
- `docs/scene-spec.md`: the authoring guide agents read. It is compiled into the binary (`animation guide`, the `scene_guide` tool), so a spec change is not done until this file says so too.
- `skill/SKILL.md`: instructions for agents that drive the CLI instead of MCP.

## Conventions

- Todos live in `todo.md` at project root. Update in place.
- Tag releases with Semantic Versioning 2.0.0.
- No em dashes in comments or generated text.
- Keep the core library free of CLI or MCP concerns. Wrappers stay thin.
- All times in the spec are seconds. Scene-local times count from the scene start.
- Tests: hash raw frames, not containers. Check frame count, duration and dimensions with ffprobe.
- Fixtures f1 to f8 in `fixtures/` are the regression set (f7 and f8 are diagrams). `fixtures/README.md` describes what each must show.
- Use subagents for independent evaluations. Keep raw output out of main context.

## Environment notes

- Machine: macOS, arm64. ffmpeg 9.1 from Homebrew (libx264, gif). Google Chrome and Firefox are installed.
- Determinism is verified on this machine only. Golden hashes may differ on another architecture.

## Layout

```
CLAUDE.md
todo.md
docs/        research.md, decisions.md
fixtures/    README.md (what each scene must show), f1 to f8 as JSON specs
schema/      scene, timing and flow schemas (generated, checked by tests)
crates/core  spec, validation, compile, eval, render, encode; assets/fonts holds the bundled fonts
crates/cli   the animation binary: CLI and MCP server
skill/       SKILL.md for agents that use the CLI
README.md    install and usage
tools/svg-check  browser comparison of SVG export against video frames (Node, puppeteer-core)
scratch/     engine comparison output from the research phase (gitignored)
out/         local render output (gitignored)
```
