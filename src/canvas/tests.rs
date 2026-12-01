use super::edit::{Editor, Gesture, Handle, Tool};
use super::file;
use super::model::*;

fn boxed(doc: &mut Doc, a: Pt, b: Pt) -> u32 {
    doc.add(Geom::Shape { form: Form::Rect, a, b }, Style::default(), "")
}

fn no_wrap(t: &str, _: f32, _: f32) -> Vec<String> {
    t.lines().map(str::to_string).collect()
}

#[test]
fn text_round_trips() {
    let mut doc = Doc::new();
    let a = doc.add(Geom::Shape { form: Form::Ellipse, a: [10.0, 20.0], b: [110.0, 80.5] }, Style { ink: Ink::Blue, weight: Weight::Bold, fill: true }, "Two\nlines\twith tab \\ slash");
    let b = boxed(&mut doc, [300.0, 20.0], [400.0, 80.0]);
    doc.add(Geom::Line { from: End { at: [0.0, 0.0], bind: Some(a) }, to: End { at: [0.0, 0.0], bind: Some(b) }, bend: 12.5, arrows: Arrows::Both }, Style::default(), "");
    doc.add(Geom::Pen { points: vec![[1.0, 2.0], [3.0, 4.0], [5.5, 6.0]] }, Style { ink: Ink::Red, ..Style::default() }, "");
    doc.add(Geom::Text { at: [5.0, 200.0], size: [80.0, 29.0] }, Style::default(), "Hello <world> & \"you\"");
    doc.resolve();
    let back = file::parse(&file::to_text(&doc)).expect("parses");
    assert_eq!(back.items.len(), doc.items.len());
    for (x, y) in back.items.iter().zip(&doc.items) {
        assert_eq!(x.id, y.id);
        assert_eq!(x.style, y.style);
        assert_eq!(x.text, y.text);
    }
    // Through the SVG too: the metadata survives XML escaping.
    let svg = file::to_svg(&doc, &no_wrap);
    assert!(svg.starts_with("<svg "));
    let back = file::from_svg(&svg).expect("reads back");
    assert_eq!(back.items.len(), 5);
    assert_eq!(back.items[4].text, "Hello <world> & \"you\"");
    assert_eq!(back.items[0].text, "Two\nlines\twith tab \\ slash");
    // New items get fresh ids after a load.
    let mut back = back;
    let id = boxed(&mut back, [0.0, 0.0], [1.0, 1.0]);
    assert!(back.items.iter().filter(|i| i.id == id).count() == 1);
}

#[test]
fn foreign_files_are_not_canvases() {
    assert!(file::from_svg("<svg xmlns=\"http://www.w3.org/2000/svg\"><rect/></svg>").is_none());
    assert!(file::parse("hello").is_none());
    // Unknown kinds in a newer file are skipped, not fatal.
    let doc = file::parse("notati-canvas 1\nstar\t1\tink\tthin\t-\t1 2 3\t\nrect\t2\tink\tthin\t-\t0 0 10 10\t\n").unwrap();
    assert_eq!(doc.items.len(), 1);
}

#[test]
fn line_ends_follow_their_shapes() {
    let mut doc = Doc::new();
    let a = boxed(&mut doc, [0.0, 0.0], [100.0, 100.0]);
    let b = boxed(&mut doc, [300.0, 0.0], [400.0, 100.0]);
    let l = doc.add(Geom::Line { from: End { at: [50.0, 50.0], bind: Some(a) }, to: End { at: [350.0, 50.0], bind: Some(b) }, bend: 0.0, arrows: Arrows::End }, Style::default(), "");
    doc.resolve();
    let ends = |doc: &Doc| match &doc.get(l).unwrap().geom {
        Geom::Line { from, to, .. } => (from.at, to.at),
        _ => unreachable!(),
    };
    let (f, t) = ends(&doc);
    assert!((f[0] - (100.0 + GAP)).abs() < 0.01 && (f[1] - 50.0).abs() < 0.01, "{f:?}");
    assert!((t[0] - (300.0 - GAP)).abs() < 0.01, "{t:?}");
    // Move the second box down: the arrow's end goes with it.
    doc.translate(&[b], [0.0, 200.0]);
    let (_, t) = ends(&doc);
    assert!(t[1] > 150.0, "{t:?}");
    // Moving the line alone lets go of both shapes.
    doc.translate(&[l], [5.0, 5.0]);
    match &doc.get(l).unwrap().geom {
        Geom::Line { from, to, .. } => assert!(from.bind.is_none() && to.bind.is_none()),
        _ => unreachable!(),
    }
}

#[test]
fn picking_prefers_what_is_drawn_over_empty_insides() {
    let mut doc = Doc::new();
    let small = boxed(&mut doc, [40.0, 40.0], [60.0, 60.0]);
    let frame = boxed(&mut doc, [0.0, 0.0], [200.0, 200.0]);
    // Inside the small box, though the big frame is on top.
    assert_eq!(doc.hit([50.0, 50.0], 3.0), Some(small));
    // On the frame's outline, and in its empty middle.
    assert_eq!(doc.hit([200.0, 100.0], 3.0), Some(frame));
    assert_eq!(doc.hit([150.0, 150.0], 3.0), Some(frame));
    assert_eq!(doc.hit([500.0, 500.0], 3.0), None);
}

