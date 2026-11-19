//! Teste ale editorului grafic.

use super::*;
use crate::i18n::Lang;
use egui_kittest::Harness;

struct St {
    c: CanvasUi,
    p: ProjectData,
    t: I18n,
    themed: bool,
}

fn harness() -> Harness<'static, St> {
    // zoom 1, pan fix → coordonate previzibile
    let c = CanvasUi { fitted: true, pan: Vec2::ZERO, ..Default::default() };
    Harness::builder().with_size(Vec2::new(1000.0, 800.0)).build_ui_state(
        |ui, s: &mut St| {
            if !s.themed {
                crate::theme::install(ui.ctx());
                s.themed = true;
            }
            s.c.ui(ui, &s.t, &mut s.p, 520.0)
        },
        St { c, p: ProjectData::default(), t: I18n::new(Lang::Ro), themed: false },
    )
}

/// Originea canvas-ului pe ecran = colțul stânga-sus al zonei de desen.
fn origin(h: &mut Harness<'static, St>) -> Pos2 {
    // Canvas-ul începe sub cele două rânduri de unelte; îl găsim după primul element.
    h.run();
    let s = h.state();
    let _ = s;
    Pos2::new(8.0, 0.0)
}

fn drag(h: &mut Harness<'static, St>, a: Pos2, b: Pos2) {
    h.hover_at(a);
    h.run();
    h.drag_at(a);
    h.run();
    for i in 1..=5 {
        h.hover_at(a + (b - a) * (i as f32 / 5.0));
        h.run();
    }
    h.drop_at(b);
    h.run();
}

#[test]
fn crop_takes_canvas_area_in_physical_pixels() {
    let mut img = egui::ColorImage::filled([20, 10], Color32::BLACK);
    img.pixels[4 * 20 + 6] = Color32::RED; // (6, 4) în pixeli fizici
    let (rgba, w, h) = crop_rgba(&img, Rect::from_min_size(Pos2::new(3.0, 2.0), Vec2::new(4.0, 3.0)), 2.0);
    assert_eq!((w, h), (8, 6));
    assert_eq!(&rgba[..4], &Color32::RED.to_array());
    // dreptunghi parțial în afara imaginii → tăiat la margine
    let (_, w, h) = crop_rgba(&img, Rect::from_min_size(Pos2::new(8.0, 4.0), Vec2::new(10.0, 10.0)), 2.0);
    assert_eq!((w, h), (4, 2));
}

