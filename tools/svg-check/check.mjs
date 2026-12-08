// Checks that the animated SVG export plays the same animation as the video
// renderer. For each fixture it renders the SVG, seeks it to several times in
// a real browser, screenshots it, and compares each screenshot with the frame
// `animation frame --t` gives, using SSIM from ffmpeg.
//
// Usage: node check.mjs [--firefox] [--threshold 0.97]
// Needs: a release build of animation, ffmpeg, Google Chrome, and for
// --firefox, Firefox. Browsers run headless with throwaway profiles.

import { execFileSync, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import puppeteer from "puppeteer-core";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "../..");
const animation = join(root, "target/release/animation");
const out = join(root, "out/svg-check");
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const FIREFOX = process.env.FIREFOX ?? "/Applications/Firefox.app/Contents/MacOS/firefox";

const args = process.argv.slice(2);
const withFirefox = args.includes("--firefox");
const threshold = Number(args[args.indexOf("--threshold") + 1]) || 0.97;

function run(cmd, cmdArgs) {
  return JSON.parse(execFileSync(cmd, cmdArgs, { encoding: "utf8" }));
}

/** Structural similarity of two images, 1 means identical. */
function ssim(a, b) {
  const r = spawnSync("ffmpeg", ["-hide_banner", "-i", a, "-i", b, "-lavfi", "ssim", "-f", "null", "-"], {
    encoding: "utf8",
  });
  const m = /All:([0-9.]+)/.exec(r.stderr);
  if (!m) throw new Error(`ffmpeg ssim failed for ${a}: ${r.stderr}`);
  return Number(m[1]);
}

function firefoxShot(svgText, t, width, height, file) {
  const dir = mkdtempSync(join(tmpdir(), "animation-ff-"));
  const html = join(dir, "page.html");
  writeFileSync(
    html,
    `<!doctype html><html><body style="margin:0;overflow:hidden">${svgText}<script>
      const s = document.querySelector("svg"); s.pauseAnimations(); s.setCurrentTime(${t});
    </script></body></html>`,
  );
  spawnSync(
    FIREFOX,
    ["--headless", "--no-remote", "--profile", join(dir, "profile"), `--window-size=${width},${height}`, "--screenshot", file, pathToFileURL(html).href],
    { encoding: "utf8", timeout: 60000 },
  );
  rmSync(dir, { recursive: true, force: true });
}

mkdirSync(out, { recursive: true });
const profile = mkdtempSync(join(tmpdir(), "animation-chrome-"));
const browser = await puppeteer.launch({
  executablePath: CHROME,
  headless: true,
  userDataDir: profile,
  args: ["--force-color-profile=srgb", "--hide-scrollbars"],
});

const rows = [];
let worst = 1;
try {
  const fixtures = readdirSync(join(root, "fixtures")).filter((f) => f.endsWith(".json")).sort();
  for (const file of fixtures) {
    const name = file.replace(/\.json$/, "");
    const spec = join(root, "fixtures", file);
    const svg = join(out, `${name}.svg`);
    const info = run(animation, ["render", spec, "-o", svg]);
    const { width, height, duration, fps } = info;
    const svgText = readFileSync(svg, "utf8");

    const page = await browser.newPage();
    await page.setViewport({ width, height, deviceScaleFactor: 1 });
    await page.goto(pathToFileURL(svg).href);

    // Frame-aligned times across the animation, plus the very end.
    const lastFrame = Math.round(duration * fps) - 1;
    const frames = [0, 0.2, 0.4, 0.6, 0.8, 1].map((f) => Math.round(f * lastFrame));
    const times = [...new Set(frames)].map((i) => i / fps).concat([duration]);

    let fixtureWorst = 1;
    let worstAt = 0;
    for (const t of times) {
      const ref = join(out, `${name}-${t.toFixed(3)}-ref.png`);
      const got = join(out, `${name}-${t.toFixed(3)}-chrome.png`);
      run(animation, ["frame", spec, "--t", String(t), "-o", ref]);
      await page.evaluate(async (time) => {
        const s = document.documentElement;
        s.pauseAnimations();
        s.setCurrentTime(time);
        await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
      }, t);
      await page.screenshot({ path: got, clip: { x: 0, y: 0, width, height } });
      const score = ssim(ref, got);
      if (score < fixtureWorst) {
        fixtureWorst = score;
        worstAt = t;
      }
    }
    await page.close();

    // The static fallback: a renderer without SMIL must show the still.
    const still = join(out, `${name}-still.png`);
    const fallback = join(out, `${name}-rsvg.png`);
    run(animation, ["still", spec, "-o", still]);
    execFileSync("rsvg-convert", [svg, "-o", fallback]);
    const fallbackScore = ssim(still, fallback);

    // Inside <img>, where script cannot reach: after a second of real time
    // the picture must have left the first frame.
    const imgPage = await browser.newPage();
    await imgPage.setViewport({ width, height, deviceScaleFactor: 1 });
    await imgPage.setContent(`<body style="margin:0"><img src="${pathToFileURL(svg).href}" width="${width}" height="${height}"></body>`);
    const first = join(out, `${name}-0.000-ref.png`);
    const inImg = join(out, `${name}-img.png`);
    await new Promise((r) => setTimeout(r, Math.min(1000, duration * 500)));
    await imgPage.screenshot({ path: inImg, clip: { x: 0, y: 0, width, height } });
    await imgPage.close();
    const moved = ssim(first, inImg) < 0.9999;

    let firefox = "";
    if (withFirefox) {
      const t = Math.round(0.5 * lastFrame) / fps;
      const got = join(out, `${name}-${t.toFixed(3)}-firefox.png`);
      const ref = join(out, `${name}-${t.toFixed(3)}-ref.png`);
      run(animation, ["frame", spec, "--t", String(t), "-o", ref]);
      firefoxShot(svgText, t, width, height, got);
      const score = ssim(ref, got);
      firefox = score.toFixed(4);
      worst = Math.min(worst, score);
    }

    worst = Math.min(worst, fixtureWorst, fallbackScore);
    rows.push({ name, bytes: info.bytes, chrome: fixtureWorst.toFixed(4), worstAt, fallback: fallbackScore.toFixed(4), imgAnimates: moved, firefox });
  }
} finally {
  await browser.close();
  rmSync(profile, { recursive: true, force: true });
}

console.table(rows);
const stuck = rows.filter((r) => !r.imgAnimates).map((r) => r.name);
if (worst < threshold || stuck.length) {
  console.error(`FAIL: worst SSIM ${worst.toFixed(4)} (threshold ${threshold}); not animating in <img>: ${stuck.join(", ") || "none"}`);
  process.exit(1);
}
console.log(`OK: worst SSIM ${worst.toFixed(4)} (threshold ${threshold})`);
