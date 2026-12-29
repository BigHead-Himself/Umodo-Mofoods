//! Mofoods: what is eaten, what is in it, and what it does to the weight.

pub mod editor;
pub mod journal;
pub mod model;
pub mod weight;

use crate::editor::Cook;
use crate::journal::Sight;
use crate::model::{Model, NUTRIENTS, few, names, nutrient};
use egui::Ui;
use jiff::civil::Date;
use metalcore::widgets::time::add_days;
use metalcore::{Btn, Metal, Theme, th};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use trakore::DAY;
use umodo_explore::{Did, Explorer, InfoKind, Item, Kind, Listed, Saved, Shown};
use umodo_formats::time::utc_text;
use umodo_formats::types::info::ViewKind;
use umodo_kit::quick::Added;
use umodo_kit::{Period, Scale, Timed, day_of, ms_of_day};
use umodo_sdk::{App, Area, Command, Context, Cx, Division, Edge, Manifest, Panel, Run, Section, SetBy, Setting, View};

pub struct Mofoods {
    pub m: Model,
    pub ex: Timed,
    pub sights: BTreeMap<Area, Sight>,
    pub theme: Theme,
    /// Nutrients that the journal shows.
    pub columns: Vec<String>,
    /// The weight that somebody wants to get to.
    pub wanted: Option<f64>,
    /// The goals are being set.
    pub aiming: bool,
    pub cook: Option<Cook>,
    /// A barcode that is being typed, and for how many pictures its field takes the keys.
    pub scanning: Option<(String, u8)>,
    /// Which of its units the food editor shows what is in it for.
    pub per: usize,
    over: String,
}

/// F1 to F6.
const SEEKS: [&str; 5] = ["Journal", "Recipes", "Foods", "Weight", "Nutrients"];

fn list() -> Listed {
    let mut infos = vec![
        InfoKind::text("brand", "Brand", "tag").filter(),
        InfoKind::new("portions", "Portions", "users", Shown::Number(String::new())),
        InfoKind::new("takes", "Takes", "timer", Shown::Duration),
        InfoKind::text("meal", "Meal", "utensils").filter(),
        InfoKind::new("time", "Time", "clock", Shown::Time),
        InfoKind::text("holds", "Holds", "list").wide(260.0),
        InfoKind::text("source", "Source", "database").filter().unseen(),
        InfoKind::new("eaten", "Eaten", "history", Shown::Number("times".into())),
    ];
    infos.extend(NUTRIENTS.iter().map(|n| {
        let i = InfoKind::new(n.name, n.title, if n.icon.is_empty() { "circle-dot" } else { n.icon }, Shown::Number(n.unit.into()));
        if ["energy", "protein", "carb", "lipid", "fiber", "salt"].contains(&n.name) { i } else { i.unseen() }
    }));
    infos.push(InfoKind::tags());
    Listed::new(
        vec![
            Kind::new("day", "Days", "calendar", "Everything that was eaten on a day"),
            Kind::new("meal", "Meals", "utensils", "What was eaten at once"),
            Kind::new("food", "Foods", "apple", "What there is, and what is in it"),
            Kind::new("recipe", "Recipes", "cooking-pot", "Foods that are cooked together"),
        ],
        infos,
        &[],
    )
}

fn seeks() -> Vec<Saved> {
    vec![
        Saved::new("Journal", "book-open", ViewKind::Table, "", "").extra("journal").about("What was eaten, day by day"),
        Saved::new("Recipes", "cooking-pot", ViewKind::Cards, "@recipe", "energy;protein;takes;tag").about("Each with what a portion holds"),
        Saved::new("Foods", "apple", ViewKind::Table, "@food", "brand;energy;protein;carb;sugar;fiber;lipid;saturated;salt").sort("name").about("What is in 100 g of each"),
        Saved::new("Weight", "scale", ViewKind::Table, "", "").extra("weight").about("Each weighing, and where it goes"),
        Saved::new("Nutrients", "layout-grid", ViewKind::Table, "", "").extra("nutrients").about("How close each day came to its goals"),
        Saved::new("Days", "calendar-days", ViewKind::HeatMap, "@day", "energy;protein").axes("time", "energy").about("How much was eaten on each day of the year"),
    ]
}

