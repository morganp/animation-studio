# Todo

## Research (done 2026-12-08)
- [x] Fixture set described in `fixtures/README.md`
- [x] Trial engines: Rust resvg, Node SVG frames, headless Chrome, skia-python, Manim CE and GL
- [x] Web survey: prior art, MCP file return, spec design, formats
- [x] Write `docs/research.md`
- [x] Draft `docs/decisions.md` (proposed)

## Confirm before building
- [x] Confirm D4 language: Rust (confirmed 2026-12-08)
- [ ] Confirm D5 output set: MP4 default, GIF and animated SVG first class
- [x] Pick bundled fonts (D6): Inter Regular and Bold, Noto Sans SC Regular, all OFL 1.1
- [ ] Pick a licence for the project itself (none set; README does not claim one)
- [ ] Delete or keep `scratch/` (1.3 GB, mostly Python venvs and Rust target dir)

## M0 Skeleton (tag v0.1.0)
- [x] `git init`, `.gitignore` (scratch/, target/, out/)
- [x] Cargo workspace: `crates/core` library, `crates/cli` binary (`animatio validate | still | schema`)
- [x] Scene spec v0: serde types + JSON Schema (`schema/scene.v0.schema.json`), strict validation, caps (D8)
- [x] Convert fixtures f1 to f5 into JSON specs in `fixtures/`
- [x] Render the static state to PNG (resvg), bundled fonts only, per-run font choice
- [x] Path length, draw progress and point along path (pulled forward from M1, the static render needs them)
- [x] First commit and tag v0.1.0

## M1 Motion and video (tag v0.2.0)
- [x] Evaluate tracks at time t: keyframes, easing (all eases are cubic beziers or steps)
- [x] `animatio frame --t`, `animatio render` (MP4, GIF), `animatio sheet` (contact sheet)
- [x] Presets: fadeIn, fadeOut, slideIn, slideOut, drawOn, followPath, grow
- [x] `scenes[]` with scene-local times, cut and crossfade transitions
- [x] General path morph: `d` tracks, outlines sampled to 128 matching points
- [x] Colour interpolation in Oklab
- [x] Parallel frame render (rayon), frames piped to ffmpeg in bounded chunks
- [x] GIF with a whole-animation palette (two passes)
- [x] Byte-identical output for the same spec and ffmpeg build (bitexact flags, fixed x264 threads)
- [x] Golden tests: raw-frame hashes, frame count, dimensions, encode determinism
- [x] `cjk` cargo feature: 5 MB binary without the CJK font, 13 MB with
- [x] Benchmark f1 to f6; results in `docs/research.md`

## M2 Animated SVG (tag v0.3.0)
- [x] Compile a timeline to self-contained SMIL SVG, text as outlines (`animatio render x.json -o x.svg`)
- [x] Static attributes are the still, so viewers without SMIL show a useful picture (checked with resvg and rsvg-convert)
- [x] Test that `values`, `keyTimes` and `keySplines` counts agree on every animation
- [x] Compare the SVG in Chrome against video frames at 7 times per fixture (`tools/svg-check`): worst SSIM 0.9988
- [x] Same comparison in Firefox at one time per fixture: worst SSIM 0.9996
- [x] Confirm the SVG animates inside `<img>` in Chrome
- [x] Refuse, with a clear message, the three combinations SMIL cannot express

## M3 MCP wrapper (tag v0.4.0)
- [x] `animatio mcp`: stdio server on rmcp (pinned to 3.12.1), same shape as `typesetter mcp`
- [x] Tools: `scene_guide`, `validate_scene`, `contact_sheet` (returns the image), `render_animation`
- [x] Results as structured content + the same JSON as text + a `file://` resource link; video never inline
- [x] Output rules: absolute path, extension must match the format; `--restrict-output` confines writes to the output directory
- [x] Protocol tests over raw JSON-RPC (`crates/cli/tests/mcp.rs`)
- [x] `docs/scene-spec.md`: the authoring guide, served by `animatio guide` and `scene_guide`
- [x] README with install and usage for agents; `skill/SKILL.md` for CLI-driving agents

## M4 Explainer layer (tag v0.5.0)
- [x] Documents with a top-level `kind` lower to a plain scene in `crates/core/src/explain/`
- [x] `kind: timing`: WaveDrom-style wave strings (p n 0 1 x z = 2-9 .), bus labels, markers, left to right reveal
- [x] `kind: flow`: nodes on a grid, straight arrows, edge labels, tokens, step by step build
- [x] `animatio lower`, `animatio schema --kind`, schemas checked in for both kinds
- [x] AXI4-Stream handshake as fixtures f7 (timing) and f8 (flow), in the golden hashes and the browser SVG comparison
- [x] Guide, README and skill cover the diagram forms

## After v0.5.0
- [x] Timing diagrams: `animation.scroll` (waves slide past a fixed "now" line, like a running simulator), `window`, `speed`, and `repeat` for endless periodic waves that loop; fixture f9
- [x] Commit and tag v0.6.0
- [ ] Scroll: pause on each marker, and a "now" cursor that follows a chosen signal edge, for walking through a handshake

## Later
- [ ] Timing: WaveDrom gaps (`|`), groups, `edge` arrows between signals, per-signal `period` and `phase`, and accepting WaveJSON as written (it is JSON5, not strict JSON)
- [ ] Timing: step through transfers one at a time (pause at each marker) instead of one continuous sweep
- [ ] Flow: edges that route around nodes, self loops, automatic layout without `col` and `row`
- [ ] Diagrams use an estimated text width, since text is not measured before layout; measure with the bundled fonts instead
- [ ] Register the MCP server at user scope and call it from a real client (`claude mcp add --scope user animatio -- animatio mcp`); only protocol-level tests so far
- [ ] Install the skill (`~/.claude/skills/animatio/`) and decide whether skill and MCP server should both be active, as with typesetter
- [ ] Image elements, with an allowlisted asset directory (none exist yet, so there is nothing to allowlist)
- [ ] Safari: open an exported SVG through `<img>` and check it plays (not automated here; WebKit has had SMIL bugs in `<img>`)
- [ ] Embed an exported SVG in a Pelican post on the blog and check the deployed page
- [ ] Check golden frame hashes on a second machine or architecture (needs another machine)
- [ ] Re-run the benchmark on an idle machine (load average was 8 when measured)
- [ ] WebM, APNG, animated WebP, Lottie export
- [ ] Maths typesetting route (Typst to SVG?), coordinate with typesetter
- [ ] Linux and no-display check
- [ ] Update SecondBrain actions on Manim and the design/animation skills with these findings
