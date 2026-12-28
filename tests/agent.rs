//! What AI apps can do with the drawing.

use base64::Engine;
use excalidraw_rs::app::App;
use excalidraw_rs::link;
use excalidraw_rs::mcp::Server;
use excalidraw_rs::model::*;
use excalidraw_rs::shape;
use serde_json::{Value, json};

struct Agent {
    ctx: egui::Context,
    app: App,
}

impl Agent {
    fn new() -> Self {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, None, None);
        app.file_dialogs = false;
        Agent { ctx, app }
    }
    fn ask(&mut self, tool: &str, args: Value) -> Result<Value, String> {
        self.app.do_for(&self.ctx, tool, &args, "Claude")
    }
    fn ok(&mut self, tool: &str, args: Value) -> Value {
        self.ask(tool, args).unwrap_or_else(|e| panic!("{tool}: {e}"))
    }
    fn fails(&mut self, tool: &str, args: Value, with: &str) {
        let before = self.app.ed.scene.elements.clone();
        let e = self.ask(tool, args).expect_err("has to fail");
        assert!(e.contains(with), "{e}");
        assert_eq!(before, self.app.ed.scene.elements, "nothing changed");
    }
    fn get(&self, id: &str) -> &Element {
        self.app.ed.get(id).unwrap_or_else(|| panic!("{id} is there"))
    }
    fn picture(&mut self, name: &str) {
        let v = self.ok("view_drawing", json!({}));
        let png = base64::engine::general_purpose::STANDARD.decode(v["image"].as_str().unwrap()).unwrap();
        assert!(image::load_from_memory(&png).unwrap().width() <= 1500);
        if let Ok(dir) = std::env::var("PICTURES") {
            std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
        }
    }
}

fn login() -> Value {
    json!({
        "title": "Signing in",
        "nodes": [
            { "id": "start", "label": "Start", "shape": "ellipse", "background_color": "#b2f2bb" },
            { "id": "form", "label": "Show the sign-in form" },
            { "id": "check", "label": "Is the password right?", "shape": "diamond", "background_color": "#ffec99" },
            { "id": "home", "label": "Open the home page", "background_color": "#a5d8ff" },
            { "id": "tries", "label": "More than 5 tries?", "shape": "diamond" },
            { "id": "lock", "label": "Lock the account for 15 minutes and send an email", "background_color": "#ffc9c9" },
        ],
        "edges": [
            { "from": "start", "to": "form" },
            { "from": "form", "to": "check" },
            { "from": "check", "to": "home", "label": "yes" },
            { "from": "check", "to": "tries", "label": "no" },
            { "from": "tries", "to": "form", "label": "no, try again", "stroke_style": "dashed" },
            { "from": "tries", "to": "lock", "label": "yes" },
        ],
    })
}

#[test]
fn a_new_diagram_is_in_view() {
    let mut a = Agent::new();
    // it starts in the corner, which the toolbar and the tabs are over
    a.ok("create_diagram", json!({ "nodes": [{ "id": "a", "label": "Start" }, { "id": "b", "label": "End" }], "edges": [{ "from": "a", "to": "b" }] }));
    let all = a.app.ed.scene.elements.iter().map(|e| e.id.clone()).collect();
    let b = a.app.ed.bounds_of(&all).unwrap();
    assert!(a.app.canvas.shows(&b));
}