#[test]
fn draw_tronson_place_hydrant_snap_and_undo() {
    let mut h = harness();
    let _ = origin(&mut h);
    let top = 140.0; // sub bara de unelte
    h.state_mut().c.tool = Tool::Tronson;
    drag(&mut h, Pos2::new(100.0, top + 100.0), Pos2::new(400.0, top + 100.0));
    {
        let s = h.state();
        assert_eq!(s.p.network_schema.len(), 1, "tronsonul trebuie creat prin tragere");
        let tr = &s.p.network_schema[0];
        assert_eq!(tr.kind, SchemaKind::Tronson);
        assert_eq!(tr.label.as_deref(), Some("Tr 1"));
        assert!((tr.x2.unwrap() - tr.x - 300.0).abs() < 1.0);
    }
    // Al doilea tronson pornește lângă capătul primului → prins exact în capăt.
    let (ex, ey) = {
        let tr = &h.state().p.network_schema[0];
        (tr.x2.unwrap() as f32, tr.y2.unwrap() as f32)
    };
    let o = {
        let tr = &h.state().p.network_schema[0];
        Pos2::new(400.0 - tr.x2.unwrap() as f32, top + 100.0 - tr.y2.unwrap() as f32)
    };
    set_setting(&mut h.state_mut().p, "snapToEndpoints", json!(true));
    h.state_mut().c.tool = Tool::Tronson;
    drag(&mut h, o + Vec2::new(ex + 5.0, ey + 4.0), o + Vec2::new(ex + 200.0, ey + 150.0));
    {
        let s = h.state();
        assert_eq!(s.p.network_schema.len(), 2);
        let t2 = &s.p.network_schema[1];
        assert_eq!((t2.x as f32, t2.y as f32), (ex, ey), "snap la capătul tronsonului anterior");
        assert_eq!(t2.label.as_deref(), Some("Tr 2"));
    }
    // Hidrant plasat cu click.
    h.state_mut().c.tool = Tool::Hidrant;
    let at = o + Vec2::new(200.0, 300.0);
    h.hover_at(at);
    h.run();
    h.drag_at(at);
    h.run();
    h.drop_at(at);
    h.run();
    assert_eq!(h.state().p.network_schema.len(), 3);
    assert_eq!(h.state().p.network_schema[2].kind, SchemaKind::Hidrant);
    assert_eq!(h.state().c.tool, Tool::Select);
    // Redimensionare: hidrantul e selectat; tragem mânerul (vârful cercului) în sus cu 15 px.
    let (hx, hy) = {
        let e = &h.state().p.network_schema[2];
        (e.x as f32, e.y as f32)
    };
    let handle = o + Vec2::new(hx, hy - CIRCLE_R);
    drag(&mut h, handle, handle - Vec2::new(0.0, 15.0));
    let r = h.state().p.network_schema[2].r.unwrap_or(0.0);
    assert!((r - 25.0).abs() < 1.0, "raza după redimensionare: {r}");
    {
        let s = h.state_mut();
        s.c.undo_once(&mut s.p);
    }
    assert_eq!(h.state().p.network_schema[2].r, None, "redimensionarea se poate anula");
    // Subsistem selectat → editorul de porturi se afișează (și trece verificarea de accesibilitate).
    {
        let s = h.state_mut();
        s.p.network_schema.push(SchemaElement { id: "sub".into(), kind: SchemaKind::Subsistem, x: 600.0, y: 300.0, label: Some("Loc 1".into()), ..Default::default() });
        s.c.selected = Some("sub".into());
    }
    h.run();
    assert_eq!(h.state().p.network_schema[3].ports.as_ref().map(Vec::len), Some(2), "porturile implicite L/R");
    h.state_mut().p.network_schema.pop();
    h.state_mut().c.selected = None;
    // Anulare: dispare hidrantul.
    {
        let s = h.state_mut();
        s.c.undo_once(&mut s.p);
    }
    assert_eq!(h.state().p.network_schema.len(), 2);
}

fn el(id: &str, kind: SchemaKind, x: f64, y: f64) -> SchemaElement {
    SchemaElement { id: id.into(), kind, x, y, label: Some(id.into()), ..Default::default() }
}

#[test]
fn polyline_is_one_tronson_with_bends() {
    let mut c = CanvasUi { zoom: 1.0, tool: Tool::Polyline, ..Default::default() };
    let mut p = ProjectData::default();
    for pt in [(0.0, 0.0), (100.0, 0.0), (100.0, 80.0)] {
        c.click_at(&mut p, Pos2::new(pt.0, pt.1), 10.0);
    }
    assert!(p.network_schema.is_empty(), "nimic până la încheiere");
    c.finish_polyline(&mut p);
    assert_eq!(p.network_schema.len(), 1);
    let tr = &p.network_schema[0];
    assert_eq!(tr.bends(), vec![(100.0, 0.0)]);
    assert_eq!((tr.x2, tr.y2), (Some(100.0), Some(80.0)));
    assert_eq!(tr.path_length(), 180.0, "lungimea e suma segmentelor, nu coarda");
    assert_eq!(c.tool, Tool::Polyline, "instrumentul rămâne activ");
    // punct nou prin dublu-click pe segment, apoi scos la fel
    assert!(c.edit_vertex(&mut p, Pos2::new(50.0, 2.0), 10.0));
    assert_eq!(p.network_schema[0].bends().len(), 2);
    assert!(c.edit_vertex(&mut p, Pos2::new(50.0, 0.0), 10.0));
    assert_eq!(p.network_schema[0].bends().len(), 1);
    // mutarea tronsonului duce cu ea și punctele de inflexiune
    c.set_selection(vec![p.network_schema[0].id.clone()]);
    c.move_selection_to(&mut p, Pos2::new(10.0, 10.0));
    assert_eq!(p.network_schema[0].bends(), vec![(110.0, 10.0)]);
}

