//! Drives the real application with mouse and keyboard events, without a window.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2, vec2};
use egui_kittest::{Harness, kittest::{NodeT, Queryable}};
use excalidraw_rs::app::{App, Dialog, Next, Tool};
use excalidraw_rs::color;
use excalidraw_rs::connect::{Client, Connections, Status};
use excalidraw_rs::editor::{ArrowType, global_points};
use excalidraw_rs::geom::*;
use excalidraw_rs::model::*;
use excalidraw_rs::shape;
use std::path::PathBuf;

type H = Harness<'static, App>;

fn start_with(dir: Option<PathBuf>, open: Option<PathBuf>) -> H {
    let mut h = start_at_home(dir, open);
    if h.state().at_home() {
        h.state_mut().new_tab();
        h.run_steps(3);
    }
    h
}

fn start_at_home(dir: Option<PathBuf>, open: Option<PathBuf>) -> H {
    let mut h = Harness::builder()
        .with_size(vec2(1440.0, 800.0))
        .with_max_steps(30)
        .with_step_dt(1.0 / 60.0)
        .wgpu()
        .build_eframe(|cc| {
            let mut app = App::new(&cc.egui_ctx, dir, open);
            app.file_dialogs = false;
            app.own_title_bar = true;
            app
        });
    h.run_steps(3);
    h
}

fn leave(h: &mut H) {
    #[cfg(windows)]
    eframe::App::on_exit(h.state_mut());
    #[cfg(not(windows))]
    eframe::App::on_exit(h.state_mut(), None);
}

fn start() -> H {
    start_with(None, None)
}

fn button(h: &mut H, pos: Pos2, button: PointerButton, pressed: bool, modifiers: Modifiers) {
    h.event(Event::ModifiersChanged(modifiers));
    h.event(Event::PointerButton { pos, button, pressed, modifiers });
    h.step();
    h.event(Event::ModifiersChanged(Modifiers::NONE));
}

fn click(h: &mut H, p: Pos2) {
    h.event(Event::PointerMoved(p));
    h.step();
    button(h, p, PointerButton::Primary, true, Modifiers::NONE);
    button(h, p, PointerButton::Primary, false, Modifiers::NONE);
}

fn drag_with(h: &mut H, path: &[Pos2], m: Modifiers) {
    h.event(Event::PointerMoved(path[0]));
    h.step();
    button(h, path[0], PointerButton::Primary, true, m);
    for w in path.windows(2) {
        for i in 1..=4 {
            h.event(Event::ModifiersChanged(m));
            h.event(Event::PointerMoved(w[0] + (w[1] - w[0]) * (i as f32 / 4.0)));
            h.step();
        }
    }
    button(h, path[path.len() - 1], PointerButton::Primary, false, m);
    h.step();
}

fn drag(h: &mut H, a: Pos2, b: Pos2) {
    drag_with(h, &[a, b], Modifiers::NONE);
}

fn key(h: &mut H, key: Key, m: Modifiers) {
    h.key_press_modifiers(m, key);
    h.run_steps(2);
}

fn press(h: &mut H, k: Key) {
    key(h, k, Modifiers::NONE);
}

fn write(h: &mut H, s: &str) {
    h.event(Event::Text(s.into()));
    h.run_steps(2);
}

/// Lets double-click detection forget about earlier clicks.
fn pause(h: &mut H) {
    h.run_steps(30);
}

fn els(h: &H) -> Vec<std::sync::Arc<Element>> {
    h.state().ed.elements().to_vec()
}

fn shot(h: &mut H, name: &str) -> image::RgbaImage {
    h.run_steps(3);
    // Windows' software renderer, which draws these, crashes when used from several threads
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let img = {
        let _lock = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        h.render().expect("renders")
    };
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    img.save(dir.join(format!("ui-{name}.png"))).unwrap();
    img
}

const CTRL: Modifiers = Modifiers::COMMAND;

#[test]
fn draw_select_move_undo() {
    let mut h = start();
    shot(&mut h, "empty");
    press(&mut h, Key::R);
    assert_eq!(h.state().tool, Tool::Rectangle);
    drag(&mut h, pos2(400.0, 200.0), pos2(600.0, 320.0));
    assert_eq!(h.state().tool, Tool::Select);
    let e = els(&h)[0].clone();
    assert_eq!((e.kind.clone(), e.x, e.y, e.width, e.height), (Kind::Rectangle, 400.0, 200.0, 200.0, 120.0));
    assert!(h.state().ed.selected.contains(&e.id));
    shot(&mut h, "rectangle");

    // by its edge, as it's hollow and not selected any more
    click(&mut h, pos2(900.0, 600.0));
    assert!(h.state().ed.selected.is_empty());
    pause(&mut h);
    drag(&mut h, pos2(480.0, 200.0), pos2(530.0, 260.0));
    assert_eq!((els(&h)[0].x, els(&h)[0].y), (450.0, 260.0));
    // by a handle: 6 pixels off the corner
    drag(&mut h, pos2(656.0, 386.0), pos2(706.0, 406.0));
    assert_eq!((els(&h)[0].width, els(&h)[0].height), (250.0, 140.0));

    key(&mut h, Key::Z, CTRL);
    assert_eq!(els(&h)[0].width, 200.0);
    key(&mut h, Key::Z, CTRL);
    assert_eq!(els(&h)[0].x, 400.0);
    key(&mut h, Key::Z, CTRL);
    assert!(els(&h).is_empty(), "each gesture is one step");
    key(&mut h, Key::Z, CTRL | Modifiers::SHIFT);
    assert_eq!(els(&h).len(), 1);
}

#[test]
fn escape_cancels_a_drag() {
    let mut h = start();
    press(&mut h, Key::R);
    drag(&mut h, pos2(400.0, 200.0), pos2(600.0, 320.0));
    pause(&mut h);
    button(&mut h, pos2(480.0, 200.0), PointerButton::Primary, true, Modifiers::NONE);
    h.event(Event::PointerMoved(pos2(500.0, 300.0)));
    h.run_steps(2);
    assert_eq!(els(&h)[0].x, 420.0);
    press(&mut h, Key::Escape);
    assert_eq!(els(&h)[0].x, 400.0);
    button(&mut h, pos2(500.0, 300.0), PointerButton::Primary, false, Modifiers::NONE);
    assert_eq!(els(&h)[0].x, 400.0);
}

#[test]
fn arrows_attach_and_labels_are_typed() {
    let mut h = start();
    press(&mut h, Key::R);
    drag(&mut h, pos2(350.0, 300.0), pos2(500.0, 400.0));
    press(&mut h, Key::O);
    drag(&mut h, pos2(800.0, 280.0), pos2(1000.0, 420.0));
    press(&mut h, Key::A);
    drag(&mut h, pos2(505.0, 350.0), pos2(796.0, 350.0));
    let arrow = els(&h)[2].clone();
    assert!(arrow.start_binding.is_some() && arrow.end_binding.is_some());

    pause(&mut h);
    let mid = pos2(425.0, 350.0);
    click(&mut h, mid);
    click(&mut h, mid);
    assert!(h.state().canvas.editing.is_some(), "double click edits the label");
    write(&mut h, "Hello");
    press(&mut h, Key::Enter);
    write(&mut h, "world");
    shot(&mut h, "typing");
    press(&mut h, Key::Escape);
    let label = els(&h).into_iter().find(|e| e.is_text()).unwrap();
    assert_eq!(label.source_text(), "Hello\nworld");
    assert_eq!(label.container_id.as_deref(), Some(els(&h)[0].id.as_str()));
    let c = shape::center(&label);
    assert!(dist(c, [425.0, 350.0]) < 1.0, "{c:?}");

    // Enter on a selected arrow labels it too
    pause(&mut h);
    click(&mut h, pos2(600.0, 350.0));
    press(&mut h, Key::Enter);
    write(&mut h, "calls");
    key(&mut h, Key::Enter, CTRL);
    assert_eq!(els(&h).iter().filter(|e| e.is_text()).count(), 2);

    // moving the ellipse takes the arrow's end along
    pause(&mut h);
    drag(&mut h, pos2(1000.0, 350.0), pos2(1000.0, 550.0));
    let arrow = els(&h).into_iter().find(|e| e.kind == Kind::Arrow).unwrap();
    let end = global_points(&arrow)[1];
    assert!(end[1] > 450.0, "{end:?}");
    shot(&mut h, "diagram");
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(dir.join("diagram.excalidraw"), h.state().ed.scene.to_file()).unwrap();
    key(&mut h, Key::Z, CTRL);
    let arrow = els(&h).into_iter().find(|e| e.kind == Kind::Arrow).unwrap();
    assert!((global_points(&arrow)[1][1] - 350.0).abs() < 1.0);
}

#[test]
fn shapes_an_arrow_attaches_to_are_highlighted() {
    let mut h = start();
    press(&mut h, Key::O);
    drag(&mut h, pos2(350.0, 250.0), pos2(550.0, 400.0));
    press(&mut h, Key::D);
    drag(&mut h, pos2(850.0, 250.0), pos2(1050.0, 400.0));
    let (a, b) = (els(&h)[0].id.clone(), els(&h)[1].id.clone());
    let lit = |h: &H| h.state().highlighted(&h.ctx).into_iter().collect::<Vec<_>>();
    let one = |a: &String| vec![a.clone()];
    let both = |a: &String, b: &String| {
        let mut v = vec![a.clone(), b.clone()];
        v.sort();
        v
    };
    let hover = |h: &mut H, x: f32, y: f32| {
        h.event(Event::PointerMoved(pos2(x, y)));
        h.run_steps(2);
    };
    hover(&mut h, 560.0, 325.0);
    assert!(lit(&h).is_empty(), "only with the arrow tool");

    // before starting, near the shape and inside it, but not with Ctrl or a panel in between
    press(&mut h, Key::A);
    assert_eq!(lit(&h), one(&a));
    let img = shot(&mut h, "attach-hover");
    let blue = |img: &image::RgbaImage| img.pixels().filter(|p| p.0 == [106, 189, 252, 255]).count();
    assert!(blue(&img) > 300, "{}", blue(&img));
    hover(&mut h, 450.0, 325.0);
    assert_eq!(lit(&h), one(&a));
    h.event(Event::ModifiersChanged(CTRL));
    h.step();
    assert!(lit(&h).is_empty());
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    hover(&mut h, 700.0, 600.0);
    assert!(lit(&h).is_empty());
    hover(&mut h, 600.0, 30.0);
    assert!(lit(&h).is_empty());

    // while drawing: the shape it starts from, then the one it gets to as well
    hover(&mut h, 555.0, 325.0);
    button(&mut h, pos2(555.0, 325.0), PointerButton::Primary, true, Modifiers::NONE);
    assert_eq!(lit(&h), one(&a));
    hover(&mut h, 700.0, 350.0);
    assert_eq!(lit(&h), one(&a));
    hover(&mut h, 845.0, 325.0);
    assert_eq!(lit(&h), both(&a, &b));
    shot(&mut h, "attach-both");
    button(&mut h, pos2(845.0, 325.0), PointerButton::Primary, false, Modifiers::NONE);
    h.step();
    assert!(lit(&h).is_empty(), "gone once it's drawn");
    let arrow = els(&h)[2].clone();
    assert_eq!(arrow.start_binding.as_ref().unwrap().element_id, a);
    assert_eq!(arrow.end_binding.as_ref().unwrap().element_id, b);

    // moving an end of a finished arrow
    pause(&mut h);
    let end = global_points(&arrow)[1];
    let end = pos2(end[0] as f32, end[1] as f32);
    hover(&mut h, end.x, end.y);
    button(&mut h, end, PointerButton::Primary, true, Modifiers::NONE);
    hover(&mut h, 700.0, 600.0);
    assert!(lit(&h).is_empty());
    hover(&mut h, 850.0, 320.0);
    assert_eq!(lit(&h), one(&b));
    button(&mut h, pos2(850.0, 320.0), PointerButton::Primary, false, Modifiers::NONE);

    // point by point
    press(&mut h, Key::A);
    pause(&mut h);
    click(&mut h, pos2(560.0, 325.0));
    assert_eq!(lit(&h), one(&a));
    hover(&mut h, 700.0, 500.0);
    assert_eq!(lit(&h), one(&a));
    click(&mut h, pos2(700.0, 500.0));
    hover(&mut h, 950.0, 405.0);
    assert_eq!(lit(&h), both(&a, &b));
}

#[test]
fn the_shape_a_text_goes_in_is_highlighted() {
    let mut h = start();
    press(&mut h, Key::R);
    drag(&mut h, pos2(400.0, 250.0), pos2(700.0, 430.0));
    let shape = els(&h)[0].id.clone();
    let lit = |h: &H| h.state().highlighted(&h.ctx).into_iter().collect::<Vec<_>>();
    let hover = |h: &mut H, x: f32, y: f32| {
        h.event(Event::PointerMoved(pos2(x, y)));
        h.run_steps(2);
    };
    hover(&mut h, 550.0, 340.0);
    assert!(lit(&h).is_empty(), "only with the text tool");
    press(&mut h, Key::T);
    assert_eq!(lit(&h), vec![shape.clone()]);
    shot(&mut h, "text-hover");

    // wherever the mouse is, a click does what the highlight says
    for (x, y) in [(550.0, 340.0), (530.0, 325.0), (510.0, 320.0), (420.0, 270.0), (405.0, 340.0), (800.0, 340.0)] {
        for m in [Modifiers::NONE, CTRL] {
            if h.state().tool != Tool::Text {
                press(&mut h, Key::T);
            }
            pause(&mut h);
            hover(&mut h, x, y);
            h.event(Event::ModifiersChanged(m));
            h.step();
            let inside = lit(&h) == [shape.as_str()];
            assert_eq!(inside, m == Modifiers::NONE && x > 520.0 && x < 600.0, "{x} {y} {m:?}");
            button(&mut h, pos2(x, y), PointerButton::Primary, true, m);
            button(&mut h, pos2(x, y), PointerButton::Primary, false, m);
            let id = h.state().canvas.editing.as_ref().unwrap().id.clone();
            let container = h.state().ed.get(&id).unwrap().container_id.clone();
            assert_eq!(container.is_some(), inside, "{x} {y} {m:?}");
            assert!(lit(&h).is_empty(), "not while typing");
            press(&mut h, Key::Escape);
            assert_eq!(els(&h).len(), 1, "nothing was typed");
        }
    }

    // a text there is already gets a box
    press(&mut h, Key::T);
    pause(&mut h);
    click(&mut h, pos2(800.0, 340.0));
    write(&mut h, "some text");
    press(&mut h, Key::Escape);
    let text = els(&h)[1].clone();
    press(&mut h, Key::T);
    let c = shape::center(&text);
    hover(&mut h, c[0] as f32, c[1] as f32);
    assert_eq!(lit(&h), vec![text.id.clone()]);
    shot(&mut h, "text-edit");
}

/// The text cursor's place on screen.
fn cursor(h: &mut H) -> Pos2 {
    h.step();
    h.output().platform_output.ime.expect("text is being edited").cursor_rect.center()
}

#[test]
fn spaces_show_as_soon_as_they_are_typed() {
    for align in ["left", "center", "right"] {
        for label in [false, true] {
            let mut h = start();
            h.state_mut().ed.style.align = align.into();
            if label {
                press(&mut h, Key::R);
                drag(&mut h, pos2(400.0, 300.0), pos2(700.0, 400.0));
                press(&mut h, Key::Enter);
                let id = h.state().canvas.editing.as_ref().unwrap().id.clone();
                h.state_mut().ed.edit(&id, |e| e.text_align = Some(align.into()));
            } else {
                press(&mut h, Key::T);
                click(&mut h, pos2(500.0, 300.0));
            }
            write(&mut h, "ab");
            let text = |h: &H| h.state().canvas.editing.as_ref().unwrap().text.clone();
            // where the text starts: it moves as well unless it's aligned left
            let start = |h: &mut H| {
                press(h, Key::Home);
                let x = cursor(h).x;
                press(h, Key::End);
                x
            };
            let mut width = cursor(&mut h).x - start(&mut h);
            for (typed, i) in ["ab ", "ab  "].iter().zip(1..) {
                write(&mut h, " ");
                assert_eq!(text(&h), *typed);
                let now = cursor(&mut h).x - start(&mut h);
                assert!(now > width + 3.0, "{align}, label {label}, space {i}: {width} to {now}");
                width = now;
            }
            write(&mut h, "c");
            assert_eq!(text(&h), "ab  c");
            press(&mut h, Key::Escape);
            assert_eq!(els(&h).last().unwrap().source_text(), "ab  c");
        }
    }
}

#[test]
fn lines_by_clicking() {
    let mut h = start();
    press(&mut h, Key::L);
    for p in [pos2(400.0, 300.0), pos2(500.0, 200.0), pos2(600.0, 300.0)] {
        click(&mut h, p);
    }
    assert_eq!(els(&h).len(), 1);
    click(&mut h, pos2(401.0, 301.0));
    h.run_steps(2);
    let e = els(&h)[0].clone();
    assert_eq!(e.points, vec![[0.0, 0.0], [100.0, -100.0], [200.0, 0.0], [0.0, 0.0]], "closed");
    assert_eq!(h.state().tool, Tool::Select);
    // and ended by Escape while open
    press(&mut h, Key::A);
    pause(&mut h);
    click(&mut h, pos2(400.0, 500.0));
    click(&mut h, pos2(500.0, 600.0));
    click(&mut h, pos2(600.0, 500.0));
    h.event(Event::PointerMoved(pos2(700.0, 700.0)));
    h.step();
    press(&mut h, Key::Escape);
    assert_eq!(els(&h)[1].points.len(), 3);
    assert_eq!(h.state().tool, Tool::Select);
    shot(&mut h, "lines");
}

#[test]
fn freehand_eraser_and_marquee() {
    let mut h = start();
    press(&mut h, Key::P);
    drag_with(&mut h, &[pos2(400.0, 300.0), pos2(450.0, 250.0), pos2(500.0, 320.0)], Modifiers::NONE);
    drag_with(&mut h, &[pos2(400.0, 500.0), pos2(450.0, 450.0), pos2(500.0, 520.0)], Modifiers::NONE);
    assert_eq!(els(&h).len(), 2);
    assert_eq!(h.state().tool, Tool::Draw, "stays active");
    press(&mut h, Key::V);
    drag(&mut h, pos2(380.0, 200.0), pos2(550.0, 350.0));
    assert_eq!(h.state().ed.selected.len(), 1);
    press(&mut h, Key::E);
    drag(&mut h, pos2(450.0, 200.0), pos2(450.0, 700.0));
    assert!(els(&h).is_empty());
    key(&mut h, Key::Z, CTRL);
    assert_eq!(els(&h).len(), 2);
}

#[test]
fn copy_paste_duplicate() {
    let mut h = start();
    press(&mut h, Key::D);
    drag(&mut h, pos2(400.0, 200.0), pos2(500.0, 300.0));
    h.event(Event::Copy);
    h.step();
    let copied = h.output().platform_output.commands.iter().find_map(|c| match c {
        egui::OutputCommand::CopyText(s) => Some(s.clone()),
        _ => None,
    });
    let copied = copied.expect("something was copied");
    assert!(copied.contains("excalidraw/clipboard"));
    h.event(Event::PointerMoved(pos2(800.0, 500.0)));
    h.event(Event::Paste(copied));
    h.run_steps(2);
    let c = shape::center(&els(&h)[1]);
    assert!(dist(c, [800.0, 500.0]) < 0.01, "pasted at the mouse: {c:?}");
    h.event(Event::Paste("plain text".into()));
    h.run_steps(2);
    assert_eq!(els(&h)[2].source_text(), "plain text");
    // Alt+drag leaves a copy behind
    pause(&mut h);
    click(&mut h, pos2(425.0, 225.0));
    pause(&mut h);
    drag_with(&mut h, &[pos2(425.0, 225.0), pos2(425.0, 625.0)], Modifiers::ALT);
    assert_eq!(els(&h).len(), 4);
    let mut img = image::RgbaImage::new(40, 20);
    img.pixels_mut().for_each(|p| *p = image::Rgba([200, 30, 30, 255]));
    let img = egui::ColorImage::from_rgba_unmultiplied([40, 20], &img);
    h.event(Event::PasteImage(img.into()));
    h.run_steps(2);
    let e = els(&h)[4].clone();
    assert_eq!((e.kind.clone(), e.width, e.height), (Kind::Image, 40.0, 20.0));
}