#[test]
fn diagrams() {
    let mut a = Agent::new();
    let v = a.ok("create_diagram", login());
    assert_eq!(v["arrow_ids"].as_array().unwrap().len(), 6);
    for id in v["arrow_ids"].as_array().unwrap() {
        let e = a.get(id.as_str().unwrap());
        assert!(e.start_binding.is_some() && e.end_binding.is_some() && e.points.len() >= 2);
    }
    let label = a.get("check").bound_text_id().unwrap().to_string();
    assert_eq!(a.get(&label).source_text(), "Is the password right?");
    // its text didn't make it grow, so what was laid out holds
    let boxes: Vec<_> = ["start", "form", "check", "home", "tries", "lock"].map(|i| shape::scene_bounds(a.get(i))).into();
    for (i, b) in boxes.iter().enumerate() {
        assert!(boxes[i + 1..].iter().all(|o| !o.intersects(b)), "{i} overlaps");
    }
    a.picture("login-down");

    // the user can take all of it back in one step
    let n = a.app.ed.elements().len();
    a.app.ed.undo();
    assert!(a.app.ed.elements().is_empty());
    a.app.ed.redo();
    assert_eq!(a.app.ed.elements().len(), n);

    // a second one goes below, and the same names give new elements
    let lowest = a.app.ed.elements().iter().map(|e| shape::scene_bounds(e).y2).fold(0.0, f64::max);
    let mut right = login();
    right["direction"] = json!("right");
    let v = a.ok("create_diagram", right);
    let id = v["node_ids"]["check"].as_str().unwrap();
    assert!(id != "check" && a.get(id).y > lowest);
    a.picture("login-both");

    a.fails("create_diagram", json!({ "nodes": [{ "id": "a", "label": "A" }], "edges": [{ "from": "a", "to": "b" }] }), "no node \"b\"");
    a.fails("create_diagram", json!({ "nodes": [{ "id": "a", "label": "A" }, { "id": "a", "label": "B" }] }), "two nodes");
    a.fails("create_diagram", json!({ "nodes": [{ "id": "a", "label": "A", "color": "red" }] }), "\"color\" isn't known");
    a.fails("create_diagram", json!({ "nodes": [{ "id": "a" }] }), "label is missing");
    a.fails("create_diagram", json!({ "nodes": [{ "id": "a", "label": "A", "background_color": "nice" }] }), "isn't a colour");
}

