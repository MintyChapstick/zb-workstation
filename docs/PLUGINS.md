# Plugins — the engine is moddable

A plugin adds a node type at runtime. No recompiling the engine, no
linking against internals: a plugin is a folder with a manifest and a
program in any language.

```
plugins/my-thing/
  plugin.json
  run.sh            (or run.py, my-thing.exe, ...)
```

```json
{"name": "my-thing", "nodeType": "plugin:my-thing",
 "command": ["sh", "plugins/my-thing/run.sh"], "timeoutMs": 5000}
```

## Protocol
The engine runs your command, writes one JSON object to stdin:

```json
{"node": {"id": "n1", "type": "plugin:my-thing", "params": {...}},
 "graph": {"id": "MyMod", "pkg": "com.me.mymod", "side": "both"}}
```

You write one JSON object to stdout and exit 0:

```json
{"files": [["lua/shared/my_thing.lua", "-- generated\nprint('hi')\n"],
           ["src/com/me/mymod/MyThing.java", "package com.me.mymod;\n..."]]}
```

Paths are relative to the export root (`src/...` for Java sources that
join the jar compile, `lua/<realm>/...` for Lua). Paths containing `..`
are rejected. Non-zero exit, garbage JSON, or exceeding `timeoutMs` is a
compile error naming your plugin — never a crash of the engine.

## Async by construction
Plugins run as processes inside the parallel scheduler: independent
plugin nodes execute concurrently, a hung plugin times out alone, a
crashing plugin cannot take the engine down. Your output is chunked and
cached exactly like a built-in node's, keyed by your manifest hash — edit
your plugin and only its downstream cone recompiles.

## Trust
Plugins execute arbitrary code on the author's machine, same as
ZombieBuddy jars in game. Only install plugins you trust; the engine
shows plugin-provided node types distinctly (`plugin:` prefix) and the
generated sources are always visible before export.

## Worked example
`plugins/example-echo/` is a complete, minimal plugin (shell script).
Copy it, rename, change the emitted files. That's the whole API.