pub fn app() -> Box<dyn App> {
    Box::new(Mofoods {
        m: Model::default(),
        ex: Timed::new(&["explore"], vec![("Journal", Scale::Day), ("Weight", Scale::Year), ("Nutrients", Scale::Month)], list, |_, l, shelf, pics| {
            let mut e = Explorer::new(Box::new(l), shelf, pics);
            e.extra = vec![("journal".into(), "Journal".into(), "book-open".into()), ("weight".into(), "Weight".into(), "scale".into()), ("nutrients".into(), "Nutrients".into(), "layout-grid".into())];
            e.nothing = ("Nothing yet".into(), "What you eat, foods and recipes show up here.".into());
            e
        }),
        sights: BTreeMap::new(),
        theme: Theme::default(),
        columns: ["energy", "protein", "carb", "lipid"].map(String::from).to_vec(),
        wanted: None,
        aiming: false,
        cook: None,
        scanning: None,
        per: 0,
        over: String::new(),
    })
}

impl Mofoods {
    /// Shows a food or a recipe in the editor.
    pub fn choose(&mut self, cx: &mut Cx, area: Area, id: &str, open: bool) {
        if let Some(s) = self.sights.get_mut(&area) {
            s.chosen = Some(id.into());
        }
        if let Some(e) = self.ex.ex.get(area) {
            e.pick(id);
        }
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

    pub fn show(&mut self, cx: &mut Cx, area: Area, seek: &str) {
        let saved = self.ex.ex.shelf.borrow().seeks.iter().find(|x| x.name == seek).cloned();
        if let (Some(e), Some(x)) = (self.ex.ex.get(area), saved) {
            e.take(&x);
        }
        cx.changed(area);
    }

    /// The journal, at a day.
    pub fn go(&mut self, cx: &mut Cx, area: Area, d: Date) {
        if let Some(s) = self.sights.get_mut(&area) {
            s.day = d;
            s.go = Some(d);
            s.only = None;
        }
        self.show(cx, area, "Journal");
        self.side(cx, area, false);
        self.ex.set_period(cx, area, Period::new(Scale::Day, d));
    }

    /// The meal that something is added to: the one that was used last on this day, or that of this time.
    pub fn meal(&self, cx: &Cx, area: Area) -> (Date, String) {
        let now = cx.now();
        let d = self.sights.get(&area).map_or(day_of(now.at, &now), |s| s.day);
        let last = self.sights.get(&area).and_then(|s| s.fresh.clone().or(s.meal.clone())).filter(|m| m.0 == d);
        last.unwrap_or_else(|| (d, self.m.name_at(ms_of_day(now.at, &now))))
    }

    fn list_all(&self, cx: &Cx) -> Vec<Item> {
        let now = cx.now();
        let mut n: BTreeMap<String, i64> = BTreeMap::new();
        let meals = self.m.meals(cx, now.at - 400 * DAY, now.at + 30 * DAY);
        meals.iter().flat_map(|m| &m.rows).for_each(|r| *n.entry(r.thing().to_string()).or_default() += 1);
        let with = |mut i: Item, l: &model::Inside| {
            for (k, v) in l {
                let by = nutrient(k).map_or(1.0, |n| n.by);
                let v = v * by;
                let by = if v >= 99.5 { 1.0 } else if v >= 9.95 { 10.0 } else { 100.0 };
                i = i.info(k, json!((v * by).round() / by));
            }
            i
        };
        let mut out = vec![];
        for t in self.m.items.all() {
            let food = t.kind == "food";
            let icon = if !t.text("icon").is_empty() { t.text("icon") } else if food { "apple" } else { "cooking-pot" };
            let mut i = Item::new(&t.kind, &t.id, t.title(), icon).hue(if food { 110.0 } else { 20.0 }).info("eaten", json!(n.get(&t.id).copied().unwrap_or(0)));
            for k in ["brand", "portions", "takes", "source", "tag"] {
                if !t.whole(k).is_null() {
                    i = i.info(k, t.whole(k).clone());
                }
            }
            let inside = if food { t.whole("per-100").as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_f64()?))).collect() } else { self.m.of_recipe(&t.id) };
            if !food {
                i = i.info("holds", json!(self.m.rows_of(&t.id).iter().map(|r| r.title.clone()).collect::<Vec<_>>().join(", ")));
            }
            out.push(with(i, &inside));
        }
        let mut days: BTreeMap<Date, model::Inside> = BTreeMap::new();
        for m in &meals {
            let l = m.inside();
            if m.t <= now.at {
                model::add_up(days.entry(day_of(m.t, &now)).or_default(), &l, 1.0);
            }
            let i = Item::new("meal", format!("meal@{}#{}", m.track, m.t), &m.name, model::icon_of(&m.name)).hue(20.0).info("time", json!(utc_text(m.t))).info("meal", json!(m.name)).info("holds", json!(m.rows.iter().map(|r| r.title.clone()).collect::<Vec<_>>().join(", ")));
            let i = with(i, &l);
            out.push(i.dim(m.t > now.at));
        }
        for (d, l) in days {
            let t = umodo_kit::day_start(d, &now);
            out.push(with(Item::new("day", format!("day@{d}"), journal::long_day(d), "calendar").hue(210.0).info("time", json!(utc_text(t))), &l));
        }
        out
    }

    /// Adds what was typed: "200 g of rice".
    fn add_text(&mut self, cx: &mut Cx, area: Area, text: &str) {
        let now = cx.now();
        let units = self.all_units();
        let r = umodo_kit::quick::read(text, &now, &units.iter().map(String::as_str).collect::<Vec<_>>());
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
        let r = umodo_kit::quick::read(&quick.text, &now, &units.iter().map(String::as_str).collect::<Vec<_>>());
        let mut words = r.words(&now);
        // What it would be, before it is added.
        if !quick.text.trim().is_empty() {
            let title = if r.title.is_empty() { quick.text.trim() } else { &r.title };
            if let Some(id) = self.m.fitting(cx, title, ms, 1).first() {
                let (a, u) = r.amount.clone().or(self.last_amount(cx, id)).unwrap_or((1.0, String::new()));
                if let Some(p) = self.m.portion(id, a, &u) {
                    words = vec![umodo_kit::Word { icon: "apple".into(), text: format!("{} {} {}", few(p.amount), p.unit, p.title) }, umodo_kit::Word { icon: "flame".into(), text: format!("{} kcal", few(p.inside.get("energy").copied().unwrap_or(0.0))) }];
                }
            } else {
                words.insert(0, umodo_kit::Word { icon: "plus".into(), text: "A new food".into() });
            }
        }
        let often = if quick.text.is_empty() { self.m.fitting(cx, "", ms, 6) } else { vec![] };
        let before: Vec<(String, String)> = often.iter().filter_map(|id| self.m.items.get(id)).map(|t| (if t.text("icon").is_empty() { "apple".into() } else { t.text("icon").to_string() }, t.title().to_string())).collect();
        metalcore::row(ui, |ui| {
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
            self.ex.set_period(cx, area, Period::new(Scale::Day, day));
        }
        let is = self.ex.period(area).unwrap_or(p);
        let eaten: std::collections::HashSet<Date> = self.m.meals(cx, now.at - 400 * DAY, now.at + 30 * DAY).iter().map(|m| day_of(m.t, &now)).collect();
        let mut ex = std::mem::replace(&mut self.ex, Timed::new(&[], vec![], list, |_, l, s, p| Explorer::new(Box::new(l), s, p)));
        ex.strip(ui, cx, area, scales, &now, &|d| eaten.contains(&d), |_| ());
        self.ex = ex;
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
                    s.high.remove(&d);
                    s.fresh = Some((d, meal));
                    s.quick.focus = true;
                }
            }
            "quick" => if let Some(s) = self.sights.get_mut(&area) { s.quick.focus = true },
            "scan" => self.scanning = Some((String::new(), 3)),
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
                match self.ex.period(area) {
                    Some(p) if p.scale != Scale::Day => { let mut p = p; p.step(n); self.ex.set_period(cx, area, p) }
                    _ => { let d = self.sights.get(&area).map_or(today, |s| s.day); self.go(cx, area, add_days(d, n)) }
                }
            }
            "goals" => self.aiming = true,
            "eat" => if let Some(id) = self.sights.get(&area).and_then(|s| s.chosen.clone()) { self.eat(cx, area, &id) },
            "cook" => if let Some(id) = self.sights.get(&area).and_then(|s| s.chosen.clone()).filter(|i| self.m.items.get(i).is_some_and(|t| t.kind == "recipe")) {
                self.cook = Some(Cook { recipe: id, step: 0, ends: None, told: false });
                cx.beat();
            },
            "new-recipe" => if let Some(id) = self.m.items.make(cx, "recipe", model::obj(json!({"title": "New recipe", "portions": 2, "foods": {"rows": []}})), "The recipe is gone") { self.choose(cx, area, &id, true) },
            "new-food" => { self.new_food(cx, area, "New food"); }
            _ => match SEEKS.iter().find(|s| name.strip_prefix("show-") == Some(s.to_lowercase().as_str())) {
                Some(s) => self.show(cx, area, s),
                None => return false,
            },
        }
        true
    }
}

