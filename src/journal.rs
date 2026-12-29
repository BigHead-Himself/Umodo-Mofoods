//! What was eaten, day by day, and how far along the goals are.

use crate::Mofoods;
use crate::model::{Aim, Inside, Meal, NUTRIENTS, Portion, few, icon_of, nutrient, obj};
use egui::{Align, Align2, Rect, Sense, Ui, pos2, vec2};
use jiff::civil::Date;
use metalcore::widgets::time::{add_days, say};
use metalcore::{Btn, Metal, Num, Pop, TimeBox, Tips, icons, pop, show, toggle};
use serde_json::json;
use std::collections::BTreeMap;
use umodo_kit::rows::{RowDid, under};
use umodo_kit::{Cell, Goal, Rows, at_day, day_of, day_start, goal_bars, ms_of_day};
use umodo_sdk::{Area, Cx};

const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

pub fn long_day(d: Date) -> String {
    format!("{}, {} {}", DAYS[d.weekday().to_monday_zero_offset() as usize], metalcore::widgets::time::MONTHS[d.month() as usize - 1], d.day())
}

/// What an area shows.
pub struct Sight {
    /// The day that the goals are about, and that things are added to.
    pub day: Date,
    /// Where the journal goes to with the next picture.
    pub go: Option<Date>,
    pub back: i64,
    pub high: BTreeMap<Date, f32>,
    pub quick: umodo_kit::Quick,
    /// The meal that was used last: its day and its name.
    pub meal: Option<(Date, String)>,
    /// The meals that are shown though nothing was eaten yet.
    pub fresh: Option<(Date, String)>,
    pub over: Option<(Meal, usize)>,
    /// Only what counted for this nutrient.
    pub only: Option<String>,
    pub average: bool,
    /// The food or recipe in the editor.
    pub chosen: Option<String>,
    pub weigh: bool,
    /// For so many pictures the journal stays where it was sent to, until it stands still.
    pub hold: u8,
}

impl Sight {
    pub fn new(day: Date) -> Sight {
        Sight { day, go: Some(day), back: 13, high: BTreeMap::new(), quick: Default::default(), meal: None, fresh: None, over: None, only: None, average: false, chosen: None, weigh: false, hold: 4 }
    }
}

enum Do {
    Change(Meal, Option<Meal>),
    Add(Date, String, Portion),
    Fresh(Date, String),
    Open(String),
    Yesterday(Date, String),
    Recipe(Meal),
    New(Date, String, String),
}