#[test]
fn panels_change_properties() {
    let mut h = start();
    h.get_by_label("Rectangle (R)").click();
    h.run_steps(2);
    assert_eq!(h.state().tool, Tool::Rectangle);
    drag(&mut h, pos2(500.0, 200.0), pos2(700.0, 400.0));
    h.run_steps(3);
    h.get_by_label("background #ffc9c9").click();
    h.run_steps(3);
    assert_eq!(els(&h)[0].background_color, "#ffc9c9");
    h.get_by_label("Hachure").click();
    h.run_steps(2);
    h.get_by_label("Dashed").click();
    h.run_steps(2);
    h.get_by_label("Bold").click();
    h.run_steps(2);
    let e = els(&h)[0].clone();
    assert_eq!((e.fill_style.as_str(), e.stroke_style.as_str(), e.stroke_width), ("hachure", "dashed", 4.0));
    let img = shot(&mut h, "properties");
    let red = img.enumerate_pixels().filter(|(x, y, p)| {
        (505..695).contains(x) && (205..395).contains(y) && p.0[0] > 240 && p.0[1] < 215
    });
    assert!(red.count() > 3000, "the fill shows");
    // the next one looks the same
    press(&mut h, Key::O);
    drag(&mut h, pos2(800.0, 200.0), pos2(900.0, 300.0));
    assert_eq!(els(&h)[1].fill_style, "hachure");
    key(&mut h, Key::D, Modifiers::ALT | Modifiers::SHIFT);
    key(&mut h, Key::A, CTRL);
    shot(&mut h, "dark");
    assert!(h.state().prefs.dark);
}

#[test]
fn zooming_keeps_the_point_under_the_mouse() {
    let mut h = start();
    press(&mut h, Key::R);
    drag(&mut h, pos2(400.0, 200.0), pos2(600.0, 320.0));
    let at = pos2(600.0, 320.0);
    h.event(Event::PointerMoved(at));
    let before = h.state().canvas.to_scene(at);
    h.event(Event::Zoom(2.0));
    h.run_steps(3);
    assert!((h.state().canvas.zoom - 2.0).abs() < 1e-6);
    assert!(dist(before, h.state().canvas.to_scene(at)) < 1e-3);
    shot(&mut h, "zoomed");
    // panning and moving use the pictures there are
    let count = h.state().canvas.rasterized;
    button(&mut h, at, PointerButton::Middle, true, Modifiers::NONE);
    h.event(Event::PointerMoved(pos2(650.0, 350.0)));
    h.step();
    button(&mut h, pos2(650.0, 350.0), PointerButton::Middle, false, Modifiers::NONE);
    h.run_steps(3);
    assert!(dist(before, h.state().canvas.to_scene(pos2(650.0, 350.0))) < 1e-3);
    assert_eq!(h.state().canvas.rasterized, count);
    key(&mut h, Key::Num0, CTRL);
    assert_eq!(h.state().canvas.zoom, 1.0);
}

#[test]
fn files_are_saved_opened_and_recovered() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("files-{}", new_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let data = dir.join("data");
    let file = dir.join("a drawing.excalidraw");

    let mut h = start_with(Some(data.clone()), None);
    press(&mut h, Key::O);
    drag(&mut h, pos2(400.0, 200.0), pos2(600.0, 320.0));
    assert!(h.state().ed.is_dirty());
    let ctx = h.ctx.clone();
    assert!(h.state_mut().save_path(&ctx, &file));
    assert!(!h.state().ed.is_dirty());
    // closing with changes asks first
    press(&mut h, Key::Delete);
    key(&mut h, Key::W, CTRL);
    assert!(matches!(h.state().dialog, Some(Dialog::Unsaved(_))));
    shot(&mut h, "unsaved");
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    key(&mut h, Key::W, CTRL);
    h.get_by_label("Save").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none() && h.state().path.is_none() && els(&h).is_empty());
    assert!(Scene::parse(&std::fs::read_to_string(&file).unwrap()).unwrap().elements.is_empty());

    // unsaved work survives a crash: no on_exit is run
    assert!(h.state().at_home());
    key(&mut h, Key::N, CTRL);
    press(&mut h, Key::R);
    drag(&mut h, pos2(400.0, 200.0), pos2(600.0, 320.0));
    h.run_steps(300);
    // a second instance leaves the first one's work alone
    let second = start_with(Some(data.clone()), None);
    assert!(els(&second).is_empty());
    drop(second);
    drop(h);
    // opening a file first doesn't lose it either
    let mut other = start_with(Some(data.clone()), Some(file.clone()));
    assert!(els(&other).is_empty());
    leave(&mut other);
    drop(other);
    let mut third = start_with(Some(data.clone()), None);
    assert_eq!(els(&third).len(), 1);
    assert!(third.state().ed.is_dirty());
    leave(&mut third);
    assert!(std::fs::read_dir(data.join("recovery")).unwrap().flatten().all(|f| {
        f.path().extension().is_some_and(|e| e == "lock")
    }));
    let fourth = start_with(Some(data), Some(dir.join("missing.excalidraw")));
    assert!(fourth.state().toast.as_ref().unwrap().0.contains("Couldn't open"));
    drop(fourth);
    std::fs::remove_dir_all(&dir).unwrap();
}

fn test_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", new_id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Writes a drawing with some shapes to a file.
fn write_drawing(path: &std::path::Path, colors: &[&str]) {
    let mut s = Scene::default();
    for (i, c) in colors.iter().enumerate() {
        let kind = [Kind::Rectangle, Kind::Ellipse, Kind::Diamond][i % 3].clone();
        let (x, background_color) = (i as f64 * 220.0, c.to_string());
        s.elements.push(std::sync::Arc::new(Element { x, width: 180.0, height: 120.0, background_color, ..Element::new(kind) }));
    }
    std::fs::write(path, s.to_file()).unwrap();
}

