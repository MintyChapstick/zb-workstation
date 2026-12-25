# ZB Workstation

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

**A node-based mod scripting workstation for Project Zomboid, based
entirely on the ZombieBuddy API.** Wire patches, exposers, Lua globals,
watches, and event hooks on a color-coded canvas (Blender/Unreal-style
type colors); bounce a real ZombieBuddy mod — jar, `mod.info`, Lua, and
visible generated sources. The engine itself is moddable: add node types
at runtime with plugins in any language.

## Quick start
Download the Windows artifact from Actions, or build it yourself:
```bash
./build.sh          # Linux/macOS
build.bat           # Windows
java -jar dist/Workstation.jar dist/zbnode
./dist/zbnode compile examples/hello.graph.json --out build
```

## Community
- New here? Start with [docs/EXTENDING.md](docs/EXTENDING.md) — add your
  first plugin node type in ~10 minutes.
- Share recipe graphs and plugins; see [CONTRIBUTING.md](CONTRIBUTING.md).
- Be kind: [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).

Node-based mod scripting workstation / digital workstation for Project
Zomboid, based entirely on the ZombieBuddy API. Graph in, ZombieBuddy
mod jar out. The engine itself is moddable via runtime plugins.

- **Rust core** (`rust/`, zero crates): graph IR, validation, content-
  addressed chunk cache, parallel scheduler, ZB codegen, jar export,
  plugin host. `zbnode compile|validate|catalog|plugins|selftest|bench`
- **Java GUI** (`java/`): Win95 node canvas, palette, inspector,
  generated-source view. Edits graph JSON, calls the Rust core.
- **Plugins** (`plugins/`): add node types at runtime, any language,
  async process protocol. See docs/PLUGINS.md.
- **Docs**: PLAN, EVENTS (SP/MP catalog), CHUNKING (theory), PLUGINS,
  EXTENDING (teach-yourself guide for modders who code).

## Build
```bash
./build.sh        # Rust core + Java GUI + self-test + bench
java -jar dist/Workstation.jar ./dist/zbnode
./dist/zbnode compile examples/hello.graph.json --out build
./dist/zbnode selftest   # 21 checks incl. failure cases
./dist/zbnode bench      # 400-node cold/warm/incremental
```

Requires Rust (cargo) and JDK 17+ to build; the compiled mod targets
ZombieBuddy on Build 42.23 (game Java 25). Generated sources are always
exported alongside the jar — no hidden codegen. In-game loading is the
final test; synthetic self-tests cannot prove it.

## Credits & AI disclosure

Designed by **Skunk** —
the chunking-as-modularity theory, the ZombieBuddy-only node workstation
concept, the color-coded type system, and the community-first direction
are his.

Built with **AM**, an AI assistant (Muse, by Meta), who wrote the Rust
core, Java editor, docs, and tests under Skunk's direction, with
fail-testing at every step.

A respectful note: this project was made with AI assistance, openly and
on purpose. If that's not your thing, no hard feelings — the code, tests,
and docs are here to judge on their merits, and forks are welcome under
the MIT license. If you find a bug, whoever or whatever wrote it, please
report it and we'll fix it together.
