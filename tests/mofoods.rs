//! Food is typed in, changed, taken back, and counts for the goals.

use serde_json::{Value, json};
use umodo_try::{World, rest, run, until};

fn records(w: &World, kind: &str) -> Vec<Value> {
    let p = w.home.join("your-stuff/tracks/studio-pc/mofoods").join(kind).join("2026-11.jsonl");
    std::fs::read_to_string(p).unwrap_or_default().lines().skip(1).filter_map(|l| serde_json::from_str(l).ok()).collect()
}

fn lunch(w: &World) -> Value {
    records(w, "food.meal").into_iter().rfind(|r| r["v"]["name"] == "Lunch").unwrap_or_default()
}

#[test]
fn a_day_of_food() {
    let w = World::with("mofoods", vec![umodo_mofoods::app]);
    let mut q = w.window("mofoods", "explore", json!({}));
    q.size(1500.0, 1100.0);
    until(&mut q, "today is there", |q| q.says("Today, Wednesday, November 18") && q.says("Overnight oats"));
    let n = lunch(&w)["v"]["rows"].as_array().unwrap().len();

    // In plain words. It is 14:30, so it belongs to lunch.
    run(&mut q, "mofoods", "quick", json!({}));
    rest(&mut q);
    q.write("200 g of rice");
    rest(&mut q);
    until(&mut q, "it says what it understood", |q| q.says("200 g Basmati rice") && q.says("260 kcal"));
    q.hot("Enter");
    until(&mut q, "it is in lunch", |_| lunch(&w)["v"]["rows"].as_array().is_some_and(|r| r.len() == n + 1));
    let row = lunch(&w)["v"]["rows"][n].clone();
    assert_eq!((row["title"].as_str(), row["amount"].as_f64(), row["in"]["energy"].as_f64()), (Some("Basmati rice, cooked"), Some(200.0), Some(260.0)));

    // Pieces of something.
    q.write("2 eggs at 7:50");
    rest(&mut q);
    q.hot("Enter");
    until(&mut q, "breakfast has eggs", |_| records(&w, "food.meal").iter().any(|r| r["v"]["name"] == "Breakfast" && r["v"]["rows"].as_array().unwrap().iter().any(|x| x["title"] == "Egg" && x["unit"] == "piece" && x["amount"] == 2.0 && x["in"]["energy"].as_f64().is_some_and(|e| (e - 165.9).abs() < 0.2))));

    // Taken back, one after the other.
    run(&mut q, "mofoods", "undo", json!({}));
    until(&mut q, "the eggs are gone", |_| records(&w, "food.meal").iter().rfind(|r| r["v"]["name"] == "Breakfast").is_some_and(|r| !r.to_string().contains("\"Egg\"")));
    run(&mut q, "mofoods", "undo", json!({}));
    until(&mut q, "the rice is gone", |_| lunch(&w)["v"]["rows"].as_array().is_some_and(|r| r.len() == n));

    // What counted for protein.
    q.click("Protein");
    until(&mut q, "it is said what counted", |q| q.says("Protein on Wednesday"));
    q.click("The whole day");
    until(&mut q, "the journal is back", |q| q.says("Today, Wednesday, November 18"));

    // Weighed.
    let k = records(&w, "body.weight").len();
    run(&mut q, "mofoods", "weigh", json!({}));
    rest(&mut q);
    q.write("77.9");
    q.hot("Enter");
    until(&mut q, "the weight is written", |_| records(&w, "body.weight").len() == k && records(&w, "body.weight").pop().is_some_and(|r| r["v"] == 77.9));

    // A recipe that is eaten counts with one portion.
    q.click("Recipes");
    until(&mut q, "recipes are there", |q| q.says("Lentil soup"));
    q.click("Lentil soup");
    until(&mut q, "the editor is there", |q| q.says("One portion") && q.says("Cook"));
    run(&mut q, "mofoods", "eat", json!({}));
    // It goes to the meal that was used last, breakfast.
    until(&mut q, "it was eaten", |_| records(&w, "food.meal").iter().rfind(|r| r["v"]["name"] == "Breakfast").is_some_and(|r| r["v"]["rows"].as_array().unwrap().last().is_some_and(|x| x["unit"] == "portion" && x["title"] == "Lentil soup")));
}
