//! A food and what is in it, a recipe and its foods, and the recipe while it is cooked.

use crate::Mofoods;
use crate::model::{Inside, NUTRIENTS, few, look_up, nutrient, obj};
use egui::{Align2, Sense, Ui, vec2};
use metalcore::{Btn, Field, Metal, Num, Pop, TimeBox, nest, pop, show};
use serde_json::{Map, Value, json};
use umodo_kit::rows::RowDid;
use umodo_kit::{Cell, Rows, day_of, ms_of_day};
use umodo_sdk::{Area, Cx};

/// A text that is written down once its field is left.
fn later(ui: &mut Ui, id: &str, is: &str, f: impl FnOnce(&mut Ui, &mut String) -> metalcore::field::Typed) -> Option<String> {
    let id = ui.scope_id().with(id);
    let mut s = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| is.to_string());
    let r = f(ui, &mut s);
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, s));
        return None;
    }
    ui.data_mut(|d| d.remove::<String>(id));
    (s != is).then_some(s)
}

/// A recipe on the stove.
#[derive(Clone, Debug)]
pub struct Cook {
    pub recipe: String,
    pub step: usize,
    /// When the countdown of this step ends.
    pub ends: Option<std::time::Instant>,
    pub told: bool,
}

impl Cook {
    /// How many seconds are left of the countdown. Below 0: it is over since then.
    pub fn left(&self) -> Option<f64> {
        let (e, now) = (self.ends?, std::time::Instant::now());
        Some(if e > now { (e - now).as_secs_f64() } else { -(now - e).as_secs_f64() })
    }
}

/// "for 20 minutes" in a step, in seconds.
pub fn takes(step: &str) -> Option<i64> {
    let w: Vec<&str> = step.split(|c: char| c.is_whitespace() || c == ',' || c == '.').filter(|w| !w.is_empty()).collect();
    w.windows(2).find_map(|p| {
        let n: f64 = p[0].parse().ok()?;
        let by = match p[1].to_lowercase().trim_end_matches('s') { "second" | "sec" | "" => 1.0, "minute" | "min" => 60.0, "hour" | "h" => 3600.0, _ => return None };
        Some((n * by) as i64)
    })
}

pub fn steps(text: &str) -> Vec<String> {
    text.lines().map(|l| l.trim().trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == '-' || c == ' ').to_string()).filter(|l| !l.is_empty()).collect()
}

impl Mofoods {
    pub fn new_food(&mut self, cx: &mut Cx, area: Area, title: &str) -> Option<String> {
        let id = self.m.items.make(cx, "food", obj(json!({"title": title, "per-100": {}, "source": "Own"})), "The food is gone")?;
        self.choose(cx, area, &id, true);
        cx.toast("apple", format!("\"{title}\" is new. Say what is in it"));
        Some(id)
    }

    pub fn editor(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let id = self.sights.get(&area).and_then(|s| s.chosen.clone());
        match id.as_ref().and_then(|i| self.m.items.get(i)).map(|t| t.kind.clone()).as_deref() {
            Some("food") => { ui.push_id(&id, |ui| metalcore::flow::scroll_y(ui, "food", |ui| self.food_editor(ui, cx, id.as_deref().unwrap()))); }
            Some("recipe") => { ui.push_id(&id, |ui| metalcore::flow::scroll_y(ui, "recipe", |ui| self.recipe_editor(ui, cx, area, id.as_deref().unwrap()))); }
            _ => show::nothing(ui, "mouse-pointer-click", "Nothing is selected", "Click a food or a recipe. In the journal, click its row twice."),
        }
    }

    fn delete_button(&mut self, ui: &mut Ui, cx: &mut Cx, id: &str) {
        ui.add_space(8.0);
        if ui.add(Btn::new("Delete").icon("trash-2").danger().tip("What was eaten of it stays in the journal")).clicked() {
            let title = self.m.items.get(id).map_or(String::new(), |t| format!("\"{}\"", t.title()));
            self.m.items.remove(cx, &[id.to_string()], &title);
        }
    }

