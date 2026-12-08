//! Encodes a timeline to a video or GIF file by piping raw frames to ffmpeg.
//! ffmpeg is the only external program this crate runs, and it only ever
//! receives arguments built here, never anything from the scene spec.

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use rayon::prelude::*;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::Error;
use crate::compile::Timeline;

/// Output formats. MP4 and GIF need ffmpeg; SVG does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// H.264 in MP4, yuv420p, tagged BT.709. Plays everywhere.
    Mp4,
    /// GIF with a palette built from the whole animation.
    Gif,
    /// Self-contained animated SVG (SMIL, no script, text as outlines).
    Svg,
}

impl Format {
    pub fn mime(self) -> &'static str {
        match self {
            Format::Mp4 => "video/mp4",
            Format::Gif => "image/gif",
            Format::Svg => "image/svg+xml",
        }
    }
}

/// What was written.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Output {
    pub path: PathBuf,
    pub mime: String,
    pub bytes: u64,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub frames: u64,
    pub duration: f64,
    pub sha256: String,
}

/// The ffmpeg program to run: `ANIMATION_FFMPEG` if set, else `ffmpeg` on the PATH.
pub fn ffmpeg_program() -> OsString {
    std::env::var_os("ANIMATION_FFMPEG").unwrap_or_else(|| "ffmpeg".into())
}

fn tool(message: impl Into<String>) -> Error {
    Error::Encode(message.into())
}

/// SHA-256 of bytes as lower case hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Describes a finished file.
pub fn describe(timeline: &Timeline, path: &Path, mime: &str) -> Result<Output, Error> {
    let data = std::fs::read(path).map_err(|e| tool(format!("cannot read {}: {e}", path.display())))?;
    Ok(Output {
        path: std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()),
        mime: mime.to_string(),
        bytes: data.len() as u64,
        width: timeline.canvas.width,
        height: timeline.canvas.height,
        fps: timeline.canvas.fps,
        frames: timeline.frame_count(),
        duration: timeline.canvas.duration,
        sha256: sha256_hex(&data),
    })
}

/// Resolves an output path to an absolute one and makes sure its directory
/// exists. Returns the path and a sibling temporary path with `suffix`.
pub fn prepare(output: &Path, suffix: &str) -> Result<(PathBuf, PathBuf), Error> {
    let output = std::path::absolute(output)
        .map_err(|e| tool(format!("bad output path {}: {e}", output.display())))?;
    let name = output
        .file_name()
        .ok_or_else(|| tool(format!("output path {} has no file name", output.display())))?
        .to_string_lossy()
        .into_owned();
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| tool(format!("cannot create {}: {e}", parent.display())))?;
    }
    let temp = output.with_file_name(format!(".{name}.{}{suffix}", std::process::id()));
    Ok((output, temp))
}

/// Runs ffmpeg with raw RGBA frames on stdin. `before_input` and `after_input`
/// are the arguments around the piped input.
fn run_ffmpeg(timeline: &Timeline, after_input: &[OsString]) -> Result<(), Error> {
    let canvas = &timeline.canvas;
    let mut command = Command::new(ffmpeg_program());
    command
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(["-f", "rawvideo", "-pix_fmt", "rgba"])
        .args(["-s", &format!("{}x{}", canvas.width, canvas.height)])
        .args(["-r", &canvas.fps.to_string()])
        .args(["-i", "pipe:0"])
        .args(after_input)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|e| {
        tool(format!(
            "cannot run ffmpeg ({e}). Install ffmpeg or set ANIMATION_FFMPEG to its path"
        ))
    })?;
    let mut stdin = child.stdin.take().ok_or_else(|| tool("ffmpeg stdin is not available"))?;

    let frames = timeline.frame_count();
    let chunk = (rayon::current_num_threads() * 2).max(1) as u64;
    let mut failure: Option<Error> = None;
    let mut start = 0;
    'frames: while start < frames {
        let end = (start + chunk).min(frames);
        let rendered: Result<Vec<Vec<u8>>, Error> = (start..end)
            .into_par_iter()
            .map(|i| timeline.render(timeline.frame_time(i)).map(|f| f.rgba().to_vec()))
            .collect();
        match rendered {
            Err(e) => {
                failure = Some(e);
                break;
            }
            Ok(batch) => {
                for frame in batch {
                    // A write error means ffmpeg stopped; its stderr says why.
                    if stdin.write_all(&frame).is_err() {
                        break 'frames;
                    }
                }
            }
        }
        start = end;
    }
    drop(stdin);

    let result = child.wait_with_output().map_err(|e| tool(format!("ffmpeg did not finish: {e}")))?;
    if let Some(e) = failure {
        return Err(e);
    }
    if !result.status.success() {
        let stderr = String::from_utf8_lossy(&result.stderr);
        return Err(tool(format!("ffmpeg failed: {}", stderr.trim())));
    }
    Ok(())
}

fn os(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}

/// Flags that keep ffmpeg from writing version strings or dates, so the same
/// frames give the same file with the same ffmpeg build.
const BITEXACT: [&str; 6] = ["-fflags", "+bitexact", "-flags:v", "+bitexact", "-map_metadata", "-1"];

/// Renders every frame of the timeline and encodes it to `output`.
pub fn encode(timeline: &Timeline, format: Format, output: &Path) -> Result<Output, Error> {
    let (output, temp) = prepare(output, ".tmp")?;
    let result = match format {
        Format::Svg => crate::smil::to_svg(timeline).and_then(|svg| {
            std::fs::write(&temp, svg)
                .map_err(|e| tool(format!("cannot write {}: {e}", temp.display())))
        }),
        Format::Mp4 => {
            let mut args = os(&[
                "-an",
                "-vf",
                "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p",
                "-c:v",
                "libx264",
                "-preset",
                "medium",
                "-crf",
                "18",
                // A fixed thread count: x264 output depends on it.
                "-threads",
                "4",
                "-colorspace",
                "bt709",
                "-color_primaries",
                "bt709",
                "-color_trc",
                "bt709",
                "-color_range",
                "tv",
                "-movflags",
                "+faststart",
            ]);
            args.extend(os(&BITEXACT));
            args.extend(os(&["-f", "mp4"]));
            args.push(temp.clone().into());
            run_ffmpeg(timeline, &args)
        }
        Format::Gif => {
            // Two passes over the frames: build one palette for the whole
            // animation, then map every frame onto it. Rendering twice is
            // cheaper than holding every frame in memory.
            let (_, palette) = prepare(&output, ".palette.png")?;
            let mut first = os(&["-vf", "palettegen=stats_mode=diff", "-frames:v", "1", "-update", "1"]);
            first.extend(os(&["-f", "image2"]));
            first.push(palette.clone().into());
            let outcome = run_ffmpeg(timeline, &first).and_then(|()| {
                let mut second: Vec<OsString> = vec!["-i".into(), palette.clone().into()];
                second.extend(os(&[
                    "-lavfi",
                    "paletteuse=dither=sierra2_4a:diff_mode=rectangle",
                    "-loop",
                    if timeline.canvas.looping { "0" } else { "-1" },
                ]));
                second.extend(os(&BITEXACT));
                second.extend(os(&["-f", "gif"]));
                second.push(temp.clone().into());
                run_ffmpeg(timeline, &second)
            });
            let _ = std::fs::remove_file(&palette);
            outcome
        }
    };

    if let Err(e) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(e);
    }
    std::fs::rename(&temp, &output)
        .map_err(|e| tool(format!("cannot write {}: {e}", output.display())))?;
    describe(timeline, &output, format.mime())
}
