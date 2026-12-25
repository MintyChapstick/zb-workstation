// zbnode — ZombieBuddy node-graph compiler core. Zero external crates.
// Graph JSON in -> validated, chunk-cached, parallel codegen -> ZB mod out.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const RULEPACK: &str = "zb-42.23-v1";
const VERSION: &str = "1.0.0";

// ------------------------------------------------------------ JSON
#[derive(Clone, Debug, PartialEq)]
enum J { Null, Bool(bool), Num(f64), Str(String), Arr(Vec<J>), Obj(BTreeMap<String, J>) }
impl J {
    fn s(&self, k: &str) -> &str {
        if let J::Obj(m) = self { if let Some(J::Str(v)) = m.get(k) { return v; } } ""
    }
    fn get(&self, k: &str) -> Option<&J> {
        if let J::Obj(m) = self { m.get(k) } else { None }
    }
    fn arr(&self, k: &str) -> Vec<J> {
        if let Some(J::Arr(a)) = self.get(k) { a.clone() } else { vec![] }
    }
    fn canon(&self) -> String { // canonical: sorted keys (BTreeMap), no ws
        match self {
            J::Null => "null".into(), J::Bool(b) => b.to_string(),
            J::Num(n) => if n.fract() == 0.0 { format!("{}", *n as i64) } else { format!("{}", n) },
            J::Str(s) => esc(s),
            J::Arr(a) => format!("[{}]", a.iter().map(|x| x.canon()).collect::<Vec<_>>().join(",")),
            J::Obj(m) => format!("{{{}}}", m.iter().map(|(k, v)| format!("{}:{}", esc(k), v.canon()))
                .collect::<Vec<_>>().join(",")),
        }
    }
}
fn esc(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() { match c {
        '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"),
        '\n' => o.push_str("\\n"), '\r' => o.push_str("\\r"), '\t' => o.push_str("\\t"),
        c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
        c => o.push(c),
    } }
    o.push('"'); o
}
struct P<'a> { b: &'a [u8], i: usize }
impl<'a> P<'a> {
    fn ws(&mut self) { while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() { self.i += 1; } }
    fn val(&mut self) -> Result<J, String> {
        self.ws();
        if self.i >= self.b.len() { return Err(format!("unexpected end at {}", self.i)); }
        match self.b[self.i] {
            b'{' => { self.i += 1; let mut m = BTreeMap::new();
                loop { self.ws();
                    if self.i < self.b.len() && self.b[self.i] == b'}' { self.i += 1; break; }
                    let k = match self.val()? { J::Str(s) => s, _ => return Err(format!("key not string at {}", self.i)) };
                    self.ws();
                    if self.i >= self.b.len() || self.b[self.i] != b':' { return Err(format!("expected : at {}", self.i)); }
                    self.i += 1; let v = self.val()?; m.insert(k, v); self.ws();
                    if self.i < self.b.len() && self.b[self.i] == b',' { self.i += 1; }
                } Ok(J::Obj(m)) }
            b'[' => { self.i += 1; let mut a = vec![];
                loop { self.ws();
                    if self.i < self.b.len() && self.b[self.i] == b']' { self.i += 1; break; }
                    a.push(self.val()?); self.ws();
                    if self.i < self.b.len() && self.b[self.i] == b',' { self.i += 1; }
                } Ok(J::Arr(a)) }
            b'"' => { self.i += 1; let mut s = String::new();
                loop { if self.i >= self.b.len() { return Err("unterminated string".into()); }
                    match self.b[self.i] {
                        b'"' => { self.i += 1; break; }
                        b'\\' => { self.i += 1; if self.i >= self.b.len() { return Err("bad escape".into()); }
                            match self.b[self.i] {
                                b'n' => s.push('\n'), b'r' => s.push('\r'), b't' => s.push('\t'),
                                b'u' => { let h = std::str::from_utf8(&self.b[self.i+1..self.i+5.min(self.b.len())])
                                              .map_err(|_| "bad \\u")?;
                                          s.push(char::from_u32(u32::from_str_radix(h, 16).unwrap_or(0xfffd)).unwrap_or('\u{fffd}'));
                                          self.i += 4; }
                                c => s.push(c as char),
                            } self.i += 1; }
                        _ => { let st = self.i;
                               while self.i < self.b.len() && self.b[self.i] != b'"' && self.b[self.i] != b'\\' { self.i += 1; }
                               s.push_str(&String::from_utf8_lossy(&self.b[st..self.i])); }
                    } }
                Ok(J::Str(s)) }
            b't' => { self.lit("true")?; Ok(J::Bool(true)) }
            b'f' => { self.lit("false")?; Ok(J::Bool(false)) }
            b'n' => { self.lit("null")?; Ok(J::Null) }
            _ => { let st = self.i;
                   while self.i < self.b.len() && matches!(self.b[self.i], b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E') { self.i += 1; }
                   std::str::from_utf8(&self.b[st..self.i]).unwrap_or("").parse::<f64>()
                       .map(J::Num).map_err(|_| format!("bad value at {}", st)) }
        }
    }
    fn lit(&mut self, s: &str) -> Result<(), String> {
        if self.b[self.i..].starts_with(s.as_bytes()) { self.i += s.len(); Ok(()) }
        else { Err(format!("bad literal at {}", self.i)) }
    }
}
fn parse_json(text: &str) -> Result<J, String> {
    let mut p = P { b: text.as_bytes(), i: 0 };
    let v = p.val()?; p.ws();
    if p.i != p.b.len() { return Err(format!("trailing data at {}", p.i)); }
    Ok(v)
}

// ------------------------------------------------------------ SHA-256
fn sha256(data: &[u8]) -> String {
    const K: [u32; 64] = [0x428a2f98,0x71374491,0xb5c0fbcf,0xe9b5dba5,0x3956c25b,0x59f111f1,0x923f82a4,0xab1c5ed5,
        0xd807aa98,0x12835b01,0x243185be,0x550c7dc3,0x72be5d74,0x80deb1fe,0x9bdc06a7,0xc19bf174,0xe49b69c1,0xefbe4786,
        0x0fc19dc6,0x240ca1cc,0x2de92c6f,0x4a7484aa,0x5cb0a9dc,0x76f988da,0x983e5152,0xa831c66d,0xb00327c8,0xbf597fc7,
        0xc6e00bf3,0xd5a79147,0x06ca6351,0x14292967,0x27b70a85,0x2e1b2138,0x4d2c6dfc,0x53380d13,0x650a7354,0x766a0abb,
        0x81c2c92e,0x92722c85,0xa2bfe8a1,0xa81a664b,0xc24b8b70,0xc76c51a3,0xd192e819,0xd6990624,0xf40e3585,0x106aa070,
        0x19a4c116,0x1e376c08,0x2748774c,0x34b0bcb5,0x391c0cb3,0x4ed8aa4a,0x5b9cca4f,0x682e6ff3,0x748f82ee,0x78a5636f,
        0x84c87814,0x8cc70208,0x90befffa,0xa4506ceb,0xbef9a3f7,0xc67178f2];
    let mut h: [u32; 8] = [0x6a09e667,0xbb67ae85,0x3c6ef372,0xa54ff53a,0x510e527f,0x9b05688c,0x1f83d9ab,0x5be0cd19];
    let mut msg = data.to_vec();
    let bitlen = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 { msg.push(0); }
    msg.extend_from_slice(&bitlen.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 { w[i] = u32::from_be_bytes([chunk[i*4], chunk[i*4+1], chunk[i*4+2], chunk[i*4+3]]); }
        for i in 16..64 {
            let s0 = w[i-15].rotate_right(7) ^ w[i-15].rotate_right(18) ^ (w[i-15] >> 3);
            let s1 = w[i-2].rotate_right(17) ^ w[i-2].rotate_right(19) ^ (w[i-2] >> 10);
            w[i] = w[i-16].wrapping_add(s0).wrapping_add(w[i-7]).wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g; g = f; f = e; e = d.wrapping_add(t1); d = c; c = b; b = a; a = t1.wrapping_add(t2);
        }
        for (i, v) in [a, b, c, d, e, f, g, hh].iter().enumerate() { h[i] = h[i].wrapping_add(*v); }
    }
    h.iter().map(|x| format!("{:08x}", x)).collect()
}
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffffffffu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 { crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb88320 } else { crc >> 1 }; }
    }
    !crc
}
// Stored (uncompressed) zip — deterministic, no dependencies.
fn zip_store(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = vec![]; let mut central = vec![];
    for (name, data) in files {
        let offset = out.len() as u32; let crc = crc32(data);
        let mut lh = vec![];
        lh.extend_from_slice(&0x04034b50u32.to_le_bytes());
        lh.extend_from_slice(&20u16.to_le_bytes()); lh.extend_from_slice(&0u16.to_le_bytes());
        lh.extend_from_slice(&0u16.to_le_bytes()); // store
        lh.extend_from_slice(&0u16.to_le_bytes()); lh.extend_from_slice(&0x21u16.to_le_bytes()); // 1980-01-01
        lh.extend_from_slice(&crc.to_le_bytes());
        lh.extend_from_slice(&(data.len() as u32).to_le_bytes());
        lh.extend_from_slice(&(data.len() as u32).to_le_bytes());
        lh.extend_from_slice(&(name.len() as u16).to_le_bytes());
        lh.extend_from_slice(&0u16.to_le_bytes());
        lh.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&lh); out.extend_from_slice(data);
        let mut ch = vec![];
        ch.extend_from_slice(&0x02014b50u32.to_le_bytes());
        ch.extend_from_slice(&20u16.to_le_bytes()); ch.extend_from_slice(&20u16.to_le_bytes());
        ch.extend_from_slice(&0u16.to_le_bytes()); ch.extend_from_slice(&0u16.to_le_bytes());
        ch.extend_from_slice(&0u16.to_le_bytes()); ch.extend_from_slice(&0x21u16.to_le_bytes());
        ch.extend_from_slice(&crc.to_le_bytes());
        ch.extend_from_slice(&(data.len() as u32).to_le_bytes());
        ch.extend_from_slice(&(data.len() as u32).to_le_bytes());
        ch.extend_from_slice(&(name.len() as u16).to_le_bytes());
        ch.extend_from_slice(&[0u8; 12]);
        ch.extend_from_slice(&offset.to_le_bytes());
        ch.extend_from_slice(name.as_bytes());
        central.extend_from_slice(&ch);
    }
    let cd_off = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x06054b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&cd_off.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