impl App for Mofoods {
    fn manifest(&self) -> Manifest {
        let mut sections = vec![Section::new("add", "Add food", "plus", "What was eaten, in plain words").bare()];
        sections.extend(umodo_explore::sections());
        sections.extend([
            Section::new("goals", "Goals", "target", "How far along the day in sight is"),
            Section::new("editor", "Food or Recipe", "apple", "What is in the selected food, or the selected recipe").fills(),
        ]);
        let mut explore = umodo_explore::area("explore", "Explore", "utensils", "What was eaten, foods, recipes, and the weight", &[], &["goals", "editor"]).up();
        for p in explore.panels.iter_mut().filter(|p| p.edge == Edge::Left) {
            *p = std::mem::take(p).closed();
        }
        // The quick add takes the place of the search bar.
        for p in explore.panels.iter_mut().filter(|p| p.edge == Edge::Top) {
            *p = Panel::at(Edge::Top).with(Division::bar("add")).with(Division::bar("seeks"));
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
        ];
        for (n, s) in SEEKS.iter().enumerate() {
            own.push(Command::new(&format!("show-{}", s.to_lowercase()), s, ["book-open", "cooking-pot", "apple", "scale", "layout-grid"][n], &[&format!("F{}", n + 1)]).area("explore").group("Seeks"));
        }
        let taken: Vec<String> = own.iter().flat_map(|c| c.keys.clone()).collect();
        let mut cmds = umodo_explore::commands(&["explore"]);
        for c in &mut cmds {
            c.keys.retain(|k| !taken.contains(k));
            if c.name == "item-tags" {
                c.keys = vec!["Alt+T".into()];
            }
        }
        own.extend(cmds);
        own.push(Command::new("undo", "Take the last change back", "undo-2", &["Ctrl+Z"]).group("Edit"));
        let mut contexts = umodo_explore::contexts();
        contexts.extend([
            Context::new("mofoods:over", "What the mouse is over", "day, meal, portion, food, recipe or nothing"),
            Context::new("mofoods:left", "A goal isn't reached yet today", "Its value is the nutrient and what is left of it"),
            Context::new("mofoods:cook", "A recipe is being cooked", "Its value is the step"),
        ]);
        Manifest {
            areas: vec![explore],
            sections,
            commands: own,
            contexts,
            settings: vec![Setting::new("Journal", "meals", "Meals", "Their names, and from when on something counts for them", SetBy::Text, json!("Breakfast 5:00, Lunch 11:00, Snack 15:00, Dinner 17:30"))],
            tips: vec!["Type \"200 g of rice\" or \"2 eggs\" above to add it to the meal of this time.".into(), "Click a goal to see what counted for it.".into(), "Plan a meal by giving it a time that is still to come.".into()],
            awake: true,
            ..Manifest::new("mofoods", "Mofoods", "apple", 20.0, "Nutrition: what is eaten, what is in it, and what it does to the weight")
        }
    }

