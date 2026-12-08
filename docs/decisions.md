# Decisions

Status: D4 (Rust) confirmed 2026-12-08. The rest are accepted as working decisions for M0 and stay open to change. Evidence is in `research.md`.

## D1. Interface: core library + CLI first, MCP wrapper second

CLI is trivial to test and usable by any agent with Bash. The MCP wrapper is a thin layer over the same core and comes once the spec is stable. Same split as typesetter.

## D2. Input model: declarative JSON scene spec

No agent-supplied code, HTML, or scripts. The spec is validated against a JSON Schema with `additionalProperties: false` and hard caps.

The implemented v0 spec is `crates/core/src/spec.rs`, with its JSON Schema in `schema/scene.v0.schema.json` and examples in `fixtures/*.json`. It has `canvas`, `elements` (rect, circle, line, path, text, group) and `tracks`. `presets` and `scenes` are not in v0: groups with opacity tracks already express scene cross-fades, so both are left as later sugar.

Original sketch, kept for the record:

```json
{
  "canvas": { "width": 640, "height": 360, "fps": 30, "duration": 3.0, "background": "#ffffff" },
  "elements": [
    { "id": "title", "type": "text", "text": "Animation Studio", "x": 320, "y": 180,
      "fontSize": 48, "fontWeight": "bold", "anchor": "middle", "fill": "#1f2937" }
  ],
  "tracks": [
    { "target": "title", "property": "opacity",
      "keyframes": [ { "t": 0, "value": 0 }, { "t": 1, "value": 1, "ease": "easeInOutCubic" } ] }
  ],
  "presets": [ { "target": "title", "use": "slideUp", "start": 0, "duration": 1, "distance": 40 } ],
  "scenes": []
}
```

Constraint: the spec stays inside what SVG can express (see D5), so one spec compiles to both video and animated SVG.

## D3. Render engine: SVG as the intermediate form, rasterised by resvg

Pipeline: spec, to a resolved scene at time t, to an SVG tree, to pixels via resvg and tiny-skia, to ffmpeg.

Why:
- Three of the four non-browser trials scored 4 or above with the same shape of engine, and two of them already use resvg.
- The SVG tree for a frame and the animated SVG export share one set of rendering semantics.
- usvg converts text to outlines, which the self-contained animated SVG needs.
- No browser, no code execution, deterministic across thread counts.

Rejected:
- **Headless Chrome**: best text, but a 755 MB dependency, determinism that hangs on one compositor flag, and a large attack surface for untrusted input.
- **Manim (CE and GL)**: heavy, LaTeX needed for basics, imperative model fits badly behind a spec, and no primitives for timing or block diagrams. This also answers the SecondBrain action `investigate-3blue1brown-manim-animation-library` for this tool. Manim may still suit hand-written maths explainers outside it.
- **rsvg-convert per frame**: 10 to 60x slower than in-process resvg.

## D4. Language: Rust (confirmed)

Rust and Python (skia-python) both work. Python scored slightly higher in the trial and would be quicker to build.

Rust is proposed because:
- A single 5 MB binary is the least setup for other agents. Python needs an 85 MB venv.
- resvg, usvg and tiny-skia are native Rust, so the SVG intermediate (D3) and text-to-path come without bindings.
- Parallel frame rendering was hash-identical across thread counts.
- rmcp is production grade for the MCP wrapper.

Costs accepted: slower compile cycles, every primitive hand built, font fallback needs work (D6).

If build speed matters more than distribution, pick Python with skia-python instead. The spec, fixtures and tests carry over unchanged.

## D5. Output formats

- Default: MP4, H.264, yuv420p, `+faststart`, even dimensions.
- First class: GIF (ffmpeg palettegen plus paletteuse) and self-contained animated SVG (SMIL, text as paths, no JavaScript).
- Later, optional: WebM VP9, APNG, animated WebP, Lottie export.
- ffmpeg is a required external dependency for video and GIF. APNG can be in process.
- gifski is not bundled (AGPL). It may be supported as an optional external binary.

## D6. Fonts: bundle a pinned font set

Host fonts made fallback machine dependent in every engine. Bundle one Latin family and one wide-coverage fallback, load only those by default, and use cosmic-text for per-run fallback if usvg alone is not enough. Host fonts are opt in and documented as non-deterministic across machines.

Chosen in M0: Inter Regular and Bold (v4.1) and Noto Sans SC Regular (subset OTF), all SIL OFL 1.1, compiled into the binary. Licence texts sit next to the fonts in `crates/core/assets/fonts/`.

How it works: each text is split into runs by which bundled font covers each character, Inter first. Each run is written as a `tspan` with an explicit family, and a custom usvg `FontResolver` maps families to the bundled faces with fallback switched off. So Latin stays in Inter next to CJK, which the usvg default fallback did not manage in the trial. cosmic-text was not needed.