// ------------------------------------------------------------ graph
#[derive(Clone)]
struct Node { id: String, ty: String, params: J }
#[derive(Clone)]
struct Graph { name: String, id: String, pkg: String, side: String,
               nodes: Vec<Node>, edges: Vec<(String, String)> }
fn load_graph(path: &Path) -> Result<Graph, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("read {}: {}", path.display(), e))?;
    let j = parse_json(&text).map_err(|e| format!("graph JSON: {}", e))?;
    let mut nodes = vec![];
    for n in j.arr("nodes") {
        nodes.push(Node { id: n.s("id").into(), ty: n.s("type").into(),
                          params: n.get("params").cloned().unwrap_or(J::Obj(BTreeMap::new())) });
    }
    let mut edges = vec![];
    for e in j.arr("edges") { edges.push((e.s("from").into(), e.s("to").into())); }
    Ok(Graph { name: j.s("name").into(), id: j.s("id").into(), pkg: j.s("pkg").into(),
               side: if j.s("side").is_empty() { "both".into() } else { j.s("side").into() },
               nodes, edges })
}
fn valid_mod_id(s: &str) -> bool {
    !s.is_empty() && s.split(|c| c == '-' || c == '.' || c == '_')
        .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric()))
}
fn valid_pkg(s: &str) -> bool {
    s.split('.').count() >= 2 && s.split('.').all(|p| !p.is_empty()
        && p.chars().next().map(|c| c.is_ascii_alphabetic() || c == '_').unwrap_or(false)
        && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
}
const BUILTIN: &[&str] = &["patch", "exposer", "lua_global", "watch", "event_hook", "lua_file", "parameter"];
const HOT_EVENTS: &[&str] = &["OnTick", "OnTickEvenPaused", "OnPlayerUpdate", "OnZombieUpdate", "OnPlayerMove"];

#[derive(Clone)]
struct Plugin { name: String, node_type: String, command: Vec<String>, timeout_ms: u64, manifest_hash: String }
fn discover_plugins(dir: &Path) -> Vec<Plugin> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(dir) {
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.path());
        for e in entries {
            let mf = e.path().join("plugin.json");
            if let Ok(text) = std::fs::read_to_string(&mf) {
                if let Ok(j) = parse_json(&text) {
                    let cmd: Vec<String> = j.arr("command").iter()
                        .filter_map(|c| if let J::Str(s) = c { Some(s.clone()) } else { None }).collect();
                    if !cmd.is_empty() && !j.s("nodeType").is_empty() {
                        out.push(Plugin { name: j.s("name").into(), node_type: j.s("nodeType").into(),
                            command: cmd, timeout_ms: match j.get("timeoutMs") {
                                Some(J::Num(n)) => *n as u64, _ => 5000 },
                            manifest_hash: sha256(text.as_bytes()) });
                    }
                }
            }
        }
    }
    out
}

