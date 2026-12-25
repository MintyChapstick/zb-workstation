# Contributing to ZB Workstation

Welcome! This project exists so Project Zomboid modders can build
ZombieBuddy mods visually — and so the tool itself can be modded by its
community. Every level of contribution is valued.

## Ways to help
- **Share a graph** — recipe graphs (patch sets, hook collections) are
  contributions. Add yours under `examples/` with a short README note.
- **Write a plugin** — new node types in any language, no engine changes.
  Start with `docs/PLUGINS.md` and copy `plugins/example-echo/`.
- **Improve docs** — if something confused you, fixing the doc is a
  first-class PR.
- **Add a built-in node type** — see `docs/EXTENDING.md` Level 3.
- **Report bugs** — include your graph JSON, the exact command, and the
  full output. A graph that reproduces it is worth a thousand words.

## House rules
1. **Fail-test everything.** Every feature ships with a way it breaks and
   proof the engine reports it cleanly. Run `zbnode selftest` before
   opening a PR; CI runs it on Windows and Linux.
2. **No hidden codegen.** Generated sources are always visible and
   exported. ZombieBuddy jars have unrestricted system access — authors
   must see exactly what they ship.
3. **Determinism.** No timestamps or absolute paths in generated output.
   Chunk caching correctness depends on it (see `docs/CHUNKING.md`).
4. **Diagnostics over panics.** Bad input is an error message, not a crash.
5. **Be kind.** See CODE_OF_CONDUCT.md.

## Dev setup
```bash
./build.sh        # Linux/macOS: Rust core + Java editor + self-test + bench
build.bat         # Windows
```
Requires Rust (rustup) and JDK 17+.
