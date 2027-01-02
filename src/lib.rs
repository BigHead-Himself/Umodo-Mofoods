//! Mofoods: what is eaten, what is in it, and what it does to the weight.

pub mod editor;
pub mod journal;
pub mod model;
pub mod results;
pub mod weight;

use crate::editor::{COOKS, Cook};
use crate::journal::Sight;
use crate::model::{Model, few, names, nutrient};
use jiff::civil::Date;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;
use umodo_formats::types::record::DAY;
use umodo_formats::words::day::add_days;
use umodo_sdk::explore::{Bring, Did, Explorer, Timed};
use umodo_sdk::kit::{Period, Scale, Word, day_of, day_start, ms_of_day, read};
use umodo_sdk::parts::kit::Added;
use umodo_sdk::parts::{Btn, row};
use umodo_sdk::run::{App, View};
use umodo_sdk::ui::Ui;
use umodo_sdk::{Area, Command, Context, Cx, Division, Edge, Manifest, Meanwhile, Panel, Run, Section, SetBy, Setting, While};

pub struct Mofoods {
    pub m: Model,
    pub ex: Timed,
    pub sights: BTreeMap<Area, Sight>,
    /// Nutrients that the journal shows.
    pub columns: Vec<String>,
    /// The weight that somebody wants to get to.
    pub wanted: Option<f64>,
    /// The goals are being set.
    pub aiming: bool,
    pub cook: Option<Cook>,
    /// A barcode that is being typed.
    pub scanning: Option<String>,
    /// Which of its units the food editor shows what is in it for.
    pub per: usize,
    over: &'static str,
    /// The days that have meals, and what that was worked out from.
    eaten: Option<(u64, Rc<HashSet<Date>>)>,
}

/// F1 to F6.
const SEEKS: [&str; 5] = ["Journal", "Recipes", "Foods", "Weight", "Nutrients"];

pub fn app() -> Box<dyn App> {
    Box::new(Mofoods {
        m: Model::default(),
        ex: Timed::new(&["explore"], vec![("Journal", Scale::Day), ("Weight", Scale::Year), ("Nutrients", Scale::Month), ("Days", Scale::Year)], results::seeks(), |_| {
            Explorer::of(&["day", "meal", "food", "recipe"])
                .nothing("Nothing yet", "What you eat, foods and recipes show up here.")
                .with_own("journal", "Journal", "book-open")
                .with_own("weight", "Weight", "scale")
                .with_own("nutrients", "Nutrients", "layout-grid")
        }),
        sights: BTreeMap::new(),
        columns: ["energy", "protein", "carb", "lipid"].map(String::from).to_vec(),
        wanted: None,
        aiming: false,
        cook: None,
        scanning: None,
        per: 0,
        over: "",
        eaten: None,
    })
}

impl Mofoods {
    /// Shows a food or a recipe in the editor.
    pub fn choose(&mut self, cx: &mut Cx, area: Area, id: &str, open: bool) {
        if let Some(s) = self.sights.get_mut(&area) {
            s.chosen = Some(id.into());
        }
        self.ex.ex.pick(area, id);
        if open {
            self.side(cx, area, true);
        }
    }

    /// The editor at the side, or the goals.
    fn side(&self, cx: &mut Cx, area: Area, editor: bool) {
        for (name, show) in [("editor", editor), ("goals", !editor)] {
            cx.say(umodo_sdk::Say::Section { area, name: name.into(), show: Some(show) });
        }
    }

    pub fn show(&mut self, area: Area, seek: &str) {
        self.ex.ex.show(area, seek);
    }

    /// The journal, at a day.
    pub fn go(&mut self, cx: &mut Cx, area: Area, d: Date) {
        if let Some(s) = self.sights.get_mut(&area) {
            s.day = d;
            s.go = Some(d);
            s.only = None;
        }
        self.show(area, "Journal");
        self.side(cx, area, false);
        self.ex.set_period(area, Period::new(Scale::Day, d));
    }

    /// The meal that something is added to: the one that was used last on this day, or that of this time.
    pub fn meal(&self, cx: &Cx, area: Area) -> (Date, String) {
        let now = cx.now();
        let d = self.sights.get(&area).map_or(day_of(now.at, &now), |s| s.day);
        let last = self.sights.get(&area).and_then(|s| s.fresh.clone().or(s.meal.clone())).filter(|m| m.0 == d);
        last.unwrap_or_else(|| (d, self.m.name_at(ms_of_day(now.at, &now))))
    }