#[test]
fn elements() {
    let mut a = Agent::new();
    let v = a.ok(
        "add_elements",
        json!({ "elements": [
            { "type": "arrow", "id": "ab", "from": "a", "to": "b", "text": "asks", "arrow_type": "elbow" },
            { "type": "frame", "id": "f", "x": -40, "y": -60, "width": 620, "height": 240, "text": "Services" },
            { "type": "rectangle", "id": "a", "x": 0, "y": 0, "text": "Client", "background_color": "#a5d8ff", "fill_style": "hachure", "group": "g" },
            { "type": "ellipse", "id": "b", "x": 380, "y": 40, "text": "Server", "stroke_color": "#e03131", "group": "g" },
            { "type": "text", "id": "t", "x": 0, "y": 220, "text": "A note below\nof two lines", "font": "code", "font_size": 16 },
            { "type": "line", "id": "l", "points": [[0, 300], [200, 320], [400, 300]], "stroke_width": "bold" },
            { "type": "sticky_note", "id": "n", "x": 640, "y": 0, "text": "Remember this" },
            { "type": "freedraw", "id": "d", "points": [[640, 260], [680, 280], [720, 250], [760, 290]] },
            { "type": "arrow", "id": "own", "from": "n", "to": "n" },
        ] }),
    );
    assert_eq!(v["ids"], json!(["ab", "f", "a", "b", "t", "l", "n", "d", "own"]));
    assert_eq!(a.get("a").frame_id.as_deref(), Some("f"));
    assert_eq!(a.get("ab").frame_id.as_deref(), Some("f"));
    assert_eq!(a.get("t").frame_id, None);
    assert!(!a.get("a").group_ids.is_empty() && a.get("a").group_ids == a.get("b").group_ids);
    assert!(a.get("ab").is_elbow());
    assert!(a.app.ed.selected.is_empty(), "the selection is the user's");
    a.picture("elements");

    let seen = a.ok("get_drawing", json!({}));
    let find = |id: &str| seen["elements"].as_array().unwrap().iter().find(|e| e["id"] == id).unwrap().clone();
    assert_eq!(seen["elements"].as_array().unwrap().len(), 9, "labels belong to their shapes");
    assert_eq!((&find("ab")["from"], &find("ab")["to"], &find("ab")["text"]), (&json!("a"), &json!("b"), &json!("asks")));
    assert_eq!(find("f")["text"], "Services");
    assert_eq!(a.get("f").name.as_deref(), Some("Services"));
    assert_eq!(find("n")["type"], "sticky_note");

    // an arrow follows what it's attached to
    let end = shape::scene_bounds(a.get("ab")).x2;
    a.ok("update_elements", json!({ "elements": [
        { "id": "b", "x": 430, "text": "Database", "background_color": "#ffec99" },
        { "id": "t", "text": "Changed" },
    ] }));
    assert!((shape::scene_bounds(a.get("ab")).x2 - end - 50.0).abs() < 2.0);
    let label = a.get("b").bound_text_id().unwrap().to_string();
    assert_eq!(a.get(&label).source_text(), "Database");
    assert_eq!(a.get("t").source_text(), "Changed");

    a.fails("update_elements", json!({ "elements": [{ "id": "a", "x": 5 }, { "id": "nope", "x": 5 }] }), "no element \"nope\"");
    a.fails("add_elements", json!({ "elements": [{ "type": "rectangle", "id": "a", "x": 0, "y": 0 }] }), "already");
    a.fails("add_elements", json!({ "elements": [{ "type": "arrow", "from": "a", "to": "l" }] }), "can't attach");
    a.fails("add_elements", json!({ "elements": [{ "type": "circle", "x": 0, "y": 0 }] }), "isn't a type");
    a.fails("add_elements", json!({ "elements": [{ "type": "rectangle", "x": 1e300, "y": 0 }] }), "number");
    a.fails("delete_elements", json!({ "ids": ["a", "nope"] }), "no element");

    a.ok("delete_elements", json!({ "ids": ["b"] }));
    assert!(a.app.ed.get("b").is_none() && a.app.ed.get(&label).is_none());
    assert!(a.get("ab").end_binding.is_none());
    a.ok("undo", json!({}));
    assert!(a.app.ed.get("b").is_some());
    // not what the user did
    a.fails("undo", json!({}), "nothing of yours");
    a.app.ed.edit("a", |e| e.locked = true);
    a.fails("update_elements", json!({ "elements": [{ "id": "a", "x": 5 }] }), "locked");
    a.fails("delete_elements", json!({ "ids": ["a"] }), "locked");
}