impl Mofoods {
    pub fn journal(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let now = cx.now();
        let today = day_of(now.at, &now);
        let Some(s) = self.sights.get(&area) else { return };
        if let Some(n) = s.only.clone() {
            return self.counted(ui, cx, area, &n);
        }
        let (active, go, back) = (s.day, s.go, s.back);
        let first = add_days(today, -back).min(add_days(active, -6));
        let planned = self.m.meals(cx, day_start(today, &now), day_start(add_days(today, 15), &now)).last().map_or(today, |m| day_of(m.t, &now));
        let last = today.max(active).max(planned);
        let mut acts = vec![];
        let mut touched = None;
        let mut seen: Vec<(Date, Rect)> = vec![];
        let mut over = None;
        egui::ScrollArea::vertical().id_salt(("journal", area)).auto_shrink([false, false]).show(ui, |ui| {
            let sight = ui.clip_rect();
            ui.vertical_centered(|ui| {
                if ui.add(Btn::new("Two weeks more").icon("arrow-up").flat().tip("Earlier days")).clicked() {
                    touched = Some((first, true));
                }
            });
            let mut d = first;
            while d <= last {
                let known = self.sights.get(&area).and_then(|s| s.high.get(&d)).copied();
                let guess = known.unwrap_or(300.0);
                let r = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), guess));
                if go == Some(d) {
                    ui.scroll_to_rect_animation(r, Some(if d == today { Align::Max } else { Align::Min }), egui::style::ScrollAnimation::none());
                }
                if known.is_some() && !sight.expand(200.0).intersects(r) {
                    ui.allocate_exact_size(r.size(), Sense::hover());
                } else {
                    let q = ui.push_id(d, |ui| self.one_day(ui, cx, area, d, d == active, &mut acts, &mut over)).response.rect;
                    if known.is_none_or(|h| (h - q.height()).abs() > 0.5) {
                        if let Some(s) = self.sights.get_mut(&area) {
                            s.high.insert(d, q.height());
                        }
                        ui.ctx().request_repaint();
                    }
                    if ui.input(|i| i.pointer.any_pressed()) && ui.rect_contains_pointer(q) {
                        touched = Some((d, false));
                    }
                    seen.push((d, q));
                }
                d = add_days(d, 1);
            }
        });
        let all = ui.min_rect();
        if let Some(s) = self.sights.get_mut(&area) {
            // Heights settle first.
            if s.go.is_some() {
                ui.ctx().request_repaint();
                let known = seen.iter().any(|x| Some(x.0) == s.go);
                s.hold = if known { s.hold.saturating_sub(1) } else { 4 };
                if s.hold == 0 {
                    s.go = None;
                    s.hold = 4;
                }
            }
            s.over = over;
            if let Some((d, more)) = touched {
                if more {
                    s.back += 14;
                    s.go = Some(d);
                } else {
                    s.day = d;
                }
            } else if go.is_none() && !seen.iter().any(|x| x.0 == active && x.1.intersects(all)) {
                // It was scrolled away: the one in the middle is it now.
                if let Some(x) = seen.iter().min_by(|a, b| (a.1.center().y - all.center().y).abs().total_cmp(&(b.1.center().y - all.center().y).abs())) {
                    s.day = x.0;
                }
            }
        }
        for a in acts {
            match a {
                Do::Change(m, n) => {
                    let n = n.filter(|n| !n.rows.is_empty());
                    self.m.change(cx, Some(m), n);
                }
                Do::Add(d, name, p) => {
                    self.m.add(cx, d, &name, vec![p]);
                    if let Some(s) = self.sights.get_mut(&area) {
                        s.fresh = None;
                        s.meal = Some((d, name));
                    }
                }
                Do::Fresh(d, name) => if let Some(s) = self.sights.get_mut(&area) {
                    s.fresh = Some((d, name.clone()));
                    s.meal = Some((d, name));
                    s.high.remove(&d);
                },
                Do::Open(id) => self.choose(cx, area, &id, true),
                Do::Yesterday(d, name) => self.same(cx, d, &name),
                Do::Recipe(m) => self.as_recipe(cx, area, &m),
                Do::New(d, name, title) => {
                    if let Some(id) = self.new_food(cx, area, &title) && let Some(p) = self.m.portion(&id, 100.0, "g") {
                        self.m.add(cx, d, &name, vec![p]);
                    }
                }
            }
        }
    }

    pub fn as_recipe(&mut self, cx: &mut Cx, area: Area, m: &Meal) {
        let title = m.rows.iter().map(|r| r.title.as_str()).take(2).collect::<Vec<_>>().join(" with ");
        if let Some(id) = self.m.items.make(cx, "recipe", obj(json!({"title": title, "portions": 1, "foods": {"rows": m.rows}})), "The recipe is gone") {
            self.choose(cx, area, &id, true);
        }
    }

    /// Eats the same as the day before.
    pub fn same(&mut self, cx: &mut Cx, d: Date, name: &str) {
        let Some(m) = (1..8).find_map(|n| self.m.day(cx, add_days(d, -n)).into_iter().find(|m| m.name == name && !m.rows.is_empty())) else {
            return cx.toast("history", format!("There was no {} in the week before", name.to_lowercase()));
        };
        self.m.add(cx, d, name, m.rows);
    }

    #[expect(clippy::too_many_arguments)]
    fn one_day(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area, d: Date, active: bool, acts: &mut Vec<Do>, over: &mut Option<(Meal, usize)>) {
        let t = self.theme.clone();
        let now = cx.now();
        let today = day_of(now.at, &now);
        let meals = self.m.day(cx, d);
        let eaten = self.m.eaten(cx, d);
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(vec2(w, t.row() * 1.15), Sense::hover());
        let p = ui.painter();
        p.rect_filled(r, t.round_small(), if active { t.c.raised_2 } else { t.c.raised });
        if active {
            p.rect_filled(Rect::from_min_size(r.min, vec2(3.0, r.height())), t.round_small(), t.c.accent);
        }
        let text = if d == today { format!("Today, {}", long_day(d)) } else { long_day(d) };
        p.text(pos2(r.min.x + 10.0, r.center().y), Align2::LEFT_CENTER, text, t.strong(), t.c.text_strong);
        p.text(pos2(r.max.x - 8.0, r.center().y), Align2::RIGHT_CENTER, format!("{} kcal", few(eaten.get("energy").copied().unwrap_or(0.0))), t.strong(), t.c.text_strong);
        // Its weight.
        let from = day_start(d, &now);
        let mut kg = self.m.weighings(cx, from, from + trakore::DAY).last().map_or(0.0, |w| w.kg);
        metalcore::row(ui, |ui| {
            ui.add_space(4.0);
            let (q, _) = ui.allocate_exact_size(vec2(16.0, t.row()), Sense::hover());
            icons::paint(ui.painter(), q.center(), "scale", 14.0, t.c.muted);
            let weigh = d == today && self.sights.get_mut(&area).is_some_and(|s| std::mem::take(&mut s.weigh));
            let r = ui.add(Num::new(&mut kg).step(0.1).range(0.0, 500.0).unit("kg").typing(weigh).tip("The weight of this day (K)"));
            if r.changed() && !r.dragged() || r.drag_stopped() {
                self.m.weigh(cx, d, kg);
            }
        });
        for m in &meals {
            ui.push_id((&m.track, m.t), |ui| self.one_meal(ui, cx, d, m, acts, over));
        }
        let fresh = self.sights.get(&area).and_then(|s| s.fresh.clone()).filter(|f| f.0 == d && !meals.iter().any(|m| m.name == f.1));
        if let Some((_, name)) = &fresh {
            let t = at_day(d, self.m.names.iter().find(|n| n.0 == *name).map_or(0, |n| n.1), &now);
            let m = Meal { name: name.clone(), t, ..Default::default() };
            ui.push_id(name, |ui| self.one_meal(ui, cx, d, &m, acts, over));
        }
        let missing: Vec<String> = self.m.names.iter().map(|n| n.0.clone()).filter(|n| !meals.iter().any(|m| m.name == *n) && fresh.as_ref().is_none_or(|f| f.1 != *n)).collect();
        if !missing.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for n in missing {
                    if ui.add(Btn::new(n.as_str()).icon("plus").flat().small().ink(t.c.muted).tip("Add this meal")).clicked() {
                        acts.push(Do::Fresh(d, n));
                    }
                }
            });
        }
        ui.add_space(10.0);
    }

    fn one_meal(&mut self, ui: &mut Ui, cx: &mut Cx, d: Date, m: &Meal, acts: &mut Vec<Do>, over: &mut Option<(Meal, usize)>) {
        let t = self.theme.clone();
        let now = cx.now();
        let ahead = m.t > now.at;
        let inside = m.inside();
        let real = !m.rows.is_empty();
        let mut ms = ms_of_day(m.t, &now);
        if ahead {
            ui.multiply_opacity(0.62);
        }
        let mut dots = None;
        metalcore::ends(ui, |ui| {
            let (q, _) = ui.allocate_exact_size(vec2(18.0, t.row()), Sense::hover());
            icons::paint(ui.painter(), q.center(), icon_of(&m.name), 15.0, t.hue(20.0));
            ui.strong_text(&m.name);
            if ahead && real {
                ui.faint("planned");
            }
        }, |ui| {
            if TimeBox::new(&mut ms).tip("When it was").show(ui).changed() && real {
                acts.push(Do::Change(m.clone(), Some(Meal { t: at_day(d, ms, &now), ..m.clone() })));
            }
            ui.faint(&format!("{} kcal", few(inside.get("energy").copied().unwrap_or(0.0))));
            dots = Some(ui.ico("ellipsis", "More actions"));
        });
        if let Some(b) = dots {
            pop::menu(&b, |ui| {
                if pop::menu_item(ui, "copy-plus", "The same as yesterday", "Y").clicked() {
                    acts.push(Do::Yesterday(d, m.name.clone()));
                }
                if real {
                    if pop::menu_item(ui, "book-plus", "Save as recipe", "").clicked() {
                        acts.push(Do::Recipe(m.clone()));
                    }
                    pop::submenu(ui, "calendar-arrow-down", "Move to another day", |ui| {
                        for n in [-2i64, -1, 1, 2, 3] {
                            let to = add_days(d, n);
                            if pop::menu_item(ui, "", &say(to, day_of(now.at, &now)), "").clicked() {
                                acts.push(Do::Change(m.clone(), Some(Meal { t: at_day(to, ms, &now), ..m.clone() })));
                            }
                        }
                    });
                    pop::menu_line(ui);
                    if pop::menu_danger(ui, "trash-2", "Delete", "").clicked() {
                        acts.push(Do::Change(m.clone(), None));
                    }
                }
            });
        }
        let wide = ui.available_width();
        let cols: Vec<&str> = if wide < 430.0 { vec!["energy"] } else { self.columns.iter().map(String::as_str).take(((wide - 330.0) / 62.0).max(1.0) as usize).collect() };
        let mut cells = vec![Cell::new("Food", if wide < 430.0 { 3.0 } else { 4.0 }).faint("Add food"), Cell::new("Amount", 58.0).number(), Cell::new("Unit", if wide < 430.0 { 56.0 } else { 78.0 })];
        cells.extend(cols.iter().filter_map(|c| nutrient(c)).map(|n| Cell::new(n.title, 1.0).says()));
        let rows: Vec<Vec<String>> = m.rows.iter().map(|p| {
            let mut l = vec![p.title.clone(), few(p.amount), p.unit.clone()];
            l.extend(cols.iter().map(|c| nutrient(c).map_or(String::new(), |n| p.inside.get(*c).map_or("–".to_string(), |v| few(v * n.by)))));
            l
        }).collect();
        let id = ui.scope_id().with("rows");
        let found: std::cell::RefCell<Vec<String>> = Default::default();
        let fits = |c: usize, text: &str| -> Vec<(String, String, String)> {
            match c {
                0 => {
                    let l = self.m.fitting(cx, text, ms, 8);
                    let out = l.iter().filter_map(|id| self.m.items.get(id)).map(|t| {
                        let kcal = if t.kind == "recipe" { self.m.of_recipe(&t.id).get("energy").copied().unwrap_or(0.0) } else { t.whole("per-100")["energy"].as_f64().unwrap_or(0.0) };
                        let icon = if t.text("icon").is_empty() { if t.kind == "recipe" { "cooking-pot" } else { "apple" } } else { t.text("icon") };
                        (icon.to_string(), t.title().to_string(), format!("{} kcal per {}", few(kcal), if t.kind == "recipe" { "portion" } else { "100 g" }))
                    }).collect();
                    *found.borrow_mut() = l;
                    out
                }
                _ => vec![],
            }
        };
        let did = Rows { id, cells: &cells, total: None, fits: &fits }.show(ui, &rows);
        if let Some(n) = under(ui, id) && real {
            *over = Some((m.clone(), n));
        }
        let put = |r: usize, p: Portion| {
            let mut n = m.clone();
            if r < n.rows.len() { n.rows[r] = p } else { n.rows.push(p) }
            n
        };
        match did {
            Some(RowDid::Fit(r, 0, k, text)) => {
                let l = { let f = found.borrow(); if f.is_empty() { self.m.fitting(cx, &text, ms, 8) } else { f.clone() } };
                if let Some(id) = l.get(k) {
                    let old = m.rows.get(r);
                    // A food that was eaten before comes with the amount of the last time.
                    let last = self.last_amount(cx, id);
                    let (a, u) = old.map(|o| (o.amount, o.unit.clone())).or(last).unwrap_or_else(|| { let u = self.m.units(id); u.get(1).map_or((100.0, u[0].0.clone()), |x| (1.0, x.0.clone())) });
                    if let Some(p) = self.m.portion(id, a, &u) {
                        if real { acts.push(Do::Change(m.clone(), Some(put(r, p)))) } else { acts.push(Do::Add(d, m.name.clone(), p)) }
                    }
                }
            }
            Some(RowDid::Set(r, 0, text)) if !text.trim().is_empty() => {
                let l = self.m.fitting(cx, &text, ms, 1);
                match l.first() {
                    Some(id) => {
                        let (a, u) = self.last_amount(cx, id).unwrap_or((100.0, "g".into()));
                        if let Some(p) = self.m.portion(id, a, &u) {
                            if real { acts.push(Do::Change(m.clone(), Some(put(r, p)))) } else { acts.push(Do::Add(d, m.name.clone(), p)) }
                        }
                    }
                    None => acts.push(Do::New(d, m.name.clone(), text)),
                }
            }
            Some(RowDid::Set(r, c, text)) => if let Some(o) = m.rows.get(r) {
                let amount = if c == 1 { text.trim().replace(',', ".").parse().unwrap_or(o.amount) } else { o.amount };
                let unit = if c == 2 { text.trim() } else { &o.unit };
                // A food that is gone keeps what it had, for the new amount.
                let p = self.m.portion(o.thing(), amount, unit).unwrap_or_else(|| { let mut i = Inside::new(); crate::model::add_up(&mut i, &o.inside, amount / o.amount.max(0.001)); Portion { amount, inside: i, ..o.clone() } });
                acts.push(Do::Change(m.clone(), Some(put(r, p))));
            },
            Some(RowDid::Gone(r)) => {
                let mut n = m.clone();
                if r < n.rows.len() {
                    n.rows.remove(r);
                    acts.push(Do::Change(m.clone(), Some(n)));
                }
            }
            _ => {}
        }
        // A click with Ctrl, or two of them, open the food.
        if let Some(n) = under(ui, id) && ui.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary) || i.modifiers.command && i.pointer.primary_clicked()) && let Some(p) = m.rows.get(n) {
            acts.push(Do::Open(p.thing().to_string()));
        }
        ui.add_space(4.0);
    }

    pub fn last_amount(&self, cx: &Cx, id: &str) -> Option<(f64, String)> {
        let now = cx.now().at;
        self.m.meals(cx, now - 60 * trakore::DAY, now + trakore::DAY).iter().rev().find_map(|m| m.rows.iter().find(|r| r.thing() == id).map(|r| (r.amount, r.unit.clone())))
    }

    /// More or less of the portion under the mouse.
    pub fn change_amount(&mut self, cx: &mut Cx, area: Area, by: f64) {
        let Some((m, r)) = self.sights.get(&area).and_then(|s| s.over.clone()) else { return cx.toast("mouse-pointer", "Point at a portion first") };
        let Some(m) = self.m.day(cx, day_of(m.t, &cx.now())).into_iter().find(|x| x.t == m.t && x.track == m.track) else { return };
        let Some(o) = m.rows.get(r) else { return };
        let step = if o.unit == "g" || o.unit == "ml" { 10.0 } else { 0.5 };
        let a = (o.amount + by * step).max(step);
        if let Some(p) = self.m.portion(o.thing(), a, &o.unit) {
            let mut n = m.clone();
            n.rows[r] = p;
            if let Some(s) = self.sights.get_mut(&area) {
                s.over = Some((n.clone(), r));
            }
            self.m.change(cx, Some(m), Some(n));
        }
    }

    /// What counted for a nutrient on the day in sight, the largest share first.
    fn counted(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area, name: &str) {
        let t = self.theme.clone();
        let Some(n) = nutrient(name) else { return };
        let Some(d) = self.sights.get(&area).map(|s| s.day) else { return };
        let now = cx.now();
        let l = self.m.day(cx, d);
        let mut rows: Vec<(&Meal, &Portion, f64)> = l.iter().filter(|m| m.t <= now.at).flat_map(|m| m.rows.iter().map(move |p| (m, p, p.inside.get(name).copied().unwrap_or(0.0)))).filter(|x| x.2 > 0.0).collect();
        rows.sort_by(|a, b| b.2.total_cmp(&a.2));
        let sum: f64 = rows.iter().map(|r| r.2).sum();
        let mut back = false;
        let mut open = None;
        metalcore::ends(ui, |ui| ui.head(if n.icon.is_empty() { "circle-dot" } else { n.icon }, &format!("{} on {}", n.title, long_day(d))), |ui| {
            back = ui.add(Btn::new("The whole day").icon("x").tip("Shows the journal again")).clicked();
        });
        metalcore::flow::scroll_y(ui, "counted", |ui| {
            for (m, p, v) in &rows {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), t.row() * 1.3), Sense::click());
                let q = ui.painter();
                if resp.hovered() {
                    q.rect_filled(r, t.round_small(), t.c.row_hover);
                }
                let part = (v / sum.max(1e-9)) as f32;
                q.rect_filled(Rect::from_min_size(pos2(r.min.x, r.max.y - 4.0), vec2(r.width() * part, 3.0)), 1.5, t.hue(n.hue));
                q.text(pos2(r.min.x + 6.0, r.center().y - 2.0), Align2::LEFT_CENTER, &p.title, t.font(), t.c.text);
                q.text(pos2(r.max.x - 90.0, r.center().y - 2.0), Align2::RIGHT_CENTER, format!("{} {}, {}", few(p.amount), p.unit, m.name), t.small(), t.c.muted);
                q.text(pos2(r.max.x - 6.0, r.center().y - 2.0), Align2::RIGHT_CENTER, format!("{} {}", few(v * n.by), n.unit), t.strong(), t.c.text_strong);
                if resp.tip(&format!("{:.0} % of the day", part * 100.0)).clicked() {
                    open = Some(p.thing().to_string());
                }
            }
            if rows.is_empty() {
                show::nothing(ui, "circle-dashed", &format!("No {} yet", n.title.to_lowercase()), "Nothing that was eaten on this day holds any.");
            }
        });
        if back && let Some(s) = self.sights.get_mut(&area) {
            s.only = None;
            s.go = Some(d);
        }
        if let Some(id) = open {
            self.choose(cx, area, &id, true);
        }
    }

    pub fn goals_panel(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let now = cx.now();
        let today = day_of(now.at, &now);
        let Some(s) = self.sights.get(&area) else { return };
        let (d, mut average, only) = (s.day, s.average, s.only.clone());
        let mut n = usize::from(average);
        if toggle::cycle(ui, &mut n, &[("calendar", "Day", "What was eaten on the day in sight"), ("calendar-range", "Average of the week", "Of the seven days up to the one in sight")]).clicked() {
            average = n % 2 == 1;
        }
        let v = if average {
            let l: Vec<Inside> = (0..7).map(|k| self.m.eaten(cx, add_days(d, -k))).filter(|m| !m.is_empty()).collect();
            let mut m = Inside::new();
            l.iter().for_each(|x| crate::model::add_up(&mut m, x, 1.0 / l.len() as f64));
            m
        } else {
            self.m.eaten(cx, d)
        };
        ui.faint(&if average { format!("The week up to {}", say(d, today)) } else { long_day(d) });
        let l: Vec<(Goal, String)> = self.m.aims.iter().filter_map(|a| {
            let n = nutrient(&a.nutrient)?;
            Some((Goal { icon: if n.icon.is_empty() { "circle-dot".into() } else { n.icon.into() }, name: n.title.into(), unit: n.unit.into(), now: v.get(n.name).copied().unwrap_or(0.0) * n.by, least: a.least.map(|x| x * n.by), most: a.most.map(|x| x * n.by), hue: Some(n.hue), on: only.as_deref() == Some(n.name) }, a.nutrient.clone()))
        }).collect();
        let goals: Vec<Goal> = l.iter().map(|x| x.0.clone()).collect();
        let hit = goal_bars(ui, &goals);
        if let Some(s) = self.sights.get_mut(&area) {
            s.average = average;
            if let Some(k) = hit {
                s.only = if s.only.as_deref() == Some(&l[k].1) { None } else { Some(l[k].1.clone()) };
            }
        }
        if goals.is_empty() {
            ui.faint("There are no goals yet.");
        }
        if ui.btn("pencil", "Set goals", "What should be reached each day, and what is too much").clicked() {
            self.aiming = true;
        }
    }

    pub fn set_goals(&mut self, ui: &mut Ui, cx: &mut Cx) {
        if !self.aiming {
            return;
        }
        let p = Pop::long("goals", "target", "Goals for each day").wide(430.0).show(ui.ctx(), |ui| {
            ui.faint("What you leave empty doesn't matter. Umodo proposes nothing.");
            let rows: Vec<Vec<String>> = self.m.aims.iter().map(|a| {
                let n = nutrient(&a.nutrient);
                let v = |x: Option<f64>| x.map_or(String::new(), |x| few(x * n.map_or(1.0, |n| n.by)).replace(',', ""));
                vec![n.map_or(a.nutrient.clone(), |n| n.title.to_string()), v(a.least), v(a.most), n.map_or("", |n| n.unit).to_string()]
            }).collect();
            let cells = [Cell::new("Nutrient", 2.0).faint("Add one"), Cell::new("At least", 1.0).number(), Cell::new("At most", 1.0).number(), Cell::new("Unit", 50.0).says()];
            let find = |text: &str| -> Vec<&'static crate::model::Nutrient> { let f = text.trim().to_lowercase(); NUTRIENTS.iter().filter(|n| n.title.to_lowercase().contains(&f)).take(8).collect() };
            let fits = |c: usize, text: &str| if c == 0 { find(text).iter().map(|n| (if n.icon.is_empty() { "circle-dot" } else { n.icon }.to_string(), n.title.to_string(), n.unit.to_string())).collect() } else { vec![] };
            Rows { id: ui.scope_id().with("aims"), cells: &cells, total: None, fits: &fits }.show(ui, &rows).map(|d| match d {
                RowDid::Fit(r, _, k, text) => (r, 0, find(&text).get(k).map_or(String::new(), |n| n.name.to_string())),
                RowDid::Set(r, 0, text) => (r, 0, find(&text).first().map_or(String::new(), |n| n.name.to_string())),
                RowDid::Set(r, c, text) => (r, c, text),
                RowDid::Gone(r) => (r, 9, String::new()),
            })
        });
        if let Some((r, c, text)) = p.inner {
            let mut l = self.m.aims.clone();
            match c {
                9 => { if r < l.len() { l.remove(r); } }
                0 if !text.is_empty() => if r < l.len() { l[r].nutrient = text } else { l.push(Aim { nutrient: text, ..Default::default() }) },
                c => if let Some(a) = l.get_mut(r) {
                    let v = text.trim().replace(',', ".").parse::<f64>().ok().map(|v| v / nutrient(&a.nutrient).map_or(1.0, |n| n.by));
                    if c == 1 { a.least = v } else { a.most = v }
                },
            }
            self.m.aims = l;
            let _ = cx.call("set", json!({"name": "goals", "value": self.m.aims}));
        }
        if p.ended.is_some() {
            self.aiming = false;
        }
    }

    /// Nutrients by days, each as bright as its goal is close.
    pub fn nutrients_view(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let now = cx.now();
        let today = day_of(now.at, &now);
        if self.m.aims.is_empty() {
            show::nothing(ui, "target", "There are no goals yet", "With goals, this shows how close each day came to them.");
            ui.vertical_centered(|ui| if ui.add(Btn::new("Set goals").icon("pencil").main()).clicked() { self.aiming = true });
            return;
        }
        let Some(p) = self.ex.period(area) else { return };
        let (a, b) = p.days();
        let n = metalcore::widgets::time::days_between(a, b).clamp(1, 400) as usize;
        let cell = ((ui.available_width() - 130.0) / n as f32).clamp(4.0, 30.0);
        let l: Vec<Inside> = (0..n as i64).map(|k| self.m.eaten(cx, add_days(a, k))).collect();
        let col: Vec<String> = (0..n).map(|k| { let d = add_days(a, k as i64); if n <= 31 && cell >= 18.0 { d.day().to_string() } else if d.day() == 1 { metalcore::widgets::time::MONTHS[d.month() as usize - 1][..3].to_string() } else { String::new() } }).collect();
        let rows: Vec<String> = self.m.aims.iter().map(|a| nutrient(&a.nutrient).map_or(a.nutrient.clone(), |n| n.title.to_string())).collect();
        ui.faint("The brighter, the closer to the goal. A click opens the day.");
        ui.add_space(4.0);
        let mut hit = None;
        metalcore::flow::scroll_y(ui, "nutrients", |ui| {
            hit = metalcore::widgets::graph::heat(ui, "nutrients", &col, &rows, &|c, r| (!l[c].is_empty()).then(|| self.m.aims[r].close(l[c].get(&self.m.aims[r].nutrient).copied().unwrap_or(0.0)).powi(2)), self.theme.c.accent, cell, &|c, r, _| {
                let (aim, d) = (&self.m.aims[r], add_days(a, c as i64));
                let k = nutrient(&aim.nutrient);
                let by = k.map_or(1.0, |k| k.by);
                let goal = match (aim.least, aim.most) { (Some(x), Some(y)) => format!("{} to {}", few(x * by), few(y * by)), (Some(x), _) => format!("at least {}", few(x * by)), (_, Some(y)) => format!("at most {}", few(y * by)), _ => String::new() };
                (rows[r].clone(), format!("{}: {} {}, goal {goal}", say(d, today), few(l[c].get(&aim.nutrient).copied().unwrap_or(0.0) * by), k.map_or("", |k| k.unit)))
            });
        });
        if let Some((c, _)) = hit {
            self.go(cx, area, add_days(a, c as i64));
        }
    }
}
