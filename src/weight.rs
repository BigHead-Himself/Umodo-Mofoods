//! The weight: each weighing as a dot, their average over a week as a line, and where it goes.

use crate::Mofoods;
use egui::Ui;
use metalcore::widgets::graph::{Graph, Series};
use metalcore::widgets::time::{add_days, say};
use metalcore::{Metal, Num, Tips, show};
use serde_json::json;
use trakore::DAY;
use umodo_kit::rows::RowDid;
use umodo_kit::{Cell, Rows, day_of, wall};
use umodo_sdk::{Area, Cx};

impl Mofoods {
    pub fn weight_view(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let t = self.theme.clone();
        let now = cx.now();
        let today = day_of(now.at, &now);
        let Some(p) = self.ex.period(area) else { return };
        let (from, to) = p.span(&now);
        let l = self.m.weighings(cx, from - 7 * DAY, to);
        let trend = self.m.trend(cx);
        let last = self.m.weighings(cx, now.at - 60 * DAY, now.at + 1).pop();
        metalcore::ends(ui, |ui| {
            if let Some(w) = &last {
                show::entry(ui, "scale", &format!("{:.1} kg", w.kg), t.strong(), t.c.text_strong);
                if let Some((k, _)) = trend {
                    let w = k * 7.0;
                    ui.ent(if w < -0.05 { "trending-down" } else if w > 0.05 { "trending-up" } else { "move-right" }, &format!("{:.1} kg per week", w.abs())).tip("The pace of the last four weeks");
                }
            }
        }, |ui| {
            let mut g = self.wanted.unwrap_or(0.0);
            let when = trend.zip(self.wanted).and_then(|((k, is), g)| {
                let days = (g - is) / k;
                (k.abs() > 1e-4 && days > 0.0 && days < 1500.0).then(|| add_days(today, days.round() as i64))
            });
            let r = ui.add(Num::new(&mut g).step(0.5).range(0.0, 400.0).unit("kg").tip("The weight you want to get to. Empty or 0: none"));
            if r.changed() {
                self.wanted = (g > 0.0).then_some(g);
                let _ = cx.call("set", json!({"name": "wanted", "value": self.wanted}));
            }
            match when {
                Some(d) => ui.ent("flag", &format!("by {}", say(d, today))).tip("At the pace of the last four weeks"),
                None => ui.ent("flag", if self.wanted.is_some() { "not at this pace" } else { "no goal" }),
            };
        });
        if l.is_empty() {
            return show::nothing(ui, "scale", "No weighings in this time", "Press K to weigh yourself, or type it below a day of the journal.");
        }
        // The average of the week around each of them.
        let dots: Vec<[f64; 2]> = l.iter().filter(|w| w.t >= from).map(|w| [wall(w.t, &now), w.kg]).collect();
        let line: Vec<[f64; 2]> = l.iter().filter(|w| w.t >= from).map(|w| {
            let near: Vec<f64> = l.iter().filter(|x| x.t <= w.t && w.t - x.t < 7 * DAY).map(|x| x.kg).collect();
            [wall(w.t, &now), near.iter().sum::<f64>() / near.len().max(1) as f64]
        }).collect();
        let high = (ui.available_height() * 0.58).max(170.0);
        let s = [Series::new("Average of a week", t.c.accent, line), Series::new("Weighings", t.c.muted, dots).dots()];
        let mut g = Graph::new("weight", &s).time().unit("kg").floating().high(high);
        let goal = self.wanted.map(|w| format!("{} kg", crate::model::few(w)));
        if let (Some(w), Some(text)) = (self.wanted, &goal) && l.iter().any(|x| (x.kg - w).abs() < 6.0) {
            g = g.goal(w, text);
        }
        g.show(ui);
        ui.add_space(6.0);
        let mine: Vec<&crate::model::Weighing> = l.iter().filter(|w| w.t >= from).rev().collect();
        let rows: Vec<Vec<String>> = mine.iter().map(|w| vec![say(day_of(w.t, &now), today), metalcore::widgets::graph::hour(wall(w.t, &now), false), format!("{:.1}", w.kg), w.comment.clone()]).collect();
        let cells = [Cell::new("Date", 120.0).says(), Cell::new("Time", 60.0).says(), Cell::new("Weight", 80.0).number(), Cell::new("Comment", 1.0)];
        let mut did = None;
        metalcore::flow::scroll_y(ui, "weighings", |ui| {
            did = Rows { id: egui::Id::unique(("weighings", area)), cells: &cells, total: None, fits: &|_, _| vec![] }.show(ui, &rows);
        });
        match did {
            Some(RowDid::Set(r, c, text)) => {
                let kg = text.trim().replace(',', ".").parse::<f64>().ok();
                match mine.get(r) {
                    Some(w) => {
                        let mut n = (*w).clone();
                        if c == 3 { n.comment = text } else if let Some(k) = kg { n.kg = k }
                        self.m.past.put(cx, &w.track, w.t, &n.rec());
                    }
                    None => if let (2, Some(k)) = (c, kg) { self.m.weigh(cx, today, k) },
                }
            }
            Some(RowDid::Gone(r)) => if let Some(w) = mine.get(r) { self.m.past.drop(cx, &w.track, w.t) },
            _ => {}
        }
    }
}