#[test]
fn a_click_with_a_shape_tool_drops_a_standard_box_and_selects_it() {
    let mut ed = Editor::new(Doc::new());
    ed.set_tool(Tool::Rect);
    ed.press([100.0, 100.0], 1);
    ed.release([100.0, 100.0]);
    assert_eq!(ed.doc.items.len(), 1);
    let f = ed.doc.items[0].frame();
    assert!((f[2] - f[0] - 160.0).abs() < 0.01);
    assert_eq!(ed.tool, Tool::Select);
    assert_eq!(ed.selected, vec![ed.doc.items[0].id]);
}

#[test]
fn drawing_an_arrow_between_shapes_connects_them() {
    let mut doc = Doc::new();
    let a = boxed(&mut doc, [0.0, 0.0], [100.0, 100.0]);
    let b = boxed(&mut doc, [300.0, 0.0], [400.0, 100.0]);
    let mut ed = Editor::new(doc);
    ed.set_tool(Tool::Arrow);
    ed.press([50.0, 50.0], 1);
    ed.drag([200.0, 60.0]);
    ed.drag([350.0, 50.0]);
    assert_eq!(ed.target, Some(b));
    ed.release([350.0, 50.0]);
    let line = ed.doc.items.last().unwrap();
    match &line.geom {
        Geom::Line { from, to, arrows, .. } => {
            assert_eq!((from.bind, to.bind), (Some(a), Some(b)));
            assert_eq!(*arrows, Arrows::End);
        }
        _ => panic!("not a line"),
    }
    // Undo takes the whole arrow away in one step.
    ed.undo();
    assert_eq!(ed.doc.items.len(), 2);
    ed.redo();
    assert_eq!(ed.doc.items.len(), 3);
}

#[test]
fn a_click_with_the_line_tool_draws_nothing() {
    let mut ed = Editor::new(Doc::new());
    ed.set_tool(Tool::Line);
    ed.press([10.0, 10.0], 1);
    ed.release([11.0, 10.0]);
    assert!(ed.doc.is_empty());
    assert!(!ed.can_undo());
}

#[test]
fn moving_and_resizing_with_the_select_tool() {
    let mut doc = Doc::new();
    let id = boxed(&mut doc, [0.0, 0.0], [100.0, 50.0]);
    let mut ed = Editor::new(doc);
    ed.press([50.0, 25.0], 1);
    assert_eq!(ed.selected, vec![id]);
    // A press that doesn't move leaves no undo step.
    ed.release([50.0, 25.0]);
    assert!(!ed.can_undo());
    ed.press([50.0, 25.0], 1);
    ed.drag([60.0, 35.0]);
    ed.release([60.0, 35.0]);
    assert_eq!(ed.doc.get(id).unwrap().frame(), [10.0, 10.0, 110.0, 60.0]);
    // Grab the bottom-right corner and pull it out.
    assert_eq!(ed.handle_at([110.0, 60.0]), Some(Handle::Corner(2)));
    ed.press([110.0, 60.0], 1);
    assert!(matches!(ed.gesture, Gesture::Resize { .. }));
    ed.drag([210.0, 110.0]);
    ed.release([210.0, 110.0]);
    assert_eq!(ed.doc.get(id).unwrap().frame(), [10.0, 10.0, 210.0, 110.0]);
}

#[test]
fn bending_a_line_from_its_middle() {
    let mut doc = Doc::new();
    let id = doc.add(Geom::Line { from: End::free([0.0, 0.0]), to: End::free([100.0, 0.0]), bend: 0.0, arrows: Arrows::None }, Style::default(), "");
    let mut ed = Editor::new(doc);
    ed.selected = vec![id];
    assert_eq!(ed.handle_at([50.0, 0.0]), Some(Handle::Bend));
    ed.press([50.0, 0.0], 1);
    ed.drag([50.0, -30.0]);
    ed.release([50.0, -30.0]);
    match ed.doc.get(id).unwrap().geom {
        Geom::Line { from, to, bend, .. } => {
            let mid = curve_mid(from.at, to.at, bend);
            assert!((mid[1] + 30.0).abs() < 0.01, "{mid:?}");
        }
        _ => unreachable!(),
    }
}

#[test]
fn marquee_selects_what_it_encloses() {
    let mut doc = Doc::new();
    let a = boxed(&mut doc, [10.0, 10.0], [20.0, 20.0]);
    let _far = boxed(&mut doc, [500.0, 500.0], [520.0, 520.0]);
    let mut ed = Editor::new(doc);
    ed.press([0.0, 0.0], 1);
    ed.drag([100.0, 100.0]);
    ed.release([100.0, 100.0]);
    assert_eq!(ed.selected, vec![a]);
}

#[test]
fn double_click_on_empty_board_starts_text_and_empty_text_vanishes() {
    let mut ed = Editor::new(Doc::new());
    let out = ed.press([40.0, 40.0], 2);
    let super::edit::Out::EditText(id) = out else { panic!("{out:?}") };
    ed.release([40.0, 40.0]);
    ed.finish_text(id);
    assert!(ed.doc.is_empty());
}