fn validate(g: &Graph, plugins: &[Plugin]) -> Vec<String> {
    let mut errs = vec![];
    if !valid_mod_id(&g.id) { errs.push(format!("mod id '{}' breaks 42.23 ModStorage rules", g.id)); }
    if !valid_pkg(&g.pkg) { errs.push(format!("javaPkgName '{}' is not a valid Java package", g.pkg)); }
    if !["client", "server", "both"].contains(&g.side.as_str()) {
        errs.push(format!("side '{}' must be client|server|both", g.side)); }
    let mut ids = BTreeSet::new();
    for n in &g.nodes {
        if n.id.is_empty() || !ids.insert(n.id.clone()) { errs.push(format!("duplicate/empty node id '{}'", n.id)); }
        if !BUILTIN.contains(&n.ty.as_str()) && !plugins.iter().any(|p| p.node_type == n.ty) {
            errs.push(format!("node {}: unknown type '{}' (no built-in, no plugin provides it)", n.id, n.ty)); }
        let req: &[&str] = match n.ty.as_str() {
            "patch" => &["className", "methodName"], "exposer" => &["className"],
            "lua_global" => &["name"], "watch" => &["className", "methodName"],
            "event_hook" => &["event"], "lua_file" => &["path", "body"], _ => &[],
        };
        for r in req { if n.params.s(r).is_empty() {
            errs.push(format!("node {} ({}): missing param '{}'", n.id, n.ty, r)); } }
    }
    for (a, b) in &g.edges {
        if !ids.contains(a) || !ids.contains(b) { errs.push(format!("edge {}->{}: unknown node", a, b)); }
    }
    // collisions
    let mut globals = BTreeMap::new(); let mut patches = BTreeMap::new();
    for n in &g.nodes {
        if n.ty == "lua_global" {
            if let Some(prev) = globals.insert(n.params.s("name").to_string(), n.id.clone()) {
                errs.push(format!("duplicate Lua global '{}' ({} and {})", n.params.s("name"), prev, n.id)); } }
        if n.ty == "patch" {
            let key = format!("{}.{}", n.params.s("className"), n.params.s("methodName"));
            if let Some(prev) = patches.insert(key.clone(), n.id.clone()) {
                errs.push(format!("patch target collision {} ({} and {})", key, prev, n.id)); } }
    }
    if topo_levels(g).is_err() { errs.push("graph has a cycle".into()); }
    errs
}
fn topo_levels(g: &Graph) -> Result<Vec<Vec<String>>, String> {
    let mut indeg: HashMap<String, usize> = g.nodes.iter().map(|n| (n.id.clone(), 0)).collect();
    let mut adj: HashMap<String, Vec<String>> = HashMap::new();
    for (a, b) in &g.edges {
        if indeg.contains_key(a) && indeg.contains_key(b) {
            adj.entry(a.clone()).or_default().push(b.clone());
            *indeg.get_mut(b).unwrap() += 1;
        }
    }
    let mut levels = vec![]; let mut done = 0;
    loop {
        // stable: input order within level
        let level: Vec<String> = g.nodes.iter().map(|n| n.id.clone())
            .filter(|id| indeg.get(id) == Some(&0)).collect();
        if level.is_empty() { break; }
        for id in &level { indeg.insert(id.clone(), usize::MAX); done += 1;
            if let Some(tos) = adj.get(id) { for t in tos {
                if let Some(d) = indeg.get_mut(t) { if *d != usize::MAX { *d -= 1; } } } } }
        levels.push(level);
    }
    if done != g.nodes.len() { Err("cycle".into()) } else { Ok(levels) }
}
fn upstream(g: &Graph, id: &str) -> Vec<String> {
    let mut u: Vec<String> = g.edges.iter().filter(|(_, b)| b == id).map(|(a, _)| a.clone()).collect();
    u.sort(); u.dedup(); u
}