    fn start(&mut self, cx: &mut Cx) {
        let folder = cx.call("folder", json!({"of": "stuff"})).ok().and_then(|v| v.as_str().map(|s| std::path::Path::new(s).join("assets/seeks/mofoods")));
        self.ex.ex.shelve(folder.as_deref(), seeks());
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
            if let Ok(l) = serde_json::from_value::<Vec<String>>(v["columns"].clone()) {
                self.columns = l;
            }
        }
    }

    fn open(&mut self, cx: &mut Cx, a: Area, kind: &str, state: &Value) {
        let now = cx.now();
        let today = day_of(now.at, &now);
        self.m.items.keep(cx);
        self.ex.open(a, kind, state, today);
        let mut s = Sight::new(state["day"].as_str().and_then(|d| d.parse().ok()).unwrap_or(today));
        s.chosen = state["thing"].as_str().map(String::from);
        self.sights.insert(a, s);
        if let Some(x) = state["show"].as_str() {
            self.show(cx, a, &x.to_string());
        }
    }

    fn close(&mut self, _: &mut Cx, a: Area) {
        self.ex.close(a);
        self.sights.remove(&a);
    }

    fn save(&self, a: Area) -> Value {
        let mut v = self.ex.save(a);
        if let (Some(s), Some(m)) = (self.sights.get(&a), v.as_object_mut())
            && let Some(c) = &s.chosen
        {
            m.insert("thing".into(), json!(c));
        }
        v
    }

    fn tick(&mut self, cx: &mut Cx) {
        self.m.items.keep(cx);
        if !self.over.is_empty() {
            cx.context(&format!("mofoods:over/{}", self.over));
        }
    }

    /// What is left of the goals of today, and a recipe that is on the stove.
    fn beat(&mut self, cx: &mut Cx) -> Option<f64> {
        self.m.items.keep(cx);
        let now = cx.now();
        let eaten = self.m.eaten(cx, day_of(now.at, &now));
        for a in &self.m.aims {
            let left = a.least.or(a.most).unwrap_or(0.0) - eaten.get(&a.nutrient).copied().unwrap_or(0.0);
            if left > 0.0 {
                cx.context(&format!("mofoods:left/{} {}", a.nutrient, few(left * nutrient(&a.nutrient).map_or(1.0, |n| n.by)).replace(',', "")));
            }
        }
        // Another day begins with all of its goals.
        Some(self.stove(cx).unwrap_or(600.0))
    }

    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        self.theme = (*th(ui)).clone();
        let a = v.area;
        let mark = self.m.mark() ^ (cx.now().at / DAY) as u64;
        let mut ex = std::mem::replace(&mut self.ex, Timed::new(&[], vec![], list, |_, l, s, p| Explorer::new(Box::new(l), s, p)));
        // The list is the same for every period.
        ex.fill(a, mark, |_| Some(self.list_all(cx)));
        self.ex = ex;
        match v.section() {
            "add" => v.first_row(ui, |ui| self.top(ui, cx, a)),
            "goals" => self.goals_panel(ui, cx, a),
            "editor" => self.editor(ui, cx, a),
            "" if self.cook.is_some() => self.cooking(ui, cx, a),
            _ => {
                if !self.ex.ex.view(ui, cx, v) && v.is_main() {
                    match self.ex.ex.get(a).and_then(|e| e.custom.clone()).as_deref() {
                        Some("weight") => {
                            self.strip(ui, cx, a, &[Scale::Week, Scale::Month, Scale::Year]);
                            self.weight_view(ui, cx, a);
                        }
                        Some("nutrients") => {
                            self.strip(ui, cx, a, &[Scale::Week, Scale::Month, Scale::Year]);
                            self.nutrients_view(ui, cx, a);
                        }
                        _ => {
                            self.strip(ui, cx, a, &[Scale::Day]);
                            self.journal(ui, cx, a);
                        }
                    }
                    let s = self.sights.get(&a);
                    self.over = if !v.focus { String::new() } else if s.is_some_and(|s| s.over.is_some()) { "portion".into() } else { "nothing".into() };
                }
            }
        }
        if v.is_main() {
            self.set_goals(ui, cx);
            self.scan(ui, cx, a);
        }
        for (area, d) in self.ex.ex.did(cx) {
            match d {
                Did::Picked => {
                    let i = self.ex.ex.active(Some(area)).filter(|i| i.kind == "food" || i.kind == "recipe").map(|i| i.id.clone());
                    if let (Some(s), Some(id)) = (self.sights.get_mut(&area), i) {
                        s.chosen = Some(id);
                        self.side(cx, area, true);
                    }
                }
                Did::Open(i, _) => match i.kind.as_str() {
                    "food" | "recipe" => self.choose(cx, area, &i.id, true),
                    "day" => if let Ok(d) = i.id.trim_start_matches("day@").parse() { self.go(cx, area, d) },
                    _ => if let Some(t) = i.id.rsplit_once('#').and_then(|x| x.1.parse::<i64>().ok()) { self.go(cx, area, day_of(t, &cx.now())) },
                },
                Did::Act(n, l) if n == "delete" => {
                    let ids: Vec<String> = l.iter().filter(|i| self.m.items.get(&i.id).is_some()).map(|i| i.id.clone()).collect();
                    if !ids.is_empty() {
                        self.m.items.remove(cx, &ids, "What was deleted");
                    }
                }
                Did::Act(n, _) if n == "new" => { self.command(cx, area, "new-recipe"); }
                _ => {}
            }
        }
    }

    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        if r.command == "undo" {
            if !self.m.undo(cx) {
                cx.toast("undo-2", "There is nothing to take back");
            }
            return true;
        }
        let Some(a) = self.ex.area(r.area) else { return self.ex.ex.run(cx, r) };
        self.command(cx, a, &r.command) || self.ex.ex.run(cx, r)
    }
}