A character that no bundled font covers (emoji, for example) is a validation error, not tofu.

Cost: the release binary is 13 MB, of which the CJK font is 8 MB. There is no bold CJK face; bold CJK text uses the regular weight.

## D7. Output delivery: file paths

Write to a caller-supplied path or a default output directory. Return path, mime, bytes, width, height, fps, frames, sha256. The MCP wrapper adds a `resource_link` and an optional PNG poster frame. Never base64 video.

## D8. Limits and safety defaults

Proposed caps, configurable downward only by the caller: 1920x1080, 60 fps, 60 s, 3600 frames, 500 elements, 1 MB spec. Image layers only from an allowlisted asset directory. No network access at any point.

## D9. Determinism and tests

- Render is a pure function of (spec, t). Randomness is seeded and resolved at compile time.
- Golden tests hash raw frames for selected t, and check frame count, duration and dimensions. Hash frames, not containers.
- Borrowed from the Animate skill: a contact sheet output (grid of sampled frames as one PNG) so a calling agent can check a render cheaply before asking for the full file.

## D10. Motion semantics (M1)

- **Easing**: every ease is a cubic bezier or a step. `easeIn`, `easeOut`, `easeInOut` are fixed control points (0.32, 0, 0.67, 0), (0.33, 1, 0.68, 1), (0.65, 0, 0.35, 1). SMIL `keySplines` and CSS `cubic-bezier()` take the same numbers, so video and animated SVG agree exactly. The ease on a keyframe shapes the segment arriving at it.
- **Holds**: before its first keyframe a track holds the first value, after its last it holds the last.
- **Colour**: mixed in Oklab, which avoids the muddy midpoint of sRGB mixing. SMIL mixes in sRGB, so the SVG export will bake colour tracks into sampled keyframes.
- **Morph**: a `d` track samples each keyframe path to 128 points at equal arc length and blends point by point. A morphed path is always drawn as its sampled outline, so it does not change shape slightly when a keyframe is reached. Single subpath only. The first point of each path is matched to the first of the next, so authors control twist by where a path starts.
- **Presets** expand to tracks at compile time, using the element's static attributes as the resting values. `grow` on a rect animates the edge geometry, not scale, so strokes and corners do not distort.
- **Scenes** become groups. Scene-local times are shifted by the scene start. A crossfade is two linear opacity ramps centred on the boundary. This is not a true pixel mix (both scenes are partly transparent mid-fade, so the background shows through), which is the price of staying SVG expressible.
- **Overlap**: several tracks or presets may drive one property if they do not overlap in time. Between two pieces the earlier value holds. Overlap is a compile error naming both sources.

## D11. Encoding (M1)

- Frames are rendered in parallel in chunks and piped to ffmpeg as raw RGBA, so memory stays bounded at the largest sizes.
- MP4: libx264, crf 18, yuv420p, tagged BT.709 limited range, `+faststart`, fixed 4 threads.
- GIF: two passes over the frames, `palettegen=stats_mode=diff` then `paletteuse=dither=sierra2_4a:diff_mode=rectangle`. Rendering twice costs less than buffering every frame. Loops only if `canvas.loop` is true.
- `-fflags +bitexact` and no metadata, so the same spec gives the same bytes with the same ffmpeg build. A different ffmpeg version may give different bytes; frame hashes are the stable contract.
- Output is written to a temporary sibling file and renamed, so a failed render never leaves a partial file at the requested path.

## D12. Animated SVG export (M2)

One spec compiles to video and to SMIL. The SVG has no script, no external reference, no font and no `style`; a test enforces that list.

- **Transforms**: an `animateTransform` replaces the whole `transform` of its parent, so each animated transform gets a group of its own, nested in the order along-path, translate x, translate y, rotate, scale. Static transforms between them are folded together.
- **Eases** go straight into `keySplines`, since every ease is a cubic bezier.
- **Steps**: SMIL has no per-segment step mode, so a step is a hold followed by a ramp lasting 1/100000 of the duration. That is far below one frame.
- **Colour**: SMIL mixes in sRGB and the video renderer in Oklab, so colour tracks are sampled into 12 linear steps per segment.
- **Motion along a path** is sampled into 24 linear translate steps per segment, not `animateMotion`, whose `keyPoints` support has been uneven across browsers.
- **Text** becomes glyph outlines made with the same shaping as the video renderer. A font size track becomes a scale of outlines made at the largest size.
- **Draw-on**: `stroke-dashoffset` runs linearly from length + stroke width to 0 with a gap of length + 2 x stroke width. That keeps the round cap of the hidden part out of sight at progress 0 without a special case, so SMIL can animate it. The video renderer uses the same formula.
- **Timing**: every animation spans the whole duration with explicit holds, and either repeats forever (`canvas.loop`) or freezes on the last value.
- **Refused**: draw progress on a morphing path, draw progress with an animated stroke width, and following a path that is itself morphing. Each needs the product of two animated values, which SMIL cannot express. The video formats handle all three.

