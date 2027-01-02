//! Foods and recipes are things; what was eaten is in tracks, one record per meal, with what was in it.

use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use umodo_formats::types::record::{DAY, HOUR, MINUTE, Rec};
use umodo_formats::words::day::add_days;
use umodo_sdk::Cx;
use umodo_sdk::kit::{Items, Past, Thing, at_day, day_of, day_start, ms_of_day};

/// Something that foods hold.
pub struct Nutrient {
    pub name: &'static str,
    pub title: &'static str,
    /// The one that it is a part of, or its group.
    pub under: &'static str,
    pub unit: &'static str,
    /// How many of the unit are in a gram, or in a kcal.
    pub by: f64,
    pub icon: &'static str,
    pub hue: f32,
}

const fn n(name: &'static str, title: &'static str, under: &'static str, unit: &'static str, by: f64, icon: &'static str, hue: f32) -> Nutrient {
    Nutrient { name, title, under, unit, by, icon, hue }
}

pub const NUTRIENTS: &[Nutrient] = &[
    n("energy", "Calories", "", "kcal", 1.0, "flame", 20.0),
    n("protein", "Protein", "", "g", 1.0, "egg", 350.0),
    n("histidine", "Histidine", "protein", "g", 1.0, "", 350.0),
    n("isoleucine", "Isoleucine", "protein", "g", 1.0, "", 350.0),
    n("leucine", "Leucine", "protein", "g", 1.0, "", 350.0),
    n("lysine", "Lysine", "protein", "g", 1.0, "", 350.0),
    n("methionine", "Methionine", "protein", "g", 1.0, "", 350.0),
    n("phenylalanine", "Phenylalanine", "protein", "g", 1.0, "", 350.0),
    n("threonine", "Threonine", "protein", "g", 1.0, "", 350.0),
    n("tryptophan", "Tryptophan", "protein", "g", 1.0, "", 350.0),
    n("valine", "Valine", "protein", "g", 1.0, "", 350.0),
    n("carb", "Carb", "", "g", 1.0, "wheat", 45.0),
    n("sugar", "Sugar", "carb", "g", 1.0, "candy", 45.0),
    n("starch", "Starch", "carb", "g", 1.0, "", 45.0),
    n("fiber", "Fiber", "carb", "g", 1.0, "leaf", 110.0),
    n("lipid", "Lipid", "", "g", 1.0, "droplet", 60.0),
    n("saturated", "Saturated", "lipid", "g", 1.0, "", 60.0),
    n("monounsaturated", "Monounsaturated", "lipid", "g", 1.0, "", 60.0),
    n("polyunsaturated", "Polyunsaturated", "lipid", "g", 1.0, "", 60.0),
    n("omega-3", "Omega-3", "lipid", "g", 1.0, "", 60.0),
    n("salt", "Salt", "Minerals", "g", 1.0, "shell", 200.0),
    n("calcium", "Calcium", "Minerals", "mg", 1e3, "bone", 200.0),
    n("iron", "Iron", "Minerals", "mg", 1e3, "", 200.0),
    n("magnesium", "Magnesium", "Minerals", "mg", 1e3, "", 200.0),
    n("potassium", "Potassium", "Minerals", "mg", 1e3, "", 200.0),
    n("zinc", "Zinc", "Minerals", "mg", 1e3, "", 200.0),
    n("iodine", "Iodine", "Minerals", "µg", 1e6, "", 200.0),
    n("selenium", "Selenium", "Minerals", "µg", 1e6, "", 200.0),
    n("vitamin-a", "Vitamin A", "Vitamins", "µg", 1e6, "", 280.0),
    n("vitamin-b1", "Vitamin B1", "Vitamins", "mg", 1e3, "", 280.0),
    n("vitamin-b2", "Vitamin B2", "Vitamins", "mg", 1e3, "", 280.0),
    n("vitamin-b6", "Vitamin B6", "Vitamins", "mg", 1e3, "", 280.0),
    n("folate", "Folate", "Vitamins", "µg", 1e6, "", 280.0),
    n("vitamin-b12", "Vitamin B12", "Vitamins", "µg", 1e6, "", 280.0),
    n("vitamin-c", "Vitamin C", "Vitamins", "mg", 1e3, "citrus", 280.0),
    n("vitamin-d", "Vitamin D", "Vitamins", "µg", 1e6, "sun", 280.0),
    n("vitamin-e", "Vitamin E", "Vitamins", "mg", 1e3, "", 280.0),
    n("vitamin-k", "Vitamin K", "Vitamins", "µg", 1e6, "", 280.0),
];