#[test]
fn styling_applies_to_the_selection() {
    let mut doc = Doc::new();
    let id = boxed(&mut doc, [0.0, 0.0], [10.0, 10.0]);
    let mut ed = Editor::new(doc);
    ed.selected = vec![id];
    ed.set_ink(Ink::Green);
    ed.set_fill(true);
    let s = ed.doc.get(id).unwrap().style;
    assert_eq!((s.ink, s.fill), (Ink::Green, true));
    ed.undo();
    assert!(!ed.doc.get(id).unwrap().style.fill);
}

#[test]
fn deleting_a_shape_frees_its_arrows() {
    let mut doc = Doc::new();
    let a = boxed(&mut doc, [0.0, 0.0], [100.0, 100.0]);
    let l = doc.add(Geom::Line { from: End { at: [0.0, 0.0], bind: Some(a) }, to: End::free([300.0, 50.0]), bend: 0.0, arrows: Arrows::End }, Style::default(), "");
    doc.resolve();
    let mut ed = Editor::new(doc);
    ed.selected = vec![a];
    ed.delete_selected();
    match &ed.doc.get(l).unwrap().geom {
        Geom::Line { from, .. } => assert!(from.bind.is_none()),
        _ => unreachable!(),
    }
}

#[test]
fn camera_keeps_the_point_under_the_pointer() {
    let mut cam = super::edit::Camera { pan: [10.0, 20.0], zoom: 1.0 };
    let at = [200.0, 150.0];
    let before = cam.to_world(at);
    cam.zoom_at(2.0, at);
    let after = cam.to_world(at);
    assert!(dist(before, after) < 0.001);
}

#[test]
fn pen_strokes_are_thinned_and_keep_their_ends() {
    // A straight run collapses to its ends; a bend keeps its corner.
    let line: Vec<Pt> = (0..100).map(|i| [i as f32 * 0.1, 0.0]).collect();
    let s = smooth(&line, 0.5);
    assert_eq!(s.len(), 2);
    assert!(dist(*s.last().unwrap(), [9.9, 0.0]) < 0.001);
    let mut corner: Vec<Pt> = (0..50).map(|i| [i as f32, 0.0]).collect();
    corner.extend((1..50).map(|i| [49.0, i as f32]));
    assert_eq!(simplify(&corner, 0.5), vec![[0.0, 0.0], [49.0, 0.0], [49.0, 49.0]]);
}

/// Writes the fixture drawing: `cargo test write_fixture -- --ignored`.
#[test]
#[ignore]
fn write_fixture() {
    let mut doc = Doc::new();
    let st = |ink, fill| Style { ink, weight: Weight::Regular, fill };
    doc.add(Geom::Text { at: [40.0, 0.0], size: [0.0, 0.0] }, Style { ink: Ink::Ink, weight: Weight::Bold, fill: false }, "Release flow");
    let idea = doc.add(Geom::Shape { form: Form::Rect, a: [40.0, 80.0], b: [200.0, 170.0] }, st(Ink::Blue, true), "Idea");
    let sketch = doc.add(Geom::Shape { form: Form::Ellipse, a: [300.0, 80.0], b: [460.0, 170.0] }, st(Ink::Ink, false), "Sketch it on a canvas");
    let ship = doc.add(Geom::Shape { form: Form::Diamond, a: [560.0, 65.0], b: [720.0, 185.0] }, st(Ink::Orange, true), "Ship?");
    let done = doc.add(Geom::Shape { form: Form::Rect, a: [560.0, 270.0], b: [720.0, 350.0] }, st(Ink::Green, true), "Done");
    let line = |from, to, bend| Geom::Line { from: End { at: [0.0, 0.0], bind: Some(from) }, to: End { at: [0.0, 0.0], bind: Some(to) }, bend, arrows: Arrows::End };
    doc.add(line(idea, sketch, 0.0), st(Ink::Ink, false), "");
    doc.add(line(sketch, ship, 0.0), st(Ink::Ink, false), "");
    doc.add(line(ship, done, 0.0), st(Ink::Green, false), "");
    doc.add(line(ship, sketch, -70.0), st(Ink::Red, false), "");
    doc.add(Geom::Text { at: [420.0, 230.0], size: [0.0, 0.0] }, Style { ink: Ink::Red, weight: Weight::Thin, fill: false }, "not yet");
    let squiggle: Vec<Pt> = (0..60).map(|i| {
        let x = i as f32 * 4.0;
        [60.0 + x, 300.0 + (x * 0.08).sin() * 14.0]
    }).collect();
    doc.add(Geom::Pen { points: squiggle }, st(Ink::Purple, false), "");
    for item in &mut doc.items {
        if let Geom::Text { size, .. } = &mut item.geom {
            *size = crate::canvases::measure(&item.text, item.style.weight.text_size());
        }
    }
    doc.resolve();
    let svg = file::to_svg(&doc, &crate::canvases::wrap);
    std::fs::write("tests/fixtures/notes/Work/Release flow.canvas.svg", svg).unwrap();
}