    /// Adds what was typed: "200 g of rice".
    fn add_text(&mut self, cx: &mut Cx, area: Area, text: &str) {
        let now = cx.now();
        let units = self.all_units();
        let r = read(text, &now, &units.iter().map(String::as_str).collect::<Vec<_>>());
        let (mut d, mut name) = self.meal(cx, area);
        if let Some(day) = r.day {
            d = day;
        }
        let ms = r.from.unwrap_or(ms_of_day(now.at, &now));
        if r.from.is_some() {
            name = self.m.name_at(ms);
        }
        let title = if r.title.is_empty() { text.trim() } else { &r.title };
        match self.m.fitting(cx, title, ms, 1).first().cloned() {
            Some(id) => {
                let (a, u) = r.amount.clone().or(self.last_amount(cx, &id)).unwrap_or((1.0, String::new()));
                // "2 eggs": pieces of it.
                if let Some(p) = self.m.portion(&id, a, &u) {
                    self.m.add(cx, d, &name, vec![p]);
                    if let Some(s) = self.sights.get_mut(&area) {
                        s.day = d;
                        s.go = Some(d);
                        s.meal = Some((d, name));
                    }
                }
            }
            None => { self.new_food(cx, area, title); }
        }
    }

    fn all_units(&self) -> Vec<String> {
        let mut l: Vec<String> = self.m.items.of("food").flat_map(|f| f.whole("units").as_object().into_iter().flatten().map(|u| u.0.clone()).collect::<Vec<_>>()).collect();
        l.extend(["g", "ml", "kg", "portion"].map(String::from));
        l.sort();
        l.dedup();
        let s: Vec<String> = l.iter().map(|u| format!("{u}s")).collect();
        l.extend(s);
        l
    }

    fn top(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let now = cx.now();
        let ms = ms_of_day(now.at, &now);
        let Some(mut quick) = self.sights.get_mut(&area).map(|s| std::mem::take(&mut s.quick)) else { return };
        let mut act = "";
        let mut added = None;
        let units = self.all_units();
        let r = read(&quick.text, &now, &units.iter().map(String::as_str).collect::<Vec<_>>());
        let mut words = r.words(&now);
        // What it would be, before it is added.
        if !quick.text.trim().is_empty() {
            let title = if r.title.is_empty() { quick.text.trim() } else { &r.title };
            if let Some(id) = self.m.fitting(cx, title, ms, 1).first() {
                let (a, u) = r.amount.clone().or(self.last_amount(cx, id)).unwrap_or((1.0, String::new()));
                if let Some(p) = self.m.portion(id, a, &u) {
                    words = vec![Word { icon: "apple".into(), text: format!("{} {} {}", few(p.amount), p.unit, p.title) }, Word { icon: "flame".into(), text: format!("{} kcal", few(p.inside.get("energy").copied().unwrap_or(0.0))) }];
                }
            } else {
                words.insert(0, Word { icon: "plus".into(), text: "A new food".into() });
            }
        }
        let often = if quick.text.is_empty() { self.m.fitting(cx, "", ms, 6) } else { vec![] };
        let before: Vec<(String, String)> = often.iter().filter_map(|id| self.m.items.get(id)).map(|t| (if t.text("icon").is_empty() { "apple".into() } else { t.text("icon").to_string() }, t.title().to_string())).collect();
        row(ui, |ui| {
            let tight = ui.available_width() < 430.0;
            let b = if tight { Btn::new("") } else { Btn::new("Add food").hot("N") };
            if ui.add(b.icon("plus").main().tip("To the meal that was used last, or that of this time of the day")).clicked() {
                act = "add";
            }
            if ui.ico("scan-barcode", "Scan a barcode (B)").clicked() {
                act = "scan";
            }
            self.columns_menu(ui, cx);
            if ui.available_width() > 120.0 {
                added = quick.show(ui, "mofoods", "200 g of rice", &words, &before);
            }
        });
        if let Some(s) = self.sights.get_mut(&area) {
            s.quick = quick;
        }
        match added {
            Some(Added::Text(t)) => self.add_text(cx, area, &t),
            Some(Added::Again(n)) => if let Some(id) = often.get(n) { self.eat(cx, area, id) },
            None => {}
        }
        if !act.is_empty() {
            self.command(cx, area, act);
        }
    }