#[test]
fn multi_select_copy_paste_move_delete() {
    let mut c = CanvasUi { zoom: 1.0, ..Default::default() };
    let mut p =
        ProjectData { network_schema: vec![el("a", SchemaKind::Hidrant, 10.0, 10.0), el("b", SchemaKind::Hidrant, 50.0, 10.0), el("c", SchemaKind::Hidrant, 300.0, 300.0)], ..Default::default() };
    c.set_selection(vec!["a".into(), "b".into()]);
    assert!(c.is_selected("b") && !c.is_selected("c"));
    c.copy_selection(&mut p);
    c.paste_at(&mut p, Pos2::new(100.0, 200.0));
    assert_eq!(p.network_schema.len(), 5);
    let (n1, n2) = (&p.network_schema[3], &p.network_schema[4]);
    assert_eq!((n1.x, n1.y, n2.x, n2.y), (100.0, 200.0, 140.0, 200.0), "se păstrează distanța dintre elemente");
    assert!(n1.id != "a" && n2.id != "b", "copiile au id-uri noi");
    assert_eq!(c.selection().len(), 2, "copiile rămân selectate");
    // Mută: primul element selectat ajunge în punctul ales.
    c.move_selection_to(&mut p, Pos2::new(0.0, 0.0));
    assert_eq!((p.network_schema[3].x, p.network_schema[4].x), (0.0, 40.0));
    c.delete_selected(&mut p);
    assert_eq!(p.network_schema.len(), 3);
    // Totul se poate anula pas cu pas.
    c.undo_once(&mut p);
    assert_eq!(p.network_schema.len(), 5, "ștergerea se anulează");
    c.undo_once(&mut p);
    c.undo_once(&mut p);
    assert_eq!(p.network_schema.len(), 3, "lipirea se anulează");
}

#[test]
fn align_rotate_group_and_redo() {
    let mut c = CanvasUi { zoom: 1.0, ..Default::default() };
    let mut p = ProjectData { network_schema: vec![el("a", SchemaKind::Hidrant, 0.0, 0.0), el("b", SchemaKind::Hidrant, 10.0, 30.0), el("c", SchemaKind::Hidrant, 40.0, 90.0)], ..Default::default() };
    c.set_selection(vec!["a".into(), "b".into(), "c".into()]);
    c.align(&mut p, Align::Left);
    assert!(p.network_schema.iter().all(|e| e.x == 0.0));
    c.align(&mut p, Align::DistributeV);
    assert_eq!(p.network_schema[1].y, 45.0, "distribuire egală între capete");
    c.transform(&mut p, Xform::MirrorV);
    assert_eq!((p.network_schema[0].y, p.network_schema[2].y), (90.0, 0.0));
    c.transform(&mut p, Xform::Rotate);
    assert!(p.network_schema.iter().all(|e| e.y == 45.0), "după rotire 90° toate stau pe aceeași orizontală");
    // grup: alegerea unui membru îl alege pe toți
    c.set_selection(vec!["a".into(), "b".into()]);
    c.set_group(&mut p, true);
    c.set_selection(vec!["a".into()]);
    c.prev_sel.clear();
    c.expand_groups(&mut p);
    assert!(c.is_selected("b") && !c.is_selected("c"));
    // refă
    let n = c.undo.len();
    c.undo_once(&mut p);
    assert_eq!(c.undo.len(), n - 1);
    c.redo_once(&mut p);
    assert_eq!(c.undo.len(), n);
    assert!(p.network_schema[0].extra.contains_key("grp"));
}