/// Waits for what's made aside.
fn wait_for(h: &mut H, label: &str) {
    for _ in 0..200 {
        h.step();
        if h.query_by_label(label).is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("{label} doesn't come");
}

#[test]
fn closing_the_last_tab_goes_home() {
    let mut h = start_at_home(None, None);
    let home = |h: &H| h.state().at_home() && h.query_by_label("New drawing").is_some() && h.query_by_label("Close Untitled").is_none();
    assert!(home(&h) && h.state().tab_count() == 0);
    // nothing to draw on yet: neither tools nor shortcuts for them
    assert!(h.query_by_label_contains("Keep selected tool active").is_none());
    press(&mut h, Key::R);
    drag(&mut h, pos2(700.0, 600.0), pos2(900.0, 700.0));
    key(&mut h, Key::S, CTRL);
    key(&mut h, Key::W, CTRL);
    key(&mut h, Key::Tab, CTRL);
    press(&mut h, Key::M);
    press(&mut h, Key::F5);
    h.event(Event::Paste("text".into()));
    h.run_steps(2);
    let s = h.state();
    assert!(home(&h) && els(&h).is_empty() && s.tool == Tool::Select && s.dialog.is_none() && s.ask.is_none());

    h.get_by_label("New drawing").click();
    h.run_steps(3);
    assert!(!h.state().at_home() && h.state().tab_count() == 1 && h.state().tab_name(0) == "Untitled");
    press(&mut h, Key::R);
    drag(&mut h, pos2(400.0, 200.0), pos2(600.0, 320.0));
    key(&mut h, Key::Z, CTRL);
    assert!(els(&h).is_empty() && !h.state().at_home(), "undoing doesn't close it");
    key(&mut h, Key::N, CTRL);
    h.run_steps(2);
    assert_eq!(h.state().tab_count(), 2);
    h.get_by_label("Close Untitled 2").click();
    h.run_steps(3);
    assert!(!h.state().at_home() && h.state().tab_count() == 1);
    // with changes it asks first
    press(&mut h, Key::R);
    drag(&mut h, pos2(400.0, 200.0), pos2(600.0, 320.0));
    h.get_by_label("Close Untitled").click();
    h.run_steps(3);
    menu(&mut h, "Cancel");
    assert!(!h.state().at_home() && els(&h).len() == 1);
    h.get_by_label("Close Untitled").click();
    h.run_steps(3);
    menu(&mut h, "Don't save");
    h.run_steps(3);
    assert!(home(&h) && els(&h).is_empty());
    // the next one starts afresh
    key(&mut h, Key::N, CTRL);
    h.run_steps(2);
    assert!(h.state().tab_count() == 1 && !h.state().ed.can_undo() && h.state().tab_name(0) == "Untitled");
    key(&mut h, Key::W, CTRL);
    h.run_steps(2);
    assert!(home(&h));
    // there are no tabs, and preferences are over the page
    assert!(h.query_by_label("New (Ctrl+N)").is_none());
    h.get_by_label("New drawing").click();
    h.run_steps(3);
    assert!(!h.state().at_home() && h.state().tab_count() == 1);
    key(&mut h, Key::W, CTRL);
    key(&mut h, Key::K, CTRL);
    h.run_steps(2);
    assert!(h.state().at_home() && matches!(h.state().dialog, Some(Dialog::Preferences(_))));
    press(&mut h, Key::Escape);
    h.run_steps(2);
    // quitting has nothing to ask about
    let ctx = h.ctx.clone();
    h.state_mut().leave(&ctx, Next::Quit);
    assert!(h.state().dialog.is_none());
}

#[test]
fn home_shows_recent_drawings() {
    let dir = test_dir("home");
    let data = dir.join("data");
    let mut h = start_at_home(Some(data.clone()), None);
    assert!(h.query_by_label("No recent drawings").is_some());
    assert!(h.query_by_label("Files opened from disk will show here").is_some());
    assert!(h.query_by_label("Clear list").is_none() && h.query_by_label_contains("Text to diagram").is_none());
    assert!(["Preferences", "Keyboard shortcuts"].iter().all(|l| h.query_by_label(l).is_none()));
    shot(&mut h, "home-empty");

    let work = dir.join("Work");
    std::fs::create_dir_all(&work).unwrap();
    let names = ["Launch plan", "Site plan", "Timeline", "A drawing with quite a long name that doesn't fit", "Empty", "Broken", "Gone"];
    let paths: Vec<_> = names.iter().map(|n| work.join(format!("{n}.excalidraw"))).collect();
    write_drawing(&paths[0], &["#a5d8ff", "#ffec99", "#b2f2bb"]);
    write_drawing(&paths[1], &["#ffc9c9"]);
    write_drawing(&paths[2], &["#d0bfff", "#a5d8ff", "#ffec99", "#b2f2bb", "#ffc9c9", "#d0bfff"]);
    write_drawing(&paths[3], &["#b2f2bb", "#ffc9c9"]);
    write_drawing(&paths[4], &[]);
    std::fs::write(&paths[5], "something else").unwrap();
    let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(400 * 86400);
    std::fs::File::options().write(true).open(&paths[1]).unwrap().set_modified(long_ago).unwrap();
    h.state_mut().prefs.recent = paths.clone();
    h.run_steps(2);
    // each is there at once, and gets its picture when it's made
    for n in names {
        assert!(h.query_by_label(n).is_some(), "{n}");
    }
    let blue = |img: &image::RgbaImage| img.pixels().filter(|p| p.0[..3] == [0xa5, 0xd8, 0xff]).count();
    for _ in 0..200 {
        if h.state().home.pictures() == 4 {
            break;
        }
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(h.state().home.pictures(), 4);
    assert!(blue(&shot(&mut h, "home")) > 500);
    h.state_mut().prefs.dark = true;
    h.run_steps(5);
    std::thread::sleep(std::time::Duration::from_millis(500));
    shot(&mut h, "home-dark");
    h.state_mut().prefs.dark = false;
    for (i, size) in [vec2(680.0, 420.0), vec2(1920.0, 1080.0)].into_iter().enumerate() {
        h.set_size(size);
        shot(&mut h, &format!("home-size-{i}"));
    }
    h.set_size(vec2(1440.0, 800.0));
    h.run_steps(3);

    // one that can't be opened leaves the list, and the page stays
    h.get_by_label("Gone").click();
    h.run_steps(3);
    assert!(h.state().at_home() && h.state().prefs.recent.len() == 6 && h.state().toast.is_some());
    h.get_by_label("Site plan").click();
    h.run_steps(3);
    assert!(!h.state().at_home() && h.state().path.as_ref() == Some(&paths[1]) && els(&h).len() == 1);
    assert_eq!((h.state().tab_count(), &h.state().prefs.recent[0]), (1, &paths[1]));
    key(&mut h, Key::W, CTRL);
    h.run_steps(3);
    assert!(h.state().at_home());
    // a drawing that's started with, or opened by a later start, comes instead of it
    let (send, receive) = std::sync::mpsc::channel();
    h.state_mut().later_starts = Some(receive);
    send.send(vec![]).unwrap();
    h.run_steps(2);
    assert!(h.state().at_home());
    send.send(vec![paths[0].clone()]).unwrap();
    h.run_steps(2);
    assert!(!h.state().at_home() && h.state().tab_count() == 1);
    key(&mut h, Key::W, CTRL);
    h.run_steps(3);
    h.get_by_label("Clear list").click();
    h.run_steps(3);
    assert!(h.query_by_label("No recent drawings").is_some() && paths[0].exists());
    leave(&mut h);
    drop(h);
    let h = start_at_home(Some(data.clone()), Some(paths[0].clone()));
    assert!(!h.state().at_home() && els(&h).len() == 3);
    drop(h);
    let mut h = start_at_home(Some(data.clone()), None);
    assert!(h.state().at_home());
    wait_for(&mut h, "Launch plan");

    // unsaved work comes back instead of the page
    h.get_by_label("New drawing").click();
    h.run_steps(3);
    press(&mut h, Key::R);
    drag(&mut h, pos2(400.0, 200.0), pos2(600.0, 320.0));
    key(&mut h, Key::N, CTRL);
    drop(h);
    let h = start_at_home(Some(data), None);
    assert!(!h.state().at_home() && els(&h).len() == 1);
    drop(h);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_home_page_fits_in_every_language() {
    let mut h = start_at_home(None, None);
    system_fonts(&h);
    let file = std::path::Path::new("nowhere").join("Work").join("Plan.excalidraw");
    h.set_size(vec2(680.0, 420.0));
    for l in excalidraw_rs::lang::LANGUAGES {
        use excalidraw_rs::lang::t;
        excalidraw_rs::lang::set(l.code);
        h.state_mut().prefs.language = l.code.into();
        h.state_mut().prefs.recent = vec![];
        h.run_steps(3);
        let right = |h: &H, s: &str| h.get_by_label(s).rect().right();
        let issue = h.get_by_label(t("helpDialog.github", "Report an issue")).rect();
        let version = h.get_by_label_contains(excalidraw_rs::update::VERSION).rect();
        assert!(issue.right() + 8.0 < version.left() && version.right() < 680.0, "{}: {issue:?} {version:?}", l.code);
        let open = h.get_by_label(t("app.open_file", "Open a file...")).rect();
        assert!(open.bottom() < issue.top(), "{}: {open:?} {issue:?}", l.code);
        assert!(right(&h, t("app.no_recent_about", "Files opened from disk will show here")) < 680.0, "{}", l.code);
        let looked_at = ["ar-SA", "de-DE", "ja-JP", "ru-RU"].contains(&l.code);
        if looked_at {
            shot(&mut h, &format!("home-none-{}", l.code));
        }
        h.state_mut().prefs.recent = vec![file.clone()];
        h.run_steps(3);
        let recent = h.get_by_label(t("app.recent", "Recent")).rect();
        let clear = h.get_by_label(t("app.clear_recent", "Clear list")).rect();
        assert!(recent.right() + 8.0 < clear.left(), "{}: {recent:?} {clear:?}", l.code);
        if looked_at {
            shot(&mut h, &format!("home-{}", l.code));
        }
    }
}

/// A picture that's dropped on the page starts a drawing. One that can't be read doesn't.
#[test]
fn pictures_can_be_dropped_on_the_home_page() {
    let dir = test_dir("home-drop");
    let mut h = start_at_home(None, None);
    let ctx = h.ctx.clone();
    let bad = dir.join("bad.png");
    std::fs::write(&bad, "no picture").unwrap();
    h.state_mut().insert_image_file(&ctx, &bad, [0.0, 0.0]);
    h.run_steps(3);
    assert!(h.state().at_home() && h.state().toast.is_some());
    let good = dir.join("good.png");
    image::RgbaImage::from_pixel(40, 30, image::Rgba([200, 0, 0, 255])).save(&good).unwrap();
    h.state_mut().insert_image_file(&ctx, &good, [700.0, 400.0]);
    h.run_steps(3);
    assert!(!h.state().at_home() && els(&h).len() == 1);
    assert_eq!((els(&h)[0].width, els(&h)[0].height), (40.0, 30.0));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn drawings_are_open_in_tabs() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("tabs-{}", new_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let data = dir.join("data");
    let file = dir.join("first.excalidraw");
    let mut h = start_with(Some(data.clone()), None);
    let ctx = h.ctx.clone();
    let names = |h: &H| (0..h.state().tab_count()).map(|i| h.state().tab_name(i)).collect::<Vec<_>>();
    // right under the menu bar and at the window's edge
    let lock = h.get_by_label_contains("Keep selected tool active").rect();
    assert!(lock.min.x < 6.0 && lock.min.y < 40.0, "{lock:?}");

    press(&mut h, Key::R);
    drag(&mut h, pos2(400.0, 200.0), pos2(600.0, 320.0));
    assert!(h.state_mut().save_path(&ctx, &file));
    h.state_mut().canvas.zoom_to(2.0);
    // each has its own elements, view and steps to undo, and they share the colours
    h.state_mut().ed.style.stroke = "#e03131".into();
    h.run_steps(3);
    h.get_by_label("New (Ctrl+N)").click();
    h.run_steps(3);
    assert_eq!(names(&h), ["first", "Untitled"]);
    assert!(els(&h).is_empty() && !h.state().ed.can_undo() && h.state().canvas.zoom == 1.0);
    assert_eq!(h.state().ed.style.stroke, "#e03131");
    press(&mut h, Key::O);
    drag(&mut h, pos2(400.0, 200.0), pos2(600.0, 320.0));
    key(&mut h, Key::N, CTRL);
    assert_eq!(names(&h), ["first", "Untitled", "Untitled 2"]);
    press(&mut h, Key::D);
    drag(&mut h, pos2(400.0, 200.0), pos2(600.0, 320.0));
    shot(&mut h, "tabs");
    h.state_mut().prefs.dark = true;
    shot(&mut h, "tabs-dark");
    h.state_mut().prefs.dark = false;
    h.run_steps(3);
    h.get_by_label("first").click();
    h.run_steps(3);
    assert_eq!((els(&h)[0].kind.clone(), h.state().canvas.zoom), (Kind::Rectangle, 2.0));
    key(&mut h, Key::Tab, CTRL);
    assert_eq!(els(&h)[0].kind, Kind::Ellipse);
    key(&mut h, Key::Tab, CTRL | Modifiers::SHIFT);
    key(&mut h, Key::Tab, CTRL | Modifiers::SHIFT);
    assert_eq!(els(&h)[0].kind, Kind::Diamond);

    // a file that's open already is shown, not opened again
    h.state_mut().open_path(&ctx, &file);
    h.run_steps(3);
    assert_eq!((h.state().front_tab(), h.state().tab_count()), (0, 3));
    // unless something else changed it
    std::fs::write(&file, Scene::default().to_file()).unwrap();
    h.state_mut().open_path(&ctx, &file);
    h.run_steps(3);
    assert!(els(&h).is_empty() && h.state().tab_count() == 3);

    // all of them survive a crash
    drop(h);
    let mut h = start_with(Some(data.clone()), None);
    assert_eq!(names(&h), ["Untitled", "Untitled 2"]);
    let mut kinds = vec![els(&h)[0].kind.clone()];
    key(&mut h, Key::Tab, CTRL);
    kinds.push(els(&h)[0].kind.clone());
    assert!(kinds.contains(&Kind::Ellipse) && kinds.contains(&Kind::Diamond));

    // quitting asks about each, and closes nothing if one is cancelled
    h.state_mut().leave(&ctx, Next::Quit);
    h.run_steps(3);
    let asked = h.state().front_tab();
    menu(&mut h, "Don't save");
    assert!(matches!(h.state().dialog, Some(Dialog::Unsaved(Next::Quit))));
    assert_ne!(h.state().front_tab(), asked);
    menu(&mut h, "Cancel");
    assert!(h.state().dialog.is_none() && h.state().tab_count() == 2);

    // replacing a file that's open in another tab doesn't lose that one's drawing
    assert!(h.state_mut().save_path(&ctx, &file));
    let other = 1 - h.state().front_tab();
    h.state_mut().show_tab(other);
    assert!(h.state_mut().save_path(&ctx, &file));
    assert!(h.state().tab_is_dirty(1 - other) && h.state().tab_path(1 - other).is_none());

    // closing: right away if it's saved, and after the last one there's the home page
    h.run_steps(3);
    h.get_by_label("Close first").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none() && names(&h).len() == 1);
    key(&mut h, Key::W, CTRL);
    menu(&mut h, "Don't save");
    assert!(names(&h).is_empty() && h.state().at_home());
    key(&mut h, Key::N, CTRL);
    assert_eq!(names(&h), ["Untitled"]);
    assert!(els(&h).is_empty() && !h.state().ed.is_dirty());

    // many of them scroll
    for _ in 0..20 {
        key(&mut h, Key::N, CTRL);
    }
    let last = h.get_by_label("Untitled 21").rect();
    assert!(last.max.x < 1440.0, "{last:?}");
    shot(&mut h, "many-tabs");
    leave(&mut h);
    assert_eq!(std::fs::read_dir(data.join("recovery")).unwrap().count(), 0);
    drop(h);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_menu_bar_is_the_title_bar() {
    use egui::ViewportCommand as V;
    let mut h = start();
    let sent = |h: &H| h.output().viewport_output.values().flat_map(|v| v.commands.clone()).collect::<Vec<_>>();
    let after = |h: &mut H, name: &str| {
        h.get_by_label(name).click();
        let mut all = vec![];
        for _ in 0..4 {
            h.step();
            all.extend(sent(h));
        }
        all
    };
    assert!(after(&mut h, "Minimize").contains(&V::Minimized(true)));
    assert!(after(&mut h, "Maximize").contains(&V::Maximized(true)));
    // also while a dialog is open
    h.state_mut().dialog = Some(Dialog::ClearCanvas);
    h.run_steps(3);
    assert!(after(&mut h, "Close (Alt+F4)").contains(&V::Close));
    let mut moved = vec![];
    h.event(Event::PointerMoved(pos2(800.0, 16.0)));
    h.step();
    button(&mut h, pos2(800.0, 16.0), PointerButton::Primary, true, Modifiers::NONE);
    for x in [805.0, 820.0, 840.0] {
        h.event(Event::PointerMoved(pos2(x, 20.0)));
        h.step();
        moved.extend(sent(&h));
    }
    assert!(moved.contains(&V::StartDrag), "{moved:?}");
    button(&mut h, pos2(840.0, 20.0), PointerButton::Primary, false, Modifiers::NONE);
    // the bars reach from the menus and the toolbar to the edge
    let rect = |h: &H, id: &str| h.ctx.memory(|m| m.area_rect(egui::Id::unique(id))).unwrap();
    for (id, left, y) in [("title bar", 250.0, 0.0..=32.0), ("tabs", 41.0, 32.0..=64.0)] {
        let r = rect(&h, id);
        assert!(r.left() < left && (r.right() - 1440.0).abs() < 1.0 && (r.top()..=r.bottom()) == y, "{id}: {r:?}");
    }
    h.state_mut().dialog = None;
    h.run_steps(3);
    // nothing is drawn behind the tabs
    press(&mut h, Key::R);
    drag(&mut h, pos2(900.0, 48.0), pos2(1000.0, 300.0));
    assert!(els(&h).is_empty());
}

/// A changes the type of the next arrow, never of those that are there.
#[test]
fn the_arrow_key_leaves_drawn_arrows_alone() {
    // drawn by dragging or by clicking, with the tool kept or not
    for (clicks, keep) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut h = start();
        h.state_mut().keep_tool = keep;
        press(&mut h, Key::A);
        if clicks {
            for p in [pos2(400.0, 300.0), pos2(500.0, 200.0), pos2(600.0, 300.0)] {
                click(&mut h, p);
                pause(&mut h);
            }
            press(&mut h, Key::Enter);
        } else {
            drag(&mut h, pos2(400.0, 300.0), pos2(600.0, 400.0));
        }
        let drawn = els(&h);
        assert_eq!(drawn.len(), 1);
        let mut seen = vec![h.state().ed.style.arrow];
        for _ in 0..4 {
            press(&mut h, Key::A);
            assert_eq!(els(&h), drawn, "clicks {clicks}, keep {keep}");
            assert_eq!(h.state().tool, Tool::Arrow);
            seen.push(h.state().ed.style.arrow);
        }
        assert!(seen.contains(&ArrowType::Sharp) && seen.contains(&ArrowType::Elbow), "{seen:?}");
        assert!(h.state().ed.selected.is_empty());
        // the next one has the new type
        let next = h.state().ed.style.arrow;
        drag(&mut h, pos2(400.0, 500.0), pos2(600.0, 600.0));
        assert_eq!(excalidraw_rs::editor::arrow_type(&els(&h)[1]), next);
    }
}

/// Something is drawn in the selection's colour around a place.
fn has_lines(img: &image::RgbaImage, x: std::ops::Range<u32>, y: std::ops::Range<u32>) -> bool {
    let bg = *img.get_pixel(x.start - 6, y.start - 6);
    x.flat_map(|x| y.clone().map(move |y| (x, y))).any(|(x, y)| {
        let p = img.get_pixel(x, y);
        (0..3).any(|i| p[i].abs_diff(bg[i]) > 30)
    })
}

/// A text that's dragged out has a box, while dragging as well as while writing in it.
#[test]
fn a_text_of_a_set_width_shows_its_box() {
    let mut h = start();
    let text = |h: &H| els(h)[0].clone();
    press(&mut h, Key::T);
    button(&mut h, pos2(400.0, 300.0), PointerButton::Primary, true, Modifiers::NONE);
    h.event(Event::PointerMoved(pos2(500.0, 310.0)));
    h.event(Event::PointerMoved(pos2(560.0, 310.0)));
    h.run_steps(2);
    let img = shot(&mut h, "text-box-drag");
    assert!(has_lines(&img, 395..398, 305..320), "left side");
    assert!(has_lines(&img, 563..566, 305..320), "right side");
    button(&mut h, pos2(560.0, 310.0), PointerButton::Primary, false, Modifiers::NONE);
    let e = text(&h);
    assert_eq!((e.x, e.y, e.width, e.auto_resize), (400.0, 300.0, 160.0, Some(false)));
    let empty = shot(&mut h, "text-box-empty");
    assert!(has_lines(&empty, 395..398, 305..320) && has_lines(&empty, 563..566, 305..320));

    write(&mut h, "some words that need more than a line");
    let e = text(&h);
    assert!(e.width == 160.0 && e.height > 40.0, "{e:?}");
    let full = shot(&mut h, "text-box-writing");
    let bottom = (e.y + e.height) as u32;
    assert!(has_lines(&full, 563..566, bottom - 15..bottom), "it grows with the text");

    // its sides can be dragged without ending typing
    let mid = (e.y + e.height / 2.0) as f32;
    drag(&mut h, pos2(564.0, mid), pos2(664.0, mid));
    assert!(h.state().canvas.editing.is_some());
    assert_eq!((text(&h).x, text(&h).width.round()), (400.0, 260.0));
    write(&mut h, " more");
    assert!(text(&h).source_text().ends_with("a line more"), "{:?}", text(&h).source_text());
    let e = text(&h);
    let mid = (e.y + e.height / 2.0) as f32;
    pause(&mut h);
    drag(&mut h, pos2(396.0, mid), pos2(376.0, mid));
    assert_eq!((text(&h).x.round(), text(&h).width.round()), (380.0, 280.0));

    // the handle beside it makes it as wide as the text
    shot(&mut h, "text-box-handle");
    let e = text(&h);
    pause(&mut h);
    click(&mut h, pos2((e.x + e.width + 16.0) as f32, (e.y + e.height / 2.0) as f32));
    assert!(h.state().canvas.editing.is_some());
    assert_eq!(text(&h).auto_resize, Some(true));
    assert!(text(&h).width > 300.0 && text(&h).height < 30.0);
    // clicking beside it ends typing
    let e = text(&h);
    pause(&mut h);
    click(&mut h, pos2(400.0, (e.y + e.height + 60.0) as f32));
    assert!(h.state().canvas.editing.is_none());
    assert_eq!(els(&h).len(), 1);
    // all of it can be undone
    press(&mut h, Key::V);
    h.state_mut().ed.undo();
    assert!(els(&h).is_empty() || text(&h).auto_resize == Some(false));
}

/// Each tool has one key, a letter. Numbers only zoom, with Ctrl or Shift.
#[test]
fn numbers_dont_pick_tools() {
    let mut h = start();
    press(&mut h, Key::R);
    assert_eq!(h.state().tool, Tool::Rectangle);
    drag(&mut h, pos2(400.0, 300.0), pos2(500.0, 380.0));
    press(&mut h, Key::A);
    let arrow = h.state().ed.style.arrow;
    for k in [Key::Num0, Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9, Key::X] {
        press(&mut h, k);
        assert_eq!(h.state().tool, Tool::Arrow, "{k:?}");
        assert!(h.state().ed.style.arrow == arrow && h.state().ask.is_none(), "{k:?}");
    }
    h.state_mut().canvas.zoom_to(3.0);
    key(&mut h, Key::Num1, Modifiers::SHIFT);
    assert_eq!(h.state().canvas.zoom, 1.0);
    h.state_mut().canvas.zoom_to(3.0);
    key(&mut h, Key::Num0, CTRL);
    assert_eq!(h.state().canvas.zoom, 1.0);
}

/// The dots are on the outline of a text an arrow is drawn to.
#[test]
fn the_dots_of_a_text_are_on_its_outline() {
    let mut h = start();
    press(&mut h, Key::T);
    click(&mut h, pos2(400.0, 300.0));
    write(&mut h, "zerzerzerzerzer");
    press(&mut h, Key::Escape);
    let e = els(&h)[0].clone();
    press(&mut h, Key::A);
    h.event(Event::PointerMoved(pos2((e.x + e.width / 2.0 + 20.0) as f32, (e.y + e.height + 8.0) as f32)));
    h.run_steps(2);
    let img = shot(&mut h, "text-dots");
    let (dots, snapped) = h.state().midpoint_dots(&h.ctx);
    let dot = dots.into_iter().chain(snapped).next().expect("a dot");
    assert!((dot[1] - (e.y + e.height)).abs() < 1e-6);
    // the line goes through it
    let y = dot[1] as u32;
    assert!(has_lines(&img, e.x as u32 + 10..e.x as u32 + 30, y - 1..y + 1));
}

/// Starting the app again with drawings opens them in the window that's there.
#[test]
fn later_starts_open_in_tabs() {
    let mut h = start();
    press(&mut h, Key::R);
    drag(&mut h, pos2(400.0, 200.0), pos2(600.0, 320.0));
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let paths: Vec<_> = ["later-1", "later-2"].map(|n| dir.join(format!("{n}.excalidraw"))).into();
    for p in &paths {
        std::fs::write(p, r##"{"type":"excalidraw","version":2,"elements":[]}"##).unwrap();
    }
    let (send, receive) = std::sync::mpsc::channel();
    h.state_mut().later_starts = Some(receive);
    send.send(vec![]).unwrap();
    h.run_steps(2);
    assert_eq!(h.state().tab_count(), 1, "only comes to the front");
    send.send(paths.clone()).unwrap();
    h.run_steps(2);
    assert_eq!(h.state().tab_count(), 3, "what was there stays");
    // again: it's open already
    send.send(vec![paths[0].clone()]).unwrap();
    h.run_steps(2);
    assert_eq!((h.state().tab_count(), h.state().front_tab()), (3, 1));
    // not while something is asked
    h.state_mut().close_tab(&egui::Context::default(), 0);
    assert!(h.state().dialog.is_some());
    send.send(vec![paths[1].clone()]).unwrap();
    h.run_steps(2);
    assert_eq!(h.state().front_tab(), 0);
    press(&mut h, Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().front_tab(), 2);
}

/// Mostly to look at: the keys in the hints are in boxes.
#[test]
fn hints_show_keys_in_boxes() {
    let mut h = start();
    system_fonts(&h);
    press(&mut h, Key::R);
    drag(&mut h, pos2(400.0, 200.0), pos2(600.0, 320.0));
    h.get_by_label("Enter to add text");
    press(&mut h, Key::Escape);
    let hint = h.get_by_label("To move canvas, hold Scroll wheel or Space while dragging, or use the hand tool").rect();
    assert!((hint.center().x - 720.0).abs() < 1.0 && hint.height() < 25.0, "{hint:?}");
    for code in ["en", "de-DE", "fr-FR", "ru-RU", "ar-SA", "fa-IR", "he-IL", "ja-JP", "zh-CN", "hi-IN"] {
        excalidraw_rs::lang::set(code);
        h.state_mut().prefs.language = code.into();
        shot(&mut h, &format!("hint-{code}"));
    }
    excalidraw_rs::lang::set("en");
    h.state_mut().prefs.language = "en".into();
    h.state_mut().prefs.dark = true;
    shot(&mut h, "hint-dark");
    // where there's no room it takes several lines
    h.set_size(vec2(720.0, 500.0));
    press(&mut h, Key::A);
    shot(&mut h, "hint-narrow");
    let hint = h.get_by_label_contains("Press A again").rect();
    assert!(hint.height() > 30.0 && hint.left() > 41.0 && hint.right() < 720.0 - 200.0, "{hint:?}");
}

#[test]
fn export_and_other_dialogs() {
    let mut h = start();
    press(&mut h, Key::R);
    drag(&mut h, pos2(400.0, 200.0), pos2(600.0, 320.0));
    key(&mut h, Key::E, CTRL | Modifiers::SHIFT);
    shot(&mut h, "export");
    let png = h.state().export_png().unwrap();
    let img = image::load_from_memory(&png).unwrap();
    assert!(img.width() > 420 && img.width() < 480, "{}", img.width());
    assert!(h.state().export_svg().unwrap().contains("<svg"));
    press(&mut h, Key::Escape);
    assert!(h.state().dialog.is_none());
    key(&mut h, Key::Slash, Modifiers::SHIFT);
    shot(&mut h, "help");
    press(&mut h, Key::Escape);
    menu(&mut h, "File");
    shot(&mut h, "menu-file");
    press(&mut h, Key::Escape);
    menu(&mut h, "Edit");
    shot(&mut h, "menu-edit");
    h.get_by_label("Undo Ctrl+Z").click();
    h.run_steps(3);
    assert!(els(&h).is_empty());
    menu(&mut h, "Edit");
    h.get_by_label("Redo Ctrl+Shift+Z").click();
    h.run_steps(3);
    assert_eq!(els(&h).len(), 1);
    let p = pos2(500.0, 200.0);
    h.event(Event::PointerMoved(p));
    h.step();
    button(&mut h, p, PointerButton::Secondary, true, Modifiers::NONE);
    button(&mut h, p, PointerButton::Secondary, false, Modifiers::NONE);
    shot(&mut h, "context");
    h.get_by_label("Duplicate").click();
    h.run_steps(3);
    assert_eq!(els(&h).len(), 2);
}

#[test]
fn a_big_drawing_stays_quick() {
    let mut scene = Scene::default();
    let ed = excalidraw_rs::editor::Editor::default();
    for i in 0..3000 {
        let mut e = ed.new_element(
            [Kind::Rectangle, Kind::Ellipse, Kind::Diamond][i % 3].clone(),
            [(i % 60) as f64 * 130.0, (i / 60) as f64 * 110.0],
        );
        (e.width, e.height) = (100.0, 80.0);
        e.background_color = "#a5d8ff".into();
        e.fill_style = "hachure".into();
        scene.elements.push(e.into());
    }
    let file = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("big-{}.excalidraw", new_id()));
    std::fs::write(&file, scene.to_file()).unwrap();
    let mut h = start_with(None, Some(file.clone()));
    std::fs::remove_file(&file).unwrap();
    shot(&mut h, "big");
    let t = std::time::Instant::now();
    for i in 0..20 {
        button(&mut h, pos2(600.0, 400.0), PointerButton::Middle, true, Modifiers::NONE);
        h.event(Event::PointerMoved(pos2(600.0 + i as f32, 400.0)));
        h.step();
        button(&mut h, pos2(600.0, 400.0), PointerButton::Middle, false, Modifiers::NONE);
    }
    println!("{:?} per frame with 3000 elements in view", t.elapsed() / 60);
}

#[test]
fn dots_show_where_arrows_snap() {
    let mut h = start();
    press(&mut h, Key::R);
    drag(&mut h, pos2(400.0, 250.0), pos2(600.0, 400.0));
    press(&mut h, Key::D);
    drag(&mut h, pos2(800.0, 250.0), pos2(1000.0, 400.0));
    press(&mut h, Key::A);
    let hover = |h: &mut H, x: f32, y: f32, m: Modifiers| {
        h.event(Event::ModifiersChanged(m));
        h.event(Event::PointerMoved(pos2(x, y)));
        h.run_steps(2);
        let dots = h.state().midpoint_dots(&h.ctx);
        h.event(Event::ModifiersChanged(Modifiers::NONE));
        dots
    };
    let none = (vec![], None);
    let at = |h: &mut H, x, y| hover(h, x, y, Modifiers::NONE);
    assert_eq!(at(&mut h, 606.0, 345.0).0, [[600.0, 325.0]], "near one, grey");
    shot(&mut h, "dot-near");
    let img = {
        assert_eq!(at(&mut h, 606.0, 328.0), (vec![], Some([600.0, 325.0])), "on it, blue");
        shot(&mut h, "dot-snapped")
    };
    assert_eq!(img.get_pixel(600, 325).0, [106, 189, 252, 255]);
    assert_eq!(at(&mut h, 606.0, 270.0), none);
    assert_eq!(at(&mut h, 590.0, 325.0), none, "not from inside");
    assert_eq!(hover(&mut h, 606.0, 328.0, Modifiers::SHIFT), none);
    assert_eq!(hover(&mut h, 606.0, 328.0, CTRL), none);

    // a snapped arrow goes from middle to corner
    drag(&mut h, pos2(606.0, 329.0), pos2(794.0, 322.0));
    let arrow = els(&h)[2].clone();
    let pts = global_points(&arrow);
    assert!((pts[0][1] - 325.0).abs() < 1.0 && (pts[1][1] - 325.0).abs() < 1.0, "{pts:?}");
    shot(&mut h, "snapped-arrow");

    // elbow arrows show all of them, from inside too
    h.state_mut().ed.style.arrow = ArrowType::Elbow;
    press(&mut h, Key::A);
    let (dots, snapped) = at(&mut h, 520.0, 380.0);
    assert_eq!((dots.len(), snapped), (4, None));
    shot(&mut h, "dots-elbow");
    let (dots, snapped) = at(&mut h, 499.0, 380.0);
    assert_eq!((dots.len(), snapped), (3, Some([500.0, 400.0])));
}

/// As eframe does for a real window.
fn system_fonts(h: &H) {
    h.ctx.add_font_provider(std::sync::Arc::new(egui_system_font_provider::SystemFontProvider::new()));
}

#[test]
fn things_snap_to_each_other() {
    let dir = test_dir("snap");
    let mut h = start_with(Some(dir.clone()), None);
    for (a, b) in [((300.0, 200.0), (420.0, 280.0)), ((700.0, 210.0), (800.0, 290.0)), ((500.0, 450.0), (580.0, 510.0))] {
        press(&mut h, Key::R);
        drag(&mut h, a.into(), b.into());
    }
    let left = |h: &H| h.state().canvas.to_screen([els(h)[2].x, els(h)[2].y]);
    // not before it's switched on
    drag(&mut h, pos2(500.0, 480.0), pos2(303.0, 480.0));
    assert_eq!(left(&h), pos2(303.0, 450.0));
    menu(&mut h, "Edit");
    menu(&mut h, "Show grid Ctrl+'");
    menu(&mut h, "Edit");
    menu(&mut h, "Snap to objects");
    assert!(h.state().prefs.snap && !h.state().prefs.grid, "one or the other");
    menu(&mut h, "Edit");
    shot(&mut h, "menu-edit-snap");
    press(&mut h, Key::Escape);
    // the lines are there for as long as the mouse is held
    let hold = |h: &mut H, path: &[Pos2]| {
        h.event(Event::PointerMoved(path[0]));
        h.step();
        button(h, path[0], PointerButton::Primary, true, Modifiers::NONE);
        for p in path {
            h.event(Event::PointerMoved(*p));
            h.step();
        }
    };
    let guides = |h: &H| h.state().guides(&h.ctx).len();
    hold(&mut h, &[pos2(303.0, 480.0), pos2(400.0, 480.0), pos2(306.0, 480.0)]);
    assert_eq!((left(&h), guides(&h)), (pos2(300.0, 450.0), 1));
    let red = |img: &image::RgbaImage| img.pixels().filter(|p| p[0] > 240 && p[1] < 130 && p[2] < 130).count();
    assert!(red(&shot(&mut h, "snap-side")) > 100);
    button(&mut h, pos2(306.0, 480.0), PointerButton::Primary, false, Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(guides(&h), 0);
    // as far from one as from the other
    hold(&mut h, &[pos2(300.0, 480.0), pos2(400.0, 300.0), pos2(523.0, 260.0)]);
    assert_eq!(left(&h).x, 520.0);
    shot(&mut h, "snap-gap");
    button(&mut h, pos2(523.0, 260.0), PointerButton::Primary, false, Modifiers::NONE);
    key(&mut h, Key::Z, CTRL);
    assert_eq!(left(&h), pos2(300.0, 450.0));
    // larger, fewer of the drawing's pixels are close enough
    h.state_mut().canvas.zoom_to(1.5);
    h.run_steps(2);
    let from = left(&h) + vec2(0.0, 40.0);
    drag(&mut h, from, from + vec2(12.0, 30.0));
    let b = els(&h)[2].clone();
    assert!((b.x - els(&h)[0].x - 8.0).abs() < 0.01, "{}", b.x - els(&h)[0].x);
    drag(&mut h, from + vec2(12.0, 30.0), from + vec2(6.0, 60.0));
    assert!((els(&h)[2].x - els(&h)[0].x).abs() < 0.01);
    // it's a preference
    leave(&mut h);
    let mut h = start_with(Some(dir), None);
    assert!(h.state().prefs.snap);
    key(&mut h, Key::S, Modifiers::ALT);
    assert!(!h.state().prefs.snap);
}

fn right_click(h: &mut H, p: Pos2) {
    h.event(Event::PointerMoved(p));
    h.step();
    button(h, p, PointerButton::Secondary, true, Modifiers::NONE);
    button(h, p, PointerButton::Secondary, false, Modifiers::NONE);
    h.run_steps(3);
}

/// What was put on the clipboard by clicking an entry.
fn copied(h: &mut H, name: &str) -> Vec<egui::OutputCommand> {
    h.get_by_label(name).click();
    let mut out = vec![];
    for _ in 0..3 {
        h.step();
        out.extend(h.output().platform_output.commands.iter().cloned());
    }
    out
}

#[test]
fn the_canvas_has_a_menu() {
    let dir = test_dir("canvas-menu");
    let mut h = start_with(Some(dir.clone()), None);
    let empty = pos2(900.0, 300.0);
    // there's nothing to copy yet
    right_click(&mut h, empty);
    assert!(h.get_by_label("Copy to clipboard as PNG").accesskit_node().is_disabled());
    press(&mut h, Key::Escape);
    press(&mut h, Key::R);
    drag(&mut h, pos2(400.0, 200.0), pos2(600.0, 320.0));
    pause(&mut h);
    let switches = ["Toggle grid", "Snap to objects", "Arrow binding", "Snap to midpoints", "Zen mode", "View mode", "Minimap"];
    right_click(&mut h, empty);
    for name in ["Paste", "Copy to clipboard as PNG", "Copy to clipboard as SVG", "Select all"].iter().chain(&switches) {
        assert!(h.query_all_by_label(name).next().is_some(), "{name}");
    }
    shot(&mut h, "canvas-menu");
    press(&mut h, Key::Escape);
    // with any tool
    press(&mut h, Key::D);
    right_click(&mut h, empty);
    menu(&mut h, "Select all");
    assert_eq!(h.state().ed.selected.len(), 1);
    // each does something, and is remembered
    let on = |h: &H| {
        let p = &h.state().prefs;
        [p.grid, p.snap, !p.no_binding, !p.no_midpoints, p.minimap]
    };
    assert_eq!(on(&h), [false, false, true, true, false]);
    for name in ["Toggle grid", "Snap to objects", "Arrow binding", "Snap to midpoints", "Minimap"] {
        right_click(&mut h, empty);
        in_menu(&h, name).click();
        h.run_steps(3);
    }
    assert_eq!(on(&h), [false, true, false, false, true]);
    // they're below the grid in the menu too, and it's the same ones
    menu(&mut h, "Edit");
    shot(&mut h, "menu-edit-switches");
    let place = |h: &H, name: &str| h.get_by_label(name).rect().top();
    let places: Vec<f32> = switches[1..6].iter().map(|n| place(&h, n)).collect();
    assert!(place(&h, "Show grid Ctrl+'") < places[0] && places.is_sorted(), "{places:?}");
    menu(&mut h, "Arrow binding");
    leave(&mut h);
    let mut h = start_with(Some(dir), None);
    assert_eq!(on(&h), [false, true, true, false, false], "all but the minimap");

    // the selected shapes can be copied as a picture, or else everything
    for x in [400.0, 700.0] {
        press(&mut h, Key::R);
        drag(&mut h, pos2(x, 200.0), pos2(x + 100.0, 300.0));
    }
    let shapes = |out: &[egui::OutputCommand]| match out {
        [egui::OutputCommand::CopyText(svg)] => svg.matches("#1e1e1e").count(),
        out => panic!("{} commands", out.len()),
    };
    right_click(&mut h, pos2(700.0, 250.0));
    let one = shapes(&copied(&mut h, "Copy to clipboard as SVG"));
    right_click(&mut h, pos2(900.0, 500.0));
    assert!(h.state().ed.selected.is_empty());
    assert_eq!(shapes(&copied(&mut h, "Copy to clipboard as SVG")), 2 * one);
    right_click(&mut h, pos2(900.0, 500.0));
    let out = copied(&mut h, "Copy to clipboard as PNG");
    assert!(matches!(&out[..], [egui::OutputCommand::CopyImage(i)] if i.resolution()[0] > 400));
    assert_eq!(els(&h).len(), 2);
}

#[test]
fn zen_mode_leaves_only_the_tools() {
    let mut h = start();
    press(&mut h, Key::R);
    drag(&mut h, pos2(400.0, 200.0), pos2(600.0, 320.0));
    h.state_mut().prefs.minimap = true;
    h.run_steps(3);
    let others = ["Undo (Ctrl+Z)", "New (Ctrl+N)", "Opacity", "Minimap", "Slides (F4)"];
    for name in others {
        assert!(h.query_all_by_label(name).next().is_some(), "{name}");
    }
    key(&mut h, Key::Z, Modifiers::ALT);
    h.run_steps(3);
    shot(&mut h, "zen");
    for name in others {
        assert!(h.query_by_label(name).is_none(), "{name}");
    }
    assert!(h.query_by_label("Zoom in (Ctrl++)").is_some() && h.query_by_label("Edit").is_some());
    // drawing goes on, up to below the menu
    press(&mut h, Key::O);
    drag(&mut h, pos2(700.0, 45.0), pos2(800.0, 120.0));
    assert_eq!(els(&h).len(), 2);
    assert_eq!((els(&h)[1].x, els(&h)[1].y), (700.0, 45.0));
    menu(&mut h, "Exit zen mode");
    assert!(!h.state().prefs.zen);
    assert!(h.query_by_label("Undo (Ctrl+Z)").is_some() && h.query_by_label("Exit zen mode").is_none());
}

#[test]
fn view_mode_changes_nothing() {
    let mut h = start();
    press(&mut h, Key::R);
    drag(&mut h, pos2(400.0, 200.0), pos2(600.0, 320.0));
    pause(&mut h);
    let before = els(&h);
    key(&mut h, Key::R, Modifiers::ALT);
    h.run_steps(3);
    assert!(h.state().view);
    shot(&mut h, "view");
    assert!(h.query_by_label("Undo (Ctrl+Z)").is_none() && h.query_by_label("Opacity").is_none());
    // the mouse moves the canvas, whatever it's on
    drag(&mut h, pos2(400.0, 250.0), pos2(500.0, 280.0));
    assert_eq!(h.state().canvas.to_screen([400.0, 200.0]), pos2(500.0, 230.0));
    for k in [Key::Delete, Key::ArrowLeft, Key::R, Key::E, Key::Enter] {
        press(&mut h, k);
    }
    for (k, m) in [(Key::Z, CTRL), (Key::A, CTRL), (Key::D, CTRL)] {
        key(&mut h, k, m);
    }
    h.event(Event::Paste("a text".into()));
    h.run_steps(3);
    let same = |h: &H| els(h).iter().zip(&before).all(|(a, b)| a == b) && els(h).len() == before.len();
    assert!(same(&h) && h.state().tool == Tool::Select);
    // what's left in the menus: the pictures, and what's about the view
    pause(&mut h);
    right_click(&mut h, pos2(900.0, 500.0));
    shot(&mut h, "canvas-menu-view");
    for (name, there) in [("Paste", false), ("Select all", false), ("Arrow binding", false), ("Zen mode", true), ("Minimap", true)] {
        assert_eq!(h.query_all_by_label(name).next().is_some(), there, "{name}");
    }
    press(&mut h, Key::Escape);
    right_click(&mut h, pos2(500.0, 260.0));
    offers(&h, &["Copy", "Copy to clipboard as PNG"], &["Cut", "Arrange", "Delete"]);
    press(&mut h, Key::Escape);
    menu(&mut h, "Edit");
    assert!(h.get_by_label("Clear canvas").accesskit_node().is_disabled());
    assert!(!in_menu(&h, "Minimap").accesskit_node().is_disabled());
    menu(&mut h, "View mode");
    assert!(!h.state().view && same(&h) && h.state().ed.selected.is_empty());
    // a new drawing is there to be drawn on
    key(&mut h, Key::R, Modifiers::ALT);
    key(&mut h, Key::N, CTRL);
    assert!(!h.state().view);
}

#[test]
fn the_minimap_shows_and_moves_the_view() {
    let mut h = start();
    for (a, b) in [((300.0, 200.0), (420.0, 280.0)), ((1000.0, 500.0), (1100.0, 600.0))] {
        press(&mut h, Key::R);
        drag(&mut h, a.into(), b.into());
    }
    press(&mut h, Key::A);
    drag(&mut h, pos2(450.0, 300.0), pos2(900.0, 500.0));
    press(&mut h, Key::F);
    drag(&mut h, pos2(550.0, 520.0), pos2(850.0, 700.0));
    // from the menu, or with the button after the zoom
    menu(&mut h, "Edit");
    in_menu(&h, "Minimap").click();
    h.run_steps(3);
    assert!(h.state().prefs.minimap);
    h.get_by_role_and_label(TILE, "Minimap").click();
    h.run_steps(3);
    let image = egui::accesskit::Role::Image;
    assert!(!h.state().prefs.minimap && h.query_by_role_and_label(image, "Minimap").is_none());
    let b = h.get_by_role_and_label(TILE, "Minimap").rect();
    let plus = h.get_by_label("Zoom in (Ctrl++)").rect();
    assert!(b.left() >= plus.right() && b.left() < plus.right() + 4.0 && b.top() == plus.top(), "{b:?} {plus:?}");
    h.get_by_role_and_label(TILE, "Minimap").click();
    h.run_steps(3);
    shot(&mut h, "minimap");
    let map = |h: &H| h.get_by_role_and_label(image, "Minimap").rect();
    let r = map(&h);
    assert_eq!(r.size(), vec2(200.0, 140.0));
    let zoom = h.get_by_label("Zoom in (Ctrl++)").rect();
    assert!(r.left() < zoom.left() && r.bottom() < zoom.top(), "{r:?} {zoom:?}");
    // in the middle of what's in the window, larger, it's what the mouse holds
    h.state_mut().canvas.zoom_to(3.0);
    h.run_steps(2);
    shot(&mut h, "minimap-close");
    let middle = |h: &H| h.state().canvas.seen().center();
    let near = |a: Pt, b: Pt, d: f64| (a[0] - b[0]).abs() < d && (a[1] - b[1]).abs() < d;
    // a click beside it brings it there
    let to = [1050.0, 550.0];
    let at = h.state().on_minimap(r, to);
    let count = els(&h).len();
    click(&mut h, at);
    assert!(near(middle(&h), to, 1.0), "{:?}", middle(&h));
    // and it can be dragged from any place in it
    let from = middle(&h);
    let (a, b) = (h.state().on_minimap(r, from) + vec2(4.0, 3.0), h.state().on_minimap(r, [500.0, 300.0]) + vec2(4.0, 3.0));
    drag(&mut h, a, b);
    assert!(near(middle(&h), [500.0, 300.0], 12.0), "{:?}", middle(&h));
    // held outside, it goes on until the drawing is just out of sight
    let a = h.state().on_minimap(r, middle(&h));
    button(&mut h, a, PointerButton::Primary, true, Modifiers::NONE);
    h.event(Event::PointerMoved(pos2(r.right() + 6.0, a.y)));
    h.run_steps(3);
    let first = middle(&h)[0];
    for _ in 0..10 {
        h.run_steps(30);
    }
    let seen = h.state().canvas.seen();
    assert!(first < middle(&h)[0] && (seen.x1 - 1100.0).abs() < 5.0, "{first} {seen:?}");
    button(&mut h, pos2(r.right() + 6.0, a.y), PointerButton::Primary, false, Modifiers::NONE);
    // the wheel zooms around the middle
    let (before, z) = (middle(&h), h.state().canvas.zoom);
    h.event(Event::PointerMoved(r.center()));
    h.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -80.0),
        source: egui::MouseWheelSource::Unknown,
        phase: egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(20);
    assert!(h.state().canvas.zoom < z && near(middle(&h), before, 0.5), "{}", h.state().canvas.zoom);
    // none of it went to the canvas
    assert_eq!(els(&h).len(), count);
    h.set_size(vec2(900.0, 450.0));
    h.run_steps(3);
    assert!(h.query_by_label("Minimap").is_none(), "there's no room for it, so no button either");
}

#[test]
fn the_minimap_is_hidden_at_each_start() {
    let dir = test_dir("minimap");
    // 1.4.0 kept it
    std::fs::write(dir.join("settings.json"), r#"{"minimap": true, "grid": true}"#).unwrap();
    let mut h = start_with(Some(dir.clone()), None);
    assert!(h.state().prefs.grid && !h.state().prefs.minimap);
    h.get_by_role_and_label(TILE, "Minimap").click();
    h.run_steps(3);
    assert!(h.state().shows_minimap());
    drop(h);
    let h = start_with(Some(dir.clone()), None);
    assert!(h.state().prefs.grid && !h.state().shows_minimap());
}

/// An entry of the open menu whose name is on a button elsewhere too: it's the widest.
fn in_menu<'a>(h: &'a H, name: &'a str) -> egui_kittest::Node<'a> {
    h.get_all_by_label(name).max_by(|a, b| a.rect().width().total_cmp(&b.rect().width())).expect(name)
}

/// Clicks a menu, or any other button.
fn menu(h: &mut H, name: &str) {
    h.get_by_label(name).click();
    h.run_steps(3);
}

#[test]
fn sticky_notes_are_placed_and_written_on() {
    let mut h = start();
    press(&mut h, Key::N);
    assert_eq!(h.state().tool, Tool::Note);
    shot(&mut h, "note-tool");
    click(&mut h, pos2(500.0, 350.0));
    assert!(h.state().canvas.editing.is_some(), "ready to type");
    let note = els(&h)[0].clone();
    assert_eq!((note.kind.clone(), note.x, note.y, note.width, note.height), (Kind::StickyNote, 375.0, 225.0, 250.0, 250.0));
    write(&mut h, "Buy milk and call the plumber");
    shot(&mut h, "note-typing");
    // far too much text: it gets smaller, then the note gets longer
    for _ in 0..8 {
        write(&mut h, " and a lot more words");
    }
    let small = els(&h)[1].clone();
    assert!(small.size() < 20.0 && small.base_size() == 20.0, "{}", small.size());
    assert_eq!(els(&h)[0].height, 250.0);
    for _ in 0..30 {
        write(&mut h, " and a lot more words");
    }
    assert!(els(&h)[0].height > 300.0 && els(&h)[1].size() == 16.0);
    shot(&mut h, "note-long");
    key(&mut h, Key::A, CTRL);
    write(&mut h, "Short");
    assert_eq!((els(&h)[0].height, els(&h)[1].size()), (250.0, 20.0));
    press(&mut h, Key::Escape);
    assert_eq!(h.state().tool, Tool::Select);

    // dragged out: square, and its own colour
    pause(&mut h);
    press(&mut h, Key::N);
    h.get_by_label("background #a5d8ff").click();
    h.run_steps(2);
    drag(&mut h, pos2(900.0, 300.0), pos2(760.0, 380.0));
    let blue = els(&h)[2].clone();
    assert_eq!((blue.x, blue.y, blue.width, blue.height), (760.0, 300.0, 140.0, 140.0));
    assert_eq!(blue.background_color, "#a5d8ff");
    press(&mut h, Key::Escape);
    assert_eq!(els(&h).len(), 3, "a note may be blank");
    assert_eq!(h.state().ed.style.background, "transparent");

    // its text keeps the note's colour
    h.get_by_label("stroke #e03131").click();
    h.run_steps(2);
    press(&mut h, Key::Enter);
    write(&mut h, "Red");
    press(&mut h, Key::Escape);
    let label = els(&h).into_iter().find(|e| e.source_text() == "Red").unwrap();
    assert_eq!(label.stroke_color, "#e03131");
    // a corner scales the text as well
    drag(&mut h, pos2(906.0, 446.0), pos2(1046.0, 586.0));
    let label = els(&h).into_iter().find(|e| e.source_text() == "Red").unwrap();
    assert_eq!((els(&h)[2].width, els(&h)[2].height, label.size()), (280.0, 280.0, 40.0));
    shot(&mut h, "notes");
    // and it's all in the file
    let again = Scene::parse(&h.state().ed.scene.to_file()).unwrap();
    assert_eq!(again.elements[2].base_height(), 280.0);
    for _ in 0..3 {
        key(&mut h, Key::Z, CTRL);
    }
    assert_eq!(els(&h).len(), 3);
}

#[test]
fn a_lasso_selects_what_it_surrounds() {
    let mut h = start();
    for x in [300.0, 500.0, 700.0] {
        press(&mut h, Key::R);
        drag(&mut h, pos2(x, 300.0), pos2(x + 100.0, 400.0));
    }
    menu(&mut h, "Lasso selection");
    assert_eq!(h.state().tool, Tool::Lasso);
    let path = [pos2(280.0, 280.0), pos2(620.0, 270.0), pos2(640.0, 420.0), pos2(290.0, 430.0)];
    h.event(Event::PointerMoved(path[0]));
    h.step();
    button(&mut h, path[0], PointerButton::Primary, true, Modifiers::NONE);
    for p in &path[1..] {
        h.event(Event::PointerMoved(*p));
        h.step();
    }
    assert_eq!(h.state().ed.selected.len(), 2);
    shot(&mut h, "lasso");
    button(&mut h, path[3], PointerButton::Primary, false, Modifiers::NONE);
    assert_eq!(h.state().ed.selected.len(), 2);
    // crossing one doesn't count
    pause(&mut h);
    click(&mut h, pos2(1000.0, 600.0));
    assert!(h.state().ed.selected.is_empty());
    drag_with(&mut h, &[pos2(680.0, 280.0), pos2(820.0, 280.0), pos2(750.0, 430.0)], Modifiers::NONE);
    assert!(h.state().ed.selected.is_empty());
    // the selection moves as usual, and the selection button switches to the lasso
    press(&mut h, Key::V);
    h.get_by_label("Selection (V)").click();
    h.run_steps(2);
    assert_eq!(h.state().tool, Tool::Lasso);
}

#[test]
fn strokes_become_shapes() {
    let mut h = start();
    key(&mut h, Key::X, Modifiers::SHIFT);
    assert_eq!(h.state().tool, Tool::Sketch);
    let stroke = |h: &mut H, pts: &[Pos2]| {
        h.event(Event::PointerMoved(pts[0]));
        h.step();
        button(h, pts[0], PointerButton::Primary, true, Modifiers::NONE);
        for w in pts.windows(2) {
            let n = ((w[1] - w[0]).length() / 6.0).ceil() as usize;
            for i in 1..=n {
                h.event(Event::PointerMoved(w[0] + (w[1] - w[0]) * (i as f32 / n as f32)));
            }
            h.step();
        }
    };
    let up = |h: &mut H, p: Pos2| button(h, p, PointerButton::Primary, false, Modifiers::NONE);
    let rect = [pos2(300.0, 300.0), pos2(500.0, 303.0), pos2(498.0, 420.0), pos2(302.0, 418.0), pos2(301.0, 305.0)];
    stroke(&mut h, &rect);
    assert_eq!(els(&h).len(), 1, "a preview");
    shot(&mut h, "sketch");
    up(&mut h, rect[4]);
    assert_eq!((els(&h)[0].kind.clone(), els(&h)[0].opacity), (Kind::Rectangle, 100.0));
    let round: Vec<Pos2> = (0..=50)
        .map(|i| (i as f32 / 50.0 * std::f32::consts::TAU).sin_cos())
        .map(|(y, x)| pos2(850.0 + x * 80.0, 360.0 + y * 60.0))
        .collect();
    stroke(&mut h, &round);
    up(&mut h, round[50]);
    assert_eq!(els(&h)[1].kind, Kind::Ellipse);
    // a line between them connects them
    let line = [pos2(505.0, 360.0), pos2(765.0, 360.0)];
    stroke(&mut h, &line);
    up(&mut h, line[1]);
    let arrow = els(&h)[2].clone();
    assert_eq!(arrow.kind, Kind::Arrow);
    assert!(arrow.start_binding.is_some() && arrow.end_binding.is_some());
    // a scribble is nothing
    let zigzag = [pos2(400.0, 600.0), pos2(440.0, 690.0), pos2(480.0, 600.0), pos2(520.0, 690.0), pos2(560.0, 600.0)];
    stroke(&mut h, &zigzag);
    up(&mut h, zigzag[4]);
    assert_eq!((els(&h).len(), h.state().tool), (3, Tool::Sketch));
    shot(&mut h, "sketched");
    key(&mut h, Key::Z, CTRL);
    assert_eq!(els(&h).len(), 2);
}

#[test]
fn the_bucket_fills_what_lines_enclose() {
    let mut h = start();
    press(&mut h, Key::R);
    drag(&mut h, pos2(300.0, 250.0), pos2(600.0, 450.0));
    press(&mut h, Key::O);
    drag(&mut h, pos2(500.0, 300.0), pos2(800.0, 550.0));
    press(&mut h, Key::B);
    click(&mut h, pos2(550.0, 400.0));
    assert_eq!(els(&h).len(), 3);
    let paint = els(&h)[0].clone();
    assert_eq!((paint.kind.clone(), paint.background_color.as_str()), (Kind::Line, "#b2f2bb"));
    press(&mut h, Key::B);
    pause(&mut h);
    click(&mut h, pos2(350.0, 300.0));
    assert_eq!(els(&h).len(), 4);
    let img = shot(&mut h, "bucket");
    assert_eq!(img.get_pixel(550, 400).0, [0xb2, 0xf2, 0xbb, 255]);
    assert_eq!(img.get_pixel(320, 400).0, [0xa5, 0xd8, 0xff, 255]);
    assert_eq!(img.get_pixel(700, 500).0, [255, 255, 255, 255]);
    // again: another colour, not another element
    pause(&mut h);
    click(&mut h, pos2(550.0, 400.0));
    assert_eq!(els(&h).len(), 4);
    let colors: Vec<_> = els(&h).iter().map(|e| e.background_color.clone()).collect();
    assert_eq!(colors.iter().filter(|c| *c == "#a5d8ff").count(), 2, "{colors:?}");
    // nothing to fill
    pause(&mut h);
    click(&mut h, pos2(1000.0, 200.0));
    assert_eq!(els(&h).len(), 4);
    assert_eq!(h.state().tool, Tool::Fill);
    shot(&mut h, "bucket-open");
}

#[test]
fn the_laser_leaves_nothing_behind() {
    let mut h = start();
    press(&mut h, Key::K);
    drag(&mut h, pos2(400.0, 300.0), pos2(700.0, 420.0));
    let red = |img: &image::RgbaImage| img.pixels().filter(|p| p.0 == [255, 0, 0, 255]).count();
    let img = shot(&mut h, "laser");
    assert!(red(&img) > 300, "{}", red(&img));
    h.run_steps(80);
    let img = shot(&mut h, "laser-gone");
    assert!(red(&img) < 80, "only the dot: {}", red(&img));
    assert!(els(&h).is_empty() && !h.state().ed.can_undo());
    assert_eq!(h.state().tool, Tool::Laser);
}

#[test]
fn web_pages_are_embedded_by_address() {
    let mut h = start();
    menu(&mut h, "Web embed");
    drag(&mut h, pos2(400.0, 250.0), pos2(750.0, 450.0));
    assert!(matches!(h.state().dialog, Some(Dialog::Address { .. })));
    h.run_steps(3);
    write(&mut h, "javascript:alert(1)");
    h.get_by_label("OK").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_some() && els(&h)[0].link.is_none());
    shot(&mut h, "embed-dialog");
    if let Some(Dialog::Address { text, .. }) = &mut h.state_mut().dialog {
        *text = "example.com/page".into();
    }
    h.run_steps(2);
    h.get_by_label("OK").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    assert_eq!(els(&h)[0].link.as_deref(), Some("https://example.com/page"));
    let file = h.state().ed.scene.to_file();
    assert!(file.contains("\"embeddable\""));
    shot(&mut h, "embed");
}

#[test]
fn the_toolbar_has_the_ticked_tools() {
    let mut h = start();
    h.get_by_label("Bucket fill (B)").click();
    h.run_steps(3);
    assert_eq!(h.state().tool, Tool::Fill);
    h.get_by_label("Laser pointer (K)").click();
    h.run_steps(3);
    assert_eq!(h.state().tool, Tool::Laser);
    // the hand and the eraser go back to what was before
    press(&mut h, Key::E);
    press(&mut h, Key::E);
    assert_eq!(h.state().tool, Tool::Laser);
    // A again changes the arrow
    press(&mut h, Key::A);
    let first = h.state().ed.style.arrow;
    press(&mut h, Key::A);
    assert_ne!(h.state().ed.style.arrow, first);
    shot(&mut h, "arrow-hint");

    // the menu stays open while tools are ticked off
    menu(&mut h, "Tools");
    for tool in ["Bucket fill", "Laser pointer", "Frame tool"] {
        h.get_by_label(tool).click();
        h.run_steps(3);
    }
    shot(&mut h, "menu-tools");
    assert!(h.query_by_label("Bucket fill (B)").is_none());
    h.get_by_label("Frame tool").click();
    h.run_steps(3);
    assert_eq!(h.state().prefs.hidden_tools, [Tool::Fill, Tool::Laser]);
    press(&mut h, Key::Escape);
    h.get_by_label("Frame tool (F)");
    press(&mut h, Key::B);
    assert_eq!(h.state().tool, Tool::Fill, "its key still works");

    // a low window gets several columns, not a toolbar that's cut off
    h.set_size(vec2(900.0, 420.0));
    h.state_mut().prefs.hidden_tools.clear();
    h.run_steps(3);
    let r = h.get_by_label("Laser pointer (K)").rect();
    assert!(r.max.y < 420.0 && r.min.x > 34.0, "{r:?}");
    shot(&mut h, "low-window");
}

#[test]
fn preferences_are_kept() {
    let dir = std::env::temp_dir().join(format!("excalidraw-rs-prefs-{}", new_id()));
    let mut h = start_with(Some(dir.clone()), None);
    menu(&mut h, "Edit");
    h.get_by_label("Preferences Ctrl+K").click();
    h.run_steps(3);
    shot(&mut h, "prefs-appearance");
    h.get_by_label("Dark mode").click();
    h.run_steps(3);
    h.get_by_label("canvas #f5faff").click();
    h.run_steps(3);
    assert!(h.state().prefs.dark);
    assert_eq!(h.state().ed.scene.background(), "#f5faff");
    h.get_by_label("Keyboard shortcuts").click();
    h.run_steps(3);
    shot(&mut h, "prefs-shortcuts");
    system_fonts(&h);
    h.get_by_label("Language").click();
    h.run_steps(3);
    h.get_by_label("Français").click();
    h.run_steps(3);
    h.get_by_label("Fermer").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    menu(&mut h, "Outils");
    h.get_by_label("Losange").click();
    h.run_steps(3);
    drop(h);
    let h = start_with(Some(dir.clone()), None);
    h.get_by_label_contains("Flèche (A)");
    assert!(h.query_by_label_contains("Losange").is_none());
    drop(h);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Any shortcut can be changed, but two things never get the same one.
#[test]
fn shortcuts_can_be_changed() {
    use excalidraw_rs::app::Page;
    use excalidraw_rs::keys::Action;
    let dir = std::env::temp_dir().join(format!("excalidraw-rs-keys-{}", new_id()));
    let mut h = start_with(Some(dir.clone()), None);
    let keys = |h: &H, a: Action| h.state().keys(a);
    let (rectangle, line) = (Action::Tool(Tool::Rectangle), Action::Tool(Tool::Line));
    key(&mut h, Key::Questionmark, Modifiers::SHIFT);
    assert!(matches!(h.state().dialog, Some(Dialog::Preferences(Page::Shortcuts))));
    let change = |h: &mut H, label: &str| {
        h.get_by_label(label).click();
        h.run_steps(3);
        assert!(h.state().recording.action.is_some(), "{label}");
    };
    // Ctrl alone is only the start of it
    change(&mut h, "Rectangle: R");
    key(&mut h, Key::ControlLeft, CTRL);
    assert!(h.state().recording.action.is_some());
    key(&mut h, Key::J, CTRL);
    assert_eq!(keys(&h, rectangle), "Ctrl+J");
    assert!(h.state().recording.action.is_none());

    // what's taken stays with what has it
    change(&mut h, "Line: L");
    press(&mut h, Key::D);
    assert_eq!((keys(&h, line), keys(&h, Action::Tool(Tool::Diamond))), ("L".into(), "D".into()));
    h.get_by_label("D is already used for “Diamond”.");
    shot(&mut h, "keys-taken");
    // Esc leaves it as it is, and the page open
    press(&mut h, Key::Escape);
    assert!(h.state().recording.action.is_none() && h.state().dialog.is_some());
    assert!(h.query_by_label("Use it here instead").is_none());
    // unless it's wanted
    change(&mut h, "Line: L");
    press(&mut h, Key::D);
    h.get_by_label("Use it here instead").click();
    h.run_steps(3);
    assert_eq!((keys(&h, line), keys(&h, Action::Tool(Tool::Diamond))), ("D".into(), String::new()));
    // its own is taken now, so it can't just go back to that
    h.get_by_label("Reset: Diamond").click();
    h.run_steps(3);
    assert_eq!((keys(&h, line), keys(&h, Action::Tool(Tool::Diamond))), ("D".into(), String::new()));
    h.get_by_label("D is already used for “Line”.");

    // some can't be used at all, and don't do what they do otherwise
    change(&mut h, "Ellipse: O");
    for (event, name) in [(Event::Copy, "Ctrl+C"), (Event::Paste("x".into()), "Ctrl+V")] {
        h.event(event);
        h.run_steps(2);
        h.get_by_label(&format!("{name} can't be used as a shortcut here."));
    }
    for k in [Key::Enter, Key::Space, Key::Tab, Key::ArrowLeft] {
        press(&mut h, k);
        assert_eq!(keys(&h, Action::Tool(Tool::Ellipse)), "O", "{k:?}");
        assert!(h.state().recording.action.is_some(), "{k:?}");
    }
    press(&mut h, Key::Backspace);
    assert_eq!(keys(&h, Action::Tool(Tool::Ellipse)), "");
    shot(&mut h, "keys-changed");
    h.get_by_label("Zoom in: Ctrl++").scroll_to_me();
    h.run_steps(5);
    shot(&mut h, "keys-view");
    h.get_by_label("New: Ctrl+N").scroll_to_me();
    h.run_steps(5);
    shot(&mut h, "keys-editor");
    press(&mut h, Key::Escape);
    assert!(h.state().dialog.is_none() && els(&h).is_empty());

    // they do what they say, and the old ones nothing
    for (k, m, tool) in [
        (Key::R, Modifiers::NONE, Tool::Select),
        (Key::O, Modifiers::NONE, Tool::Select),
        (Key::J, CTRL, Tool::Rectangle),
        (Key::D, Modifiers::NONE, Tool::Line),
        (Key::L, Modifiers::NONE, Tool::Line),
    ] {
        key(&mut h, k, m);
        assert_eq!(h.state().tool, tool, "{k:?}");
    }
    h.get_by_label("Rectangle (Ctrl+J)");
    press(&mut h, Key::M);
    assert!(matches!(h.state().dialog, Some(Dialog::Describe)));
    press(&mut h, Key::Escape);
    assert!(h.state().dialog.is_none());
    h.get_by_label("Line (D)");
    h.get_by_label("Diamond");
    drop(h);

    // they're kept
    let mut h = start_with(Some(dir.clone()), None);
    assert_eq!((keys(&h, rectangle), keys(&h, line)), ("Ctrl+J".into(), "D".into()));
    h.state_mut().dialog = Some(Dialog::Preferences(Page::Shortcuts));
    h.run_steps(3);
    h.get_by_label("Reset all shortcuts").click();
    h.run_steps(3);
    assert_eq!((keys(&h, rectangle), keys(&h, line), keys(&h, Action::Tool(Tool::Diamond))), ("R".into(), "L".into(), "D".into()));
    drop(h);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ctrl_k_opens_the_preferences() {
    use excalidraw_rs::app::Page;
    let mut h = start();
    let open = |h: &H| matches!(h.state().dialog, Some(Dialog::Preferences(Page::Appearance)));
    key(&mut h, Key::K, CTRL);
    assert!(open(&h) && h.state().tool == Tool::Select);
    press(&mut h, Key::Escape);
    assert!(h.state().dialog.is_none());
    // from a text as well, which is kept
    press(&mut h, Key::T);
    click(&mut h, pos2(400.0, 300.0));
    write(&mut h, "words");
    key(&mut h, Key::K, CTRL);
    assert!(open(&h));
    assert_eq!(els(&h)[0].text.as_deref(), Some("words"));
}

/// The instructions name the user's shortcut, and can be left out.
#[test]
fn hints_can_be_hidden() {
    use excalidraw_rs::keys::Action;
    let dir = std::env::temp_dir().join(format!("excalidraw-rs-hints-{}", new_id()));
    let mut h = start_with(Some(dir.clone()), None);
    let there = |h: &H, s: &str| h.query_by_label_contains(s).is_some();
    press(&mut h, Key::A);
    assert!(there(&h, "Press A again to change arrow type"));
    h.state_mut().prefs.keys.set(Action::Tool(Tool::Arrow), None);
    h.run_steps(2);
    assert!(there(&h, "Click to start multiple points") && !there(&h, "again to change arrow type"));
    menu(&mut h, "Edit");
    h.get_by_label("Preferences Ctrl+K").click();
    h.run_steps(3);
    h.get_by_label("Toolbar hints").click();
    h.run_steps(3);
    h.get_by_label("Close").click();
    h.run_steps(3);
    assert_eq!(h.state().tool, Tool::Arrow);
    assert!(!there(&h, "Click to start multiple points"));
    shot(&mut h, "no-hints");
    drop(h);
    let mut h = start_with(Some(dir.clone()), None);
    press(&mut h, Key::L);
    assert!(!there(&h, "Click to start multiple points"));
    drop(h);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Mostly to look at: scripts that are written from right to left, or need other fonts.
#[test]
fn other_scripts_are_drawn() {
    use excalidraw_rs::app::Page;
    let mut h = start();
    system_fonts(&h);
    press(&mut h, Key::R);
    drag(&mut h, pos2(400.0, 250.0), pos2(600.0, 400.0));
    for code in ["ar-SA", "he-IL", "hi-IN", "ja-JP", "de-DE"] {
        excalidraw_rs::lang::set(code);
        h.state_mut().prefs.language = code.into();
        shot(&mut h, &format!("lang-{code}"));
    }
    h.state_mut().dialog = Some(Dialog::Preferences(Page::Language));
    shot(&mut h, "prefs-language");
    excalidraw_rs::lang::set("ar-SA");
    h.state_mut().dialog = Some(Dialog::ClearCanvas);
    shot(&mut h, "lang-ar-clear");
}

/// Nothing shows in English that has a translation, and every language can be drawn.
#[test]
fn every_language_has_all_pages() {
    use excalidraw_rs::app::Page;
    let dir = std::env::temp_dir().join(format!("excalidraw-rs-languages-{}", new_id()));
    let mut h = start_with(Some(dir.clone()), None);
    system_fonts(&h);
    for l in &excalidraw_rs::lang::LANGUAGES[1..] {
        excalidraw_rs::lang::set(l.code);
        h.state_mut().prefs.language = l.code.into();
        h.state_mut().dialog = Some(Dialog::Preferences(Page::Ai));
        shot(&mut h, &format!("ai-{}", l.code));
        // long words don't make the page wider
        let get = h.get_by_label(excalidraw_rs::lang::t("app.get_key", "")).rect().right();
        let close = h.get_by_label(excalidraw_rs::lang::t("buttons.close", "")).rect().right();
        assert!(get < close && close < 1095.0, "{}: {get} {close}", l.code);
        if matches!(l.code, "ar-SA" | "he-IL" | "de-DE" | "hu-HU" | "ja-JP" | "ru-RU") {
            h.state_mut().dialog = Some(Dialog::Preferences(Page::Shortcuts));
            shot(&mut h, &format!("keys-{}", l.code));
            h.state_mut().dialog = Some(Dialog::Unsaved(Next::Close));
            shot(&mut h, &format!("unsaved-{}", l.code));
        }
    }
    drop(h);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn pictures_are_the_same_wherever_they_are() {
    let mut h = start();
    h.set_pixels_per_point(1.25);
    h.run_steps(3);
    press(&mut h, Key::N);
    click(&mut h, pos2(850.0, 300.0));
    press(&mut h, Key::Escape);
    press(&mut h, Key::Escape);
    h.event(Event::PointerMoved(pos2(300.0, 700.0)));
    let id = els(&h)[0].id.clone();
    let mut views = vec![];
    // the date goes across the middle of the window, pixel by pixel
    for i in 0..24 {
        let y = 175.0 + i as f64 * 0.8;
        h.state_mut().ed.edit(&id, |e| e.y = y);
        h.run_steps(2);
        let img = shot(&mut h, "moved");
        let (x, y) = (906, 380 + i);
        views.push(image::imageops::crop_imm(&img, x, y, 314, 140).to_image());
    }
    for (i, v) in views.iter().enumerate() {
        assert!(*v == views[0], "differs when moved by {i} pixels");
    }
}

#[test]
fn ai_apps_can_be_set_up_and_kept_out() {
    let dir = std::env::temp_dir().join(format!("excalidraw-rs-ai-{}", new_id()));
    let mut h = start_with(Some(dir.clone()), None);
    assert!(h.state().link.is_some());
    menu(&mut h, "Edit");
    h.get_by_label("Preferences Ctrl+K").click();
    h.run_steps(3);
    h.get_by_label("AI").click();
    h.run_steps(3);
    // the look at what's installed comes from another thread
    let until = |h: &mut H, done: &dyn Fn(&App) -> bool| {
        for _ in 0..200 {
            std::thread::sleep(std::time::Duration::from_millis(5));
            h.step();
            if done(h.state()) {
                return;
            }
        }
        panic!("it never came");
    };
    until(&mut h, &|a| a.connections.as_ref().unwrap().statuses.is_some());
    std::thread::sleep(std::time::Duration::from_millis(100));
    h.run_steps(3);
    let links = |h: &mut H, f: &dyn Fn(&mut Connections)| f(h.state_mut().connections.as_mut().unwrap());
    let missing = Some([Status::Missing; 4]);
    links(&mut h, &|c| assert_eq!(c.statuses, missing, "nothing is installed in the test's folder"));
    links(&mut h, &|c| c.statuses = Some([Status::Connected, Status::Ready, Status::Missing, Status::Moved]));
    h.run_steps(3);
    h.get_by_label("Connect Claude chats").scroll_to_me();
    h.run_steps(20);
    h.get_by_label("Connect Claude chats").click();
    h.run_steps(3);
    let made = std::fs::read(h.state().connections.as_ref().unwrap().extension_path()).unwrap();
    assert!(made.starts_with(b"PK"));
    shot(&mut h, "ai-apps");
    h.get_by_label("Fix VS Code").scroll_to_me();
    h.run_steps(20);
    h.get_by_label("Fix VS Code").click();
    h.run_steps(3);
    h.get_by_label_contains("Now confirm it in VS Code");
    // without Claude Code there's nothing to disconnect from
    h.get_by_label("Disconnect Claude Code").scroll_to_me();
    h.run_steps(20);
    h.get_by_label("Disconnect Claude Code").click();
    until(&mut h, &|a| a.connections.as_ref().unwrap().busy.is_none());
    links(&mut h, &|c| assert!(matches!(&c.note, Some((Client::Code, Err(_))))));
    until(&mut h, &|a| a.connections.as_ref().unwrap().statuses == Some([Status::Missing; 4]));
    h.run_steps(5);
    h.get_by_label("Set up by hand").scroll_to_me();
    h.run_steps(20);
    h.get_by_label("Set up by hand").click();
    h.run_steps(20);
    h.get_by_label_contains("Any app that supports MCP");
    shot(&mut h, "ai-apps-by-hand");
    h.get_by_label("Let AI apps see and change drawings").scroll_to_me();
    h.run_steps(20);
    h.get_by_label("Let AI apps see and change drawings").click();
    h.run_steps(3);
    assert!(h.state().link.is_none());
    h.get_by_label("Close").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    drop(h);
    // and that's remembered
    let mut h = start_with(Some(dir.clone()), None);
    assert!(h.state().link.is_none());

    // a drawing in progress isn't interrupted, and comes in view if it's elsewhere
    h.state_mut().prefs.refuse_agents = false;
    let ctx = h.ctx.clone();
    h.state_mut().allow_agents(&ctx, true);
    press(&mut h, Key::R);
    h.event(Event::PointerMoved(pos2(500.0, 300.0)));
    h.step();
    button(&mut h, pos2(500.0, 300.0), PointerButton::Primary, true, Modifiers::NONE);
    h.event(Event::PointerMoved(pos2(600.0, 400.0)));
    h.step();
    let to = dir.clone();
    let asked = std::thread::spawn(move || {
        let args = serde_json::json!({ "elements": [{ "type": "ellipse", "id": "far", "x": 9000, "y": 9000 }] });
        excalidraw_rs::link::ask(&to, "add_elements", &args, "Claude")
    });
    for _ in 0..30 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        h.step();
    }
    assert_eq!(els(&h).len(), 1);
    assert!(!asked.is_finished());
    button(&mut h, pos2(600.0, 400.0), PointerButton::Primary, false, Modifiers::NONE);
    for _ in 0..200 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        h.step();
        if asked.is_finished() {
            break;
        }
    }
    assert!(asked.join().unwrap().unwrap().is_ok());
    let far = shape::scene_bounds(h.state().ed.get("far").unwrap());
    assert!(h.state().canvas.view_bounds().contains_bounds(&far));
    shot(&mut h, "ai-changed");
    drop(h);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A service on this computer that lists two models, and answers with a diagram.
fn ai_service() -> String {
    use std::io::{BufRead, BufReader, Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/v1", l.local_addr().unwrap());
    std::thread::spawn(move || {
        for s in l.incoming() {
            let mut s = s.unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let (mut first, mut size) = (String::new(), 0);
            r.read_line(&mut first).unwrap();
            loop {
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                if line.trim().is_empty() {
                    break;
                }
                if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                    size = n.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; size];
            r.read_exact(&mut body).unwrap();
            let asked = String::from_utf8(body).unwrap();
            let diagram = if asked.contains("with milk") {
                "flowchart TD\nA([Boil water]) --> B{Hot?}\nB -->|yes| C[Pour]\nB -->|no| A\nC --> D[Add milk]"
            } else {
                "```mermaid\n---\ntitle: Tea\n---\nflowchart TD\nA([Boil water]) --> B{Hot?}\nB -->|yes| C[Pour]\nB -->|no| A\nclassDef a fill:#a5d8ff\nclass A a\n```"
            };
            let answer = if first.starts_with("GET") {
                serde_json::json!({ "data": [{ "id": "llama" }, { "id": "mistral" }] })
            } else {
                serde_json::json!({ "choices": [{ "finish_reason": "stop", "message": { "content": diagram } }] })
            };
            let answer = answer.to_string();
            write!(s, "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}", answer.len()).unwrap();
        }
    });
    address
}

#[test]
fn a_description_becomes_a_diagram() {
    let wait = |h: &mut H, done: &dyn Fn(&App) -> bool| {
        for _ in 0..500 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            h.step();
            if done(h.state()) {
                return h.run_steps(3);
            }
        }
        panic!("it never came: {:?}", h.state().describe.problem);
    };
    let dir = std::env::temp_dir().join(format!("excalidraw-rs-text-{}", new_id()));
    let mut h = start_with(Some(dir.clone()), None);
    menu(&mut h, "Text to diagram (M)");
    h.get_by_label_contains("First choose an AI service");
    shot(&mut h, "describe-first");
    menu(&mut h, "Preferences (AI)");
    shot(&mut h, "prefs-ai");

    // the key is typed, and saved so that nobody can read it
    let field = h.get_by_role(egui::accesskit::Role::PasswordInput).rect().center();
    click(&mut h, field);
    write(&mut h, "sk-very-secret");
    menu(&mut h, "Save key");
    h.get_by_label_contains(if cfg!(windows) { "encrypted by Windows" } else { "encrypted by Linux" });
    let saved = std::fs::read_to_string(dir.join("settings.json")).unwrap();
    assert!(saved.contains("\"Claude\"") && !saved.contains("very-secret"));
    h.get_by_label("Remove").click();
    h.run_steps(3);
    assert!(!h.state().prefs.ai.has_key());

    let ai = &mut h.state_mut().prefs.ai;
    ai.service = excalidraw_rs::ai::Service::Compatible;
    ai.set_address(&ai_service());
    h.run_steps(3);
    h.get_by_label("Choose").click();
    wait(&mut h, &|a| a.describe.models.is_some());
    shot(&mut h, "prefs-models");
    menu(&mut h, "mistral");
    assert_eq!(h.state().prefs.ai.model(), "mistral");
    menu(&mut h, "Close");

    press(&mut h, Key::R);
    drag(&mut h, pos2(400.0, 200.0), pos2(600.0, 320.0));
    menu(&mut h, "Text to diagram (M)");
    write(&mut h, "How to make tea");
    shot(&mut h, "describe");
    press(&mut h, Key::Enter);
    wait(&mut h, &|a| a.describe.making.is_none());
    assert_eq!((h.state().describe.said.len(), &h.state().describe.problem), (2, &None));
    shot(&mut h, "describe-answer");

    // it can be changed, before it's put in the drawing
    write(&mut h, "with milk");
    press(&mut h, Key::Enter);
    wait(&mut h, &|a| a.describe.making.is_none());
    assert!(h.state().describe.code().contains("Add milk"));
    shot(&mut h, "describe-changed");
    assert_eq!(els(&h).len(), 1);
    let first = h.get_all_by_label("Insert").next().unwrap().rect().center();
    click(&mut h, first);
    assert!(h.state().dialog.is_none());
    // the first one: a title, three shapes with labels, and three arrows of which two have one
    assert_eq!(els(&h).len(), 1 + 1 + 6 + 5);
    shot(&mut h, "described");
    key(&mut h, Key::Z, CTRL);
    assert_eq!(els(&h).len(), 1);

    // what was said is still there, and can go on by hand, where there's an example first
    menu(&mut h, "Text to diagram (M)");
    menu(&mut h, "Mermaid to Excalidraw");
    assert!(h.state().describe.code().contains("Go shopping"));
    shot(&mut h, "mermaid-example");
    h.state_mut().describe.mermaid.clear();
    h.run_steps(3);
    shot(&mut h, "mermaid-empty");
    h.get_all_by_label("Text to diagram").last().unwrap().click();
    h.run_steps(3);
    h.get_by_label("with milk");
    h.get_all_by_label("View as Mermaid").last().unwrap().click();
    h.run_steps(3);
    assert!(h.state().describe.by_hand && h.state().describe.mermaid.contains("Add milk"));
    h.state_mut().describe.mermaid = "sequenceDiagram\nA->>B: Hi\nB-->>A: Hello\nwhat".into();
    h.run_steps(3);
    h.get_by_label_contains("Mermaid syntax error: 4 | what");
    shot(&mut h, "mermaid-wrong");
    h.state_mut().describe.mermaid = "sequenceDiagram\nactor A as Ann\nA->>B: Hi\nB-->>A: Hello".into();
    h.run_steps(3);
    shot(&mut h, "mermaid");
    menu(&mut h, "Insert");
    assert!(h.state().dialog.is_none() && els(&h).iter().any(|e| e.kind == Kind::Arrow));
    drop(h);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Finds out about a new version, whose download fails, from a server of its own.
#[test]
fn updates_are_offered() {
    use excalidraw_rs::update::{State, Updates};
    use std::io::{BufRead, BufReader, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    let release = serde_json::json!({ "tag_name": "v99.1.0", "assets": [{ "name": "a-portable.zip", "size": 10,
        "digest": format!("sha256:{}", "0".repeat(64)), "browser_download_url": format!("{at}/file") }] });
    std::thread::spawn(move || {
        for s in l.incoming() {
            let mut s = s.unwrap();
            let lines = BufReader::new(s.try_clone().unwrap()).lines().map_while(Result::ok);
            let head: Vec<String> = lines.take_while(|l| !l.is_empty()).collect();
            let body = if head[0].contains("/latest") { release.to_string() } else { "no".into() };
            let _ = write!(s, "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
        }
    });
    let dir = std::env::temp_dir().join(format!("excalidraw-rs-offered-{}", new_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut h = start_with(Some(dir.clone()), None);
    let wait = |h: &mut H, until: &dyn Fn(&State) -> bool| {
        for _ in 0..500 {
            h.run_steps(2);
            if until(&h.state().updates.as_ref().unwrap().state) {
                h.run_steps(3);
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("nothing happened");
    };
    // turned off, it doesn't look by itself
    h.state_mut().prefs.no_update_check = true;
    h.state_mut().updates = Some(Updates::of(dir.join("app.exe"), &format!("{at}/latest")));
    h.run_steps(5);
    assert!(matches!(h.state().updates.as_ref().unwrap().state, State::Idle));
    // the help menu does it right away
    menu(&mut h, "Help");
    shot(&mut h, "help");
    h.get_by_label("Report an issue");
    h.get_by_label("Donate");
    h.get_by_label("Check for updates").click();
    wait(&mut h, &|s| matches!(s, State::Available(_)));
    assert!(matches!(h.state().dialog, Some(Dialog::Preferences(excalidraw_rs::app::Page::Updates))));
    h.state_mut().dialog = None;
    h.run_steps(3);
    menu(&mut h, "Help");
    assert_eq!(h.query_all_by_label("Update to 99.1.0").count(), 2);
    shot(&mut h, "help-newer");
    press(&mut h, Key::Escape);
    h.state_mut().updates = Some(Updates::of(dir.join("app.exe"), &format!("{at}/latest")));
    h.state_mut().dialog = Some(Dialog::Preferences(excalidraw_rs::app::Page::Updates));
    h.run_steps(3);
    shot(&mut h, "updates-idle");
    h.get_by_label("Check for updates automatically").click();
    h.run_steps(3);
    assert!(!h.state().prefs.no_update_check);
    h.get_by_label("Close").click();
    wait(&mut h, &|s| matches!(s, State::Available(_)));
    assert!(h.state().dialog.is_none(), "it doesn't get in the way");
    shot(&mut h, "updates-offered");
    h.get_by_label("Update to 99.1.0").click();
    h.run_steps(3);
    h.get_by_label("Version 99.1.0 is available");
    shot(&mut h, "updates-available");
    h.get_by_label("Update").click();
    wait(&mut h, &|s| matches!(s, State::Failed(..)));
    h.get_by_label("The download was damaged. Try again.");
    shot(&mut h, "updates-failed");
    h.get_by_label("Retry").click();
    h.run_steps(1);
    wait(&mut h, &|s| matches!(s, State::Failed(..)));

    // restarting asks about unsaved changes first. Closing later, for another reason, doesn't install it
    let restarts = |h: &H| h.state().updates.as_ref().unwrap().restart;
    let u = h.state_mut().updates.as_mut().unwrap();
    let State::Failed(_, Some(release)) = std::mem::replace(&mut u.state, State::Idle) else { panic!() };
    u.state = State::Ready { release, start: dir.join("app.exe") };
    h.state_mut().dialog = None;
    press(&mut h, Key::R);
    drag(&mut h, pos2(400.0, 300.0), pos2(500.0, 380.0));
    h.get_by_label("Update to 99.1.0").click();
    h.run_steps(3);
    shot(&mut h, "updates-ready");
    h.get_by_label("Restart now").click();
    h.run_steps(3);
    assert!(restarts(&h) && matches!(h.state().dialog, Some(Dialog::Unsaved(Next::Quit))));
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    let ctx = h.ctx.clone();
    h.state_mut().leave(&ctx, Next::Quit);
    assert!(!restarts(&h));
    h.run_steps(2);
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    h.get_by_label("Update to 99.1.0").click();
    h.run_steps(3);
    h.get_by_label("Restart now").click();
    h.run_steps(3);
    h.get_by_label("Don't save").click();
    let mut sent = vec![];
    for _ in 0..4 {
        h.step();
        sent.extend(h.output().viewport_output.values().flat_map(|v| v.commands.clone()));
    }
    assert!(restarts(&h) && sent.contains(&egui::ViewportCommand::Close));

    // the drawings that were open are there again, once
    let paths = ["one", "two"].map(|n| dir.join(format!("{n}.excalidraw")));
    for p in &paths {
        std::fs::write(p, r##"{"type":"excalidraw","version":2,"elements":[]}"##).unwrap();
    }
    h.state_mut().prefs.reopen = vec![paths[0].clone(), dir.join("gone.excalidraw"), paths[1].clone()];
    // it closes as always, or what was drawn would be recovered
    h.state_mut().updates = None;
    leave(&mut h);
    drop(h);
    let h = start_with(Some(dir.clone()), None);
    assert_eq!((h.state().tab_count(), h.state().path.as_ref()), (2, Some(&paths[1])));
    assert!(h.state().prefs.reopen.is_empty());
    drop(h);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Presses the buttons for what's really on this computer. Opens VS Code and a folder,
/// so it only runs when asked to. PROGRAM is the program to connect.
#[test]
#[ignore]
fn real_ai_apps_are_offered_the_connection() {
    let dir = std::env::temp_dir().join("excalidraw-rs-real");
    let mut h = start_with(Some(dir.clone()), None);
    let mut c = Connections::new(excalidraw_rs::connect::Places::usual().unwrap(), &dir);
    c.program = std::env::var("PROGRAM").unwrap().into();
    c.look(&h.ctx);
    h.state_mut().connections = Some(c);
    h.state_mut().dialog = Some(Dialog::Preferences(excalidraw_rs::app::Page::Ai));
    for _ in 0..50 {
        std::thread::sleep(std::time::Duration::from_millis(20));
        h.step();
    }
    println!("{:?}", h.state().connections.as_ref().unwrap().statuses);
    for b in ["Connect VS Code", "Connect Claude chats"] {
        h.get_by_label(b).click();
        h.run_steps(5);
        println!("{:?}", h.state().connections.as_ref().unwrap().note);
        shot(&mut h, &b.replace(' ', "-"));
    }
}

/// As in the original: grey, and equally thin at every zoom.
#[test]
fn frames_have_a_thin_grey_line() {
    let mut h = start();
    press(&mut h, Key::F);
    drag(&mut h, pos2(500.0, 250.0), pos2(900.0, 550.0));
    press(&mut h, Key::Escape);
    h.state_mut().ed.selected.clear();
    for dark in [false, true] {
        h.state_mut().prefs.dark = dark;
        let color::Rgba(r, g, b, _) = color::resolve("#bbb", dark);
        for zoom in [0.5, 1.0, 3.0] {
            h.state_mut().canvas.zoom_to(zoom);
            h.run_steps(3);
            let edge = h.state().canvas.to_screen([els(&h)[0].x, els(&h)[0].y + 150.0]);
            let img = shot(&mut h, &format!("frame-{dark}-{zoom}"));
            let line = |x: &i32| img.get_pixel(*x as u32, edge.y as u32).0[..3] == [r, g, b];
            let x = edge.x.round() as i32;
            assert_eq!((x - 12..x + 12).filter(line).count(), 2, "dark: {dark}, zoom: {zoom}");
            // the name is there for clicks as it's shown
            let hit = |x: f32, y: f32| {
                let c = &h.state().canvas;
                let at = c.to_scene(c.to_screen([els(&h)[0].x, els(&h)[0].y]) + vec2(x, y));
                h.state().ed.hit(at, 6.0 / c.zoom).is_some()
            };
            assert!(hit(20.0, -14.0) && !hit(20.0, -30.0) && !hit(80.0, -14.0), "zoom: {zoom}");
        }
    }
}

#[test]
fn frames_are_renamed() {
    let mut h = start();
    press(&mut h, Key::F);
    drag(&mut h, pos2(500.0, 250.0), pos2(900.0, 550.0));
    press(&mut h, Key::Escape);
    let name = |h: &H| els(h)[0].name.clone();
    let twice = |h: &mut H, at: Pos2| {
        pause(h);
        click(h, at);
        click(h, at);
        h.run_steps(3);
    };
    let on_name = pos2(515.0, 238.0);
    twice(&mut h, on_name);
    assert!(h.state().canvas.editing.is_some());
    shot(&mut h, "name-selected");
    // all of it is selected, letters aren't shortcuts, and Enter ends it
    write(&mut h, " Sign in ");
    shot(&mut h, "name-typed");
    press(&mut h, Key::Enter);
    assert!(h.state().canvas.editing.is_none());
    assert_eq!((name(&h).as_deref(), els(&h).len(), h.state().tool), (Some("Sign in"), 1, Tool::Select));
    shot(&mut h, "name-done");
    // in one step
    key(&mut h, Key::Z, CTRL);
    assert_eq!(name(&h), None);
    key(&mut h, Key::Z, CTRL | Modifiers::SHIFT);
    assert_eq!(name(&h).as_deref(), Some("Sign in"));
    // a click beside it ends it as well, and zooming doesn't move the name away
    h.state_mut().canvas.zoom_to(2.0);
    h.run_steps(3);
    let at = h.state().canvas.to_screen([els(&h)[0].x, els(&h)[0].y]) + vec2(15.0, -12.0);
    twice(&mut h, at);
    write(&mut h, "Home");
    click(&mut h, at + vec2(200.0, 150.0));
    h.run_steps(3);
    assert!(h.state().canvas.editing.is_none());
    assert_eq!(name(&h).as_deref(), Some("Home"));
    // without a name it's a frame again, and nothing changes if nothing's typed
    twice(&mut h, at);
    press(&mut h, Key::Backspace);
    press(&mut h, Key::Escape);
    assert_eq!((name(&h), els(&h).len()), (None, 1));
    twice(&mut h, at);
    press(&mut h, Key::Escape);
    assert_eq!((name(&h), els(&h).len()), (None, 1));
    h.state_mut().prefs.dark = true;
    twice(&mut h, at);
    write(&mut h, "A name that's longer than the one before");
    shot(&mut h, "name-dark");
    press(&mut h, Key::Escape);
    // elsewhere in it, a text begins as before
    twice(&mut h, at + vec2(200.0, 150.0));
    assert_eq!(els(&h).len(), 2);
}

#[test]
fn held_keys_count_without_moving_the_mouse() {
    let mut h = start();
    let size = |h: &H| {
        let e = &els(h)[0];
        [e.x, e.y, e.width, e.height].map(f64::round)
    };
    let hold = |h: &mut H, m: Modifiers| {
        h.event(Event::ModifiersChanged(m));
        h.step();
    };
    let begin = |h: &mut H, a: Pos2, b: Pos2| {
        h.event(Event::PointerMoved(a));
        h.step();
        button(h, a, PointerButton::Primary, true, Modifiers::NONE);
        h.event(Event::PointerMoved(b));
        h.step();
    };
    press(&mut h, Key::R);
    let (a, b) = (pos2(500.0, 300.0), pos2(600.0, 360.0));
    begin(&mut h, a, b);
    let [x, y, w, t] = size(&h);
    assert_eq!([w, t], [100.0, 60.0]);
    // from the middle, and back
    hold(&mut h, Modifiers::ALT);
    assert_eq!(size(&h), [x - 100.0, y - 60.0, 200.0, 120.0]);
    hold(&mut h, Modifiers::ALT | Modifiers::SHIFT);
    assert_eq!(size(&h), [x - 100.0, y - 100.0, 200.0, 200.0]);
    hold(&mut h, Modifiers::SHIFT);
    assert_eq!(size(&h), [x, y, 100.0, 100.0]);
    hold(&mut h, Modifiers::NONE);
    assert_eq!(size(&h), [x, y, 100.0, 60.0]);
    button(&mut h, b, PointerButton::Primary, false, Modifiers::NONE);
    h.run_steps(2);
    // once it's drawn, keys don't change it
    hold(&mut h, Modifiers::ALT);
    hold(&mut h, Modifiers::NONE);
    assert_eq!(size(&h), [x, y, 100.0, 60.0]);
    // the same when resizing
    let corner = h.state().canvas.to_screen([x + w, y + t]) + vec2(4.0, 4.0);
    begin(&mut h, corner, corner + vec2(20.0, 10.0));
    assert_eq!(size(&h), [x, y, 120.0, 70.0]);
    hold(&mut h, Modifiers::ALT);
    assert_eq!(size(&h), [x - 20.0, y - 10.0, 140.0, 80.0]);
    button(&mut h, corner + vec2(20.0, 10.0), PointerButton::Primary, false, Modifiers::ALT);
}

/// Three frames beside each other, each with a shape of its own colour in it.
fn with_slides() -> H {
    let mut h = start();
    for (i, (name, color)) in [("One", "#ff0000"), ("Two", "#00ff00"), ("Three", "#0000ff")].into_iter().enumerate() {
        let x = 100.0 + 400.0 * i as f64;
        let id = format!("f{}", i + 1);
        let ed = &mut h.state_mut().ed;
        ed.add(Element {
            id: format!("r{}", i + 1), x: x + 50.0, y: 250.0, width: 200.0, height: 80.0, frame_id: Some(id.clone()),
            background_color: color.into(), stroke_color: color.into(), roughness: 0.0,
            ..Element::new(Kind::Rectangle)
        });
        ed.add(Element { id, x, y: 200.0, width: 320.0, height: 180.0, name: Some(name.into()), ..Element::new(Kind::Frame) });
        ed.commit();
    }
    h.run_steps(2);
    h
}

fn full_screen(h: &H) -> Option<bool> {
    let out = h.output().viewport_output.values().flat_map(|v| v.commands.clone());
    out.rev().find_map(|c| if let egui::ViewportCommand::Fullscreen(on) = c { Some(on) } else { None })
}

#[test]
fn frames_are_presented() {
    let mut h = with_slides();
    let before = (els(&h), h.state().canvas.view());
    h.state_mut().ed.selected = ["r2".to_string()].into();
    h.key_down(Key::F5);
    h.step();
    assert_eq!(full_screen(&h), Some(true));
    h.key_up(Key::F5);
    h.run_steps(2);
    assert_eq!(h.state().presented(), Some("f2"), "it starts where the selection is");
    assert!(h.state().ed.selected.is_empty());
    assert!(h.query_by_label("2 / 3").is_some() && h.query_by_label("File").is_none());
    // the frame is as wide as fits, and there's nothing of the others beside it
    let img = shot(&mut h, "presentation");
    assert_eq!(img.get_pixel(720, 300).0[..3], [0, 255, 0]);
    let only_green = img.pixels().all(|p| !(p.0[0] > 200 && p.0[1] < 60) && !(p.0[2] > 200 && p.0[0] < 60 && p.0[1] < 60));
    assert!(only_green);

    for (k, slide) in [
        (Key::ArrowRight, "f3"), (Key::Space, "f3"), (Key::PageUp, "f2"), (Key::ArrowLeft, "f1"), (Key::ArrowLeft, "f1"),
        (Key::PageDown, "f2"), (Key::End, "f3"), (Key::Home, "f1"), (Key::Enter, "f2"), (Key::Backspace, "f1"),
    ] {
        press(&mut h, k);
        assert_eq!(h.state().presented(), Some(slide), "after {k:?}");
    }
    // the bar
    h.get_by_label("Next slide").click();
    h.run_steps(2);
    assert_eq!(h.state().presented(), Some("f2"));
    press(&mut h, Key::Space);
    assert_eq!(h.state().presented(), Some("f3"), "the button that was clicked doesn't hear it as well");

    // it stays under the mouse, goes when that rests elsewhere, and comes back
    h.run_steps(200);
    assert!(h.query_by_label("3 / 3").is_some());
    h.event(Event::PointerMoved(pos2(300.0, 320.0)));
    h.run_steps(200);
    assert!(h.query_by_label("3 / 3").is_none());
    h.event(Event::PointerMoved(pos2(300.0, 300.0)));
    h.run_steps(2);
    assert!(h.query_by_label("3 / 3").is_some());

    // nothing changes anything
    for k in [Key::Delete, Key::R, Key::D] {
        press(&mut h, k);
    }
    key(&mut h, Key::A, CTRL);
    key(&mut h, Key::Z, CTRL);
    drag(&mut h, pos2(400.0, 300.0), pos2(700.0, 400.0));
    assert_eq!(h.state().presented(), Some("f3"));
    h.key_down(Key::Escape);
    h.step();
    assert_eq!(full_screen(&h), Some(false));
    h.key_up(Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().presented(), None);
    assert!(h.query_by_label("File").is_some());
    assert_eq!((els(&h), h.state().canvas.view()), before);
    assert_eq!(h.state().tool, Tool::Select);
    assert!(h.state().ed.selected.contains("r2"));
}

#[test]
fn a_click_points_or_goes_on() {
    let mut h = with_slides();
    press(&mut h, Key::F5);
    click(&mut h, pos2(600.0, 300.0));
    assert_eq!((h.state().presented(), h.state().tool), (Some("f1"), Tool::Laser));
    press(&mut h, Key::K);
    pause(&mut h);
    click(&mut h, pos2(600.0, 300.0));
    assert_eq!(h.state().presented(), Some("f2"));
    press(&mut h, Key::K);
    assert_eq!(h.state().tool, Tool::Laser);
    h.get_by_label("End presentation (Esc)").click();
    h.run_steps(2);
    assert_eq!((h.state().presented(), h.state().tool), (None, Tool::Select));
    // opening something ends it
    press(&mut h, Key::F5);
    h.state_mut().new_tab();
    h.run_steps(2);
    assert_eq!(h.state().presented(), None);
}

#[test]
fn slides_are_listed_and_put_in_order() {
    let mut h = with_slides();
    h.get_by_label("Slides (F4)").click();
    h.run_steps(6);
    let at = |h: &H, label: &str| h.get_by_label(label).rect();
    let img = shot(&mut h, "slides");
    let c = at(&h, "2 Two").center_top() + vec2(0.0, 40.0);
    assert_eq!(img.get_pixel(c.x as u32, c.y as u32).0[..3], [0, 255, 0], "it's a picture of the frame");

    // a click goes to it
    let p = at(&h, "3 Three").center();
    click(&mut h, p);
    assert!(h.state().ed.selected.contains("f3"));
    let view = h.state().canvas.view_bounds();
    assert!(view.contains_bounds(&shape::unrotated_bounds(&h.state().ed.get("f3").unwrap().clone())));
    pause(&mut h);

    // the last one to the top
    let (from, to) = (at(&h, "3 Three").center(), at(&h, "1 One").center_top() + vec2(0.0, 5.0));
    drag(&mut h, from, to);
    pause(&mut h);
    let order = |h: &H| h.state().slides().iter().map(|f| f.id.clone()).collect::<Vec<_>>().join(" ");
    assert_eq!(order(&h), "f3 f1 f2");
    assert!(h.query_by_label("1 Three").is_some());
    let again = Scene::parse(&h.state().ed.scene.to_file()).unwrap();
    let ids: Vec<_> = excalidraw_rs::present::slides(&again.elements).iter().map(|f| f.id.clone()).collect();
    assert_eq!(ids, ["f3", "f1", "f2"], "it's in the file");
    // it's one step, and dropping one where it was is none
    let was = els(&h);
    let r = at(&h, "2 One");
    drag(&mut h, r.center(), r.center() + vec2(0.0, 12.0));
    assert_eq!(els(&h), was);
    key(&mut h, Key::Z, CTRL);
    assert_eq!(order(&h), "f1 f2 f3");
    pause(&mut h);

    // a new name
    let p = at(&h, "2 Two").center();
    click(&mut h, p);
    click(&mut h, p);
    h.run_steps(2);
    write(&mut h, "Plan r");
    press(&mut h, Key::Enter);
    assert_eq!(h.state().ed.get("f2").unwrap().name.as_deref(), Some("Plan r"));
    assert_eq!(h.state().tool, Tool::Select, "the letters weren't shortcuts");
    pause(&mut h);
    click(&mut h, p);
    click(&mut h, p);
    h.run_steps(2);
    write(&mut h, "no");
    press(&mut h, Key::Escape);
    assert_eq!(h.state().ed.get("f2").unwrap().name.as_deref(), Some("Plan r"));
    assert!(h.state().ed.selected.contains("f2"), "Esc only ended the typing");

    h.get_by_label("Start presentation").click();
    h.run_steps(2);
    assert_eq!(h.state().presented(), Some("f2"));
}

#[test]
fn slides_make_room_for_the_one_being_dragged() {
    let mut h = with_slides();
    h.get_by_label("Slides (F4)").click();
    h.run_steps(6);
    let at = |h: &H, name: &str| h.get_by_label_contains(name).rect();
    let homes = ["1 One", "2 Two", "3 Three"].map(|n| at(&h, n));
    let (from, to) = (homes[0].center(), homes[1].center() + vec2(-30.0, 10.0));
    let was = els(&h);
    let pick_up = |h: &mut H| {
        h.event(Event::PointerMoved(from));
        h.step();
        button(h, from, PointerButton::Primary, true, Modifiers::NONE);
        for i in 1..=5 {
            h.event(Event::PointerMoved(from + (to - from) * (i as f32 / 5.0)));
            h.step();
        }
    };
    pick_up(&mut h);
    h.step();
    // it's at the mouse, and the second one on its way to the first place
    assert!((at(&h, "One").center() - to).length() < 1.0, "{:?} isn't at {to:?}", at(&h, "One"));
    let between = at(&h, "Two").top();
    assert!(between > homes[0].top() + 1.0 && between < homes[1].top() - 1.0, "{between}");
    pause(&mut h);
    assert_eq!((at(&h, "1 Two").top(), at(&h, "3 Three").top()), (homes[0].top(), homes[2].top()));
    assert_eq!(els(&h), was, "nothing is changed yet");
    shot(&mut h, "slide-dragged");
    // Esc puts it back, and leaves the selection
    h.state_mut().ed.selected = ["r2".to_string()].into();
    press(&mut h, Key::Escape);
    pause(&mut h);
    button(&mut h, to, PointerButton::Primary, false, Modifiers::NONE);
    pause(&mut h);
    assert_eq!(["1 One", "2 Two", "3 Three"].map(|n| at(&h, n)), homes);
    assert_eq!(els(&h), was);
    assert!(h.state().ed.selected.contains("r2"));
    // let go, it glides to its place
    pick_up(&mut h);
    button(&mut h, to, PointerButton::Primary, false, Modifiers::NONE);
    h.step();
    let settling = at(&h, "2 One").left();
    assert!(settling < homes[1].left() - 1.0 && settling > homes[1].left() - 30.0, "{settling}");
    pause(&mut h);
    assert_eq!(at(&h, "2 One"), homes[1]);
    let order: Vec<_> = h.state().slides().iter().map(|f| f.id.clone()).collect();
    assert_eq!(order, ["f2", "f1", "f3"]);
}

#[test]
fn slides_change_by_themselves() {
    let mut h = with_slides();
    press(&mut h, Key::F5);
    let (auto, seconds) = ("Change slides by themselves", |n: usize| n * 60);
    assert_eq!(h.state().presented(), Some("f1"));
    h.run_steps(seconds(6));
    assert_eq!(h.state().presented(), Some("f1"), "not unless asked to");
    for x in [590.0, 600.0] {
        h.event(Event::PointerMoved(pos2(x, 300.0)));
        h.step();
    }
    shot(&mut h, "slides-bar");
    h.get_by_label(auto).click();
    h.run_steps(seconds(5) - 30);
    assert_eq!(h.state().presented(), Some("f1"));
    h.run_steps(60);
    assert_eq!(h.state().presented(), Some("f2"));
    // another time, during whose choice nothing changes
    h.event(Event::PointerMoved(pos2(600.0, 320.0)));
    h.run_steps(2);
    h.get_by_label("5 s").click();
    h.run_steps(4);
    shot(&mut h, "slides-time");
    h.run_steps(seconds(6));
    assert_eq!(h.state().presented(), Some("f2"));
    h.get_by_label("2 s").click();
    h.run_steps(2);
    h.get_by_label("Start over after the last slide").click();
    h.run_steps(2);
    assert_eq!((h.state().prefs.slide_seconds, h.state().prefs.slides_repeat), (2, true));
    // Esc closes the menu, not the presentation
    press(&mut h, Key::Escape);
    assert_eq!(h.state().presented(), Some("f2"));
    h.run_steps(seconds(2) + 10);
    assert_eq!(h.state().presented(), Some("f3"));
    h.run_steps(seconds(2) + 10);
    assert_eq!(h.state().presented(), Some("f1"), "it starts over");
    // changing it by hand starts the time again, and pointing at something holds it
    h.run_steps(90);
    press(&mut h, Key::ArrowRight);
    h.run_steps(90);
    assert_eq!(h.state().presented(), Some("f2"));
    h.event(Event::PointerMoved(pos2(600.0, 300.0)));
    h.step();
    button(&mut h, pos2(600.0, 300.0), PointerButton::Primary, true, Modifiers::NONE);
    h.run_steps(seconds(3));
    assert_eq!(h.state().presented(), Some("f2"));
    button(&mut h, pos2(600.0, 300.0), PointerButton::Primary, false, Modifiers::NONE);
    h.run_steps(3);
    assert_eq!(h.state().presented(), Some("f3"));
    // or it stops at the last one
    h.state_mut().prefs.slides_repeat = false;
    h.run_steps(seconds(5));
    assert_eq!(h.state().presented(), Some("f3"));
    press(&mut h, Key::Home);
    h.run_steps(seconds(3));
    assert_eq!(h.state().presented(), Some("f1"), "it's off now");
    press(&mut h, Key::Escape);
    assert_eq!(h.state().presented(), None);
}

#[test]
fn slides_are_exported() {
    let mut h = with_slides();
    // in the order of the slides
    h.state_mut().ed.edit("f3", |e| {
        e.extra.insert("customData".into(), serde_json::json!({"slide": 1}));
    });
    key(&mut h, Key::E, CTRL | Modifiers::SHIFT);
    pause(&mut h);
    assert!(h.query_by_label("PDF and PowerPoint get a page for each frame.").is_some());
    let app = h.state();
    let pdf = app.export_pages(false).unwrap();
    assert!(pdf.windows(8).any(|w| w == b"/Count 3"));
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(app.export_pages(true).unwrap())).unwrap();
    let first = std::io::read_to_string(zip.by_name("ppt/slides/slide1.xml").unwrap()).unwrap();
    assert!(first.contains("name=\"Three\"") && first.contains("0000FF") && !first.contains("FF0000"));
    // as pictures, which is kept for the next time
    h.get_by_label("Images").click();
    h.run_steps(2);
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(h.state().export_pages(true).unwrap())).unwrap();
    assert!(zip.by_name("ppt/media/image3.png").is_ok());
    shot(&mut h, "export-slides");
    h.get_by_label("Close").click();
    pause(&mut h);
    key(&mut h, Key::E, CTRL | Modifiers::SHIFT);
    pause(&mut h);
    assert!(h.state().prefs.slide_pictures && h.state().export_scope().1.pictures);
    h.get_by_label("Close").click();
    pause(&mut h);
    // only what's selected
    h.state_mut().ed.selected = ["f2".to_string()].into();
    key(&mut h, Key::E, CTRL | Modifiers::SHIFT);
    pause(&mut h);
    let pdf = h.state().export_pages(false).unwrap();
    assert!(pdf.windows(8).any(|w| w == b"/Count 1"));
}

#[test]
fn without_frames_the_panel_says_how_to_make_slides() {
    let mut h = start();
    press(&mut h, Key::F5);
    assert_eq!(h.state().presented(), None);
    shot(&mut h, "no-slides");
    assert!(h.query_by_label_contains("Each frame becomes a slide").is_some());
    // the toolbar has one as well
    let right = h.get_all_by_label("Frame tool (F)").map(|n| n.rect().center()).max_by(|a, b| a.x.total_cmp(&b.x));
    click(&mut h, right.unwrap());
    h.run_steps(2);
    assert_eq!(h.state().tool, Tool::Frame);
    drag(&mut h, pos2(300.0, 200.0), pos2(700.0, 450.0));
    h.run_steps(3);
    assert!(h.query_by_label("1 Frame").is_some());
}

/// A box with a text in it, that's selected.
fn draw_box(h: &mut H, from: Pos2, text: &str) {
    press(h, Key::R);
    drag(h, from, from + vec2(160.0, 80.0));
    if !text.is_empty() {
        press(h, Key::Enter);
        write(h, text);
        press(h, Key::Escape);
    }
    pause(h);
}

/// The names in the library, in the order they're shown.
fn kept(h: &mut H) -> Vec<String> {
    h.state_mut().library.items().into_iter().map(|i| i.name).collect()
}

/// Where something in the library is, or its tick box.
fn tile(h: &H, name: &str, role: egui::accesskit::Role) -> egui::Rect {
    h.get_by_role_and_label(role, name).rect()
}

const TILE: egui::accesskit::Role = egui::accesskit::Role::Button;
const TICK: egui::accesskit::Role = egui::accesskit::Role::CheckBox;

#[test]
fn things_are_kept_in_the_library() {
    let dir = test_dir("library");
    let mut h = start_with(Some(dir.clone()), None);
    h.get_by_role_and_label(TILE, "Library (F6)").click();
    h.run_steps(5);
    wait_for(&mut h, "No items added yet...");
    shot(&mut h, "library-empty");
    h.get_by_role_and_label(TILE, "Library (F6)").click();
    h.run_steps(3);
    assert!(h.query_by_label("Browse libraries").is_none());

    // from the menu, and it opens the panel and asks for a name
    draw_box(&mut h, pos2(400.0, 200.0), "Log in");
    right_click(&mut h, pos2(480.0, 201.0));
    h.get_by_label("Add to library").click();
    h.run_steps(5);
    assert_eq!(kept(&mut h), ["Log in"]);
    shot(&mut h, "library-naming");
    assert!(h.query_by_label("Type a name, then press Enter").is_some());
    write(&mut h, "Sign r");
    press(&mut h, Key::Enter);
    assert_eq!(kept(&mut h), ["Sign r"]);
    assert_eq!((els(&h).len(), h.state().tool), (2, Tool::Select), "the letters weren't shortcuts");
    press(&mut h, Key::F6);
    assert!(!h.state().library.open, "F6 closes it");
    press(&mut h, Key::F6);
    assert!(h.state().library.open, "and opens it again");
    press(&mut h, Key::F4);
    assert!(h.state().slides.open && !h.state().library.open, "F4 shows the slides instead");
    press(&mut h, Key::F6);
    assert!(h.state().library.open && !h.state().slides.open);
    h.get_by_label("Menu").click();
    h.run_steps(3);
    offers(&h, &["Export library"], &["Export 1..."]);
    shot(&mut h, "library-menu-all");
    press(&mut h, Key::Escape);

    // with the + and with Esc, which keeps what was suggested
    h.state_mut().ed.selected.clear();
    draw_box(&mut h, pos2(400.0, 400.0), "");
    h.get_by_label("Add to library").click();
    h.run_steps(3);
    write(&mut h, "no");
    press(&mut h, Key::Escape);
    assert_eq!(kept(&mut h), ["Item 2", "Sign r"]);
    assert_eq!(h.state().ed.selected.len(), 1, "Esc only ended the typing");

    // a click puts one in the middle, a drag where it's dropped
    let before = els(&h).len();
    let p = tile(&h, "Sign r", TILE).center();
    click(&mut h, p);
    h.run_steps(2);
    assert_eq!(els(&h).len(), before + 2);
    let ids = h.state().ed.selected.clone();
    let c = h.state().ed.bounds_of(&ids).unwrap().center();
    let seen = h.state().canvas.rect.center() - vec2(excalidraw_rs::library::PANEL / 2.0, 0.0);
    let middle = h.state().canvas.to_scene(seen);
    assert!((c[0] - middle[0]).abs() < 1.0 && (c[1] - middle[1]).abs() < 1.0);
    pause(&mut h);
    let to = pos2(300.0, 600.0);
    h.event(Event::PointerMoved(p));
    h.step();
    button(&mut h, p, PointerButton::Primary, true, Modifiers::NONE);
    for i in 1..=5 {
        h.event(Event::PointerMoved(p + (to - p) * (i as f32 / 5.0)));
        h.step();
    }
    shot(&mut h, "library-dragging");
    button(&mut h, to, PointerButton::Primary, false, Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(els(&h).len(), before + 4);
    let ids = h.state().ed.selected.clone();
    let c = h.state().ed.bounds_of(&ids).unwrap().center();
    assert_eq!(c, h.state().canvas.to_scene(to));
    // back on the panel, or with Esc, nothing comes of it
    pause(&mut h);
    drag(&mut h, p, p + vec2(20.0, 200.0));
    h.event(Event::PointerMoved(p));
    h.step();
    button(&mut h, p, PointerButton::Primary, true, Modifiers::NONE);
    h.event(Event::PointerMoved(to));
    h.run_steps(2);
    press(&mut h, Key::Escape);
    button(&mut h, to, PointerButton::Primary, false, Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(els(&h).len(), before + 4);
    key(&mut h, Key::Z, CTRL);
    assert_eq!(els(&h).len(), before + 2, "each is one step");

    // both together
    pause(&mut h);
    for n in ["Sign r", "Item 2"] {
        let t = tile(&h, n, TICK).center();
        click(&mut h, t);
        pause(&mut h);
    }
    shot(&mut h, "library-ticked");
    click(&mut h, p);
    h.run_steps(2);
    assert_eq!(els(&h).len(), before + 5);
    h.get_by_label("Menu").click();
    h.run_steps(3);
    offers(&h, &["Export 2..."], &["Export library"]);
    shot(&mut h, "library-menu");
    press(&mut h, Key::Escape);

    // a new name, with a double click and from the menu
    for n in ["Item 2", "Sign r"] {
        let t = tile(&h, n, TICK).center();
        click(&mut h, t);
        pause(&mut h);
    }
    let r = tile(&h, "Item 2", TILE);
    let name = r.center_bottom() + vec2(0.0, 10.0);
    click(&mut h, name);
    click(&mut h, name);
    h.run_steps(2);
    write(&mut h, "Box");
    click(&mut h, pos2(200.0, 700.0));
    h.run_steps(2);
    assert_eq!(kept(&mut h), ["Box", "Sign r"]);
    pause(&mut h);
    right_click(&mut h, r.center());
    shot(&mut h, "library-item-menu");
    h.get_by_label("Rename").click();
    h.run_steps(3);
    write(&mut h, "no");
    press(&mut h, Key::Escape);
    assert_eq!(kept(&mut h), ["Box", "Sign r"], "Esc keeps the old one");

    // it's there the next time, and in dark mode
    leave(&mut h);
    drop(h);
    let mut h = start_with(Some(dir.clone()), None);
    h.state_mut().prefs.dark = true;
    h.get_by_role_and_label(TILE, "Library (F6)").click();
    wait_for(&mut h, "Browse libraries");
    h.run_steps(5);
    assert_eq!(kept(&mut h), ["Box", "Sign r"]);
    shot(&mut h, "library-dark");

    // looking for something
    h.get_by_role(egui::accesskit::Role::TextInput).focus();
    h.run_steps(2);
    write(&mut h, "SIGN");
    assert!(h.query_by_label("Library matches").is_some() && h.query_by_role_and_label(TILE, "Box").is_none());
    h.get_by_label("Clear search").click();
    h.run_steps(2);

    // deleting asks first
    for (button, left) in [("Cancel", 2), ("Delete", 1)] {
        let at = tile(&h, "Box", TILE).center();
        right_click(&mut h, at);
        h.get_by_label("Delete").click();
        h.run_steps(3);
        assert!(h.query_by_label("Delete 1 item(s) from library?").is_some());
        h.get_by_label(button).click();
        h.run_steps(3);
        assert_eq!(kept(&mut h).len(), left);
    }
    // the slides are in the same place, so it's one or the other
    h.get_by_label("Slides (F4)").click();
    h.run_steps(3);
    assert!(h.query_by_label("Browse libraries").is_none());
    h.get_by_role_and_label(TILE, "Library (F6)").click();
    h.run_steps(3);
    assert!(h.query_by_label("Browse libraries").is_some() && h.query_by_label("Start presentation").is_none());
    h.get_by_label("Menu").click();
    h.run_steps(3);
    h.get_by_label("Reset library").click();
    h.run_steps(3);
    h.get_by_label("Delete").click();
    h.run_steps(3);
    assert!(kept(&mut h).is_empty());
    drop(h);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn library_files_are_opened_and_saved() {
    let dir = test_dir("library-files");
    let mut h = start();
    let ctx = h.ctx.clone();
    let shape = |id: &str| serde_json::json!({ "id": id, "type": "ellipse", "x": 0, "y": 0, "width": 90, "height": 60 });
    let items = serde_json::json!([
        { "id": "a", "status": "unpublished", "name": "Mine", "elements": [shape("1")] },
        { "id": "b", "status": "published", "name": "Theirs", "elements": [shape("2")] },
        { "id": "c", "status": "published", "elements": [shape("3")] },
    ]);
    let file = dir.join("things.excalidrawlib");
    std::fs::write(&file, serde_json::json!({ "type": "excalidrawlib", "version": 2, "libraryItems": items }).to_string()).unwrap();
    h.state_mut().open_path(&ctx, &file);
    h.run_steps(5);
    assert!(h.state().library.open && els(&h).is_empty() && h.state().tab_count() == 1, "it isn't a drawing");
    assert_eq!(kept(&mut h), ["Mine", "Theirs", "Item 3"]);
    assert!(h.query_by_label("Excalidraw Library").is_some());
    // what's there isn't added again
    h.state_mut().open_path(&ctx, &file);
    assert_eq!(kept(&mut h).len(), 3);

    let out = dir.join("out.excalidrawlib");
    h.state_mut().save_library(&ctx, &out);
    let saved = excalidraw_rs::library::parse(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(saved.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["Mine", "Theirs", "Item 3"]);
    std::fs::write(&file, "something else").unwrap();
    h.state_mut().open_path(&ctx, &file);
    assert!(h.state().toast.as_ref().unwrap().0.contains("Couldn't load library"));
    // image without backing file data is rejected
    let id = new_id();
    h.state_mut().ed.add(Element { id: id.clone(), width: 50.0, height: 50.0, ..Element::new(Kind::Image) });
    h.state_mut().ed.selected = [id].into();
    h.state_mut().add_to_library(&ctx);
    assert_eq!(kept(&mut h).len(), 3);

    // image with backing file data is kept, rendered in the panel, saved and inserted back
    let img_path = dir.join("red.png");
    image::RgbaImage::from_pixel(40, 40, image::Rgba([220, 20, 20, 255])).save(&img_path).unwrap();
    h.state_mut().ed.selected.clear();
    h.state_mut().insert_image_file(&ctx, &img_path, [500.0, 300.0]);
    h.run_steps(3);
    h.state_mut().add_to_library(&ctx);
    h.run_steps(5);
    press(&mut h, Key::Enter);
    h.run_steps(5);
    assert_eq!(kept(&mut h).len(), 4);
    let panel_img = shot(&mut h, "library-with-image");
    let red_in_panel = panel_img
        .enumerate_pixels()
        .filter(|(x, _, p)| *x > 1000 && p.0[0] > 180 && p.0[1] < 80 && p.0[2] < 80)
        .count();
    assert!(red_in_panel > 200, "expected red image thumbnail in library panel, got {red_in_panel}");

    let out_with_img = dir.join("out-img.excalidrawlib");
    h.state_mut().save_library(&ctx, &out_with_img);
    let saved_with_img = excalidraw_rs::library::parse(&std::fs::read_to_string(&out_with_img).unwrap()).unwrap();
    assert!(saved_with_img.iter().any(|i| !i.files.is_empty()));

    // inserting the library image restores its file payload on the canvas
    h.state_mut().ed.scene.elements.clear();
    h.state_mut().ed.scene.files.clear();
    let r = tile(&h, "Item 4", TILE);
    click(&mut h, r.center());
    h.run_steps(3);
    assert_eq!(els(&h).len(), 1);
    assert_eq!(els(&h)[0].kind, Kind::Image);
    let fid = els(&h)[0].file_id.clone().unwrap();
    assert!(h.state().ed.scene.files.contains_key(&fid));

    drop(h);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A site with public libraries, on this computer. Gives its address, and what it was asked for.
fn library_site() -> (String, std::sync::mpsc::Receiver<String>) {
    use std::io::{BufRead, BufReader, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let names = ["Cloud icons", "Stick figures", "Web kit", "UML", "Drwnio", "Data flow", "Forms", "Office plan"];
        let list: Vec<_> = names.iter().enumerate().map(|(i, n)| serde_json::json!({
            "name": n, "description": "Shapes to draw with", "authors": [{ "name": format!("Author {i}") }],
            "source": format!("a{i}/my lib.excalidrawlib"), "preview": format!("a{i}/p.png"), "created": format!("2024-01-0{}", i + 1),
        })).collect();
        let shape = |id: &str, kind: &str| serde_json::json!({ "id": id, "type": kind, "x": 0, "y": 0, "width": 90, "height": 60 });
        let library = serde_json::json!({ "type": "excalidrawlib", "version": 1,
            "library": [[shape("1", "ellipse")], [shape("2", "diamond")]] });
        let mut png = std::io::Cursor::new(vec![]);
        image::RgbaImage::from_pixel(600, 300, image::Rgba([0, 0, 255, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
        for s in l.incoming() {
            let mut s = s.unwrap();
            let lines = BufReader::new(s.try_clone().unwrap()).lines().map_while(Result::ok);
            let head: Vec<String> = lines.take_while(|l| !l.is_empty()).collect();
            let path = head[0].split(' ').nth(1).unwrap_or_default().to_string();
            let body = match path.as_str() {
                "/libraries.json" => serde_json::to_vec(&list).unwrap(),
                "/stats.json" => br#"{"a1-my lib":{"total":201634},"a2-my lib":{"total":50}}"#.to_vec(),
                p if p.ends_with(".png") => png.get_ref().clone(),
                p if p.starts_with("/libraries/a5/") => b"broken".to_vec(),
                p if p.ends_with("/my%20lib.excalidrawlib") => library.to_string().into_bytes(),
                _ => b"no".to_vec(),
            };
            let _ = tx.send(path);
            let _ = write!(s, "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
            let _ = s.write_all(&body);
        }
    });
    (at, rx)
}

#[test]
fn public_libraries_are_browsed() {
    let (site, asked) = library_site();
    let dir = test_dir("browse");
    let mut h = start_with(Some(dir.clone()), None);
    // without a connection it says so
    h.state_mut().library.browse.site = Some("http://127.0.0.1:9".into());
    h.get_by_role_and_label(TILE, "Library (F6)").click();
    wait_for(&mut h, "Browse libraries");
    h.get_by_label("Browse libraries").click();
    wait_for(&mut h, "The libraries couldn't be loaded.");
    shot(&mut h, "browse-failed");
    assert!(asked.try_recv().is_err());
    h.state_mut().library.browse.site = Some(site);
    h.get_by_label("Try again").click();
    wait_for(&mut h, "Add Stick figures");
    // the pictures come by themselves
    let blue = |img: &image::RgbaImage| img.pixels().filter(|p| p.0[..3] == [0, 0, 255]).count();
    for _ in 0..200 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(blue(&shot(&mut h, "browse")) > 20000);
    let left = |h: &H, n: &str| h.get_by_label(&format!("Add {n}")).rect().min;
    // the one that's downloaded most is the first
    assert!(left(&h, "Stick figures").y == left(&h, "Web kit").y && left(&h, "Stick figures").x < left(&h, "Web kit").x);
    h.get_by_label("Newest").click();
    h.run_steps(3);
    assert!(left(&h, "Office plan").x < left(&h, "Forms").x);

    // one that can't be added says so
    h.get_by_label("Add Data flow").click();
    for _ in 0..200 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(10));
        if h.state().toast.is_some() {
            break;
        }
    }
    assert!(h.state().toast.as_ref().unwrap().0.contains("Data flow") && h.query_by_label("Add Data flow").is_some());
    shot(&mut h, "browse-broken");

    // the field has the focus
    write(&mut h, "author 1");
    h.run_steps(3);
    assert!(h.query_by_label("Add Forms").is_none());
    h.get_by_label("Add Stick figures").click();
    wait_for(&mut h, "Added Stick figures");
    assert_eq!(kept(&mut h), ["Item 1", "Item 2"]);
    assert!(els(&h).is_empty() && h.state().tool == Tool::Select);
    // however slowly the mouse gets there, past the hint of the card
    let (button, about) = (h.get_by_label("Added Stick figures").rect(), "Shapes to draw with");
    let hint = "Click to remove its items from your library";
    h.event(Event::PointerMoved(button.left_center() - vec2(12.0, 0.0)));
    h.run_steps(60);
    assert!(h.query_by_label(about).is_some() && h.query_by_label(hint).is_none());
    for x in 0..30 {
        h.event(Event::PointerMoved(button.left_center() + vec2(x as f32 - 10.0, 0.0)));
        h.step();
    }
    h.run_steps(60);
    shot(&mut h, "browse-hint");
    assert!(h.query_by_label(hint).is_some() && h.query_by_label(about).is_none());
    // and it can be taken out again
    h.get_by_label("Added Stick figures").click();
    h.run_steps(3);
    assert!(kept(&mut h).is_empty());
    h.get_by_label("Add Stick figures").click();
    wait_for(&mut h, "Added Stick figures");
    h.state_mut().prefs.dark = true;
    shot(&mut h, "browse-dark");
    h.state_mut().prefs.dark = false;
    press(&mut h, Key::Escape);
    h.run_steps(3);
    assert!(h.state().dialog.is_none() && h.query_by_label("Excalidraw Library").is_some());
    shot(&mut h, "browse-after");
    leave(&mut h);
    drop(h);

    // it's there without the site
    let mut h = start_with(Some(dir.clone()), None);
    assert_eq!(kept(&mut h), ["Item 1", "Item 2"]);
    drop(h);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_library_fits_in_every_language() {
    let (site, _asked) = library_site();
    let mut h = start();
    system_fonts(&h);
    h.state_mut().library.browse.site = Some(site);
    draw_box(&mut h, pos2(400.0, 200.0), "Log in");
    let ctx = h.ctx.clone();
    h.state_mut().add_to_library(&ctx);
    h.run_steps(5);
    press(&mut h, Key::Enter);
    h.state_mut().browse_libraries(&ctx);
    for _ in 0..60 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    h.set_size(vec2(900.0, 560.0));
    for code in ["de-DE", "ru-RU", "fr-FR", "he-IL", "ja-JP", "hu-HU"] {
        excalidraw_rs::lang::set(code);
        shot(&mut h, &format!("browse-{code}"));
    }
    h.state_mut().dialog = None;
    for code in ["de-DE", "ru-RU", "he-IL"] {
        excalidraw_rs::lang::set(code);
        shot(&mut h, &format!("library-{code}"));
    }
}

/// Whether each entry is in the menu that's open.
fn offers(h: &H, there: &[&str], missing: &[&str]) {
    for name in there {
        assert!(h.query_all_by_label(name).next().is_some(), "{name} is missing");
    }
    for name in missing {
        assert!(h.query_all_by_label(name).next().is_none(), "{name} is there");
    }
}

/// Clicks an entry of the menu that "Arrange" opens.
fn arrange(h: &mut H, name: &str) {
    let p = h.get_by_label("Arrange").rect().center();
    h.event(Event::PointerMoved(p));
    h.run_steps(4);
    // the panel at the right can have the same
    let all = h.query_all_by_label(name).map(|n| n.rect().center());
    let to = all.min_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
    // across to it, along the entry
    for i in 1..=6 {
        h.event(Event::PointerMoved(p + vec2((to.x - p.x) * i as f32 / 6.0, 0.0)));
        h.step();
    }
    click(h, to);
    h.run_steps(3);
}

#[test]
fn the_selection_has_a_menu() {
    let mut h = start();
    draw_box(&mut h, pos2(300.0, 150.0), "One");
    right_click(&mut h, pos2(380.0, 151.0));
    shot(&mut h, "menu-one");
    offers(
        &h,
        &["Cut", "Copy", "Paste", "Wrap selection in frame", "Copy to clipboard as PNG", "Copy to clipboard as SVG",
          "Copy to clipboard as text", "Copy styles", "Paste styles", "Unbind text", "Add to library", "Arrange", "Duplicate", "Lock", "Delete"],
        &["Group selection", "Ungroup selection", "Wrap text in a container", "Copy link to object", "Edit line", "Remove frame"],
    );
    // the texts, those in shapes too
    let out = copied(&mut h, "Copy to clipboard as text");
    assert!(matches!(&out[..], [egui::OutputCommand::CopyText(s)] if s == "One"));
    assert!(h.query_by_label("Cut").is_none(), "it closed");

    // what's beside "Arrange" depends on how much there is
    right_click(&mut h, pos2(380.0, 151.0));
    let p = h.get_by_label("Arrange").rect().center();
    h.event(Event::PointerMoved(p));
    h.run_steps(4);
    offers(&h, &["Send to back", "Flip horizontal"], &["Center horizontally", "Distribute horizontally"]);
    press(&mut h, Key::Escape);
    press(&mut h, Key::Escape);
    draw_box(&mut h, pos2(520.0, 280.0), "");
    draw_box(&mut h, pos2(340.0, 430.0), "");
    key(&mut h, Key::A, CTRL);
    pause(&mut h);
    right_click(&mut h, pos2(380.0, 151.0));
    let p = h.get_by_label("Arrange").rect().center();
    h.event(Event::PointerMoved(p));
    h.run_steps(4);
    shot(&mut h, "menu-arrange");
    offers(&h, &["Align left", "Center horizontally", "Distribute vertically", "Group selection"], &[]);
    h.state_mut().prefs.dark = true;
    shot(&mut h, "menu-arrange-dark");
    h.state_mut().prefs.dark = false;
    arrange(&mut h, "Align left");
    assert!(h.query_by_label("Cut").is_none(), "both menus closed");
    assert!(els(&h).iter().filter(|e| e.kind == Kind::Rectangle).all(|e| e.x == 300.0));
    key(&mut h, Key::Z, CTRL);
    assert_eq!(els(&h).iter().filter(|e| e.kind == Kind::Rectangle).map(|e| e.x).collect::<Vec<_>>(), [300.0, 520.0, 340.0]);

    // a frame around them, and away again
    pause(&mut h);
    key(&mut h, Key::A, CTRL);
    right_click(&mut h, pos2(380.0, 151.0));
    h.get_by_label("Wrap selection in frame").click();
    h.run_steps(3);
    let frame = els(&h).iter().find(|e| e.kind == Kind::Frame).cloned().unwrap();
    assert_eq!((frame.x, frame.y, frame.width, frame.height), (284.0, 134.0, 412.0, 392.0));
    assert_eq!(h.state().ed.selected, [frame.id.clone()].into());
    shot(&mut h, "menu-framed");
    pause(&mut h);
    right_click(&mut h, pos2(284.0, 300.0));
    offers(&h, &["Select all elements in frame", "Remove all elements from frame"], &["Wrap selection in frame", "Paste text"]);
    h.get_by_label("Select all elements in frame").click();
    h.run_steps(3);
    assert_eq!(h.state().ed.selected.len(), 3);
    right_click(&mut h, pos2(380.0, 151.0));
    h.get_by_label("Remove frame").click();
    h.run_steps(3);
    assert!(els(&h).iter().all(|e| e.kind != Kind::Frame && e.frame_id.is_none()));
    assert_eq!((els(&h).len(), h.state().ed.selected.len()), (4, 3));

    // a small window scrolls it
    h.set_size(vec2(680.0, 420.0));
    h.run_steps(3);
    right_click(&mut h, pos2(380.0, 151.0));
    shot(&mut h, "menu-low");
    let below = h.get_by_label("Cut").rect().top();
    assert!(below > 32.0, "it's below the title bar, not at {below}");
    // the last entry is reached with the wheel
    h.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -900.0),
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
        phase: egui::TouchPhase::Move,
    });
    h.run_steps(40);
    let last = h.get_by_label("Delete").rect();
    assert!(last.bottom() < 420.0);
    click(&mut h, last.center());
    h.run_steps(3);
    assert!(els(&h).is_empty());
}

#[test]
fn texts_go_in_and_out_of_shapes_from_the_menu() {
    let mut h = start();
    press(&mut h, Key::T);
    click(&mut h, pos2(400.0, 250.0));
    write(&mut h, "Hello there");
    press(&mut h, Key::Escape);
    pause(&mut h);
    let text = els(&h)[0].clone();
    let middle = pos2((text.x + text.width / 2.0) as f32, (text.y + text.height / 2.0) as f32);
    right_click(&mut h, middle);
    offers(&h, &["Wrap text in a container"], &["Unbind text", "Bind text to the container", "Enable text auto-resizing"]);
    h.get_by_label("Wrap text in a container").click();
    h.run_steps(3);
    let (list, chosen) = (els(&h), h.state().ed.selected.clone());
    assert_eq!((list.len(), list[0].kind.clone()), (2, Kind::Rectangle));
    assert_eq!((chosen, list[1].container_id.as_ref()), ([list[0].id.clone()].into(), Some(&list[0].id)));
    shot(&mut h, "menu-wrapped");
    pause(&mut h);
    right_click(&mut h, middle);
    h.get_by_label("Unbind text").click();
    h.run_steps(3);
    assert!(els(&h)[1].container_id.is_none() && h.state().ed.selected.len() == 2);
    right_click(&mut h, middle);
    offers(&h, &["Bind text to the container"], &["Wrap text in a container", "Unbind text"]);
    press(&mut h, Key::Escape);
    h.state_mut().ed.selected = [text.id.clone()].into();
    pause(&mut h);
    right_click(&mut h, middle);
    h.get_by_label("Enable text auto-resizing").click();
    h.run_steps(3);
    assert_eq!(els(&h).iter().find(|e| e.is_text()).unwrap().auto_resize, Some(true));

    // the points of a line
    h.state_mut().ed.selected.clear();
    press(&mut h, Key::L);
    drag(&mut h, pos2(400.0, 400.0), pos2(600.0, 500.0));
    pause(&mut h);
    right_click(&mut h, pos2(460.0, 430.0));
    h.get_by_label("Edit line").click();
    h.run_steps(3);
    assert!(h.state().line_editing().is_some());
}

#[test]
fn the_menu_of_the_selection_fits_in_every_language() {
    let mut h = start();
    system_fonts(&h);
    draw_box(&mut h, pos2(100.0, 150.0), "One");
    draw_box(&mut h, pos2(100.0, 300.0), "Two");
    draw_box(&mut h, pos2(100.0, 450.0), "Three");
    press(&mut h, Key::T);
    click(&mut h, pos2(100.0, 600.0));
    write(&mut h, "Four");
    press(&mut h, Key::Escape);
    key(&mut h, Key::A, CTRL);
    h.state_mut().ed.group_selected();
    pause(&mut h);
    for code in ["de-DE", "ru-RU", "fr-FR", "he-IL", "hu-HU", "el-GR"] {
        excalidraw_rs::lang::set(code);
        right_click(&mut h, pos2(180.0, 151.0));
        let p = h.get_by_label(excalidraw_rs::lang::t("labels.arrange", "Arrange")).rect().center();
        h.event(Event::PointerMoved(p));
        h.run_steps(4);
        shot(&mut h, &format!("menu-{code}"));
        press(&mut h, Key::Escape);
        press(&mut h, Key::Escape);
    }
}