    fn strip(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area, scales: &[Scale]) {
        let now = cx.now();
        let Some(p) = self.ex.period(area) else { return };
        let day = self.sights.get(&area).map_or(p.day, |s| s.day);
        // In the journal, the day in sight is the period.
        if scales == [Scale::Day] && p.day != day {
            self.ex.set_period(area, Period::new(Scale::Day, day));
        }
        let is = self.ex.period(area).unwrap_or(p);
        let mark = self.m.past.mark ^ ((now.at / DAY) as u64) << 32;
        let eaten = match &self.eaten {
            Some((m, l)) if *m == mark => l.clone(),
            _ => {
                let l: Rc<HashSet<Date>> = Rc::new(self.m.meals(cx, now.at - 400 * DAY, now.at + 30 * DAY).iter().map(|m| day_of(m.t, &now)).collect());
                self.eaten.insert((mark, l)).1.clone()
            }
        };
        self.ex.strip(ui, area, scales, &now, &|d| eaten.contains(&d), |_| ());
        let new = self.ex.period(area).unwrap_or(is);
        if new != is && scales == [Scale::Day] && let Some(s) = self.sights.get_mut(&area) {
            s.day = new.day;
            s.go = Some(new.day);
        }
    }

    fn command(&mut self, cx: &mut Cx, area: Area, name: &str) -> bool {
        let now = cx.now();
        let today = day_of(now.at, &now);
        match name {
            "add" => {
                let (d, meal) = self.meal(cx, area);
                self.go(cx, area, d);
                if let Some(s) = self.sights.get_mut(&area) {
                    s.meal = Some((d, meal.clone()));
                    s.fresh = Some((d, meal));
                    s.quick.focus = true;
                }
            }
            "quick" => if let Some(s) = self.sights.get_mut(&area) { s.quick.focus = true },
            "scan" => self.scanning = Some(String::new()),
            "yesterday" => {
                let (d, meal) = self.meal(cx, area);
                self.same(cx, d, &meal);
            }
            "weigh" => {
                self.go(cx, area, today);
                if let Some(s) = self.sights.get_mut(&area) {
                    s.weigh = true;
                }
            }
            "more" => self.change_amount(cx, area, 1.0),
            "less" => self.change_amount(cx, area, -1.0),
            "today" => self.go(cx, area, today),
            "previous" | "next" => {
                let n = if name == "next" { 1 } else { -1 };
                match self.ex.period(area).filter(|p| p.scale != Scale::Day && self.ex.ex.when(area).is_some()) {
                    Some(mut p) => { p.step(n); self.ex.set_period(area, p) }
                    None => { let d = self.sights.get(&area).map_or(today, |s| s.day); self.go(cx, area, add_days(d, n)) }
                }
            }
            "goals" => self.aiming = true,
            "eat" => if let Some(id) = self.sights.get(&area).and_then(|s| s.chosen.clone()) { self.eat(cx, area, &id) },
            "cook" => if let Some(id) = self.sights.get(&area).and_then(|s| s.chosen.clone()).filter(|i| self.m.items.get(i).is_some_and(|t| t.kind == "recipe")) {
                self.put_on(cx, &id);
            },
            "new-recipe" => if let Some(id) = self.m.items.make(cx, "recipe", model::obj(json!({"title": "New recipe", "portions": 2, "foods": {"rows": []}})), "The recipe is gone") { self.choose(cx, area, &id, true) },
            "new-food" => { self.new_food(cx, area, "New food"); }
            _ => match SEEKS.iter().find(|s| name.strip_prefix("show-") == Some(s.to_lowercase().as_str())) {
                Some(s) => self.show(area, s),
                None => return false,
            },
        }
        true
    }
}

