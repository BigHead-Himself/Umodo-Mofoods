//! Meals, days, foods and recipes as searches find them: in Mofoods, and wherever else somebody looks for them.

use crate::Mofoods;
use crate::model::{Inside, Meal, NUTRIENTS, add_up, icon_of, nutrient, obj};
use jiff::civil::Date;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use umodo_formats::time::utc_text;
use umodo_formats::types::info::ViewKind;
use umodo_formats::types::record::{DAY, MINUTE};
use umodo_formats::words::day::long;
use umodo_sdk::explore::{Action, Bring, Did, InfoKind, Item, ItemType, Saved, Shown};
use umodo_sdk::kit::{day_of, day_start};
use umodo_sdk::{Area, Cx, How};

/// So far from now meals are looked for where a search is open at that end.
const BACK: i64 = 10 * 366 * DAY;
const ON: i64 = 366 * DAY;
/// How often something was eaten is counted for so long.
const LATELY: i64 = 400 * DAY;
/// The time of searches for meals and days that say none.
const USUAL: &str = "last30days";

/// The types of things that Mofoods has. Umodo's index knows them by it: `@meal when:yesterday` finds them everywhere.
pub fn types() -> Vec<ItemType> {
    let with = |own: Vec<InfoKind>| -> Vec<InfoKind> {
        let nutrients = NUTRIENTS.iter().map(|n| {
            let i = InfoKind::new(n.name, n.title, if n.icon.is_empty() { "circle-dot" } else { n.icon }, Shown::Number(n.unit.into()));
            if ["energy", "protein", "carb", "lipid", "fiber", "salt"].contains(&n.name) { i } else { i.unseen() }
        });
        own.into_iter().chain(nutrients).collect()
    };
    let time = || InfoKind::new("time", "Time", "clock", Shown::Time);
    let holds = || InfoKind::text("holds", "Holds", "list").wide(260.0);
    let of = |l: Vec<InfoKind>| {
        let last = [InfoKind::text("source", "Source", "database").filter().unseen(), InfoKind::new("eaten", "Eaten", "history", Shown::Number("times".into())), InfoKind::tags()];
        with(l).into_iter().chain(last).collect::<Vec<_>>()
    };
    let eat = Action::new("eat", "utensils", "Eat", "");
    vec![
        ItemType::new("day", "Days", "calendar", "Time", with(vec![time(), InfoKind::new("weight", "Weight", "scale", Shown::Number("kg".into()))]))
            .about("Everything that was eaten on a day, and what somebody weighed")
            .hue(210.0)
            .at("time", "")
            .timed(USUAL)
            .lacks(&["rename", "duplicate", "cut", "copy", "paste", "delete", "beside"]),
        ItemType::new("meal", "Meals", "utensils", "Journal", with(vec![time(), InfoKind::text("meal", "Meal", "utensils").filter(), holds()]))
            .about("What was eaten at once, and what is planned")
            .hue(20.0)
            .at("time", "")
            .timed(USUAL)
            .lacks(&["duplicate", "cut", "copy", "paste", "beside"]),
        ItemType::new("food", "Foods", "apple", "Data", of(vec![InfoKind::text("brand", "Brand", "tag").filter().edit()]))
            .about("What there is, and what is in 100 g of it")
            .hue(110.0)
            .actions(vec![eat.clone()])
            .lacks(&["duplicate", "cut", "copy", "paste", "beside"]),
        ItemType::new("recipe", "Recipes", "cooking-pot", "Data", of(vec![InfoKind::new("portions", "Portions", "users", Shown::Number(String::new())), InfoKind::new("takes", "Takes", "timer", Shown::Duration), holds()]))
            .about("Foods that are cooked together, and what one portion holds")
            .hue(20.0)
            .actions(vec![eat, Action::new("cook", "cooking-pot", "Cook", "")])
            .lacks(&["duplicate", "cut", "copy", "paste", "beside"]),
    ]
}

pub fn seeks() -> Vec<Saved> {
    vec![
        Saved::new("Journal", "book-open", ViewKind::Table, "@meal when:today", "").extra("journal").about("What was eaten, day by day"),
        Saved::new("Recipes", "cooking-pot", ViewKind::Cards, "@recipe", "energy;protein;takes;tag").about("Each with what a portion holds"),
        Saved::new("Foods", "apple", ViewKind::Table, "@food", "brand;energy;protein;carb;sugar;fiber;lipid;saturated;salt").sort("name").about("What is in 100 g of each"),
        Saved::new("Weight", "scale", ViewKind::Line, "@day weight:* when:this-year", "weight").axes("time", "weight").extra("weight").about("Each weighing, and where it goes"),
        Saved::new("Nutrients", "layout-grid", ViewKind::Table, "@day when:this-month", "").extra("nutrients").about("How close each day came to its goals"),
        Saved::new("Days", "calendar-days", ViewKind::HeatMap, "@day when:this-year", "energy;protein").axes("time", "energy").about("How much was eaten on each day of the year"),
    ]
}

