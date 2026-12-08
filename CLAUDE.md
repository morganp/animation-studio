# Animatio Studio

Animation generation utility for other agents. An agent sends a description (or a structured scene spec, or a suggested rendering/layout) and gets an animation file back. Sibling of `../typesetter`: same shape of tool, but the output is motion (GIF, MP4, WebM, animated SVG, Lottie) instead of a PDF.

## Status

M0 done 2026-12-08: Rust workspace, scene spec v0 with JSON Schema and strict validation, static render to PNG with bundled fonts. No animation yet: tracks are parsed and validated but not evaluated. Next is M1 (track evaluation, MP4 and GIF). Plan and milestones are in `todo.md`.

Research is in `docs/research.md`. Decisions are in `docs/decisions.md` and override the "Open decisions" list below, which is kept as the original brief.

## Commands

```sh
cargo test                                             # all tests
cargo clippy --all-targets                             # lint, keep it clean
cargo run -p animatio -- validate fixtures/f1-title.json
cargo run -p animatio -- still fixtures/f1-title.json -o out/f1.png
cargo run -p animatio -- schema > schema/scene.v0.schema.json   # after any spec.rs change
```

A test fails if `schema/scene.v0.schema.json` is stale. Every CLI command prints one JSON object and exits 0 or 1.

## Code map

- `crates/core/src/spec.rs`: the spec types. Every struct denies unknown fields. The `drawable!` macro repeats the shared element fields because serde cannot mix `flatten` with `deny_unknown_fields`.
- `crates/core/src/validate.rs`: ranges, references, caps (`limits`), font coverage. Reports every issue with a document path.
- `crates/core/src/svg.rs`: scene to SVG string. `lib.rs` rasterises it with resvg.
- `crates/core/src/fonts.rs`: bundled fonts, per-run face choice, a `FontResolver` with no fallback. Host fonts are never read.
- `crates/core/src/geom.rs`: path length and point at length (kurbo).
- `crates/cli`: thin clap wrapper. Keep logic out of it.

## Goals

- Input: a scene spec (JSON/YAML, or a small markup), plus optional rendering hints (size, fps, duration, theme, background, loop, output format).
- Output: an animation file path (and optionally bytes) returned to the caller.
- Callable by other agents with minimal setup.
- Deterministic: same input gives same frames. Seed any randomness.
- Fast and offline. No network calls at render time.

## Open decisions (resolve in research, record answers in `docs/decisions.md`)

1. **Interface**: CLI script, MCP server, or both.
   - Leaning: core library + thin CLI + thin MCP wrapper over the same core, so the choice stays cheap to change. Same approach as typesetter.
   - MCP pros: discoverable tool schema, agents call it natively.
   - MCP cons: more moving parts, server lifecycle, file transfer across sandboxes.
   - CLI pros: trivial to test, usable from any agent with Bash.
2. **Input model**: what agents author. Options: declarative scene graph (shapes, text, tweens, timeline), SVG plus animation hints, HTML/CSS/JS captured frame by frame, or a Python/JS script. Prefer declarative: safer and easier for agents to emit.
3. **Render engine**. Candidates to compare on quality, install weight, speed, text and vector support, easing control, frame accuracy:
   - SVG/Canvas scene rendered to frames (resvg or rsvg-convert, skia, cairo), then encoded with ffmpeg
   - Headless Chromium frame capture (HTML/CSS/Web Animations API), then ffmpeg
   - Manim (Python), good for math and diagrams, heavy install
   - Lottie (rlottie, lottie-web) for vector animation JSON
   - Rust-native (tiny-skia, vello) with in-process encoding
4. **Language**: Rust, Python, or Node. Weigh against the engine choice and MCP SDK maturity.
5. **Output formats**: GIF (needs a palette step for quality), MP4/H.264, WebM/VP9, APNG, animated SVG, Lottie JSON. Decide the default and which are optional.
6. **Rendering hints schema**: likely a small JSON/YAML options object (width, height, fps, duration, loop, background, theme, easing defaults) plus a raw escape hatch.
7. **Output delivery**: write to a path the caller gives, to a default output dir, or return base64. Decide based on how agents share filesystems. Animations are large, so prefer paths.

## Relationship to typesetter

- Same conventions, same layout, same core/CLI/MCP split. Keep the two projects consistent so an agent learns one calling pattern.
- Where a decision (MCP vs CLI, language, output delivery, size caps) is settled in `../typesetter/docs/decisions.md`, follow it unless animation needs differ. Record any divergence and why.
- Possible shared use: typesetter renders a static frame or title card, animatio renders the motion. Do not couple the code. Share only the calling convention.

## Environment notes

- Machine: macOS, arm64. Available: node, python3, cargo, ffmpeg, rsvg-convert.
- Not installed as of 2026-12-08: manim, lottie tools, gifski. Install via Homebrew or pip when a candidate is chosen. Note installs in README.
- Git repository initialised 2026-12-08 on `main`. M0 is tagged `v0.1.0`.

## Research method

- Build a small fixture set in `fixtures/`: animated title text, shape morph, bar chart growing, line draw-on, fade/slide transitions, a loop, a multi-scene sequence, unicode/CJK text, an image layer.
- Render each fixture with every candidate engine into `scratch/<engine>/`. Compare visually and by time, file size, and frame accuracy.
- Record results in `docs/research.md` as a table. Pick the engine with evidence, not memory.
- Use subagents for independent engine evaluations. Keep raw output out of main context.

## Conventions

- Todos live in `todo.md` at project root. Update in place.
- Tag releases with Semantic Versioning 2.0.0.
- No em dashes in comments or generated text.
- Keep the core library free of CLI or MCP concerns. Wrappers stay thin.
- Time is explicit: all durations in milliseconds or frames, never implicit. Render from a pure function of (scene, t) so any frame can be reproduced alone.
- Tests: golden-file checks on selected frames (compare pixels with a small tolerance), frame count, duration, and dimensions. Not byte equality, since encoders vary. Pin encoder settings and seeds.
- Cap resolution, fps, duration, and frame count to bound CPU, memory, and output size.
- Any MCP tool must validate input, cap input size, and never execute embedded code or shell from the scene spec. Treat specs from other agents as untrusted (no arbitrary file reads via asset paths, no remote fetches unless allowed, no script execution inside HTML/SVG layers).

## Layout (planned, adjust after research)

```
CLAUDE.md
todo.md
docs/        research.md, decisions.md
fixtures/    README.md (scene descriptions), f1 to f5 as JSON specs
schema/      scene.v0.schema.json (generated, checked by a test)
crates/core  spec, validation, render; assets/fonts holds the bundled fonts
crates/cli   the animatio binary
scratch/     engine comparison output (gitignored)
out/         local render output (gitignored)
```
