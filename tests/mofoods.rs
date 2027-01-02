//! Food is typed in, changed, taken back, and counts for the goals.

use serde_json::{Value, json};
use umodo_try::{World, dot, rest, run, until};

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
    // A picture of it, which is kept with Mofoods.
    let photo = w.home.join("studio/A bowl of soup.png");
    dot(&photo);
    q.click("Picture of the dish");
    until(&mut q, "a picture can be chosen", |q| q.says("Search, or type a path"));
    q.write(&photo.to_string_lossy());
    until(&mut q, "it is the one of the path", |q| q.says("A bowl of soup.png"));
    q.hot("Enter");
    let soup = || w.call("mofoods", "item.all", json!({"kinds": ["recipe"]})).as_array().unwrap().iter().find(|r| r["infos"]["title"] == "Lentil soup").unwrap()["infos"]["picture"].clone();
    until(&mut q, "the recipe has it", |q| soup() == "assets/mofoods/pictures/A bowl of soup.png" && !q.says("Picture of the dish"));
    assert!(w.home.join("your-stuff/assets/mofoods/pictures/A bowl of soup.png").is_file());
    run(&mut q, "mofoods", "eat", json!({}));
    // It goes to the meal that was used last, breakfast.
    until(&mut q, "it was eaten", |_| records(&w, "food.meal").iter().rfind(|r| r["v"]["name"] == "Breakfast").is_some_and(|r| r["v"]["rows"].as_array().unwrap().last().is_some_and(|x| x["unit"] == "portion" && x["title"] == "Lentil soup")));

    // For its goals and for the stove it needn't run.
    w.away(&mut q);
    let second = |_: &umodo_try::Quiet| w.core.look_after_apps();
    w.call("", "set", json!({"app": "mofoods", "name": "goals", "value": [{"nutrient": "protein", "least": 900.0}]}));
    until(&mut q, "the core knows of the goal", |q| { second(q); w.held("mofoods:left").len() == 1 });
    w.ends(&mut q, "mofoods");
    let left = || w.held("mofoods:left/protein ")[0].rsplit(' ').next().unwrap().parse::<f64>().unwrap();
    let before = left();
    let meal = |at: i64, g: f64| json!({"kind": "food.meal", "t": at, "v": {"name": "Snack", "rows": [{"title": "Skyr", "amount": 100.0, "unit": "g", "in": {"protein": g}}]}});
    let now = w.core.now().at;
    w.call("mofoods", "track.add", meal(now - 1_000_000, 11.0));
    until(&mut q, "there is less left", |q| { second(q); left() == before - 11.0 });
    // What is planned counts from its time on.
    w.call("mofoods", "track.add", meal(now + 90 * 60_000_000, 20.0));
    until(&mut q, "it has seen the plan", |q| { second(q); w.core.left()["mofoods"].to_string().contains(&format!("protein {}", before - 31.0)) });
    w.ends(&mut q, "mofoods");
    assert_eq!(left(), before - 11.0);
    w.clock(&mut q, "16:01");
    w.second(&mut q);
    assert_eq!((left(), q.shell.apps.running.contains_key("mofoods")), (before - 31.0, false));

    let now = w.core.now().at;
    w.call("", "set", json!({"app": "mofoods", "name": "cook", "value": {"recipe": "one", "title": "Lentil soup", "step": 1, "since": now, "ends": now + 4 * 60_000_000}}));
    until(&mut q, "the core knows of the pot", |q| { second(q); w.held("mofoods:cook") == ["mofoods:cook/2"] });
    w.ends(&mut q, "mofoods");
    w.clock(&mut q, "16:05");
    until(&mut q, "the step is done", |q| { second(q); q.says("Lentil soup, step 2 is done") });
    w.ends(&mut q, "mofoods");
    assert_eq!(w.held("mofoods:cook"), ["mofoods:cook/2"]);
}
