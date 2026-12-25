# Extending ZB Workstation — a guide for modders who code

You know Project Zomboid modding and you can code. Here's how to add
your own features, from easiest to deepest. Each level is a chunk:
replaceable, testable, and it doesn't fork the engine.

## Level 1 — a new node type via plugin (10 minutes, any language)
Copy `plugins/example-echo/`, rename it, edit `plugin.json`
(`nodeType: "plugin:your-thing"`), and make the program emit the files
your node should generate. Read PLUGINS.md for the JSON protocol.
Test: add `{"id":"x","type":"plugin:your-thing","params":{}}` to a
graph, run `zbnode compile graph.json --out build`, inspect `build/src`.
Your node now appears in validation, chunking, caching, and parallel
scheduling for free.

## Level 2 — a macro / recipe graph
A graph JSON is a recipe. Save graphs that encode your pack pipeline
(patch set + exposers + hooks) and share them; others compile them with
their own mod id/package. Parameters are just node params — document
which ones a user should change.

## Level 3 — a built-in node type (Rust)
In `rust/src/main.rs`:
1. Add the type name to `BUILTIN`.
2. Add required params in `validate()` and any collision rules.
3. Add a `codegen()` arm returning `Vec<(path, content)>`. Generated
   Java goes under `src/<pkg-path>/...`, Lua under `lua/<realm>/...`.
4. Add a self-test case in `selftest()` — including a failure case.
   Periodically fail-testing is the house rule: every feature ships
   with a way it breaks and proof the engine reports it cleanly.
5. `cargo build --release && ./target/release/zbnode selftest`

Keep codegen deterministic: no timestamps, no absolute paths, sorted
output. Determinism is what makes chunk caching correct (CHUNKING.md).

## Level 4 — a rule pack (new game/ZB version)
Rules live in `validate()` + `RULEPACK` version string. For a new build:
bump `RULEPACK`, adjust validation (mod-id rules, packaging), add
fixtures. Old caches invalidate automatically because the rule-pack
version is inside every chunk hash.

## Level 5 — another editor
The GUI is one client. The contract is graph JSON in, `zbnode` CLI out.
Write a web editor, a VS Code extension, a TUI — if it emits graph JSON
and shells out to the core, it's a first-class citizen.

## House rules
- Generated source is always visible. No hidden codegen, ever —
  ZombieBuddy jars have unrestricted system access; authors must see
  exactly what they ship.
- Diagnostics over panics. Bad input is an error message, not a crash.
- Every feature gets a fail-test. Run `zbnode selftest` before sharing.
