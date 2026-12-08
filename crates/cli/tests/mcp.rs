//! Drives `animation mcp` over stdio with raw JSON-RPC, as a client would.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

struct Client {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

/// A fresh directory for one test.
fn dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("mcp").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::canonicalize(dir).unwrap()
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(name)
}

fn small_spec() -> Value {
    json!({
        "version": 0,
        "canvas": { "width": 64, "height": 64, "fps": 10, "duration": 1 },
        "elements": [ { "type": "rect", "id": "box", "x": 8, "y": 8, "width": 48, "height": 48, "fill": "#0f766e" } ],
        "presets": [ { "target": "box", "use": "fadeIn", "duration": 1 } ]
    })
}

impl Client {
    fn start(output_dir: &PathBuf, extra: &[&str]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_animation"))
            .arg("mcp")
            .arg("--output-dir")
            .arg(output_dir)
            .args(extra)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let mut client = Self { child, stdin, stdout, next_id: 0 };
        let init = client.request(
            "initialize",
            json!({"protocolVersion": "2025-06-18", "capabilities": {},
                   "clientInfo": {"name": "test", "version": "0"}}),
        );
        assert_eq!(init["serverInfo"]["name"], "animation");
        assert!(init["instructions"].as_str().unwrap().contains("render_animation"));
        client.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        client
    }

    fn send(&mut self, message: Value) {
        writeln!(self.stdin, "{message}").unwrap();
        self.stdin.flush().unwrap();
    }

