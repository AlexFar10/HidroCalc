//! Operații de editare pe selecție: selecție multiplă, clipboard, aliniere, transformări, grupare.

use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Align {
    Left,
    Right,
    Top,
    Bottom,
    CenterH,
    CenterV,
    DistributeH,
    DistributeV,
}

#[derive(Clone, Copy)]
pub(super) enum Xform {
    Rotate,
    MirrorH,
    MirrorV,
}

impl CanvasUi {
    pub(super) fn is_selected(&self, id: &str) -> bool {
        self.selected.as_deref() == Some(id) || (self.selected.is_some() && self.multi.iter().any(|m| m == id))
    }

    /// Toate elementele selectate (cel principal primul).
    pub(super) fn selection(&self) -> Vec<String> {
        let mut v: Vec<String> = self.selected.iter().cloned().collect();
        if let Some(s) = &self.selected {
            v.extend(self.multi.iter().filter(|m| *m != s).cloned());
        }
        v
    }

    pub(super) fn set_selection(&mut self, ids: Vec<String>) {
        let mut it = ids.into_iter();
        self.selected = it.next();
        self.multi = it.collect();
    }

    pub(super) fn toggle_selected(&mut self, id: &str) {
        let mut v = self.selection();
        match v.iter().position(|x| x == id) {
            Some(i) => {
                v.remove(i);
            }
            None => v.push(id.to_string()),
        }
        self.set_selection(v);
    }

    pub(super) fn copy_selection(&mut self, p: &mut ProjectData) {
        let ids = self.selection();
        self.clipboard = self.level(p).iter().filter(|e| ids.contains(&e.id)).cloned().collect();
    }

    /// Lipește conținutul clipboard-ului cu colțul stânga-sus în `at`; elementele noi devin selecția.
    pub(super) fn paste_at(&mut self, p: &mut ProjectData, at: Pos2) {
        if self.clipboard.is_empty() {
            return;
        }
        let pts: Vec<Pos2> = self.clipboard.iter().flat_map(anchor_points).collect();
        let min = Rect::from_points(&pts).min;
        let d = at - min;
        self.checkpoint(p);
        let mut ids = Vec::new();
        let mut groups: std::collections::HashMap<String, String> = Default::default();
        for src in self.clipboard.clone() {
            let mut el = src;
            if let Some(g) = el.extra.get("grp").and_then(Value::as_str).map(str::to_string) {
                let ng = groups.entry(g).or_insert_with(|| uuid::Uuid::new_v4().to_string()).clone();
                el.extra.insert("grp".into(), json!(ng));
            }
            shift_el(&mut el, d);
            reid(&mut el);
            if el.label.is_some() {
                el.label = next_label(el.kind, self.level(p));
            }
            ids.push(el.id.clone());
            self.level(p).push(el);
        }
        self.set_selection(ids);
    }

    /// Aplică `f` fiecărui element selectat, ca un singur pas de anulare.
    pub(super) fn edit_selection(&mut self, p: &mut ProjectData, mut f: impl FnMut(&mut SchemaElement)) {
        let ids = self.selection();
        if ids.is_empty() {
            return;
        }
        self.checkpoint(p);
        self.level(p).iter_mut().filter(|e| ids.contains(&e.id)).for_each(&mut f);
    }