pub fn nutrient(name: &str) -> Option<&'static Nutrient> {
    NUTRIENTS.iter().find(|n| n.name == name)
}

pub type Inside = BTreeMap<String, f64>;

pub fn add_up(to: &mut Inside, l: &Inside, by: f64) {
    for (k, v) in l {
        *to.entry(k.clone()).or_default() += v * by;
    }
}

/// "0.4", "12" or "1,240": three digits, no more.
pub fn few(v: f64) -> String {
    let a = v.abs();
    if a < 0.005 {
        return "0".into();
    }
    let s = if a >= 99.5 { format!("{v:.0}") } else if a >= 9.95 { format!("{v:.1}") } else { format!("{v:.2}") };
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    if a >= 1000.0 {
        let (h, t) = s.split_at(s.len() - 3);
        return format!("{h},{t}");
    }
    s
}

/// A row of a meal, or of a recipe.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Portion {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub food: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub recipe: String,
    pub title: String,
    pub amount: f64,
    pub unit: String,
    #[serde(rename = "in")]
    pub inside: Inside,
}

impl Portion {
    pub fn thing(&self) -> &str {
        if self.recipe.is_empty() { &self.food } else { &self.recipe }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meal {
    pub track: String,
    pub t: i64,
    pub name: String,
    pub rows: Vec<Portion>,
}

impl Meal {
    pub fn read(track: &str, r: &Rec) -> Meal {
        Meal { track: track.into(), t: r.t, name: r.v["name"].as_str().unwrap_or("Meal").into(), rows: serde_json::from_value(r.v["rows"].clone()).unwrap_or_default() }
    }
    pub fn rec(&self) -> Rec {
        Rec::new(self.t, 0, json!({"name": self.name, "rows": self.rows})).by("user")
    }
    pub fn inside(&self) -> Inside {
        let mut m = Inside::new();
        self.rows.iter().for_each(|r| add_up(&mut m, &r.inside, 1.0));
        m
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Aim {
    pub nutrient: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub least: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub most: Option<f64>,
}

impl Aim {
    /// From 0, far from it, to 1, reached.
    pub fn close(&self, v: f64) -> f64 {
        let low = self.least.filter(|l| *l > 0.0).map_or(1.0, |l| (v / l).min(1.0));
        let high = self.most.filter(|m| *m > 0.0).map_or(1.0, |m| if v <= m { 1.0 } else { (2.0 - v / m).max(0.0) });
        low.min(high)
    }
}

/// A weighing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Weighing {
    pub track: String,
    pub t: i64,
    pub kg: f64,
    pub comment: String,
}

impl Weighing {
    pub fn rec(&self) -> Rec {
        Rec::new(self.t, 0, if self.comment.is_empty() { json!(self.kg) } else { json!({"kg": self.kg, "comment": self.comment}) }).by("user")
    }
}

pub struct Model {
    pub items: Items,
    pub past: Past,
    /// Names of the meals, and from which hour on.
    pub names: Vec<(String, i64)>,
    pub aims: Vec<Aim>,
    steps: Vec<Step>,
}

/// Meals that were changed at once.
struct Step {
    /// What was there before, and after it.
    meals: Vec<(Option<Meal>, Option<Meal>)>,
    /// How many changes to foods and recipes came before.
    after: usize,
}

impl Default for Model {
    fn default() -> Model {
        Model { items: Items::new(&["food", "recipe"]), past: Past::default(), names: names(""), aims: vec![], steps: vec![] }
    }
}

/// "Breakfast 5, Lunch 11:00" as names and times in milliseconds of the day.
pub fn names(s: &str) -> Vec<(String, i64)> {
    let l: Vec<(String, i64)> = s.split(',').filter_map(|x| {
        let (name, at) = x.trim().rsplit_once(' ')?;
        let (h, m) = at.split_once(':').unwrap_or((at, "0"));
        Some((name.trim().to_string(), (h.parse::<i64>().ok()? * 60 + m.parse::<i64>().ok()?) * 60_000))
    }).collect();
    if l.is_empty() { names("Breakfast 5:00, Lunch 11:00, Snack 15:00, Dinner 17:30") } else { l }
}

pub fn icon_of(meal: &str) -> &'static str {
    let m = meal.to_lowercase();
    if m.contains("breakfast") { "egg-fried" } else if m.contains("lunch") { "sandwich" } else if m.contains("dinner") { "utensils" } else if m.contains("snack") { "apple" } else { "utensils" }
}

impl Model {
    pub fn mark(&self) -> u64 {
        self.items.mark ^ self.past.mark << 24 ^ (self.aims.len() as u64) << 50
    }

    pub fn meals(&self, cx: &Cx, from: i64, to: i64) -> Vec<Meal> {
        let mut l: Vec<Meal> = self.past.read(cx, "food.meal", from, to).iter().flat_map(|(t, l)| l.iter().filter(|r| r.t >= from && r.t < to).map(move |r| Meal::read(t, r))).collect();
        l.sort_by_key(|m| m.t);
        l
    }

    pub fn day(&self, cx: &Cx, d: Date) -> Vec<Meal> {
        let now = cx.now();
        self.meals(cx, day_start(d, &now), day_start(add_days(d, 1), &now))
    }

    /// What was eaten on a day. What is planned doesn't count before its time.
    pub fn eaten(&self, cx: &Cx, d: Date) -> Inside {
        let now = cx.now().at;
        let mut m = Inside::new();
        self.day(cx, d).iter().filter(|x| x.t <= now).for_each(|x| add_up(&mut m, &x.inside(), 1.0));
        m
    }

    /// Its units and how much each weighs, those of all foods first.
    pub fn units(&self, thing: &str) -> Vec<(String, f64)> {
        let Some(t) = self.items.get(thing) else { return vec![("g".into(), 1.0)] };
        if t.kind == "recipe" {
            return vec![("portion".into(), 1.0)];
        }
        let base = if t.text("base").is_empty() { "g" } else { t.text("base") };
        let mut l = vec![(base.to_string(), 1.0)];
        l.extend(t.whole("units").as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_f64()?))));
        l
    }

    /// What is in so many grams of a food.
    fn grams(t: &Thing, g: f64) -> Inside {
        t.whole("per-100").as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_f64()? * g / 100.0))).collect()
    }

    pub fn rows_of(&self, recipe: &str) -> Vec<Portion> {
        self.items.get(recipe).and_then(|r| serde_json::from_value(r.whole("foods")["rows"].clone()).ok()).unwrap_or_default()
    }

    /// What one portion of a recipe holds.
    pub fn of_recipe(&self, recipe: &str) -> Inside {
        let n = self.items.get(recipe).and_then(|r| r.number("portions")).unwrap_or(1.0).max(0.1);
        let mut m = Inside::new();
        self.rows_of(recipe).iter().for_each(|r| add_up(&mut m, &self.portion(r.thing(), r.amount, &r.unit).map_or(r.inside.clone(), |p| p.inside), 1.0 / n));
        m
    }

    /// So much of a food or a recipe. An empty unit is its own first one.
    pub fn portion(&self, thing: &str, amount: f64, unit: &str) -> Option<Portion> {
        let t = self.items.get(thing)?;
        let units = self.units(thing);
        let singular = unit.strip_suffix('s').unwrap_or(unit);
        let (unit, by) = units.iter().find(|u| u.0 == unit || u.0 == singular).or(units.get(1).filter(|_| unit.is_empty())).unwrap_or(&units[0]).clone();
        let inside = if t.kind == "recipe" { let mut m = Inside::new(); add_up(&mut m, &self.of_recipe(thing), amount); m } else { Model::grams(t, amount * by) };
        let digits = |v: f64| if v == 0.0 { 0.0 } else { format!("{v:.3e}").parse().unwrap_or(v) };
        let id = thing.to_string();
        let (food, recipe) = if t.kind == "recipe" { (String::new(), id) } else { (id, String::new()) };
        Some(Portion { food, recipe, title: t.title().into(), amount, unit, inside: inside.into_iter().map(|(k, v)| (k, digits(v))).collect() })
    }

    /// The meal of a time of the day.
    pub fn name_at(&self, ms: i64) -> String {
        self.names.iter().rev().find(|n| n.1 <= ms).or(self.names.last()).map_or("Meal".into(), |n| n.0.clone())
    }

    /// When a meal usually is, in milliseconds of the day.
    fn usual(&self, cx: &Cx, name: &str) -> i64 {
        let now = cx.now();
        let mut l: Vec<i64> = self.meals(cx, now.at - 30 * DAY, now.at).iter().filter(|m| m.name == name).map(|m| ms_of_day(m.t, &now)).collect();
        l.sort();
        l.get(l.len() / 2).copied().unwrap_or_else(|| self.names.iter().find(|n| n.0 == name).map_or(12 * 3_600_000, |n| n.1 + 3_600_000 + 1_800_000))
    }

    /// Foods and recipes that a text fits, those first that are eaten most at this time of the day.
    pub fn fitting(&self, cx: &Cx, text: &str, ms: i64, most: usize) -> Vec<String> {
        let now = cx.now();
        let mut n: BTreeMap<String, (i64, i64)> = BTreeMap::new();
        for m in self.meals(cx, now.at - 60 * DAY, now.at) {
            let near = (ms_of_day(m.t, &now) - ms).abs() < 2 * 3_600_000;
            for r in &m.rows {
                let e = n.entry(r.thing().to_string()).or_default();
                e.0 += i64::from(near);
                e.1 += 1;
            }
        }
        let find = text.trim().to_lowercase();
        let words: Vec<&str> = find.split_whitespace().collect();
        let mut l: Vec<(&Thing, i64)> = self.items.all().filter(|t| {
            let s = format!("{} {}", t.title(), t.text("brand")).to_lowercase();
            words.iter().all(|w| s.contains(w) || s.contains(w.strip_suffix('s').unwrap_or(w)))
        }).map(|t| {
            let u = n.get(&t.id).copied().unwrap_or_default();
            let (title, one) = (t.title().to_lowercase(), find.strip_suffix('s').unwrap_or(&find));
            // Its very name counts more than how often it is eaten.
            let named = if find.is_empty() { 0 } else if title == find || title == one { 100_000 } else if title.starts_with(one) { 10_000 } else { 0 };
            (t, u.0 * 100 + u.1 + named)
        }).collect();
        l.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.title().cmp(b.0.title())));
        l.into_iter().take(most).map(|x| x.0.id.clone()).collect()
    }

    pub fn change(&mut self, cx: &mut Cx, was: Option<Meal>, is: Option<Meal>) {
        self.change_all(cx, vec![(was, is)]);
    }

    /// Several meals at once: they are taken back at once too.
    pub fn change_all(&mut self, cx: &mut Cx, meals: Vec<(Option<Meal>, Option<Meal>)>) {
        if meals.is_empty() {
            return;
        }
        meals.iter().for_each(|(was, is)| self.set(cx, was, is));
        self.steps.push(Step { meals, after: self.items.steps() });
        if self.steps.len() > 200 {
            self.steps.remove(0);
        }
    }

    fn set(&mut self, cx: &mut Cx, was: &Option<Meal>, is: &Option<Meal>) {
        match (was, is) {
            (Some(a), Some(b)) if a.t == b.t && a.track == b.track => { self.past.put(cx, &a.track, a.t, &b.rec()); }
            (a, b) => {
                if let Some(a) = a {
                    self.past.drop(cx, &a.track, a.t);
                }
                if let Some(b) = b {
                    self.past.add(cx, "food.meal", &b.rec());
                }
            }
        }
    }

    /// Takes back what was done last, to meals or to foods and recipes. False: there is nothing.
    pub fn undo(&mut self, cx: &mut Cx) -> bool {
        let n = self.items.steps();
        let Some(s) = self.steps.pop_if(|s| s.after >= n) else { return self.items.undo(cx) };
        for (was, is) in s.meals.into_iter().rev() {
            // The track of a new one is known only once it is written.
            let is = is.map(|m| if m.track.is_empty() { self.meals(cx, m.t, m.t + 1).pop().unwrap_or(m) } else { m });
            self.set(cx, &is, &was);
        }
        true
    }

    /// Adds portions to a meal of a day, which may be new.
    pub fn add(&mut self, cx: &mut Cx, d: Date, name: &str, l: Vec<Portion>) {
        let now = cx.now();
        if let Some(m) = self.day(cx, d).into_iter().rev().find(|m| m.name == name) {
            let mut n = m.clone();
            n.rows.extend(l);
            return self.change(cx, Some(m), Some(n));
        }
        let ms = ms_of_day(now.at, &now);
        let t = if d == day_of(now.at, &now) && self.name_at(ms) == name { now.at } else { at_day(d, self.usual(cx, name), &now) };
        self.change(cx, None, Some(Meal { track: String::new(), t, name: name.into(), rows: l }));
    }

    pub fn weighings(&self, cx: &Cx, from: i64, to: i64) -> Vec<Weighing> {
        let mut l: Vec<Weighing> = self.past.read(cx, "body.weight", from, to).iter().flat_map(|(t, l)| l.iter().filter(|r| r.t >= from && r.t < to).filter_map(move |r| {
            let kg = r.v.as_f64().or(r.v["kg"].as_f64())?;
            Some(Weighing { track: t.clone(), t: r.t, kg, comment: r.v["comment"].as_str().unwrap_or("").into() })
        })).collect();
        l.sort_by_key(|w| w.t);
        l
    }

    pub fn weigh(&mut self, cx: &mut Cx, d: Date, kg: f64) {
        let now = cx.now();
        let a = day_start(d, &now);
        let l = self.weighings(cx, a, a + 25 * HOUR);
        if let Some(w) = l.into_iter().rev().find(|w| day_of(w.t, &now) == d) {
            if kg > 0.0 { self.past.put(cx, &w.track, w.t, &Weighing { kg, ..w.clone() }.rec()); } else { self.past.drop(cx, &w.track, w.t) }
        } else if kg > 0.0 {
            let t = if d == day_of(now.at, &now) { now.at } else { a + 7 * HOUR + 30 * MINUTE };
            self.past.add(cx, "body.weight", &Weighing { t, kg, ..Default::default() }.rec());
        }
    }

    /// Of the last four weeks: kilograms per day, and where the average is now.
    pub fn trend(&self, cx: &Cx) -> Option<(f64, f64)> {
        let now = cx.now().at;
        let l = self.weighings(cx, now - 28 * DAY, now + 1);
        if l.len() < 3 {
            return None;
        }
        let k = l.len() as f64;
        let x = |w: &Weighing| (w.t - now) as f64 / DAY as f64;
        let (mx, my) = (l.iter().map(x).sum::<f64>() / k, l.iter().map(|w| w.kg).sum::<f64>() / k);
        let (a, b) = l.iter().fold((0.0, 0.0), |s, w| (s.0 + (x(w) - mx) * (w.kg - my), s.1 + (x(w) - mx).powi(2)));
        if b < 1e-9 { None } else { Some((a / b, my - a / b * mx)) }
    }

    pub fn aim(&self, nutrient: &str) -> Option<&Aim> {
        self.aims.iter().find(|a| a.nutrient == nutrient)
    }

    /// The food with a barcode, among those that are here.
    pub fn by_code(&self, code: &str) -> Option<String> {
        self.items.of("food").find(|f| f.text("barcode") == code).map(|f| f.id.clone())
    }
}

