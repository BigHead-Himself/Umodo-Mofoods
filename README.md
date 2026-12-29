# Umodo-Mofoods

**Mofoods**, a main app of [Umodo](https://github.com/BigHead-Himself/Umodo-Core): first-party, its own process.
What is eaten, what is in it, and what it does to the weight.

| File | What |
|---|---|
| `src/model.rs` | Nutrients, foods, recipes, meals, goals, weighings. |
| `src/journal.rs` | The days with their meals, goals, and nutrients by days. |
| `src/weight.rs` | The weight and where it goes. |
| `src/editor.rs` | Food, recipe, barcode, and cooking step by step. |
| `tests/` | Goes through the app as somebody does who uses it, on a made-up home. |
| `examples/look.rs` | Pictures of it, for looking at changes. |

Foods and recipes are items of Umodex. A meal is a record of the kind `food.meal` that holds what was in it, so that it stays true when a food is changed later.

Looking up a barcode on the web is a placeholder (`look_up` in `src/model.rs`) until there is a website for it.

The app talks to the core through `umodo-sdk` and draws with `metalcore`; what the main apps share is `umodo-kit`. All of
them are crates of Umodo-Core, pinned to one commit in `Cargo.toml` (`rev`) and fetched with git itself
(`.cargo/config.toml`), so with your GitHub login.

```
cargo test
cargo build --release
```

Umodo starts the app from its package. `umodo-pack` in Umodo-Core asks the program what it is (`--manifest`), makes the
package and puts it into a main folder, at `packages/apps/main/mofoods/<version>`:

```
umodo-pack target/release/mofoods.exe --to <main folder>
```