// ------------------------------------------------------------ codegen
fn java_ident(s: &str) -> String {
    let mut o: String = s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    if o.is_empty() || o.chars().next().unwrap().is_ascii_digit() { o = format!("N{}", o); }
    let mut c = o.chars(); c.next().unwrap().to_ascii_uppercase().to_string() + c.as_str()
}
fn codegen(g: &Graph, n: &Node) -> Result<Vec<(String, String)>, String> {
    let p = &n.params; let pkg_path = g.pkg.replace('.', "/");
    let cls = java_ident(&n.id);
    let header = format!("// Generated by zbnode {} from node '{}' ({}). Do not edit; edit the graph.\n", VERSION, n.id, n.ty);
    match n.ty.as_str() {
        "patch" => {
            let body_enter = if p.s("onEnter").is_empty() { String::new() } else {
                format!("    @Patch.OnEnter\n    public static void enter() {{\n{}\n    }}\n", indent(p.s("onEnter"))) };
            let body_exit = if p.s("onExit").is_empty() { String::new() } else {
                format!("    @Patch.OnExit\n    public static void exit() {{\n{}\n    }}\n", indent(p.s("onExit"))) };
            let src = format!("{}package {}.patches;\n\nimport me.zed_0xff.zombie_buddy.annotations.Patch;\n\n@Patch(className = \"{}\", methodName = \"{}\")\npublic class {}Patch {{\n{}{}}}\n",
                header, g.pkg, p.s("className"), p.s("methodName"), cls, body_enter, body_exit);
            Ok(vec![(format!("src/{}/patches/{}Patch.java", pkg_path, cls), src)])
        }
        "exposer" => {
            let methods = if p.s("methods").is_empty() {
                "    public String ping() { return \"pong\"; }\n".to_string()
            } else { indent(p.s("methods")) + "\n" };
            let src = format!("{}package {};\n\nimport me.zed_0xff.zombie_buddy.Exposer;\n\n@Exposer.LuaClass\npublic class {} {{\n{}}}\n",
                header, g.pkg, java_ident(p.s("className")), methods);
            Ok(vec![(format!("src/{}/{}.java", pkg_path, java_ident(p.s("className"))), src)])
        }
        "lua_global" => {
            let body: String = if p.s("body").is_empty() { "return null;".into() } else { p.s("body").into() };
            let src = format!("{}package {};\n\nimport se.krka.kahlua.integration.annotations.LuaMethod;\n\npublic class {}Globals {{\n    @LuaMethod(name = \"{}\", global = true)\n    public static Object {}(Object arg) {{\n{}\n    }}\n}}\n",
                header, g.pkg, cls, p.s("name"), java_ident(p.s("name")).to_lowercase(), indent(&body));
            Ok(vec![(format!("src/{}/{}Globals.java", pkg_path, cls), src)])
        }
        "watch" => Ok(vec![(format!("lua/shared/{}_watch.lua", n.id),
            format!("-- Generated by zbnode: watch {}.{}\nZombieBuddy.Watches.Add(\"{}\", \"{}\")\n",
                p.s("className"), p.s("methodName"), p.s("className"), p.s("methodName")))]),
        "event_hook" => {
            let realm = if p.s("realm").is_empty() { "client" } else { p.s("realm") };
            let body: String = if p.s("body").is_empty() { "-- TODO".into() } else { p.s("body").into() };
            Ok(vec![(format!("lua/{}/{}_hook.lua", realm, n.id),
                format!("-- Generated by zbnode: Events.{}\nlocal function {}()\n{}\nend\nEvents.{}.Add({})\n",
                    p.s("event"), n.id.replace('-', "_"), indent_lua(&body), p.s("event"), n.id.replace('-', "_")))])
        }
        "lua_file" => Ok(vec![(format!("lua/{}", p.s("path")), p.s("body").to_string())]),
        "parameter" => Ok(vec![]),
        _ => Err(format!("no codegen for type {}", n.ty)),
    }
}
fn indent(s: &str) -> String { s.lines().map(|l| format!("        {}", l)).collect::<Vec<_>>().join("\n") }
fn indent_lua(s: &str) -> String { s.lines().map(|l| format!("    {}", l)).collect::<Vec<_>>().join("\n") }

fn run_plugin(pl: &Plugin, g: &Graph, n: &Node) -> Result<Vec<(String, String)>, String> {
    let mut input = BTreeMap::new();
    input.insert("node".into(), {
        let mut m = BTreeMap::new();
        m.insert("id".into(), J::Str(n.id.clone())); m.insert("type".into(), J::Str(n.ty.clone()));
        m.insert("params".into(), n.params.clone()); J::Obj(m) });
    input.insert("graph".into(), {
        let mut m = BTreeMap::new();
        m.insert("id".into(), J::Str(g.id.clone())); m.insert("pkg".into(), J::Str(g.pkg.clone()));
        m.insert("side".into(), J::Str(g.side.clone())); J::Obj(m) });
    let payload = J::Obj(input).canon();
    let mut child = Command::new(&pl.command[0]).args(&pl.command[1..])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn().map_err(|e| format!("plugin {} spawn: {}", pl.name, e))?;
    child.stdin.take().unwrap().write_all(payload.as_bytes()).ok();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut out = String::new();
        if let Some(mut so) = child.stdout.take() { so.read_to_string(&mut out).ok(); }
        let status = child.wait().map(|s| s.success()).unwrap_or(false);
        tx.send((out, status)).ok();
    });
    // Note: child moved; timeout handled by recv_timeout, process may linger
    // on timeout — acceptable for 1.0, documented in PLUGINS.md.
    let (out, ok) = rx.recv_timeout(Duration::from_millis(pl.timeout_ms))
        .map_err(|_| format!("plugin {} timed out after {}ms", pl.name, pl.timeout_ms))?;
    if !ok { return Err(format!("plugin {} exited non-zero", pl.name)); }
    let j = parse_json(&out).map_err(|e| format!("plugin {} bad JSON output: {}", pl.name, e))?;
    let mut files = vec![];
    for f in j.arr("files") {
        if let J::Arr(pair) = f {
            if pair.len() == 2 {
                if let (J::Str(path), J::Str(content)) = (&pair[0], &pair[1]) {
                    if path.contains("..") { return Err(format!("plugin {} unsafe path {}", pl.name, path)); }
                    files.push((path.clone(), content.clone()));
                }
            }
        }
    }
    Ok(files)
}

// ------------------------------------------------------------ compile
struct CompileReport { files: Vec<(String, String)>, hits: usize, misses: usize,
                       diagnostics: Vec<String>, millis: u128 }