    /// Aliniază (sau distribuie uniform) selecția după punctele de reper ale elementelor.
    pub(super) fn align(&mut self, p: &mut ProjectData, how: Align) {
        let ids = self.selection();
        let refs: Vec<(String, Pos2)> = self.level(p).iter().filter(|e| ids.contains(&e.id)).map(|e| (e.id.clone(), ref_point(e))).collect();
        if refs.len() < 2 {
            return;
        }
        let xs = refs.iter().map(|r| r.1.x);
        let ys = refs.iter().map(|r| r.1.y);
        let (minx, maxx) = (xs.clone().fold(f32::MAX, f32::min), xs.fold(f32::MIN, f32::max));
        let (miny, maxy) = (ys.clone().fold(f32::MAX, f32::min), ys.fold(f32::MIN, f32::max));
        let mut delta: std::collections::HashMap<String, Vec2> = std::collections::HashMap::new();
        let simple = |r: &Pos2| match how {
            Align::Left => Some(Vec2::new(minx - r.x, 0.0)),
            Align::Right => Some(Vec2::new(maxx - r.x, 0.0)),
            Align::Top => Some(Vec2::new(0.0, miny - r.y)),
            Align::Bottom => Some(Vec2::new(0.0, maxy - r.y)),
            Align::CenterH => Some(Vec2::new((minx + maxx) / 2.0 - r.x, 0.0)),
            Align::CenterV => Some(Vec2::new(0.0, (miny + maxy) / 2.0 - r.y)),
            _ => None,
        };
        for (id, r) in &refs {
            if let Some(d) = simple(r) {
                delta.insert(id.clone(), d);
            }
        }
        match how {
            Align::DistributeH | Align::DistributeV => {
                let horiz = how == Align::DistributeH;
                let key = |r: &Pos2| if horiz { r.x } else { r.y };
                let mut sorted = refs.clone();
                sorted.sort_by(|a, b| key(&a.1).total_cmp(&key(&b.1)));
                let (lo, hi) = (key(&sorted[0].1), key(&sorted[sorted.len() - 1].1));
                let n = (sorted.len() - 1) as f32;
                for (i, (id, r)) in sorted.iter().enumerate() {
                    let d = lo + (hi - lo) * i as f32 / n - key(r);
                    delta.insert(id.clone(), if horiz { Vec2::new(d, 0.0) } else { Vec2::new(0.0, d) });
                }
            }
            _ => {}
        }
        self.checkpoint(p);
        for e in self.level(p).iter_mut() {
            if let Some(d) = delta.get(&e.id) {
                shift_el(e, *d);
            }
        }
    }

    /// Transformă geometric selecția în jurul centrului ei (rotire 90° sau oglindire).
    pub(super) fn transform(&mut self, p: &mut ProjectData, how: Xform) {
        let ids = self.selection();
        let pts: Vec<Pos2> = self.level(p).iter().filter(|e| ids.contains(&e.id)).map(ref_point).collect();
        if pts.is_empty() {
            return;
        }
        let c = Rect::from_points(&pts).center();
        let f = move |x: f64, y: f64| -> (f64, f64) {
            let (dx, dy) = (x - c.x as f64, y - c.y as f64);
            let (nx, ny) = match how {
                Xform::Rotate => (-dy, dx),
                Xform::MirrorH => (-dx, dy),
                Xform::MirrorV => (dx, -dy),
            };
            (c.x as f64 + nx, c.y as f64 + ny)
        };
        self.edit_selection(p, |e| {
            (e.x, e.y) = f(e.x, e.y);
            if let (Some(x2), Some(y2)) = (e.x2, e.y2) {
                let (a, b) = f(x2, y2);
                e.x2 = Some(a);
                e.y2 = Some(b);
            }
            let bends = e.bends();
            if !bends.is_empty() {
                e.set_bends(&bends.iter().map(|(x, y)| f(*x, *y)).collect::<Vec<_>>());
            }
        });
    }

    /// Grupează selecția (sau o desparte): grupul se alege și se mută dintr-o bucată.
    pub(super) fn set_group(&mut self, p: &mut ProjectData, group: bool) {
        let id = uuid::Uuid::new_v4().to_string();
        self.edit_selection(p, |e| {
            if group {
                e.extra.insert("grp".into(), json!(id));
            } else {
                e.extra.remove("grp");
            }
        });
    }

    /// Elementele nou alese trag după ele întregul grup din care fac parte.
    pub(super) fn expand_groups(&mut self, p: &mut ProjectData) {
        let now = self.selection();
        let fresh: Vec<String> = now.iter().filter(|i| !self.prev_sel.contains(i)).cloned().collect();
        if !fresh.is_empty() {
            let level = self.level(p).clone();
            let groups: Vec<&Value> = level.iter().filter(|e| fresh.contains(&e.id)).filter_map(|e| e.extra.get("grp")).collect();
            if !groups.is_empty() {
                let extra: Vec<String> = level.iter().filter(|e| e.extra.get("grp").is_some_and(|g| groups.contains(&g)) && !now.contains(&e.id)).map(|e| e.id.clone()).collect();
                let mut ids = now.clone();
                ids.extend(extra);
                self.set_selection(ids);
            }
        }
        self.prev_sel = self.selection();
    }

    /// Mută selecția astfel încât primul element ales să ajungă în `to`.
    pub(super) fn move_selection_to(&mut self, p: &mut ProjectData, to: Pos2) {
        let ids = self.selection();
        let Some(first) = self.level(p).iter().find(|e| ids.first() == Some(&e.id)).map(|e| Pos2::new(e.x as f32, e.y as f32)) else { return };
        let d = to - first;
        self.checkpoint(p);
        for e in self.level(p).iter_mut().filter(|e| ids.contains(&e.id)) {
            shift_el(e, d);
        }
    }
}
