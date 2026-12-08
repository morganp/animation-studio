---
name: animation
description: Make a short animation (MP4, GIF, or animated SVG) with the local `animation` CLI from a JSON scene spec. Use this whenever the user wants an animated explainer, an animated diagram or chart, a title card, a looping graphic, or "an animation of" something for a blog post, slide, README or chat ("animate this", "make a GIF showing", "animated SVG for the post"). Not for editing existing video, screen recordings, or 3D.
---

# animation

`animation` turns a JSON scene spec into an animation. You write the spec; the tool renders it. Shapes, text, paths and groups, moved with presets and keyframes.

## Workflow

1. Read the spec guide once per session: `animation guide`.
2. Write the spec to a `.json` file. Draw the finished picture first, then add motion.
3. Validate: `animation validate scene.json`. Fix every error; each names its place, like `elements[2].fill`.
4. Look at it: `animation sheet scene.json -o sheet.png`, then read `sheet.png`. Check layout, overlaps, text that runs off the canvas, and that things happen in the right order. Fix and repeat.
5. Render: `animation render scene.json -o out.mp4` (or `.gif`, `.svg`).
6. Give the user the `path` from the JSON result.

Never skip step 4. A spec that validates can still look wrong.

## Timing diagrams and block diagrams

Do not draw these by hand. A document with `"kind": "timing"` takes WaveDrom-style wave strings (`"wave": "01..0."`) and a document with `"kind": "flow"` takes nodes on a grid and edges between them. Both lay themselves out and animate as a reveal. For a timing diagram that should look like a simulation running, add `"animation": { "scroll": true }` (waves slide left past a fixed "now" line; `"repeat": true` makes it loop forever for periodic waves). The guide's "Diagrams" section has the format. Every command works on them. `animation lower diagram.json` prints the plain scene they turn into, if you need to edit beyond what the diagram form allows.

## Choosing a format

- `.mp4`: the default. Plays everywhere.
- `.gif`: chat, documents, slides. Bigger files.
- `.svg`: web pages and blog posts through an `<img>` tag. Sharp at any size and very small. Set `"loop": true` on the canvas if it should repeat.

mp4 and gif need `ffmpeg` on the PATH. svg does not.

## Things that trip people up

- Text does not wrap and cannot be measured. Use one text element per line, centre with `"anchor": "middle"`, and leave margin. Check the sheet.
- Only the bundled fonts exist. Emoji and unusual symbols are rejected; the error names the character.
- `rotate` and `scale` act about the element's own (0, 0) unless `originX` and `originY` say otherwise. To spin a shape about its centre, draw it centred on (0, 0) and place it with `translateX` and `translateY`.
- To make something appear at an exact moment, use a two-keyframe opacity track with `"ease": "stepEnd"` on the second keyframe.
- For a loop, each track's last value must equal its first.
- For several screens in a row, use `scenes`, not hand-made opacity tracks. Times inside a scene start at 0.
- Sizes must be even numbers of pixels. 640x360 is a good default; 1280x720 for something to present.

## Reading results

Every command except `guide` prints one JSON object. `"ok": true` with `path`, `bytes`, `frames` and so on, or `"ok": false` with an `errors` list of `{path, message}`.

## Other commands

- `animation frame scene.json --t 1.5 -o frame.png`: one frame at a time in seconds.
- `animation still scene.json -o still.png`: the static state, which is what an SVG shows where animation is not supported.
- `animation schema`: the JSON Schema, if the guide leaves a question open. `--kind timing` or `--kind flow` for the diagram forms.
