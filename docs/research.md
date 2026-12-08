# Research

Date: 2026-12-08. Machine: macOS arm64, 8 cores, node 26, python 3.15, cargo 1.100, ffmpeg 9.1.

Five independent evaluations: four hands-on engine trials rendering the same five fixtures (`fixtures/README.md`), and one web survey of prior art. Trial code and outputs are in `scratch/<engine>/`.

## Caveat on timings

The four trials ran at the same time, so the machine was at load average 30 to 90. Absolute times are upper bounds and are noisy. Ratios of 5x or more are trustworthy; differences under 2x are not. A clean sequential re-run is a todo item, but no decision below depends on it.

## Engine comparison

Time is frames to encoded MP4 (H.264, yuv420p, crf 18). All engines produced correct frame counts, a seamless f4 loop, and identical raw-frame hashes across repeat runs.

| Engine | f1 time | f5 time | Install weight | Text and CJK | Maps to JSON spec | Safe on untrusted input | Score |
|---|---|---|---|---|---|---|---|
| Rust: resvg + tiny-skia, rayon | 0.33 s | 0.66 s | 4.9 MB binary, 84 crates, 66 to 84 s clean build | Good rendering, crude font fallback in usvg; cosmic-text probe fixed it | Good (serde) | Yes, no code runs | 4 |
| Python: skia-python | 0.24 s | 0.30 s | 85 MB venv, one pip install | Good, automatic fallback | Very good, a 188-line interpreter already runs JSON specs | Yes, no code runs | 4.5 |
| Node: SVG frames + resvg-js | 1.2 to 1.8 s | 3.5 to 8.3 s | 3.4 MB node_modules | Good, but fallback needs a pinned wide font; font db rebuilt per frame | Very good | Yes, no code runs | 4 |
| Node: SVG frames + rsvg-convert | 8.8 to 50.9 s | 8.6 to 53.6 s | system binary | Good, fallback works with no config | Very good | Yes | not viable (process and fontconfig cost per frame) |
| Headless Chrome (puppeteer-core) | 3.4 s + 1 s launch | 2.8 s + 1 s launch | 32 MB + Chrome 755 MB | Best of all | Good, least authoring effort | Only with request interception + CSP + JS disabled together | 4 |
| Manim CE 0.22.1 | 1.87 s | 1.71 s | 327 MB venv, needs Homebrew cairo, LaTeX for any numbers or math | Good | Poor, imperative play/wait model | Only behind a spec | 2 |
| ManimGL 1.7.2 | smoke test only | | 482 MB venv, needed two extra packages to start on 3.15 | CJK glyphs corrupted | Poor | | not scored |

MP4 sizes were 10 to 41 KB and GIF sizes 14 to 178 KB for every engine, so output size does not separate them. GIF encoding with ffmpeg palettegen takes 0.8 to 3.4 s and is usually slower than rendering.

## Findings per engine

### Rust native (resvg, tiny-skia, usvg, fontdb, rayon)
- Fastest renderer: 4 to 180 ms per fixture on 8 threads, 4 to 5x speedup from rayon. ffmpeg dominates total time.
- Hashes identical across 1 and 8 threads.
- Text is shaped once by usvg into outlines, then transformed per frame. That same step gives text-as-paths for free, which a self-contained animated SVG needs.
- usvg fallback swaps the whole run to another font, and one emoji turned a whole string to tofu. A side probe with cosmic-text gave correct per-run fallback (not wired into the fixtures; colour emoji not drawn).
- No pure-Rust H.264 or VP9 encoder worth using. Keep ffmpeg for video. GIF and APNG can be in process, but the `gif` crate output is 2 to 15x larger than ffmpeg palette output.
- Everything is hand built: layers, group opacity, cross-fade, path length, morph.

### Python light engine (skia-python)
- Highest score. Real JSON specs of 9 to 29 lines per fixture, all correct on first render.
- Font fallback works out of the box through `skia.textlayout`.
- pycairo was rejected: no macOS wheel and no font fallback.
- Colour interpolation in plain sRGB gives a muddy midpoint in f4. Applies to any engine; interpolate in a perceptual or linear space.

### SVG frames (Node)
- Each frame is an SVG string, a pure function of (scene, t). Very natural mapping to a spec, and the same intermediate form as an animated SVG export.
- resvg-js is 10 to 60x faster than spawning rsvg-convert per frame.
- Same resvg core as the Rust trial, and the same weakness: font fallback needs a pinned or bundled wide font.
- Path draw-on used stroke-dasharray with a computed length. Morph used matched point sampling. Arbitrary paths would need a flattening library.

### Headless Chrome
- Best text and layout, smallest authoring effort (two fixtures were pure CSS).
- Not deterministic by default: f1 gave different pixels run to run until `--disable-threaded-animation` was set. Fragile across Chrome versions.
- `HeadlessExperimental.beginFrame` does not exist in full Chrome.
- Security probe: an unprotected page ran scripts and made 12 network requests. Interception plus CSP plus disabled JavaScript gave 0 and 0. `file://` reads never succeeded. Denial of service and renderer exploits were not tested.
- Needs a 755 MB browser and about 1 s startup.