/// What is in something, in the units that people know: three digits, no more.
fn inside(mut i: Item, l: &Inside) -> Item {
    for (k, v) in l {
        let v = v * nutrient(k).map_or(1.0, |n| n.by);
        let by = if v >= 99.5 { 1.0 } else if v >= 9.95 { 10.0 } else { 100.0 };
        i = i.info(k, (v * by).round() / by);
    }
    i
}

/// The meal of an id: its track, and its time.
fn read_meal(id: &str) -> Option<(&str, i64)> {
    let (track, t) = id.rsplit_once('#')?;
    Some((track, t.parse().ok()?))
}

fn meal(m: &Meal, now: i64) -> Item {
    let holds: Vec<&str> = m.rows.iter().map(|r| r.title.as_str()).collect();
    let i = Item::new("meal", format!("{}#{}", m.track, m.t), &m.name, icon_of(&m.name)).hue(20.0).dim(m.t > now);
    inside(i.info("time", utc_text(m.t)).info("meal", m.name.as_str()).info("holds", holds.join(", ")), &m.inside())
}

impl Mofoods {
    pub fn bring_all(&mut self, cx: &mut Cx, b: &mut Bring) {
        let now = cx.now();
        let today = day_of(now.at, &now);
        let (from, to) = b.span();
        let (from, to) = (from.max(now.at - BACK), to.min(now.at + ON));
        // What was planned is there as soon as its time has come.
        let goes_on = if to > now.at { now.at / (5 * MINUTE) } else { 0 };
        match b.kind() {
            "meal" => if b.is_new((self.m.past.mark, goes_on)) {
                b.set(self.m.meals(cx, from, to).iter().map(|m| meal(m, now.at)).collect());
            },
            "day" => if b.is_new((self.m.past.mark, goes_on, today)) {
                let to = to.min(now.at + 1);
                let mut days: BTreeMap<Date, (Inside, Option<f64>)> = BTreeMap::new();
                self.m.meals(cx, from, to).iter().for_each(|m| add_up(&mut days.entry(day_of(m.t, &now)).or_default().0, &m.inside(), 1.0));
                // The last weighing of a day counts.
                self.m.weighings(cx, from, to).iter().for_each(|w| days.entry(day_of(w.t, &now)).or_default().1 = Some(w.kg));
                b.set(days.into_iter().map(|(d, (l, kg))| {
                    let i = Item::new("day", d.to_string(), long(d), "calendar").hue(210.0).info("time", utc_text(day_start(d, &now)));
                    inside(match kg { Some(kg) => i.info("weight", kg), None => i }, &l)
                }).collect());
            },
            kind => {
                self.m.items.keep(cx);
                // They are on their way. Then this is asked again.
                if self.m.items.waits.is_some() || !b.is_new((self.m.items.mark, self.m.past.mark, today)) {
                    return;
                }
                let mut eaten: BTreeMap<String, i64> = BTreeMap::new();
                self.m.meals(cx, now.at - LATELY, now.at).iter().flat_map(|m| &m.rows).for_each(|r| *eaten.entry(r.thing().to_string()).or_default() += 1);
                b.set(self.m.items.of(kind).map(|t| self.thing(t, eaten.get(&t.id).copied().unwrap_or(0))).collect());
            }
        }
    }