Checked: Chrome and Firefox render the export to within SSIM 0.9988 of the video frames across all fixtures (`tools/svg-check`), and it animates inside `<img>` in Chrome. Not checked: Safari, and a deployed Pelican page.

## D13. MCP wrapper (M3)

- `animation mcp` is a subcommand of the one binary, over stdio, on rmcp pinned to exactly 3.12.1. This mirrors `typesetter mcp`, so an agent meets one calling pattern for both tools.
- Four tools. `scene_guide` exists because the full scene schema is about 30 KB: putting it in the `render_animation` input schema would cost every client that context in every session. The spec argument is an open JSON value and the guide is fetched on demand.
- `contact_sheet` returns the PNG as image content, so a model can look at its work before rendering. This replaces the "optional poster frame" idea: a sheet shows motion, a poster does not.
- Results follow typesetter: structured content, the same JSON as a text block for clients that ignore structured content, plus a `file://` resource link. Failures are tool errors the model can read, not protocol errors.
- **Output paths**: like typesetter, a caller may name an absolute output path, since a local stdio server already runs as the user. Unlike typesetter, the extension must match the format, so a call cannot replace a dotfile or a document with a video. `--restrict-output` confines every write to the output directory, checked on the resolved parent so `..` and symlinks cannot escape. D7's "sandboxed directory" is therefore opt-in, not the default.
- The asset allowlist from D8 has nothing to guard yet: the spec has no image element and no other way to name a file.

## D14. Explainer layer: diagrams lower to scenes (M4)

- A document with a top-level `kind` (`timing`, `flow`) is a diagram. It lowers to a plain `Scene` in `crates/core/src/explain/` and goes through the same validation, compile and output paths. Nothing downstream knows diagrams exist, so MP4, GIF and animated SVG all work without new code, and the "stay inside SVG" rule holds by construction.
- The diagram owns layout: canvas size, positions and timing come from the content. Agents are poor at placing things by pixel, and these two shapes have an obvious layout. `animation lower` prints the scene for anything the diagram form cannot say.
- **Timing notation is WaveDrom's wave string**, because agents and the user already know it and typesetter draws WaveDrom for static documents. Only the core is taken: `p n 0 1 x z = 2-9 .` plus `data` labels. Unsupported characters are errors, never ignored, so a diagram is not silently wrong. Full WaveJSON is not accepted: it is JSON5, and its `edge`, `groups` and `config` features have no lowering yet.
- **The reveal is a curtain**, a background-coloured rect that shrinks to the right, with a cursor line on its edge. A clip path would be the direct way, but the spec has no clip. Draw progress was rejected because arc length does not follow x: a clock would race ahead of a flat signal. The cost is that a diagram cannot sit on a non-uniform background.
- **Flow layout is a grid the author fills in** (`col`, `row`). Automatic graph layout was left out: it is a large dependency or a large amount of code, and its output is hard to predict from the input. Edges are straight and do not route around nodes.
- Errors refer to the diagram (`signals[1].wave`), not to generated elements. A diagram that lowers past the scene limits is reported as too large. Any other failure of a lowered scene is reported as a render error, because it is a bug in the lowering, not in the input.
- Diagram text is laid out with an estimated width (0.62 em per ASCII character, 1.05 em otherwise), since the engine does not measure text before layout. It is generous, so labels fit but boxes can be wider than needed.

## D15. Scrolling timing diagrams

- `animation.scroll` is a second animation mode for `kind: timing`, not a new kind. Waves live in a group whose `translateX` is animated; two background-coloured rects hide the waves left of the names and right of a fixed "now" line, and the names and the line are drawn on top. Like the reveal curtain (D14) this needs no clip, so it exports to SMIL unchanged, and the cost is the same: a diagram cannot sit on a non-uniform background.
- The motion is linear, at a constant cycles-per-second `speed`. It is a simulation view, so constant speed is the point. The duration is derived from the speed, so `duration` is rejected rather than silently ignored.
- Without `repeat` the waves start off screen to the right and end with the last cycle at the "now" line. The still shows the first window, which is the most informative static view of a wave longer than the window.
- `repeat` draws the wave twice, end to start, and scrolls by exactly one wave length, so the first frame equals the frame after the last. It cannot check that the wave ends where it begins, so the guide says so. The duration is rounded to a whole number of frames, which makes the speed slightly different from the one asked for.
- Known imperfection: where the two copies meet, their round line caps overlap and can darken one or two pixels. The test allows for it.

## Deferred

- Timing-diagram layer (WaveDrom-style signals lowering into the core spec) for AXI and handshake explainers.
- Maths typesetting. Possible route: Typst to SVG, shared with typesetter if it picks Typst. Not researched.
- Chrome backend as an opt-in for rich HTML layouts. Not planned.
