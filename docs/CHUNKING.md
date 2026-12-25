# Chunking theory — down to a science

## Definition
A **chunk** is the output of one node, content-addressed:
`chunkId = SHA256(rulePackVersion ‖ nodeType ‖ canonicalParams ‖ sorted(upstreamChunkIds) ‖ pluginManifestHash?)`

Canonical params = JSON with sorted keys, no whitespace variance. Two
graphs that mean the same thing hash the same. That one property buys
everything below.

## Theorems we rely on (and test)
1. **Determinism**: same graph + rule pack ⇒ byte-identical outputs.
   No timestamps, no HashMap iteration order, no absolute paths in
   generated code. (Self-test: compile twice, diff trees.)
2. **Incremental correctness**: if a node's chunkId is unchanged, its
   output is unchanged — because everything it depends on is inside the
   hash. Editing a node invalidates exactly its downstream cone, never
   the whole graph. (Self-test: edit 1 of N nodes, count recompiles.)
3. **Cache integrity**: a cached chunk stores a checksum of its files;
   on load the checksum is verified. Poisoned/corrupt cache ⇒ recompute
   + diagnostic, never silent wrong output. (Fail-test included.)
4. **Parallel safety**: nodes in the same topological level are
   independent by construction; they run on threads with no shared
   mutable state. Plugins are processes, so they parallelise and crash
   in isolation, with timeouts.
5. **Self-sufficiency**: the core has zero external crates and the graph
   format is plain JSON. The cache is a directory of JSON files you can
   inspect, delete, or ship. Nothing phones home; nothing needs a
   registry. A chunk cache from another machine is valid if hashes match.

## Why this is the Unreal trick
Unreal's speed isn't magic; it's derived-data caching + parallel cooking
+ never redoing work whose inputs didn't change. Same here: the graph is
the level, chunks are cooked assets, the cache is DerivedDataCache,
"bouncing" a mod is cooking. Cold compile pays full price once; warm
edits are proportional to the size of the change, not the size of the mod.

## Chunk granularity
One node = one chunk is the default. Too fine (per-file) drowns in
hashing/IO; too coarse (whole graph) kills incrementality. Node is the
unit the author already thinks in, and its output (a Java class, a Lua
file) is the unit javac/the game consumes. Macro/subgraph nodes will
chunk as one unit with their internal graph hashed recursively.

## Failure modes designed for
Cycle in graph (reject at validate), duplicate Lua global, patch-target
collision, invalid mod id / package, plugin crash/hang/garbage output,
cache poisoning, missing javac (export sources + clear diagnostic),
graph JSON corruption (parse error with position, no partial export).

## Chunking as modularity (the other half of the theory)
A chunk is also a *unit of authorship*: a node type, a plugin, a macro,
a rule pack. The engine is itself chunked — core scheduler, codegen
chunks, plugin chunks, GUI chunk — each replaceable behind a JSON
contract, each content-addressed, each independently testable. Modding
the engine = adding/replacing chunks, never forking the whole. That is
why plugins run as processes with a manifest hash in the chunkId: a
plugin is a chunk that happens to execute.