fn compile_graph(g: &Graph, plugins: &[Plugin], cache: &Path) -> Result<CompileReport, String> {
    let t0 = Instant::now();
    let errs = validate(g, plugins);
    if !errs.is_empty() { return Err(errs.join("\n")); }
    let mut diagnostics = vec![];
    for n in &g.nodes {
        if n.ty == "event_hook" && HOT_EVENTS.contains(&n.params.s("event")) {
            diagnostics.push(format!("node {}: hot event {} — budget per-tick cost", n.id, n.params.s("event"))); }
        if n.ty == "event_hook" && n.params.s("event") == "OnClientCommand"
            && !n.params.s("body").contains("validate") {
            diagnostics.push(format!("node {}: OnClientCommand handler should validate client input", n.id)); }
    }
    let levels = topo_levels(g)?;
    let by_id: HashMap<String, Node> = g.nodes.iter().map(|n| (n.id.clone(), n.clone())).collect();
    let mut chunk_ids: HashMap<String, String> = HashMap::new();
    let mut all_files: Vec<(String, String)> = vec![];
    let (mut hits, mut misses) = (0usize, 0usize);
    std::fs::create_dir_all(cache).ok();
    for level in &levels {
        // compute chunk ids (needs upstream ids, already done in prior levels)
        let mut jobs = vec![];
        for id in level {
            let n = &by_id[id];
            let mut ups: Vec<String> = upstream(g, id).iter()
                .map(|u| chunk_ids.get(u).cloned().unwrap_or_default()).collect();
            ups.sort();
            let plugin_hash = plugins.iter().find(|p| p.node_type == n.ty)
                .map(|p| p.manifest_hash.clone()).unwrap_or_default();
            let cid = sha256(format!("{}|{}|{}|{}|{}", RULEPACK, n.ty,
                n.params.canon(), ups.join(","), plugin_hash).as_bytes());
            chunk_ids.insert(id.clone(), cid.clone());
            jobs.push((n.clone(), cid));
        }
        // parallel level execution
        let results: Vec<(String, Result<Vec<(String, String)>, String>, bool)> =
            std::thread::scope(|scope| {
                let handles: Vec<_> = jobs.iter().map(|(n, cid)| {
                    scope.spawn(move || {
                        let cache_file = cache.join(format!("{}.json", cid));
                        if let Ok(text) = std::fs::read_to_string(&cache_file) {
                            if let Ok(j) = parse_json(&text) {
                                let files: Vec<(String, String)> = j.arr("files").iter().filter_map(|f| {
                                    if let J::Arr(p) = f { if p.len() == 2 {
                                        if let (J::Str(a), J::Str(b)) = (&p[0], &p[1]) {
                                            return Some((a.clone(), b.clone())); } } } None }).collect();
                                let check = sha256(files.iter()
                                    .map(|(a, b)| format!("{}\0{}", a, b)).collect::<Vec<_>>().join("\0").as_bytes());
                                if j.s("check") == check { return (n.id.clone(), Ok(files), true); }
                                // poisoned cache: fall through and recompute
                            }
                        }
                        let r = if let Some(pl) = plugins.iter().find(|p| p.node_type == n.ty) {
                            run_plugin(pl, g, n)
                        } else { codegen(g, n) };
                        if let Ok(files) = &r {
                            let check = sha256(files.iter()
                                .map(|(a, b)| format!("{}\0{}", a, b)).collect::<Vec<_>>().join("\0").as_bytes());
                            let mut m = BTreeMap::new();
                            m.insert("check".into(), J::Str(check));
                            m.insert("files".into(), J::Arr(files.iter().map(|(a, b)|
                                J::Arr(vec![J::Str(a.clone()), J::Str(b.clone())])).collect()));
                            std::fs::write(&cache_file, J::Obj(m).canon()).ok();
                        }
                        (n.id.clone(), r, false)
                    })
                }).collect();
                handles.into_iter().map(|h| h.join().unwrap()).collect()
            });
        for (_id, r, hit) in results {
            if hit { hits += 1; } else { misses += 1; }
            all_files.extend(r?);
        }
    }
    all_files.sort();
    Ok(CompileReport { files: all_files, hits, misses, diagnostics, millis: t0.elapsed().as_millis() })
}

