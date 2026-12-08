# Fixtures

The scenes below exist as JSON specs next to this file (`f1-title.json` and so on) and are the regression set: tests validate them, hash their frames, and encode them. Between them they use tracks, every preset family, scenes with crossfades, path following, draw-on, colour and path morphing, and mixed-script text.

Engine-neutral scene descriptions used to compare render engines. Every candidate engine implements the same scenes natively, so results are comparable.

Common settings unless a scene says otherwise: 640x360, 30 fps, white background (#ffffff), sans-serif font (Helvetica or the engine default sans), teal #0f766e and burnt orange #c2410c as accent colours, dark text #1f2937. Easing: cubic ease-in-out unless stated.

| id | name | duration | description |
|----|------|----------|-------------|
| f1 | title | 3 s | Text "Animation Studio" (48 px, bold, centred) fades in and slides up 40 px over 0 to 1 s, holds, then a subtitle "animations for agents" (20 px, teal) fades in 1.2 to 2 s. |
| f2 | bars | 3 s | Bar chart with 5 bars (values 3, 7, 5, 9, 4), labelled A to E under each bar. Bars grow from zero height, staggered 150 ms apart, 800 ms each. Value label appears above each bar when it finishes. |
| f3 | draw | 3 s | A sine-like path (2 periods across the frame, 4 px stroke, orange) draws on from left to right over 2 s, then a teal dot (r = 8) travels along the path 2 to 3 s. |
| f4 | morph | 2 s, loop | A teal circle (r = 60) morphs to a rounded square (120 px, radius 16) while rotating 90 degrees and changing colour to orange, then back. Must loop seamlessly (frame 0 equals frame after last). |
| f6 | pathmorph | 2 s, loop | A teal square morphs into an orange triangle and back, as a general path morph (`d` track). Must loop seamlessly. |
| f7 | timing | 4.5 s | A timing diagram (`kind: timing`) of an AXI4-Stream handshake: ACLK, TVALID, TREADY, TDATA with four labelled beats, TLAST, and a marker at each clock edge where a beat transfers. Revealed left to right behind a cursor. The canvas is sized by the diagram, not 640x360. |
| f8 | flow | 5.5 s | A flow diagram (`kind: flow`): Source, FIFO and Sink in a row with a Control block below the FIFO. Paired arrows in opposite directions sit side by side; two edges carry a token. Nodes fade in, then edges draw in order. |
| f9 | timing-scroll | 6 s | The f7 handshake as a scrolling timing diagram (`animation.scroll`, 8 cycles in view, 2 cycles a second): names stay fixed on the left, waves flow in from the right past a red "now" line and end with the last cycle at the line. The still shows the first 8 cycles. |
| f5 | sequence | 6 s | Three scenes of 2 s each with 400 ms cross-fades: scene 1 = f1 title text static, scene 2 = static bar chart from f2, scene 3 = text "Done ✓ 完成 Ünïcödé" centred (32 px). Tests multi-scene timeline, unicode and CJK text. |

## What to measure per engine

- Render wall time per fixture (frames to encoded file) on this machine.
- Output size for MP4 (H.264, yuv420p, crf 18) and GIF (palettegen/paletteuse or gifski).
- Frame accuracy: frame count equals fps x duration, and rendering twice gives identical frames (hash raw frames, not the container).
- Text quality: antialiasing, kerning, CJK glyph coverage.
- Install weight: disk size of dependencies and number of install steps.
- Authoring effort: how many lines to express each fixture, and how naturally it maps to a declarative JSON scene spec that an agent could emit.
