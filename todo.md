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
- [ ] Pick a licence for the project itself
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
- [ ] Evaluate tracks at time t (spec and validation already exist): keyframes, easing
- [ ] `animatio frame --t` and `animatio render`
- [ ] Presets: fadeIn, fadeOut, slide, drawOn, followPath, grow
- [ ] Groups, group opacity, scenes with cross-fade
- [ ] General shape morph with matched sampling (f4 avoids it by animating `rx` on a rect)
- [ ] `scenes[]` and presets as sugar over groups and tracks
- [ ] Trim the binary: 13 MB now, 8 MB of it is the CJK font (subset, or make it a cargo feature)
- [ ] Golden frame hashes checked on a second machine or architecture
- [ ] Colour interpolation in a perceptual or linear space
- [ ] Parallel frame render (rayon), pipe to ffmpeg: MP4 and GIF
- [ ] Golden tests: raw-frame hashes, frame count, duration, dimensions
- [ ] Contact sheet output
- [ ] Clean, unloaded benchmark of f1 to f5; update `docs/research.md`

## M2 Animated SVG (tag v0.3.0)
- [ ] Compile spec to self-contained SMIL SVG, text as paths
- [ ] Base attributes set to the most informative frame, so static renderers show a useful still
- [ ] Validate `values` and `keyTimes` counts on every `<animate>`
- [ ] Test in Chrome, Firefox and Safari via `<img>`; test in a Pelican post
- [ ] Check video frames against the SVG export at sampled times

## M3 MCP wrapper (tag v0.4.0)
- [ ] rmcp server (pinned version) over the same core: `render`, `validate`, `contact_sheet`
- [ ] Return structured metadata + `resource_link` + optional poster frame
- [ ] Input size caps, output directory sandbox, asset allowlist
- [ ] README: install and usage for other agents, ffmpeg requirement

## M4 Explainer layer (tag v0.5.0)
- [ ] Timing-diagram input (WaveDrom-style signals) lowering into the core spec
- [ ] Block and arrow helpers for signal-flow diagrams
- [ ] Example: AXI handshake animation

## Later
- [ ] WebM, APNG, animated WebP, Lottie export
- [ ] Maths typesetting route (Typst to SVG?), coordinate with typesetter
- [ ] Linux and no-display check
- [ ] Update SecondBrain actions on Manim and the design/animation skills with these findings