### Manim
- CE is better supported than ManimGL and easier to install. ManimGL rendered only in a GUI session; no-display rendering was not tested.
- Without LaTeX, `MathTex`, `Integer`, axis numbers and the built-in `BarChart` all fail.
- Five LLM-written scenes ran first time but two were visually wrong, so a render, look, fix loop is required.
- No waveform or block-diagram primitives, so it adds little for AXI, timing and signal-flow explainers.
- `--format png-sequence` silently drops `wait()` frames.

## Prior art (web survey)

Claims marked [U] were not verified from a primary source.

| Tool | Licence | Takeaway |
|---|---|---|
| HyperFrames (HeyGen) | Apache 2.0 | Closest agent-oriented prior art. HTML seeked per frame in headless Chrome, ffmpeg encode. Borrow the seek-per-frame contract. |
| Remotion | Source available, paid for companies over 3 staff | Borrow "frame is a pure function of frame number". Do not depend on it. |
| Revideo, Motion Canvas | MIT | Generator timelines, Node plus Chromium. |
| Lottie, dotLottie, ThorVG | Open spec, MIT | Good layer and keyframe model, but terse keys are unreliable for LLMs. Export target only. |
| Theatre.js | Apache 2.0 core | Clean "keyframe track per object property" model. |
| GSAP | Proprietary no-charge licence | Borrow timeline position semantics and named eases. Do not depend on it. |
| Shotstack, Creatomate | Commercial APIs | Best LLM-facing JSON shapes: timeline, tracks, clips, per-property keyframes, animation presets. |
| gifski | AGPL-3.0 | Better GIFs [U], but licence rules it out as a bundled dependency. |

Claude Code skills from the SecondBrain note:
- **Animate** (`cth9191/animate`, MIT): canvas page, Playwright capture, ffmpeg. Worth borrowing: frame-hash regression check, and a contact sheet preview before the full render.
- **Oil Motion** (`oil-oil/oil-motion`, MIT): scrubs pre-rendered frame sequences on scroll. Little to reuse.
- **Impeccable, Taste Skill, Hallmark**: static design skills with no animation engine.

## MCP findings

- Existing Manim and ffmpeg MCP servers return a file path as text. One all-base64 server reports a 4 to 6 MB ceiling.
- MCP spec 2026-07-28 has text, image, audio, `resource_link`, embedded resource, and `structuredContent`. No video content type, no stated size limit.
- Recommended return: write to a caller-supplied or sandboxed directory, then return structured metadata (path, mime, bytes, width, height, fps, frames, sha256), a `resource_link`, and optionally one small PNG poster frame. Never base64 video.
- SDKs: TypeScript, Python and Rust (`rmcp` 3.12.1) are all production grade. rmcp has had three majors in about a year, so pin it.

## Scene spec findings

- Smallest sensible model: `canvas`, `elements[]` (rect, circle, line, path, text, group, image), `tracks[]` of `{target, property, keyframes: [{t, value, ease}]}`, preset macros that expand to keyframes (`fadeIn`, `drawOn`, `moveTo`), optional `scenes[]` with a transition enum. Verbose key names, JSON Schema with `additionalProperties: false`, hard caps.
- One spec can compile to both video frames and a self-contained SMIL animated SVG if it stays inside what SVG can express: transform, opacity, fill, stroke, stroke-dashoffset, path `d` with matching structure; easing limited to linear, steps and cubic-bezier; text converted to paths; no per-frame code.
- SMIL is the safer mechanism inside `<img>`. WebKit has open bugs here, so Safari needs testing [partly U].
- Timing diagrams: a WaveDrom-style signal list that lowers into the core spec, using steps easing for crisp edges [U, design idea].

## Output format findings

- Default MP4 H.264, yuv420p, `+faststart`, even dimensions.
- First class: animated SVG and GIF (ffmpeg palettegen plus paletteuse).
- Optional: WebM VP9, APNG, animated WebP, Lottie export. Skip animated AVIF.

## Benchmark of the built tool (M1, 2026-12-08)

`animation render` release build, best of 5, whole process including ffmpeg. Load average was about 8 from other work, so an idle machine would be a little faster.

| Fixture | Frames | MP4 time | MP4 size | GIF time | GIF size |
|---|---|---|---|---|---|
| f1-title | 90 | 0.15 s | 29 KB | 0.20 s | 90 KB |
| f2-bars | 90 | 0.13 s | 9 KB | 0.18 s | 68 KB |
| f3-draw | 90 | 0.12 s | 16 KB | 0.15 s | 14 KB |
| f4-morph | 60 | 0.12 s | 23 KB | 0.16 s | 52 KB |
| f5-sequence | 180 | 0.31 s | 33 KB | 0.49 s | 144 KB |
| f6-pathmorph | 60 | 0.13 s | 33 KB | 0.18 s | 89 KB |

This is faster than any trial engine, because frames render in parallel and the per-frame cost is one SVG parse and one rasterise. GIF renders the frames twice (palette pass, then mapping pass) and still finishes in under half a second.

## Not tested

- Clean, unloaded timings.
- Safari playback of SMIL in `<img>` (the SMIL compiler itself was built in M2 and checked in Chrome and Firefox).
- Bundled-font rendering for cross-machine determinism.
- Rendering on a machine with no display, or on Linux.
- SVG filters, blend modes, images as layers.
