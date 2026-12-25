# ZB Workstation 1.0 — plan

A node-based mod scripting workstation based entirely on the ZombieBuddy
API. The graph is the source; a ZombieBuddy mod (jar + mod.info + Lua) is
the bounce. The engine itself is moddable: node types can be added by
plugins at runtime, asynchronously, without recompiling the engine.

## Architecture (Java + Rust, Unreal-style split)
- **Rust core (`zbnode`)** — the engine: graph IR, validation, chunk
  cache, parallel scheduler, ZombieBuddy codegen, jar/mod export, plugin
  host. No external crates; one static binary; deterministic output.
  This is the "ultra-fast" layer: content-addressed chunks mean an edit
  recompiles only its downstream cone, levels run in parallel.
- **Java GUI (`Workstation.jar`)** — the editor: Win95 node canvas,
  palette, inspector, generated-source view, compile log. It owns no
  semantics; it edits graph JSON and calls the Rust core. Any other
  editor (web, CLI, another mod) can do the same.
- **Plugins** — external processes speaking JSON over stdin/stdout,
  discovered in `plugins/*/plugin.json`, run asynchronously in the
  scheduler with timeouts. A plugin adds node types; the engine treats
  its output as a chunk like any built-in node. See PLUGINS.md.
- **Docs** — human-readable, teach-by-example: EXTENDING.md walks a
  modder who knows coding through adding a node type end to end.

## Node types (all ZombieBuddy primitives)
`patch` (@Patch OnEnter/OnExit), `exposer` (@Exposer.LuaClass),
`lua_global` (@LuaMethod global), `watch` (ZombieBuddy.Watches),
`event_hook` (Events.*.Add Lua), `lua_file`, `parameter`,
`plugin:<name>` (runtime-registered). One graph = one javaPkgName;
side lanes client/server/both map to media/java/{client,server}/.

## 1.0 definition of done
Graph in → validated → chunked/incremental compile → generated Java
sources visible → compiled jar (against compile-only ZB stubs) →
42.23 mod folder with correct mod.info → self-test incl. failure cases
→ benchmark cold vs warm → plugin example working → GUI mockup editing
and compiling a graph. In-game loading remains the user's test.