    /// A food or a recipe. What was said about it is known anyway: here is only what is worked out, and what it looks like.
    fn thing(&self, t: &umodo_sdk::kit::Thing, eaten: i64) -> Item {
        let food = t.kind == "food";
        let icon = if !t.text("icon").is_empty() { t.text("icon") } else if food { "apple" } else { "cooking-pot" };
        let i = Item::new(&t.kind, &t.id, t.title(), icon).hue(if food { 110.0 } else { 20.0 }).picture(t.text("picture")).info("eaten", eaten);
        if food {
            return inside(i, &t.whole("per-100").as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_f64()?))).collect());
        }
        let holds: Vec<String> = self.m.rows_of(&t.id).into_iter().map(|r| r.title).collect();
        inside(i.info("holds", holds.join(", ")), &self.m.of_recipe(&t.id))
    }

    fn meal_of(&self, cx: &Cx, id: &str) -> Option<Meal> {
        let (track, t) = read_meal(id)?;
        self.m.meals(cx, t, t + 1).into_iter().find(|m| m.track == track)
    }

    /// Somebody did something with them, in an area of Mofoods or wherever else they were found.
    pub fn done(&mut self, cx: &mut Cx, area: Option<Area>, d: Did) {
        let is_thing = |i: &Item| i.kind == "food" || i.kind == "recipe";
        match d {
            Did::Picked => {
                let i = self.ex.ex.active(area).filter(is_thing);
                if let (Some(a), Some(i)) = (area, i) {
                    if let Some(s) = self.sights.get_mut(&a) {
                        s.chosen = Some(i.id);
                    }
                    self.side(cx, a, true);
                }
            }
            Did::Open(i, how) => self.show_it(cx, area, &i, how),
            Did::Act(what, l) => match what.as_str() {
                "delete" => {
                    let ids: Vec<String> = l.iter().filter(|i| is_thing(i)).map(|i| i.id.clone()).collect();
                    if !ids.is_empty() {
                        self.m.items.remove(cx, &ids, "What was deleted");
                    }
                    let meals: Vec<Meal> = l.iter().filter(|i| i.kind == "meal").filter_map(|i| self.meal_of(cx, &i.id)).collect();
                    if let Some(m) = meals.last() {
                        let what = if meals.len() == 1 { m.name.clone() } else { format!("{} meals", meals.len()) };
                        cx.undo_toast("trash-2", format!("{what} is deleted"), "undo", Value::Null);
                    }
                    self.m.change_all(cx, meals.into_iter().map(|m| (Some(m), None)).collect());
                }
                "eat" => for i in l.iter().filter(|i| is_thing(i)) {
                    self.eat(cx, area.unwrap_or_default(), &i.id);
                },
                "cook" => if let Some(i) = l.iter().find(|i| i.kind == "recipe") {
                    self.put_on(cx, &i.id);
                    if area.is_none() {
                        self.show_it(cx, None, i, How::Best);
                    }
                },
                "new" => if let Some(a) = area { self.command(cx, a, "new-recipe"); },
                _ => {}
            },
            Did::Set(ids, info, v) => {
                let (things, meals): (Vec<String>, Vec<String>) = ids.into_iter().partition(|id| self.m.items.get(id).is_some());
                let name = match info.as_str() { "tags" => "tag", i => i };
                self.m.items.put_all(cx, things.into_iter().map(|id| (id, obj(json!({ name: v })))).collect(), "It is as before");
                let new = v.as_str().unwrap_or("").trim();
                if name == "title" && !new.is_empty() {
                    let l: Vec<Meal> = meals.iter().filter_map(|id| self.meal_of(cx, id)).collect();
                    self.m.change_all(cx, l.into_iter().map(|m| (Some(m.clone()), Some(Meal { name: new.into(), ..m }))).collect());
                }
            }
            _ => {}
        }
    }

    /// A food or a recipe in its editor, a day or a meal in the journal.
    fn show_it(&mut self, cx: &mut Cx, area: Option<Area>, i: &Item, how: How) {
        let day = match i.kind.as_str() { "day" => i.id.parse().ok(), _ => read_meal(&i.id).map(|m| day_of(m.1, &cx.now())) };
        match (area, day) {
            (Some(a), Some(d)) => self.go(cx, a, d),
            (Some(a), None) => self.choose(cx, a, &i.id, true),
            (None, Some(d)) => cx.open("explore", how, None, json!({"show": "Journal", "day": d.to_string()})),
            (None, None) => cx.open("explore", how, None, json!({"show": if i.kind == "recipe" { "Recipes" } else { "Foods" }, "thing": i.id})),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_in_it_has_three_digits() {
        let i = inside(Item::new("food", "a", "Rice", ""), &[("energy".to_string(), 129.7), ("iron".to_string(), 0.00123), ("salt".to_string(), 12.34)].into());
        assert_eq!([&i.infos["energy"], &i.infos["iron"], &i.infos["salt"]], [&json!(130.0), &json!(1.23), &json!(12.3)]);
    }

    #[test]
    fn a_meal_is_called_by_its_track_and_time() {
        let m = Meal { track: "pc/mofoods/food.meal".into(), t: 17, name: "Lunch".into(), ..Default::default() };
        let i = meal(&m, 16);
        assert_eq!((read_meal(&i.id), i.dim), (Some(("pc/mofoods/food.meal", 17)), true));
        assert_eq!(read_meal("2026-11-18"), None);
    }
}