impl App for Mofoods {
    fn manifest(&self) -> Manifest {
        let sections = vec![
            Section::new("add", "Add food", "plus", "What was eaten, in plain words").bare(),
            Section::new("goals", "Goals", "target", "How far along the day in sight is"),
            Section::new("editor", "Food or Recipe", "apple", "What is in the selected food, or the selected recipe").fills(),
        ];
        let mut explore = umodo_sdk::explore::area("explore", "Explore", "utensils", "What was eaten, foods, recipes, and the weight", &[], &["goals", "editor"]).up();
        for p in explore.panels.iter_mut().filter(|p| p.edge == Edge::Left) {
            *p = std::mem::take(p).closed();
        }
        // The quick add takes the place of the search bar.
        for p in explore.panels.iter_mut().filter(|p| p.edge == Edge::Top) {
            *p = Panel::at(Edge::Top).with(Division::bar("add")).with(Division::new(0.0, &["seeks"]));
        }
        let c = |name: &str, title: &str, icon: &str, keys: &[&str]| Command::new(name, title, icon, keys).area("explore").group("Journal");
        let mut own = vec![
            c("add", "Add food", "plus", &["N"]).about("To the meal that was used last, or that of this time of the day"),
            c("quick", "Quick add", "plus", &["Shift+N"]).about("What was eaten, in plain words"),
            c("scan", "Scan a barcode", "scan-barcode", &["B"]),
            c("yesterday", "The same as yesterday", "copy-plus", &["Y"]),
            c("weigh", "Weigh", "scale", &["K"]),
            c("more", "More of a portion", "plus", &["Alt+D"]),
            c("less", "Less of a portion", "minus", &["Alt+A"]),
            c("today", "Today", "calendar-check", &["T"]),
            c("previous", "Previous day", "chevron-left", &["Ctrl+Left"]),
            c("next", "Next day", "chevron-right", &["Ctrl+Right"]),
            c("goals", "Set goals", "target", &[]),
            c("eat", "Eat the selected one", "utensils", &[]),
            c("cook", "Cook the selected recipe", "cooking-pot", &[]),
            c("new-recipe", "New recipe", "cooking-pot", &[]),
            c("new-food", "New food", "apple", &[]),
            // The core carries it out. T is for today here.
            Command::new("item-tags", "Tags", "tags", &["Alt+T"]).area("explore").group("Explore"),
        ];
        for (n, s) in SEEKS.iter().enumerate() {
            own.push(Command::new(&format!("show-{}", s.to_lowercase()), s, ["book-open", "cooking-pot", "apple", "scale", "layout-grid"][n], &[&format!("F{}", n + 1)]).area("explore").group("Seeks"));
        }
        own.push(Command::new("undo", "Take the last change back", "undo-2", &["Ctrl+Z"]).group("Edit"));
        let contexts = vec![
            Context::new("mofoods:over", "What the mouse is over", "day, meal, portion, food, recipe or nothing"),
            Context::new("mofoods:left", "A goal isn't reached yet today", "Its value is the nutrient and what is left of it"),
            Context::new("mofoods:cook", "A recipe is being cooked", "Its value is the step"),
        ];
        Manifest {
            areas: vec![explore],
            sections,
            commands: own,
            contexts,
            types: results::types(),
            settings: vec![Setting::new("Journal", "meals", "Meals", "Their names, and from when on something counts for them", SetBy::Text, json!("Breakfast 5:00, Lunch 11:00, Snack 15:00, Dinner 17:30"))],
            tips: vec!["Type \"200 g of rice\" or \"2 eggs\" above to add it to the meal of this time.".into(), "Click a goal to see what counted for it.".into(), "Plan a meal by giving it a time that is still to come.".into()],
            ..Manifest::new("mofoods", "Mofoods", "apple", 20.0, "Nutrition: what is eaten, what is in it, and what it does to the weight")
        }
    }

    fn start(&mut self, cx: &mut Cx) {
        self.event(cx, "settings", &Value::Null);
    }

    fn event(&mut self, cx: &mut Cx, name: &str, with: &Value) {
        self.m.past.event(name, with);
        self.m.items.event(name);
        if name == "settings"
            && let Ok(v) = cx.call("settings", Value::Null)
        {
            self.m.names = names(v["meals"].as_str().unwrap_or(""));
            self.m.aims = serde_json::from_value(v["goals"].clone()).unwrap_or_default();
            self.wanted = v["wanted"].as_f64();
            self.cook = serde_json::from_value::<Option<Cook>>(v["cook"].clone()).ok().flatten().filter(|c| cx.clock() - c.since < COOKS);
            if let Ok(l) = serde_json::from_value::<Vec<String>>(v["columns"].clone()) {
                self.columns = l;
            }
        }
    }

    fn open(&mut self, cx: &mut Cx, a: Area, kind: &str, state: &Value) {
        let now = cx.now();
        let today = day_of(now.at, &now);
        self.m.items.keep(cx);
        self.ex.open(cx, a, kind, state);
        let day = state["day"].as_str().and_then(|d| d.parse().ok());
        self.sights.insert(a, Sight::new(day.unwrap_or(today)));
        if let Some(x) = state["show"].as_str() {
            self.show(a, x);
        }
        if let Some(d) = day {
            self.go(cx, a, d);
        }
        if let Some(id) = state["thing"].as_str() {
            // Somebody wants to see just this one. Otherwise it is only selected, as it was.
            self.choose(cx, a, id, state.get("seek").is_none());
        }
    }