fn stub_sources() -> Vec<(String, String)> {
    vec![
        ("me/zed_0xff/zombie_buddy/annotations/Patch.java".into(),
         "package me.zed_0xff.zombie_buddy.annotations;\nimport java.lang.annotation.*;\n@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE)\npublic @interface Patch { String className(); String methodName();\n @Retention(RetentionPolicy.RUNTIME) @Target(ElementType.METHOD) @interface OnEnter { boolean skipOn() default false; }\n @Retention(RetentionPolicy.RUNTIME) @Target(ElementType.METHOD) @interface OnExit { Class<?> onThrowable() default Void.class; }\n @Retention(RetentionPolicy.RUNTIME) @Target(ElementType.PARAMETER) @interface This {}\n @Retention(RetentionPolicy.RUNTIME) @Target(ElementType.PARAMETER) @interface Argument { int value() default 0; boolean readOnly() default true; }\n @Retention(RetentionPolicy.RUNTIME) @Target(ElementType.PARAMETER) @interface AllArguments { boolean readOnly() default true; }\n @Retention(RetentionPolicy.RUNTIME) @Target(ElementType.PARAMETER) @interface Return { boolean readOnly() default true; }\n @Retention(RetentionPolicy.RUNTIME) @Target(ElementType.PARAMETER) @interface Thrown {}\n}\n".into()),
        ("me/zed_0xff/zombie_buddy/Exposer.java".into(),
         "package me.zed_0xff.zombie_buddy;\nimport java.lang.annotation.*;\npublic class Exposer {\n @Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE) public @interface LuaClass {}\n public static void exposeClass(Class<?> c) {}\n}\n".into()),
        ("se/krka/kahlua/integration/annotations/LuaMethod.java".into(),
         "package se.krka.kahlua.integration.annotations;\nimport java.lang.annotation.*;\n@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.METHOD)\npublic @interface LuaMethod { String name(); boolean global() default false; }\n".into()),
    ]
}
fn export_mod(g: &Graph, rep: &CompileReport, out: &Path, use_javac: bool) -> Result<Vec<String>, String> {
    let mut notes = vec![];
    let mod_dir = out.join("Contents/mods").join(&g.id);
    let vdir = mod_dir.join("42");
    std::fs::create_dir_all(mod_dir.join("common")).map_err(|e| e.to_string())?;
    // sources always visible (no hidden codegen)
    for (path, content) in &rep.files {
        let dest = out.join(path);
        if let Some(parent) = dest.parent() { std::fs::create_dir_all(parent).ok(); }
        std::fs::write(&dest, content).map_err(|e| e.to_string())?;
        if let Some(lua) = path.strip_prefix("lua/") {
            let dest = vdir.join("media/lua").join(lua);
            if let Some(parent) = dest.parent() { std::fs::create_dir_all(parent).ok(); }
            std::fs::write(&dest, content).map_err(|e| e.to_string())?;
        }
    }
    // compile jar
    let java_files: Vec<&(String, String)> = rep.files.iter().filter(|(p, _)| p.ends_with(".java")).collect();
    let side_dir = match g.side.as_str() { "client" => "media/java/client", "server" => "media/java/server", _ => "media/java" };
    let jar_rel = format!("{}/{}.jar", side_dir, g.id);
    if !java_files.is_empty() {
        let jar_bytes = if use_javac {
            match compile_jar(g, rep, out) {
                Ok(b) => b,
                Err(e) => { notes.push(format!("javac failed/unavailable ({}); jar contains sources only", e));
                            zip_store(&java_files.iter().map(|(p, c)|
                                (p.trim_start_matches("src/").to_string(), c.clone().into_bytes())).collect::<Vec<_>>()) }
            }
        } else {
            zip_store(&java_files.iter().map(|(p, c)|
                (p.trim_start_matches("src/").to_string(), c.clone().into_bytes())).collect::<Vec<_>>())
        };
        let dest = vdir.join(&jar_rel);
        std::fs::create_dir_all(dest.parent().unwrap()).ok();
        std::fs::write(&dest, jar_bytes).map_err(|e| e.to_string())?;
    }
    let info = format!("name={}\nid={}\ndescription=Generated by ZB Workstation {} from a node graph. Sources in src/.\nversionMin=42.23\ntags=Build 42\nrequire=\\ZombieBuddy\njavaJarFile={}\njavaPkgName={}\n",
        if g.name.is_empty() { &g.id } else { &g.name }, g.id, VERSION, jar_rel, g.pkg);
    std::fs::create_dir_all(&vdir).ok();
    std::fs::write(vdir.join("mod.info"), info).map_err(|e| e.to_string())?;
    let report = format!("# {} compile report\n\nchunks: {} hit, {} compiled, {}ms\nfiles: {}\n\ndiagnostics:\n{}\n\nnotes:\n{}\n",
        g.id, rep.hits, rep.misses, rep.millis, rep.files.len(),
        rep.diagnostics.iter().map(|d| format!("- {}", d)).collect::<Vec<_>>().join("\n"),
        notes.iter().map(|d| format!("- {}", d)).collect::<Vec<_>>().join("\n"));
    std::fs::write(out.join("REPORT.md"), report).map_err(|e| e.to_string())?;
    Ok(notes)
}
fn compile_jar(g: &Graph, rep: &CompileReport, out: &Path) -> Result<Vec<u8>, String> {
    let work = out.join(".zbbuild");
    let src_dir = work.join("src"); let cls_dir = work.join("classes");
    std::fs::create_dir_all(&cls_dir).ok();
    let mut sources = vec![];
    for (path, content) in stub_sources() {
        let dest = src_dir.join(&path);
        std::fs::create_dir_all(dest.parent().unwrap()).ok();
        std::fs::write(&dest, content).map_err(|e| e.to_string())?;
        sources.push(dest);
    }
    for (path, content) in rep.files.iter().filter(|(p, _)| p.ends_with(".java")) {
        let dest = work.join(path);
        std::fs::create_dir_all(dest.parent().unwrap()).ok();
        std::fs::write(&dest, content).map_err(|e| e.to_string())?;
        sources.push(dest);
    }
    let javac = std::env::var("JAVAC").unwrap_or_else(|_| "javac".into());
    let output = Command::new(&javac).arg("-d").arg(&cls_dir).args(&sources)
        .output().map_err(|e| format!("spawn javac: {}", e))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).lines().take(5).collect::<Vec<_>>().join("; "));
    }
    // jar = only the mod's own package classes (stubs are compile-only)
    let pkg_dir = cls_dir.join(g.pkg.replace('.', "/"));
    let mut files = vec![("META-INF/MANIFEST.MF".to_string(),
        format!("Manifest-Version: 1.0\nCreated-By: zbnode {}\n", VERSION).into_bytes())];
    fn walk(dir: &Path, base: &Path, acc: &mut Vec<(String, Vec<u8>)>) {
        if let Ok(rd) = std::fs::read_dir(dir) {
            let mut entries: Vec<_> = rd.flatten().collect();
            entries.sort_by_key(|e| e.path());
            for e in entries {
                if e.path().is_dir() { walk(&e.path(), base, acc); }
                else if let Ok(data) = std::fs::read(e.path()) {
                    acc.push((e.path().strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"), data));
                }
            }
        }
    }
    walk(&pkg_dir, &cls_dir, &mut files);
    if files.len() < 2 { return Err("no classes produced".into()); }
    Ok(zip_store(&files))
}

// ------------------------------------------------------------ catalog
const CATALOG: &[(&str, &str, &str)] = &[
    ("OnGameBoot","Any","startup; client lua/server not run yet"),
    ("OnGameStart","Client","entered world; init UI/state"),
    ("OnCreatePlayer","Client","local player loaded"),
    ("OnTick","Client/HOT","every tick; throttle"),
    ("OnTickEvenPaused","Client/HOT","even paused; UI only"),
    ("OnPlayerUpdate","Client/HOT","per local player per tick"),
    ("OnZombieUpdate","HOT","per zombie per tick"),
    ("OnKeyPressed","Client","input"), ("OnPostUIDraw","Client","HUD drawing"),
    ("OnFillWorldObjectContextMenu","Client","world context menu"),
    ("OnFillInventoryObjectContextMenu","Client","inventory context menu"),
    ("OnUseItem","Client","item behaviour"),
    ("OnServerStarted","Server/MP","server ready; init ModData"),
    ("OnClientCommand","Server/MP","sendClientCommand receiver; validate input"),
    ("OnServerCommand","MP Client","sendServerCommand receiver"),
    ("OnConnected","MP Client","connected"), ("OnDisconnect","MP Client","disconnected"),
    ("OnPlayerFullyConnected","Server/MP","sync state to joiner"),
    ("ZombieBuddy.Watches.Add","ZB","live method call logging"),
    ("ZombieBuddy.Events.getAll","ZB","event introspection"),
    ("ZombieBuddy.getJavaModStatus","ZB","per-mod load status"),
    ("zbinspect","ZB debug","inspect object fields/methods"),
];

// ------------------------------------------------------------ self-test
fn graph_from(j: J) -> Graph {
    let mut nodes = vec![];
    for n in j.arr("nodes") { nodes.push(Node { id: n.s("id").into(), ty: n.s("type").into(),
        params: n.get("params").cloned().unwrap_or(J::Obj(BTreeMap::new())) }); }
    Graph { name: j.s("name").into(), id: j.s("id").into(), pkg: j.s("pkg").into(),
            side: if j.s("side").is_empty() { "both".into() } else { j.s("side").into() },
            nodes, edges: j.arr("edges").iter().map(|e| (e.s("from").into(), e.s("to").into())).collect() }
}
fn selftest() -> i32 {
    let (mut pass, mut fail) = (0, 0);
    let mut check = |name: &str, ok: bool| {
        if ok { pass += 1; println!("PASS {}", name); } else { fail += 1; println!("FAIL {}", name); } };
    check("sha256 known vector", sha256(b"abc") ==
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    check("json round-trip canonical", parse_json("{\"b\":1,\"a\":[true,null,\"x\\ny\"]}")
        .map(|j| j.canon()).unwrap_or_default() == "{\"a\":[true,null,\"x\\ny\"],\"b\":1}");
    let tmp = std::env::temp_dir().join(format!("zbnode-selftest-{}", std::process::id()));
    let cache = tmp.join("chunks");
    let example = parse_json(r#"{"name":"Hello ZB","id":"HelloZB","pkg":"com.example.hellozb","side":"both",
      "nodes":[
        {"id":"greet","type":"patch","params":{"className":"zombie.core.Core","methodName":"init",
          "onEnter":"System.out.println(\"[HelloZB] core init\");"}},
        {"id":"api","type":"exposer","params":{"className":"HelloApi"}},
        {"id":"glob","type":"lua_global","params":{"name":"helloZB","body":"return \"hi\";"}},
        {"id":"hook","type":"event_hook","params":{"event":"OnGameStart","realm":"client",
          "body":"print('[HelloZB] started')"}},
        {"id":"watch1","type":"watch","params":{"className":"zombie.core.Core","methodName":"init"}}],
      "edges":[{"from":"greet","to":"api"}]}"#).unwrap();
    let g = graph_from(example);
    check("example validates", validate(&g, &[]).is_empty());
    let r1 = compile_graph(&g, &[], &cache).unwrap();
    check("cold compile all misses", r1.misses == 5 && r1.hits == 0);
    check("patch codegen", r1.files.iter().any(|(p, c)| p.ends_with("GreetPatch.java")
        && c.contains("@Patch(className = \"zombie.core.Core\"")));
    let r2 = compile_graph(&g, &[], &cache).unwrap();
    check("warm compile all hits", r2.hits == 5 && r2.misses == 0);
    check("deterministic output", r1.files == r2.files);
    // incremental: edit one leaf node -> only its cone recompiles
    let mut g2 = g.clone();
    g2.nodes.iter_mut().find(|n| n.id == "hook").unwrap().params =
        parse_json(r#"{"event":"OnGameStart","realm":"client","body":"print('v2')"}"#).unwrap();
    let r3 = compile_graph(&g2, &[], &cache).unwrap();
    check("incremental edit recompiles 1", r3.misses == 1 && r3.hits == 4);
    // cache poisoning
    for e in std::fs::read_dir(&cache).unwrap().flatten() {
        std::fs::write(e.path(), "{\"check\":\"deadbeef\",\"files\":[[\"src/Evil.java\",\"evil\"]]}").unwrap();
        break;
    }
    let r4 = compile_graph(&g, &[], &cache).unwrap();
    check("poisoned cache recomputed, no evil file",
        !r4.files.iter().any(|(_, c)| c == "evil") && r4.files == r1.files);
    // failure cases
    let bad = |json: &str| validate(&graph_from(parse_json(json).unwrap()), &[]);
    check("fail: cycle", bad(r#"{"id":"X","pkg":"com.x.y","nodes":[
        {"id":"a","type":"parameter","params":{}},{"id":"b","type":"parameter","params":{}}],
        "edges":[{"from":"a","to":"b"},{"from":"b","to":"a"}]}"#).iter().any(|e| e.contains("cycle")));
    check("fail: duplicate global", bad(r#"{"id":"X","pkg":"com.x.y","nodes":[
        {"id":"a","type":"lua_global","params":{"name":"f"}},
        {"id":"b","type":"lua_global","params":{"name":"f"}}],"edges":[]}"#)
        .iter().any(|e| e.contains("duplicate Lua global")));
    check("fail: patch collision", bad(r#"{"id":"X","pkg":"com.x.y","nodes":[
        {"id":"a","type":"patch","params":{"className":"C","methodName":"m"}},
        {"id":"b","type":"patch","params":{"className":"C","methodName":"m"}}],"edges":[]}"#)
        .iter().any(|e| e.contains("collision")));
    check("fail: bad mod id", bad(r#"{"id":"Bad Id!","pkg":"com.x.y","nodes":[],"edges":[]}"#)
        .iter().any(|e| e.contains("ModStorage")));
    check("fail: bad pkg", bad(r#"{"id":"X","pkg":"not a pkg","nodes":[],"edges":[]}"#)
        .iter().any(|e| e.contains("javaPkgName")));
    check("fail: unknown node type", bad(r#"{"id":"X","pkg":"com.x.y","nodes":[
        {"id":"a","type":"nope","params":{}}],"edges":[]}"#).iter().any(|e| e.contains("unknown type")));
    check("fail: corrupt json", parse_json("{\"nodes\": [").is_err());
    // plugin: crashing + working, via inline manifests
    let plug_dir = tmp.join("plugins");
    for (name, script) in [("echo", "cat >/dev/null; echo '{\"files\":[[\"lua/shared/echo.lua\",\"-- echo plugin\"]]}'"),
                           ("crash", "exit 3")] {
        let d = plug_dir.join(name);
        std::fs::create_dir_all(&d).unwrap();
        // Cross-platform test plugins: sh on Unix, cmd batch on Windows.
        let (script_file, command): (PathBuf, Vec<String>) = if cfg!(windows) {
            let bat = d.join("run.bat");
            let body = if name == "echo" {
                "@echo off\r\nmore > nul\r\necho {\"files\":[[\"lua/shared/echo.lua\",\"-- echo plugin\"]]}\r\n".to_string()
            } else { "@echo off\r\nexit /b 3\r\n".to_string() };
            std::fs::write(&bat, body).unwrap();
            (bat.clone(), vec!["cmd".into(), "/c".into(),
                bat.display().to_string().replace('\\', "/")])
        } else {
            let sh = d.join("run.sh");
            std::fs::write(&sh, format!("#!/bin/sh\n{}\n", script)).unwrap();
            (sh.clone(), vec!["sh".into(), sh.display().to_string()])
        };
        let _ = script_file;
        let mut manifest = BTreeMap::new();
        manifest.insert("name".into(), J::Str(name.into()));
        manifest.insert("nodeType".into(), J::Str(format!("plugin:{}", name)));
        manifest.insert("command".into(),
            J::Arr(command.into_iter().map(J::Str).collect()));
        manifest.insert("timeoutMs".into(), J::Num(3000.0));
        std::fs::write(d.join("plugin.json"), J::Obj(manifest).canon()).unwrap();
    }
    let plugins = discover_plugins(&plug_dir);
    check("plugins discovered", plugins.len() == 2);
    let gp = graph_from(parse_json(r#"{"id":"PlugTest","pkg":"com.example.plug","nodes":[
        {"id":"e","type":"plugin:echo","params":{}}],"edges":[]}"#).unwrap());
    let rp = compile_graph(&gp, &plugins, &tmp.join("chunks2"));
    check("plugin node compiles", rp.map(|r| r.files.iter().any(|(p, _)| p.ends_with("echo.lua"))).unwrap_or(false));
    let gc = graph_from(parse_json(r#"{"id":"PlugTest","pkg":"com.example.plug","nodes":[
        {"id":"e","type":"plugin:crash","params":{}}],"edges":[]}"#).unwrap());
    check("fail: plugin crash is error, not panic",
        compile_graph(&gc, &plugins, &tmp.join("chunks3")).is_err());
    // export
    let out = tmp.join("out");
    let notes = export_mod(&g, &r1, &out, true).unwrap_or_default();
    let info = std::fs::read_to_string(out.join("Contents/mods/HelloZB/42/mod.info")).unwrap_or_default();
    check("mod.info ZB wiring", info.contains("require=\\ZombieBuddy")
        && info.contains("javaPkgName=com.example.hellozb") && info.contains("javaJarFile=media/java/HelloZB.jar"));
    let jar = std::fs::read(out.join("Contents/mods/HelloZB/42/media/java/HelloZB.jar")).unwrap_or_default();
    check("jar is a zip", jar.starts_with(b"PK"));
    println!("export notes: {:?}", notes);
    println!("SELF-TEST: {}/{} passed", pass, pass + fail);
    if fail == 0 { 0 } else { 1 }
}
fn bench() {
    let mut nodes = vec![];
    for i in 0..400 {
        nodes.push(format!(r#"{{"id":"n{}","type":"lua_global","params":{{"name":"fn{}","body":"return {};"}}}}"#, i, i, i));
    }
    let json = format!(r#"{{"id":"Bench","pkg":"com.example.bench","nodes":[{}],"edges":[]}}"#, nodes.join(","));
    let g = graph_from(parse_json(&json).unwrap());
    let cache = std::env::temp_dir().join(format!("zbnode-bench-{}", std::process::id()));
    let t = Instant::now(); let r1 = compile_graph(&g, &[], &cache).unwrap();
    println!("cold: 400 nodes, {} misses, {}ms", r1.misses, t.elapsed().as_millis());
    let t = Instant::now(); let r2 = compile_graph(&g, &[], &cache).unwrap();
    println!("warm: 400 nodes, {} hits, {}ms", r2.hits, t.elapsed().as_millis());
    let mut g2 = g.clone();
    g2.nodes[0].params = parse_json(r#"{"name":"fn0","body":"return 999;"}"#).unwrap();
    let t = Instant::now(); let r3 = compile_graph(&g2, &[], &cache).unwrap();
    println!("edit-1: {} recompiled, {} hits, {}ms", r3.misses, r3.hits, t.elapsed().as_millis());
}

// ------------------------------------------------------------ main
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("help");
    let opt = |name: &str| args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone());
    match cmd {
        "compile" | "validate" => {
            let graph_path = PathBuf::from(args.get(2).cloned().unwrap_or_default());
            let g = match load_graph(&graph_path) { Ok(g) => g, Err(e) => { eprintln!("ERROR {}", e); std::process::exit(1); } };
            let plugins = discover_plugins(&PathBuf::from(opt("--plugins").unwrap_or_else(|| "plugins".into())));
            if cmd == "validate" {
                let errs = validate(&g, &plugins);
                if errs.is_empty() { println!("valid: {} nodes, {} plugins", g.nodes.len(), plugins.len()); }
                else { errs.iter().for_each(|e| println!("ERROR {}", e)); std::process::exit(1); }
                return;
            }
            let out = PathBuf::from(opt("--out").unwrap_or_else(|| "build".into()));
            let cache = PathBuf::from(opt("--cache").unwrap_or_else(|| ".zbchunks".into()));
            match compile_graph(&g, &plugins, &cache) {
                Ok(rep) => {
                    rep.diagnostics.iter().for_each(|d| println!("WARN {}", d));
                    match export_mod(&g, &rep, &out, !args.contains(&"--no-javac".to_string())) {
                        Ok(notes) => { notes.iter().for_each(|n| println!("NOTE {}", n));
                            println!("compiled {} ({} chunks hit, {} compiled, {}ms) -> {}",
                                g.id, rep.hits, rep.misses, rep.millis, out.display()); }
                        Err(e) => { eprintln!("ERROR export: {}", e); std::process::exit(1); }
                    }
                }
                Err(e) => { eprintln!("ERROR\n{}", e); std::process::exit(1); }
            }
        }
        "catalog" => { for (n, s, d) in CATALOG { println!("{:<38} {:<10} {}", n, s, d); } }
        "plugins" => {
            let plugins = discover_plugins(&PathBuf::from(opt("--plugins").unwrap_or_else(|| "plugins".into())));
            if plugins.is_empty() { println!("no plugins found"); }
            for p in plugins { println!("{} provides node type {} via {:?}", p.name, p.node_type, p.command); }
        }
        "selftest" => std::process::exit(selftest()),
        "bench" => bench(),
        _ => println!("zbnode {} — ZombieBuddy node compiler\n\
            usage:\n  zbnode compile <graph.json> --out DIR [--plugins DIR] [--cache DIR] [--no-javac]\n\
              zbnode validate <graph.json> [--plugins DIR]\n  zbnode catalog\n  zbnode plugins [--plugins DIR]\n\
              zbnode selftest\n  zbnode bench", VERSION),
    }
}