#[test]
fn files() {
    let dir = std::env::temp_dir().join(format!("excalidraw-rs-agent-{}", new_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a.excalidraw");
    let mut a = Agent::new();
    a.ok("add_elements", json!({ "elements": [{ "type": "rectangle", "id": "r", "x": 0, "y": 0 }] }));
    a.fails("save_drawing", json!({}), "path is needed");
    a.fails("save_drawing", json!({ "path": "a.excalidraw" }), "full path");
    a.fails("save_drawing", json!({ "path": dir.join("a.exe") }), "Only .excalidraw");
    if cfg!(windows) {
        a.fails("open_drawing", json!({ "path": r"\\somewhere\share\a.excalidraw" }), "this computer");
    }
    std::fs::write(&file, "something else").unwrap();
    let broken = dir.join("broken.excalidraw");
    std::fs::write(&broken, "something else").unwrap();
    a.fails("save_drawing", json!({ "path": file }), "exists already");
    a.ok("save_drawing", json!({ "path": file, "overwrite": true }));
    // the user's drawings stay open
    a.ok("new_drawing", json!({}));
    assert!(a.app.ed.elements().is_empty());
    assert_eq!(a.ok("get_drawing", json!({}))["other_tabs"][0]["document"], "a");
    let v = a.ok("open_drawing", json!({ "path": file }));
    assert_eq!(v["elements"][0]["id"], "r");
    assert_eq!(a.app.tab_count(), 2);
    a.fails("open_drawing", json!({ "path": broken }), "Couldn't open");
    assert_eq!(a.app.tab_count(), 2);
    // to its own file without asking
    a.ok("update_elements", json!({ "elements": [{ "id": "r", "x": 9 }] }));
    a.ok("save_drawing", json!({}));
    assert!(!a.app.ed.is_dirty());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn images() {
    let dir = std::env::temp_dir().join(format!("excalidraw-rs-images-{}", new_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let [png, svg, broken, text, drawing] = ["a.png", "b.SVG", "broken.png", "a.txt", "a.excalidraw"].map(|n| dir.join(n));
    image::RgbaImage::from_pixel(1000, 500, image::Rgba([224, 49, 49, 255])).save(&png).unwrap();
    std::fs::write(&svg, r#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="40"><rect width="80" height="40" fill="blue"/></svg>"#).unwrap();
    std::fs::write(&broken, "something else").unwrap();
    std::fs::write(&text, "something else").unwrap();

    let mut a = Agent::new();
    a.ok("add_elements", json!({ "elements": [
        { "type": "arrow", "id": "to", "from": "box", "to": "large" },
        { "type": "rectangle", "id": "box", "x": -300, "y": 100, "text": "Photo" },
        { "type": "image", "id": "large", "x": 0, "y": 0, "path": png },
        { "type": "image", "id": "wide", "x": 0, "y": 300, "width": 200, "path": png, "angle": 90, "opacity": 50 },
        { "type": "image", "id": "high", "x": 300, "y": 300, "height": 200, "path": png, "rounded": true },
        { "type": "image", "id": "both", "x": 800, "y": 300, "width": 70, "height": 70, "path": png },
        { "type": "image", "id": "small", "x": 0, "y": 600, "path": svg },
    ] }));
    let size = |a: &Agent, id: &str| (a.get(id).width, a.get(id).height);
    assert_eq!(size(&a, "large"), (500.0, 250.0), "not larger than fits");
    assert_eq!(size(&a, "wide"), (200.0, 100.0));
    assert_eq!(size(&a, "high"), (400.0, 200.0));
    assert_eq!(size(&a, "both"), (70.0, 70.0));
    assert_eq!(size(&a, "small"), (80.0, 40.0), "a vector image has its own size");
    assert_eq!((a.get("large").x, a.get("large").y), (0.0, 0.0));
    assert_eq!((a.get("wide").opacity, a.get("wide").angle.to_degrees().round()), (50.0, 90.0));
    assert!(a.get("high").roundness.is_some() && a.get("large").roundness.is_none());
    assert_eq!(a.get("to").end_binding.as_ref().unwrap().element_id, "large");
    let seen = a.ok("get_drawing", json!({ "ids": ["large"] }));
    assert_eq!(seen["elements"][0]["type"], "image");

    // it's really in the picture
    let v = a.ok("view_drawing", json!({ "ids": ["large"] }));
    let seen = base64::engine::general_purpose::STANDARD.decode(v["image"].as_str().unwrap()).unwrap();
    let seen = image::load_from_memory(&seen).unwrap().into_rgba8();
    assert_eq!(seen.get_pixel(seen.width() / 2, seen.height() / 2).0, [224, 49, 49, 255]);
    a.picture("images");

    // and in the file
    a.ok("save_drawing", json!({ "path": drawing }));
    let saved = Scene::parse(&std::fs::read_to_string(&drawing).unwrap()).unwrap();
    assert_eq!(saved.files.len(), 5);
    assert_eq!(saved.files[a.get("large").file_id.as_ref().unwrap()].bytes().unwrap(), std::fs::read(&png).unwrap());

    let files = a.app.ed.scene.files.len();
    let one = |more: Value| {
        let mut v = json!({ "type": "image", "x": 0, "y": 0 });
        v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        json!({ "elements": [v] })
    };
    a.fails("add_elements", one(json!({})), "needs a path or an svg");
    a.fails("add_elements", one(json!({ "path": "a.png" })), "full path");
    a.fails("add_elements", one(json!({ "path": dir.join("nope.png") })), "no file");
    a.fails("add_elements", one(json!({ "path": text })), "Only PNG");
    a.fails("add_elements", one(json!({ "path": broken })), "isn't an image");
    a.fails("add_elements", one(json!({ "path": png, "text": "Label" })), "can't have a text");
    a.fails("add_elements", one(json!({ "path": png, "type": "rectangle" })), "Only images");
    if cfg!(windows) {
        a.fails("add_elements", one(json!({ "path": r"\\somewhere\share\a.png" })), "this computer");
    }
    // all or nothing, also for what's in the files
    a.fails("add_elements", json!({ "elements": [{ "type": "image", "x": 0, "y": 0, "path": png }, { "type": "text", "x": 0, "y": 0 }] }), "needs a text");
    assert_eq!(a.app.ed.scene.files.len(), files);

    a.ok("undo", json!({}));
    assert!(a.app.ed.elements().is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn pictures_as_code() {
    let mut a = Agent::new();
    let svg = |size: &str, inside: &str| format!(r#"<svg xmlns="http://www.w3.org/2000/svg" {size}>{inside}</svg>"#);
    let blue = svg(r#"width="80" height="40""#, r##"<rect width="80" height="40" fill="#0000ff"/>"##);
    a.ok("add_elements", json!({ "elements": [
        { "type": "image", "id": "logo", "x": 0, "y": 0, "width": 160, "svg": format!("\n  {blue}\n") },
        { "type": "rectangle", "id": "box", "x": -300, "y": 0, "text": "Shop" },
        { "type": "arrow", "id": "to", "from": "box", "to": "logo" },
        { "type": "image", "id": "own", "x": 0, "y": 200, "svg": blue },
    ] }));
    assert_eq!((a.get("logo").width, a.get("logo").height), (160.0, 80.0));
    assert_eq!((a.get("own").width, a.get("own").height), (80.0, 40.0));
    assert_eq!(a.get("to").end_binding.as_ref().unwrap().element_id, "logo");
    // it's kept in the drawing as it was sent
    let file = &a.app.ed.scene.files[a.get("logo").file_id.as_ref().unwrap()];
    assert_eq!((file.mime_type.as_str(), file.bytes().unwrap()), ("image/svg+xml", blue.clone().into_bytes()));
    let colour = |a: &mut Agent, id: &str| {
        let v = a.ok("view_drawing", json!({ "ids": [id] }));
        let seen = base64::engine::general_purpose::STANDARD.decode(v["image"].as_str().unwrap()).unwrap();
        let seen = image::load_from_memory(&seen).unwrap().into_rgba8();
        seen.get_pixel(seen.width() / 2, seen.height() / 2).0
    };
    assert_eq!(colour(&mut a, "logo"), [0, 0, 255, 255]);

    let (files, elements) = (a.app.ed.scene.files.len(), a.app.ed.elements().len());
    let one = |svg: &str| json!({ "elements": [{ "type": "image", "x": 0, "y": 0, "svg": svg }] });
    a.fails("add_elements", one("a logo"), "can't be read");
    a.fails("add_elements", one(""), "can't be read");
    a.fails("add_elements", one("<svg width='9' height='9'></svg>"), "xmlns");
    a.fails("add_elements", one(&blue.replace("/>", ">")), "can't be read");
    a.fails("add_elements", one(&svg("width='9' height='9'", &" ".repeat(1 << 20))), "larger than 1 MB");
    a.fails("add_elements", json!({ "elements": [{ "type": "image", "x": 0, "y": 0, "svg": blue, "path": "a.png" }] }), "not both");
    a.fails("add_elements", json!({ "elements": [{ "type": "rectangle", "x": 0, "y": 0, "svg": blue }] }), "Only images");
    assert_eq!((a.app.ed.scene.files.len(), a.app.ed.elements().len()), (files, elements));

    // other files aren't loaded, and scripts are left out
    let dir = std::env::temp_dir().join(format!("excalidraw-rs-svg-{}", new_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let secret = dir.join("secret.png");
    image::RgbaImage::from_pixel(80, 40, image::Rgba([224, 49, 49, 255])).save(&secret).unwrap();
    for (i, href) in [secret.display().to_string(), format!("file:///{}", secret.display())].iter().enumerate() {
        let id = format!("outside{i}");
        let inside = format!(
            r##"<rect width="80" height="40" fill="#0000ff"/><script>alert(1)</script><image href="{href}" width="80" height="40"/>"##
        );
        let svg = svg(r#"width="80" height="40""#, &inside);
        a.ok("add_elements", json!({ "elements": [{ "type": "image", "id": id, "x": 0, "y": 400, "svg": svg }] }));
        assert_eq!(colour(&mut a, &id), [0, 0, 255, 255]);
    }
    std::fs::remove_dir_all(&dir).unwrap();

    // one that says it's enormous takes no more memory than others
    let huge = svg(r#"width="4000000" height="2000000""#, r##"<rect width="4000000" height="2000000" fill="#0000ff"/>"##);
    a.ok("add_elements", json!({ "elements": [{ "type": "image", "id": "huge", "x": 0, "y": 600, "svg": huge }] }));
    assert_eq!((a.get("huge").width, a.get("huge").height), (500.0, 250.0));
    let id = a.get("huge").file_id.clone().unwrap();
    assert_eq!(a.app.canvas.images.get(&id, &a.app.ed.scene.files).unwrap().width(), 2048);

    a.ok("undo", json!({}));
    assert!(a.app.ed.get("huge").is_none());
}

#[test]
fn protocol() {
    let mut a = Agent::new();
    let mut s = Server::new(|tool, args, client| {
        assert_eq!(client, "Claude");
        a.ask(tool, args.clone())
    });
    let mut say = |v: Value| s.handle(&v.to_string());
    let hello = json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "claude-ai", "version": "1" } } });
    let v = say(hello).unwrap();
    assert_eq!((&v["id"], &v["result"]["protocolVersion"]), (&json!(0), &json!("2025-06-18")));
    assert!(say(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    let v = say(json!({ "jsonrpc": "2.0", "id": "x", "method": "tools/list" })).unwrap();
    let tools = v["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().all(|t| t["inputSchema"]["type"] == "object"));
    assert!(tools.iter().any(|t| t["name"] == "export_drawing"));
    let mut call = |name: &str, args: Value| {
        say(json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": name, "arguments": args } })).unwrap()
    };
    assert!(call("create_diagram", login())["result"]["isError"].is_null());
    let v = call("view_drawing", json!({}));
    assert_eq!(v["result"]["content"][0]["mimeType"], "image/png");
    assert_eq!(call("delete_elements", json!({ "ids": ["nope"] }))["result"]["isError"], true);
    assert_eq!(call("format_disk", json!({}))["error"]["code"], -32602);
    assert_eq!(say(json!({ "jsonrpc": "2.0", "id": 6, "method": "resources/list" })).unwrap()["error"]["code"], -32601);
    assert_eq!(s.handle("{").unwrap()["error"]["code"], -32700);
}

#[test]
fn connection() {
    let dir = std::env::temp_dir().join(format!("excalidraw-rs-link-{}", new_id()));
    let ctx = egui::Context::default();
    let mut app = App::new(&ctx, Some(dir.clone()), None);
    let ask = |tool: &'static str, args: Value| {
        let dir = dir.clone();
        std::thread::spawn(move || link::ask(&dir, tool, &args, "Claude"))
    };
    let asked = ask("add_elements", json!({ "elements": [{ "type": "ellipse", "id": "e", "x": 0, "y": 0 }] }));
    while !asked.is_finished() {
        app.serve_agents(&ctx);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(asked.join().unwrap().unwrap().unwrap()["ids"][0], "e");
    assert!(app.toast.as_ref().unwrap().0.starts_with("Claude changed the drawing"));

    // not in the middle of a presentation, though it may look
    app.ed.add(Element { width: 300.0, height: 200.0, ..Element::new(Kind::Frame) });
    app.ed.commit();
    app.present();
    let before = app.ed.elements().to_vec();
    for (tool, args, works) in [("delete_elements", json!({ "ids": ["e"] }), false), ("get_drawing", json!({}), true)] {
        let asked = ask(tool, args);
        while !asked.is_finished() {
            app.serve_agents(&ctx);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(asked.join().unwrap().unwrap().is_ok(), works, "{tool}");
    }
    assert!(app.presented().is_some() && app.ed.elements() == before);
    app.stop_presenting();

    // without the key there's no answer
    use std::io::{Read, Write};
    let notice = std::fs::read_dir(dir.join("windows")).unwrap().next().unwrap().unwrap().path();
    let notice: Value = serde_json::from_str(&std::fs::read_to_string(notice).unwrap()).unwrap();
    let mut s = std::net::TcpStream::connect(("127.0.0.1", notice["port"].as_u64().unwrap() as u16)).unwrap();
    s.write_all(b"{\"key\":\"guess\",\"tool\":\"get_drawing\"}\n").unwrap();
    let mut got = String::new();
    let _ = s.read_to_string(&mut got);
    assert_eq!(got, "");

    // turned off, nobody gets in
    app.allow_agents(&ctx, false);
    assert!(ask("get_drawing", json!({})).join().unwrap().is_none());
    drop(app);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// While no drawing is open, looking leaves the page there, and drawing starts one.
#[test]
fn drawing_from_the_home_page() {
    let mut a = Agent::new();
    assert!(a.app.at_home());
    let v = a.ok("get_drawing", json!({}));
    assert!(v["note"].as_str().unwrap().starts_with("No drawing is open") && v["other_tabs"].is_null());
    a.fails("add_elements", json!({ "elements": [{ "type": "ellipse", "x": "far" }] }), "x");
    a.fails("delete_elements", json!({ "ids": ["nope"] }), "nope");
    assert!(a.app.at_home());
    a.ok("add_elements", json!({ "elements": [{ "type": "ellipse", "id": "e", "x": 0, "y": 0 }] }));
    assert!(!a.app.at_home() && a.app.tab_count() == 1);
    assert!(a.ok("get_drawing", json!({}))["note"].is_null());
    a.ok("undo", json!({}));
    assert!(!a.app.at_home());

    let mut a = Agent::new();
    a.ok("new_drawing", json!({}));
    assert!(!a.app.at_home() && a.app.tab_count() == 1);
}

#[test]
fn exporting() {
    let dir = std::env::temp_dir().join(format!("excalidraw-rs-export-{}", new_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pdf = dir.join("slides.pdf");
    let pdf_upper = dir.join("ONE.PDF");
    let svg = dir.join("diagram.svg");
    let png = dir.join("diagram.png");
    let folder = dir.join("dir.pdf");
    std::fs::create_dir_all(&folder).unwrap();

    let mut a = Agent::new();
    a.fails("export_drawing", json!({ "path": pdf }), "empty");

    a.ok("add_elements", json!({ "elements": [
        { "type": "frame", "id": "f1", "x": 0, "y": 0, "width": 300, "height": 200, "text": "První" },
        { "type": "rectangle", "id": "a", "x": 40, "y": 40, "text": "Příliš žluťoučký kůň" },
        { "type": "frame", "id": "f2", "x": 400, "y": 0, "width": 300, "height": 200, "text": "Druhý" },
        { "type": "ellipse", "id": "b", "x": 440, "y": 40, "text": "Výstup" },
    ] }));

    // Multi-page PDF by default when frames exist
    let v = a.ok("export_drawing", json!({ "path": pdf }));
    assert_eq!((&v["format"], &v["pages"]), (&json!("pdf"), &json!(2)));
    let bytes = std::fs::read(&pdf).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    assert!(String::from_utf8_lossy(&bytes).contains("/Count 2"));

    // Overwrite protection
    a.fails("export_drawing", json!({ "path": pdf }), "exists already");

    // Single-page A4 PDF overwriting existing file
    let v = a.ok("export_drawing", json!({
        "path": pdf,
        "overwrite": true,
        "each_frame": false,
        "paper": "a4",
        "background": false,
        "dark": true,
        "padding": 20,
    }));
    assert_eq!(v["pages"], json!(1));
    let bytes = std::fs::read(&pdf).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("/Count 1") && text.contains("595.27559"));

    // Subset export & uppercase extension
    let v = a.ok("export_drawing", json!({ "path": pdf_upper, "ids": ["a"] }));
    assert_eq!((&v["format"], &v["pages"]), (&json!("pdf"), &json!(1)));
    assert!(std::fs::read(&pdf_upper).unwrap().starts_with(b"%PDF-"));

    // SVG export with embedded drawing data
    let v = a.ok("export_drawing", json!({ "path": svg, "embed_scene": true }));
    assert_eq!(v["format"], json!("svg"));
    assert!(v["pages"].is_null());
    let svg_bytes = std::fs::read(&svg).unwrap();
    let svg_text = std::str::from_utf8(&svg_bytes).unwrap();
    assert!(svg_text.starts_with("<svg ") && svg_text.trim_end().ends_with("</svg>"));
    let embedded = excalidraw_rs::embed::drawing(&svg_bytes).unwrap();
    assert!(Scene::parse(&embedded).is_ok());

    // PNG export with scale and embedded drawing data
    let v = a.ok("export_drawing", json!({ "path": png, "scale": 1, "embed_scene": true }));
    assert_eq!(v["format"], json!("png"));
    let png_bytes = std::fs::read(&png).unwrap();
    let img = image::load_from_memory(&png_bytes).unwrap();
    assert!(img.width() > 0 && img.height() > 0);
    let embedded = excalidraw_rs::embed::drawing(&png_bytes).unwrap();
    assert!(Scene::parse(&embedded).is_ok());

    // Validation errors
    a.fails("export_drawing", json!({}), "path is missing");
    a.fails("export_drawing", json!({ "path": "relative.pdf" }), "full path");
    a.fails("export_drawing", json!({ "path": dir.join("bad.docx") }), "Only .pdf, .svg and .png");
    a.fails("export_drawing", json!({ "path": folder }), "folder");
    a.fails("export_drawing", json!({ "path": pdf, "overwrite": true, "embed_scene": true }), "PDF files can't include drawing data");
    a.fails("export_drawing", json!({ "path": pdf, "overwrite": true, "paper": "b5" }), "paper can't be");
    a.fails("export_drawing", json!({ "path": pdf, "overwrite": true, "padding": -1 }), "padding");
    a.fails("export_drawing", json!({ "path": png, "overwrite": true, "scale": 0 }), "scale");
    a.fails("export_drawing", json!({ "path": pdf, "overwrite": "yes" }), "true or false");
    a.fails("export_drawing", json!({ "path": pdf, "overwrite": true, "ids": ["nope"] }), "no element");
    if cfg!(windows) {
        a.fails("export_drawing", json!({ "path": r"\\somewhere\share\a.pdf" }), "this computer");
    }

    std::fs::remove_dir_all(&dir).unwrap();
}