    /// Send a request and return its `result`.
    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        let mut line = String::new();
        self.stdout.read_line(&mut line).unwrap();
        let reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["id"], id, "unexpected reply: {reply}");
        reply["result"].clone()
    }

    fn call(&mut self, tool: &str, arguments: Value) -> Value {
        self.request("tools/call", json!({"name": tool, "arguments": arguments}))
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn lists_tools_with_described_arguments() {
    let mut client = Client::start(&dir("list"), &[]);
    let tools = client.request("tools/list", json!({}));
    let tools = tools["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    for expected in ["scene_guide", "validate_scene", "contact_sheet", "render_animation"] {
        assert!(names.contains(&expected), "{expected} missing from {names:?}");
    }
    assert_eq!(tools.len(), 4);
    for tool in tools {
        assert!(tool["description"].as_str().unwrap().len() > 40, "{}", tool["name"]);
        if let Some(props) = tool["inputSchema"]["properties"].as_object() {
            for (key, schema) in props {
                assert!(schema["description"].is_string(), "{}.{key} has no description", tool["name"]);
            }
        }
    }
}

#[test]
fn guide_and_validation() {
    let mut client = Client::start(&dir("guide"), &[]);
    let guide = client.call("scene_guide", json!({}));
    let text = guide["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("# Writing a scene spec") && text.contains("presets"));

    let ok = client.call("validate_scene", json!({ "spec": small_spec() }));
    assert_eq!(ok["isError"], false, "{ok}");
    assert_eq!(ok["structuredContent"]["frames"], 10);

    // A spec sent as a JSON string is accepted too.
    let stringified = client.call("validate_scene", json!({ "spec": small_spec().to_string() }));
    assert_eq!(stringified["isError"], false, "{stringified}");

    // Diagrams go through the same tools.
    let timing = json!({ "kind": "timing", "version": 0, "signals": [ { "name": "clk", "wave": "p..." } ] });
    let ok = client.call("validate_scene", json!({ "spec": timing }));
    assert_eq!(ok["isError"], false, "{ok}");
    let bad = json!({ "kind": "flow", "version": 0, "nodes": [ { "id": "a", "col": 0, "row": 0 } ],
                      "edges": [ { "from": "a", "to": "b" } ] });
    let result = client.call("validate_scene", json!({ "spec": bad }));
    assert!(result["content"][0]["text"].as_str().unwrap().contains("edges[0].to"), "{result}");
    assert!(text.contains("\"kind\": \"timing\"") && text.contains("\"kind\": \"flow\""));

    let mut bad = small_spec();
    bad["elements"][0]["fill"] = json!("teal");
    bad["presets"][0]["target"] = json!("nobody");
    let result = client.call("validate_scene", json!({ "spec": bad }));
    assert_eq!(result["isError"], true);
    let text = result["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("elements[0].fill") && text.contains("presets[0].target"), "{text}");
}

#[test]
fn renders_to_default_and_given_paths() {
    let out = dir("render");
    let mut client = Client::start(&out, &[]);

    // Inline spec, no path: lands in the output directory. SVG needs no ffmpeg.
    let result = client.call("render_animation", json!({ "spec": small_spec(), "format": "svg" }));
    assert_eq!(result["isError"], false, "{result}");
    let info = &result["structuredContent"];
    let path = PathBuf::from(info["path"].as_str().unwrap());
    assert!(path.starts_with(&out) && path.extension().unwrap() == "svg", "{path:?}");
    assert_eq!((info["mime"].as_str(), info["frames"].as_u64()), (Some("image/svg+xml"), Some(10)));
    assert_eq!(std::fs::metadata(&path).unwrap().len(), info["bytes"].as_u64().unwrap());
    // The text block carries the same JSON for clients that ignore structured content.
    let text: Value = serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(&text, info);
    // And a resource link points at the file.
    let link = &result["content"][1];
    assert_eq!(link["type"], "resource_link");
    assert!(link["uri"].as_str().unwrap().starts_with("file:///"));
    assert_eq!(link["mimeType"], "image/svg+xml");

    // Spec by path, no output path: beside the spec, default format mp4.
    let spec = out.join("work/scene.json");
    std::fs::create_dir_all(spec.parent().unwrap()).unwrap();
    std::fs::write(&spec, small_spec().to_string()).unwrap();
    let result = client.call("render_animation", json!({ "spec_path": spec }));
    assert_eq!(result["isError"], false, "{result}");
    assert_eq!(result["structuredContent"]["path"], json!(out.join("work/scene.mp4")));
    assert_eq!(result["structuredContent"]["mime"], "video/mp4");

    // Explicit output path, GIF, from a fixture.
    let target = out.join("deep/er/morph.gif");
    let result = client.call(
        "render_animation",
        json!({ "spec_path": fixture("f4-morph.json"), "format": "gif", "output_path": target }),
    );
    assert_eq!(result["isError"], false, "{result}");
    assert!(std::fs::read(&target).unwrap().starts_with(b"GIF89a"));
    assert_eq!(result["structuredContent"]["frames"], 60);
}

#[test]
fn contact_sheet_returns_an_image() {
    let out = dir("sheet");
    let mut client = Client::start(&out, &[]);
    let result = client.call("contact_sheet", json!({ "spec": small_spec(), "count": 4, "columns": 2 }));
    assert_eq!(result["isError"], false, "{result}");
    let path = PathBuf::from(result["structuredContent"]["path"].as_str().unwrap());
    assert!(path.starts_with(&out) && path.to_string_lossy().ends_with(".sheet.png"));
    assert!(std::fs::read(&path).unwrap().starts_with(b"\x89PNG"));
    let kinds: Vec<&str> =
        result["content"].as_array().unwrap().iter().map(|c| c["type"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["text", "resource_link", "image"]);
    assert_eq!(result["content"][2]["mimeType"], "image/png");
    assert!(result["content"][2]["data"].as_str().unwrap().starts_with("iVBOR"));
}

#[test]
fn bad_calls_are_tool_errors_not_crashes() {
    let out = dir("errors");
    let mut client = Client::start(&out, &[]);
    for (arguments, expect) in [
        (json!({}), "give spec or spec_path"),
        (json!({ "spec": small_spec(), "spec_path": "/tmp/x.json" }), "not both"),
        (json!({ "spec_path": "relative.json" }), "absolute path"),
        (json!({ "spec_path": "/no/such/file.json" }), "reading /no/such/file.json"),
        (json!({ "spec": small_spec(), "output_path": "out.mp4" }), "absolute path"),
        (json!({ "spec": small_spec(), "output_path": "/tmp/animation-test/.profile" }), "must end in .mp4"),
        (json!({ "spec": small_spec(), "format": "gif", "output_path": "/tmp/animation-test/x.mp4" }), "must end in .gif"),
        (json!({ "spec": { "version": 0 } }), "not valid"),
        (json!({ "spec": "not json" }), "not valid"),
    ] {
        let result = client.call("render_animation", arguments.clone());
        assert_eq!(result["isError"], true, "{arguments} gave {result}");
        let text = result["content"][0]["text"].as_str().unwrap();
        assert!(text.contains(expect), "{arguments} gave {text:?}");
    }
    assert!(!PathBuf::from("/tmp/animation-test").exists(), "a refused call created a directory");
    // The server is still alive after the failures.
    assert!(client.request("ping", json!({})).is_object());
}

#[test]
fn restricted_server_only_writes_inside_its_directory() {
    let out = dir("restricted");
    let elsewhere = dir("restricted-elsewhere");
    let mut client = Client::start(&out, &["--restrict-output"]);

    let result = client.call(
        "render_animation",
        json!({ "spec": small_spec(), "format": "svg", "output_path": elsewhere.join("x.svg") }),
    );
    assert_eq!(result["isError"], true, "{result}");
    assert!(result["content"][0]["text"].as_str().unwrap().contains("restricts output"));
    assert!(!elsewhere.join("x.svg").exists());

    let sneaky = out.join("../restricted-elsewhere/y.svg");
    let result = client.call(
        "render_animation",
        json!({ "spec": small_spec(), "format": "svg", "output_path": sneaky }),
    );
    assert_eq!(result["isError"], true, "{result}");
    assert!(!elsewhere.join("y.svg").exists());

    // A spec read from elsewhere still writes into the output directory.
    let spec = elsewhere.join("scene.json");
    std::fs::write(&spec, small_spec().to_string()).unwrap();
    let result = client.call("render_animation", json!({ "spec_path": spec, "format": "svg" }));
    assert_eq!(result["isError"], false, "{result}");
    assert_eq!(result["structuredContent"]["path"], json!(out.join("scene.svg")));
    assert!(!elsewhere.join("scene.svg").exists());
}
