# Most useful functions & events — SP and MP

Scope tags: Client = SP + MP client, Server = dedicated/host server,
MP = multiplayer only. Cost: hot = per-tick, budget carefully.
(244 events declared in B42 stubs; this is the working set, not all.)

## Lifecycle (both)
- `OnGameBoot` (Any) — startup; client has NOT run lua/server yet.
- `OnGameStart` (Client) — entered world; init UI/state here.
- `OnNewGame` (Client) — fresh save setup.
- `OnCreatePlayer` (Client) — local player loaded (index, IsoPlayer).
- `OnServerStarted` (Server/MP) — server ready; init ModData.
- `OnSave` / `OnServerStartSaving` — persistence hooks.

## Per-tick (hot — the performance budget)
- `OnTick` (Client) — every tick; throttle with tick counters.
- `OnTickEvenPaused` — even paused; UI/animation only.
- `OnPlayerUpdate` (Client) — per local player per tick.
- `OnZombieUpdate` — per zombie per tick; the classic hotspot.
- `OnClimateTick`, `OnObjectAdded`/`OnObjectRemoved` (world changes).

## Input & UI (Client/SP)
- `OnKeyPressed` / `OnKeyRelease`, `OnMouseDown/Up/Move`, `OnPostUIDraw`.
- `OnFillWorldObjectContextMenu`, `OnFillInventoryObjectContextMenu` —
  where most mod UI actually lives.
- `OnUseItem`, `OnEquipPrimary/Secondary`, `OnPlayerDeath`.

## Multiplayer & networking
- `sendClientCommand(module, command, args)` → server
  `Events.OnClientCommand(module, command, player, args)`.
- `sendServerCommand(module, command, args)` → client
  `Events.OnServerCommand(module, command, args)`.
- `OnConnected`, `OnDisconnect`, `OnConnectFailed` (MP Client).
- `OnPlayerFullyConnected` (Server) — sync state to the joiner.
- Guards: `isClient()`, `isServer()`, `isMultiplayer()`; realm folders
  shared/client/server decide what even loads where.
- ModData sync: `ModData.getOrCreate`, `ModData.transmit` (server→all),
  `ModData.request` (client asks). Server is authority; never trust
  client-sent state without validation in OnClientCommand.

## ZombieBuddy surface (the workstation's native nodes)
- `@Patch(className, methodName)` + OnEnter/OnExit, This/Argument/
  AllArguments/Return/Thrown bindings, skipOn, readOnly.
- `@Exposer.LuaClass`, `@LuaMethod(name, global=true)`, `Exposer.exposeClass`.
- `ZombieBuddy.Events.getAll/getByName/getByFile` — event introspection.
- `ZombieBuddy.Watches.Add/Remove/Clear` — live method call logging.
- `ZombieBuddy.getPolicy()`, `getJavaModStatus(modId)` — trust/status.
- Debug: `zbinspect`, `zbmethods`, `zbgrep`, `zbmap`, `zbset`.
- Packaging: `require=\ZombieBuddy`, `javaJarFile`, `javaPkgName`,
  `ZBVersionMin/Max` (+numbered candidates), `javaPreload`+signing,
  client/server jar segmentation.

## Rules of thumb encoded as node diagnostics
Hot event + heavy body = warning. Client node touching server-only
event = error. Duplicate Lua global / patch target = error.
Unvalidated OnClientCommand handler = warning.