/// Asks a database on the web what has this barcode.
/// PLACEHOLDER: there is no website for it yet. It will answer with the infos of a food: title, brand, per-100, units, source.
pub fn look_up(_code: &str) -> Result<Map<String, Value>, String> {
    Err("Foods can't be looked up on the web yet".into())
}

pub fn obj(v: Value) -> Map<String, Value> {
    match v { Value::Object(m) => m, _ => Map::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_things() {
        assert_eq!([few(0.0), few(3.456), few(12.04), few(1240.4), few(99.96), few(0.5)], ["0", "3.46", "12", "1,240", "100", "0.5"]);
        assert_eq!(names("Meal 1 6:30, Meal 2 13"), [("Meal 1".to_string(), 23_400_000), ("Meal 2".to_string(), 46_800_000)]);
        assert_eq!(names("nothing").len(), 4);
        let a = Aim { nutrient: "energy".into(), least: Some(2000.0), most: Some(2400.0) };
        assert_eq!([a.close(1000.0), a.close(2200.0), a.close(3600.0)], [0.5, 1.0, 0.5]);
    }

    #[test]
    fn a_meal_is_read_as_it_was_written() {
        let p = Portion { food: "x".into(), title: "Rice".into(), amount: 200.0, unit: "g".into(), inside: [("energy".to_string(), 260.0)].into(), ..Default::default() };
        let m = Meal { t: 5, name: "Lunch".into(), rows: vec![p], track: "a/b/c".into() };
        assert_eq!(Meal::read("a/b/c", &m.rec()), m);
        assert!(!m.rec().v.to_string().contains("recipe"));
    }
}