    fn close(&mut self, _: &mut Cx, a: Area) {
        self.ex.close(a);
        self.sights.remove(&a);
    }

    fn save(&self, a: Area) -> Value {
        self.sights.get(&a).and_then(|s| s.chosen.as_ref()).map_or(Value::Null, |c| json!({"thing": c}))
    }

    fn bring(&mut self, cx: &mut Cx, b: &mut Bring) {
        self.bring_all(cx, b);
    }

    fn did(&mut self, cx: &mut Cx, what: Did) {
        self.m.items.keep(cx);
        self.done(cx, None, what);
    }

    fn tick(&mut self, cx: &mut Cx) {
        self.m.items.keep(cx);
        if !self.over.is_empty() {
            cx.context(&format!("mofoods:over/{}", self.over));
        }
    }

    /// A recipe that is on the stove.
    fn beat(&mut self, cx: &mut Cx) -> Option<f64> {
        self.stove(cx)
    }

    /// The core knows by itself what is left of the goals of the next days, and when a step is done.
    fn meanwhile(&mut self, cx: &mut Cx) -> Option<Meanwhile> {
        let now = cx.now();
        let mut m = Meanwhile { tracks: vec!["food.meal".into()], ..Default::default() };
        if let Some(c) = &self.cook {
            m.holds.push(While::new(format!("mofoods:cook/{}", c.step + 1), c.since, c.since + COOKS));
            m.at = c.ends.filter(|_| !c.told);
        }
        if self.m.aims.is_empty() {
            return Some(m);
        }
        const DAYS: i64 = 8;
        let today = day_of(now.at, &now);
        for n in 0..DAYS {
            let day = add_days(today, n);
            let end = day_start(add_days(day, 1), &now);
            let (mut from, mut eaten) = (day_start(day, &now), model::Inside::new());
            // From one meal to the next. What is planned counts from its time on.
            let meals = self.m.day(cx, day);
            for next in meals.iter().map(Some).chain([None]) {
                let to = next.map_or(end, |x| x.t);
                for a in &self.m.aims {
                    let left = a.least.or(a.most).unwrap_or(0.0) - eaten.get(&a.nutrient).copied().unwrap_or(0.0);
                    if left > 0.0 && to > from {
                        m.holds.push(While::new(format!("mofoods:left/{} {}", a.nutrient, few(left * nutrient(&a.nutrient).map_or(1.0, |n| n.by)).replace(',', "")), from, to));
                    }
                }
                if let Some(x) = next {
                    model::add_up(&mut eaten, &x.inside(), 1.0);
                    from = x.t;
                }
            }
        }
        // All of this is made anew while a day of it is left.
        let again = day_start(add_days(today, DAYS - 1), &now);
        m.at = Some(m.at.map_or(again, |a| a.min(again)));
        Some(m)
    }

    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let a = v.area;
        match v.section() {
            "add" => v.first_row(ui, |ui| self.top(ui, cx, a)),
            "goals" => self.goals_panel(ui, cx, a),
            "editor" => self.editor(ui, cx, a),
            "" if self.cook.is_some() => self.cooking(ui, cx, a),
            _ => {
                let own = self.ex.ex.own(a);
                if v.is_main() && (own.is_some() || self.ex.ex.when(a).is_some()) {
                    self.strip(ui, cx, a, if own.as_deref() == Some("journal") { &[Scale::Day] } else { &[Scale::Week, Scale::Month, Scale::Year] });
                }
                if !self.ex.ex.view(ui, v) && v.is_main() {
                    match own.as_deref() {
                        Some("weight") => self.weight_view(ui, cx, a),
                        Some("nutrients") => self.nutrients_view(ui, cx, a),
                        _ => self.journal(ui, cx, a),
                    }
                    let s = self.sights.get(&a);
                    self.over = if !v.focus { "" } else if s.is_some_and(|s| s.over.is_some()) { "portion" } else { "nothing" };
                }
            }
        }
        if v.is_main() {
            self.set_goals(ui, cx);
            self.scan(ui, cx, a);
        }
        for (area, d) in self.ex.ex.did() {
            self.done(cx, Some(area), d);
        }
    }

    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        if r.command == "undo" {
            if !self.m.undo(cx) {
                cx.toast("undo-2", "There is nothing to take back");
            }
            return true;
        }
        let Some(a) = self.ex.area(r.area) else { return false };
        self.command(cx, a, &r.command)
    }
}