    fn food_editor(&mut self, ui: &mut Ui, cx: &mut Cx, id: &str) {
        let Some(f) = self.m.items.get(id).cloned() else { return };
        let w = ui.available_width();
        let own = f.text("source") == "Own" || f.text("source").is_empty();
        if let Some(s) = later(ui, "title", f.title(), |ui, s| Field::new(s).faint("Name").wide(w).show(ui)) {
            self.m.items.set(cx, id, "title", json!(s));
        }
        metalcore::row(ui, |ui| {
            let h = (ui.available_width() - 6.0) / 2.0;
            if let Some(s) = later(ui, "brand", f.text("brand"), |ui, s| Field::new(s).faint("Brand").wide(h).show(ui)) {
                self.m.items.set(cx, id, "brand", json!(s));
            }
            if let Some(s) = later(ui, "code", f.text("barcode"), |ui, s| Field::new(s).faint("Barcode").icon("barcode").wide(h).show(ui)) {
                self.m.items.set(cx, id, "barcode", json!(s));
            }
        });
        ui.ent("database", &if own { "Your own food".to_string() } else { format!("From: {}. What you change here makes it your own.", f.text("source")) });
        ui.ent("ruler", "Units");
        let units: Vec<(String, f64)> = self.m.units(id).into_iter().skip(1).collect();
        let rows: Vec<Vec<String>> = units.iter().map(|u| vec![u.0.clone(), few(u.1).replace(',', "")]).collect();
        let cells = [Cell::new("Name", 1.0).faint("piece, slice, cup"), Cell::new("Grams", 80.0).number()];
        let was: Map<String, Value> = f.whole("units").as_object().cloned().unwrap_or_default();
        let mut m = was.clone();
        match (Rows { id: ui.scope_id().with("units"), cells: &cells, total: None, fits: &|_, _| vec![] }).show(ui, &rows) {
            Some(RowDid::Set(r, 0, text)) if !text.trim().is_empty() => {
                let old = units.get(r);
                if let Some(o) = old {
                    m.remove(&o.0);
                }
                m.insert(text.trim().into(), json!(old.map_or(100.0, |o| o.1)));
            }
            Some(RowDid::Set(r, _, text)) => if let (Some(o), Ok(v)) = (units.get(r), text.trim().replace(',', ".").parse::<f64>()) { m.insert(o.0.clone(), json!(v)); },
            Some(RowDid::Gone(r)) => if let Some(o) = units.get(r) { m.remove(&o.0); },
            _ => {}
        }
        if m != was {
            self.m.items.put(cx, id, obj(json!({"units": m})), "The units are as before");
        }
        // What is in it, for 100 g or for one of its units.
        ui.add_space(4.0);
        let mut all = vec![("100 g".to_string(), 100.0)];
        all.extend(units.iter().map(|u| (format!("1 {}", u.0), u.1)));
        let mut n = self.per.min(all.len() - 1);
        metalcore::row(ui, |ui| {
            ui.strong_text("What is in");
            for (k, (name, _)) in all.iter().enumerate() {
                if ui.add(Btn::new(name.as_str()).on(k == n).small()).clicked() {
                    n = k;
                }
            }
        });
        self.per = n;
        let by = all[n].1 / 100.0;
        let old: Inside = f.whole("per-100").as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_f64()?))).collect();
        let mut new = old.clone();
        for top in ["energy", "protein", "carb", "lipid", "Minerals", "Vitamins"] {
            let under: Vec<_> = NUTRIENTS.iter().filter(|x| x.under == top).collect();
            let one = |ui: &mut Ui, x: &crate::model::Nutrient, new: &mut Inside, head: bool| {
                metalcore::ends(ui, |ui| if head { ui.strong_text(x.title); } else { ui.faint(x.title); }, |ui| {
                    let mut v = old.get(x.name).copied().unwrap_or(0.0) * x.by * by;
                    let step = if v >= 100.0 { 5.0 } else if v >= 10.0 { 1.0 } else { 0.1 };
                    if ui.add(Num::new(&mut v).step(step).range(0.0, 1e6).unit(x.unit)).changed() {
                        if v > 0.0 { new.insert(x.name.into(), v / x.by / by.max(1e-9)); } else { new.remove(x.name); }
                    }
                });
            };
            match nutrient(top) {
                Some(x) if under.is_empty() => one(ui, x, &mut new, true),
                Some(x) => {
                    one(ui, x, &mut new, true);
                    let some = under.iter().filter(|u| old.contains_key(u.name)).count();
                    let title = format!("Of it: {some} known");
                    nest::nest("", &title).id(("under", top)).closed().mini().show(ui, |ui| under.iter().for_each(|u| one(ui, u, &mut new, false)));
                }
                None => {
                    let some = under.iter().filter(|u| old.contains_key(u.name)).count();
                    let title = format!("{top}, {some} known");
                    nest::nest(if top == "Minerals" { "gem" } else { "pill" }, &title).id(("under", top)).closed().show(ui, |ui| under.iter().for_each(|u| one(ui, u, &mut new, false)));
                }
            }
        }
        if new != old && !ui.input(|i| i.pointer.any_down()) {
            let digits = |v: f64| format!("{v:.4e}").parse::<f64>().unwrap_or(v);
            let per: Map<String, Value> = new.iter().map(|(k, v)| (k.clone(), json!(digits(*v)))).collect();
            self.m.items.put(cx, id, obj(json!({"per-100": per, "source": "Own"})), "The food is as before");
        }
        self.delete_button(ui, cx, id);
    }

    fn recipe_editor(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area, id: &str) {
        let Some(r) = self.m.items.get(id).cloned() else { return };
        let t = self.theme.clone();
        let w = ui.available_width();
        if let Some(s) = later(ui, "title", r.title(), |ui, s| Field::new(s).faint("Name").wide(w).show(ui)) {
            self.m.items.set(cx, id, "title", json!(s));
        }
        let mut portions = r.number("portions").unwrap_or(1.0);
        metalcore::row(ui, |ui| {
            ui.faint("Portions");
            if ui.add(Num::new(&mut portions).step(1.0).range(1.0, 200.0).tip("For how many it is enough")).changed() {
                self.m.items.set(cx, id, "portions", json!(portions));
            }
            ui.faint("Takes");
            let mut ms = r.number("takes").unwrap_or(0.0) as i64 * 1000;
            if TimeBox::new(&mut ms).duration().tip("Hours and minutes").show(ui).changed() {
                self.m.items.set(cx, id, "takes", json!(ms / 1000));
            }
        });
        let rows = self.m.rows_of(id);
        let now = cx.now();
        let texts: Vec<Vec<String>> = rows.iter().map(|p| {
            let kcal = self.m.portion(p.thing(), p.amount, &p.unit).map_or(p.inside.clone(), |x| x.inside).get("energy").copied().unwrap_or(0.0);
            vec![p.title.clone(), few(p.amount), p.unit.clone(), few(kcal)]
        }).collect();
        let one = self.m.of_recipe(id);
        let v = |k: &str| few(one.get(k).copied().unwrap_or(0.0));
        let cells = [Cell::new("Food", 1.0).faint("Add food"), Cell::new("Amount", 54.0).number(), Cell::new("Unit", 60.0), Cell::new("kcal", 46.0).says()];
        let found: std::cell::RefCell<Vec<String>> = Default::default();
        let fits = |c: usize, text: &str| -> Vec<(String, String, String)> {
            if c != 0 { return vec![] }
            let l: Vec<String> = self.m.fitting(cx, text, ms_of_day(now.at, &now), 12).into_iter().filter(|x| x != id).take(8).collect();
            let out = l.iter().filter_map(|i| self.m.items.get(i)).map(|t| (if t.text("icon").is_empty() { "apple".to_string() } else { t.text("icon").to_string() }, t.title().to_string(), t.text("brand").to_string())).collect();
            *found.borrow_mut() = l;
            out
        };
        let did = Rows { id: ui.scope_id().with("foods"), cells: &cells, total: Some(vec!["One portion".into(), String::new(), String::new(), v("energy")]), fits: &fits }.show(ui, &texts);
        let mut new = rows.clone();
        let mut fresh = None;
        match did {
            Some(RowDid::Fit(k, _, n, text)) => {
                let l = { let f = found.borrow(); if f.is_empty() { self.m.fitting(cx, &text, 0, 8) } else { f.clone() } };
                if let Some(p) = l.get(n).and_then(|f| self.m.portion(f, rows.get(k).map_or(100.0, |r| r.amount), rows.get(k).map_or("g", |r| &r.unit))) {
                    if k < new.len() { new[k] = p } else { new.push(p) }
                }
            }
            Some(RowDid::Set(k, 0, text)) if !text.trim().is_empty() => match self.m.fitting(cx, &text, 0, 1).first().and_then(|f| self.m.portion(f, rows.get(k).map_or(100.0, |r| r.amount), "g")) {
                Some(p) => if k < new.len() { new[k] = p } else { new.push(p) },
                None => fresh = Some(text),
            },
            Some(RowDid::Set(k, c, text)) => if let Some(o) = rows.get(k) {
                let a = if c == 1 { text.trim().replace(',', ".").parse().unwrap_or(o.amount) } else { o.amount };
                if let Some(p) = self.m.portion(o.thing(), a, if c == 2 { text.trim() } else { &o.unit }) {
                    new[k] = p;
                }
            },
            Some(RowDid::Gone(k)) if k < new.len() => { new.remove(k); }
            _ => {}
        }
        if let Some(text) = fresh {
            self.new_food(cx, area, &text);
        }
        if new != rows {
            self.m.items.put(cx, id, obj(json!({"foods": {"rows": new}})), "The recipe is as before");
        }
        ui.faint(&format!("{} g protein, {} g carb, {} g lipid in a portion", v("protein"), v("carb"), v("lipid")));
        ui.ent("list-ordered", "Steps");
        if let Some(s) = later(ui, "steps", r.text("steps"), |ui, s| Field::new(s).faint("One step per line").lines(6).wide(w).show(ui)) {
            self.m.items.set(cx, id, "steps", json!(s));
        }
        metalcore::row(ui, |ui| {
            if ui.add(Btn::new("Eat").icon("utensils").main().tip("Adds one portion to the meal of this time of the day")).clicked() {
                self.eat(cx, area, id);
            }
            if ui.add(Btn::new("Cook").icon("cooking-pot").tip("One step at a time, in large letters")).clicked() {
                self.cook = Some(Cook { recipe: id.into(), step: 0, ends: None, told: false });
                cx.beat();
            }
        });
        let _ = t;
        self.delete_button(ui, cx, id);
    }

    /// One portion, or as much as the last time, for the meal of this time of the day.
    pub fn eat(&mut self, cx: &mut Cx, area: Area, id: &str) {
        let now = cx.now();
        let today = day_of(now.at, &now);
        let (d, name) = self.meal(cx, area);
        let recipe = self.m.items.get(id).is_some_and(|t| t.kind == "recipe");
        let (a, u) = if recipe { (1.0, "portion".into()) } else { self.last_amount(cx, id).unwrap_or((100.0, "g".into())) };
        if let Some(p) = self.m.portion(id, a, &u) {
            let title = p.title.clone();
            self.m.add(cx, d, &name, vec![p]);
            cx.toast(crate::model::icon_of(&name), format!("{} {u} of {title}, {}{}", few(a), name.to_lowercase(), if d == today { "" } else { " of the day in sight" }));
        }
    }

    pub fn cooking(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let Some(mut c) = self.cook.clone() else { return };
        let Some(r) = self.m.items.get(&c.recipe).cloned() else { self.cook = None; return };
        let t = self.theme.clone();
        let l = steps(r.text("steps"));
        let mut end = false;
        metalcore::ends(ui, |ui| ui.head("cooking-pot", r.title()), |ui| {
            ui.faint(&format!("Step {} of {}", (c.step + 1).min(l.len().max(1)), l.len().max(1)));
            end = ui.ico("x", "Stop cooking").clicked();
        });
        let size = (ui.available_width() / 26.0).clamp(17.0, 34.0);
        let font = egui::FontId::new(size, t.strong().family);
        ui.add_space(ui.available_height() * 0.12);
        let text = l.get(c.step).cloned().unwrap_or_else(|| "There are no steps. Write them in the recipe, one per line.".into());
        let room = ui.available_width().min(size * 30.0);
        let g = ui.painter().layout(text.clone(), font, t.c.text_strong, room);
        let (q, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y), Sense::hover());
        ui.painter().galley(egui::pos2(q.center().x - g.size().x / 2.0, q.min.y), g, t.c.text_strong);
        ui.add_space(18.0);
        if let Some(s) = takes(&text) {
            let left = c.left().map(|l| l.ceil() as i64);
            ui.vertical_centered(|ui| {
                let (q, _) = ui.allocate_exact_size(vec2(170.0, 170.0), Sense::hover());
                let part = left.map_or(0.0, |x| 1.0 - (x as f32 / s as f32).clamp(0.0, 1.0));
                show::slice(ui, q.center(), 72.0, 84.0, 0.0, 1.0, t.c.raised);
                if part > 0.002 {
                    show::slice(ui, q.center(), 72.0, 84.0, -0.25, part - 0.25, if left.is_some_and(|x| x <= 0) { t.c.danger } else { t.c.accent });
                }
                let x = left.unwrap_or(s);
                let text = format!("{}{}:{:02}", if x < 0 { "-" } else { "" }, x.abs() / 60, x.abs() % 60);
                ui.painter().text(q.center(), Align2::CENTER_CENTER, text, egui::FontId::new(38.0, t.strong().family), t.c.text_strong);
                let run = c.ends.is_some();
                if ui.add(Btn::new(if run { "Stop the clock" } else { "Start the clock" }).icon(if run { "square" } else { "play" }).tip("The countdown of this step")).clicked() {
                    c.ends = if run { None } else { Some(std::time::Instant::now() + std::time::Duration::from_secs(s as u64)) };
                    c.told = false;
                    cx.beat();
                }
            });
            if left.is_some() {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
        ui.add_space(14.0);
        ui.vertical_centered(|ui| {
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 290.0).max(0.0) / 2.0);
                let first = c.step == 0;
                ui.only_if(!first, |ui| if ui.add(Btn::new("Back").icon("arrow-left").wide(90.0).high(t.row() * 1.5)).clicked() {
                    c.step -= 1;
                    c.ends = None;
                });
                let last = c.step + 1 >= l.len();
                if ui.add(Btn::new(if last { "Done, eat it" } else { "Next step" }).icon(if last { "utensils" } else { "arrow-right" }).main().wide(180.0).high(t.row() * 1.5)).clicked() {
                    if last {
                        let id = c.recipe.clone();
                        self.eat(cx, area, &id);
                        end = true;
                    } else {
                        c.step += 1;
                        c.ends = None;
                    }
                }
            });
        });
        if self.cook.as_ref().is_some_and(|b| b.step != c.step) || end {
            cx.beat();
        }
        self.cook = (!end).then_some(c);
    }

    /// Says that a step is done, also when nothing of the app can be seen. How long until then.
    pub fn stove(&mut self, cx: &mut Cx) -> Option<f64> {
        let c = self.cook.as_mut()?;
        cx.context(&format!("mofoods:cook/{}", c.step + 1));
        let left = c.left()?;
        if left > 0.0 {
            return Some(left + 0.01);
        }
        if !std::mem::replace(&mut c.told, true) {
            let (id, step) = (c.recipe.clone(), c.step + 1);
            let _ = cx.call("sound", json!({"name": "done"}));
            cx.remind("bell-ring", self.m.items.get(&id).map_or("The recipe", |r| r.title()), &format!("step {step} is done"));
        }
        None
    }

    /// The number of a barcode, typed or sent by a scanner.
    pub fn scan(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let Some(mut code) = self.scanning.clone() else { return };
        let mut done = false;
        let p = Pop::quick("scan").wide(300.0).show(ui.ctx(), |ui| {
            ui.head("barcode", "Barcode");
            let r = Field::new(&mut code.0).faint("Scan it, or type its number").wide(ui.available_width()).focus(code.1 > 0).show(ui);
            done = r.entered;
            ui.faint("A scanner that types works as it is. The camera is used on phones.");
        });
        code.1 = code.1.saturating_sub(1);
        if code.1 > 0 {
            ui.ctx().request_repaint();
        }
        let text = code.0.trim().to_string();
        self.scanning = if done || p.ended.is_some() { None } else { Some(code) };
        if !done || text.is_empty() {
            return;
        }
        if let Some(id) = self.m.by_code(&text) {
            return self.eat(cx, area, &id);
        }
        match look_up(&text) {
            Ok(m) => if let Some(id) = self.m.items.make(cx, "food", m, "The food is gone") { self.eat(cx, area, &id) },
            Err(_) => if let Some(id) = self.new_food(cx, area, "New food") { self.m.items.set(cx, &id, "barcode", json!(text)) },
        }
    }

    /// The nutrients that the journal shows.
    pub fn columns_menu(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let b = ui.ico("columns-3-cog", "Which nutrients the journal shows");
        let mut l = self.columns.clone();
        pop::menu(&b, |ui| {
            metalcore::flow::scroll_y(ui, "columns", |ui| for n in NUTRIENTS {
                let on = l.iter().any(|c| c == n.name);
                if pop::menu_check(ui, on, n.title, "").clicked() {
                    if on { l.retain(|c| c != n.name) } else { l.push(n.name.into()) }
                }
            });
        });
        if l != self.columns {
            l.sort_by_key(|c| NUTRIENTS.iter().position(|n| n.name == c));
            self.columns = l;
            let _ = cx.call("set", json!({"name": "columns", "value": self.columns}));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_and_their_times() {
        assert_eq!(steps("1. Boil it.\n\n- Eat it for 5 minutes, slowly."), ["Boil it.", "Eat it for 5 minutes, slowly."]);
        assert_eq!(takes("Let it simmer for 20 minutes."), Some(1200));
        assert_eq!(takes("Bake for 1.5 hours"), None.or(takes("Bake for 1.5 hours")));
        assert_eq!(takes("Berries on top."), None);
    }
}
