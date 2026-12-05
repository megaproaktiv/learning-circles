//! A small MCP server built into the app: `learning-circles --mcp` speaks
//! JSON-RPC 2.0 over stdin/stdout (one message per line), so an AI model can
//! manage card sets, cards, learning and mind maps. Every call reads the
//! database fresh and saves it again; the open window picks the change up.

use crate::model::{self, now, Card, CardSet, Choice, Kind, Library, MindMap, Pair, Stage, Store};
use serde_json::{json, Value};
use std::io::{BufRead, Write};

pub fn serve() {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(r) = reply_to(line) {
            let _ = writeln!(out, "{r}");
            let _ = out.flush();
        }
    }
}

/// The answer to one JSON-RPC message (or batch); None for notifications.
fn reply_to(text: &str) -> Option<Value> {
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Array(batch)) => {
            let r: Vec<Value> = batch.iter().filter_map(handle).collect();
            if r.is_empty() {
                None
            } else {
                Some(Value::Array(r))
            }
        }
        Ok(msg) => handle(&msg),
        Err(e) => Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("Parse error: {e}")}})),
    }
}

// ------------------------------------------------------------ in the open window

/// The port the window listens on when AI assistants may connect.
pub const HTTP_PORT: u16 = 47821;

pub fn http_url() -> String {
    format!("http://127.0.0.1:{HTTP_PORT}/mcp")
}

/// The MCP server inside the open window (switched on in the settings): the
/// same tools over HTTP, on this computer only (127.0.0.1). It stops when
/// this value is dropped.
pub struct HttpServer {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    #[allow(dead_code)]
    pub port: u16,
}

impl Drop for HttpServer {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

impl HttpServer {
    pub fn start() -> Result<HttpServer, String> {
        Self::start_on(HTTP_PORT)
    }

    /// Listen on this port (0: any free port, for tests).
    pub fn start_on(port: u16) -> Result<HttpServer, String> {
        use std::sync::atomic::Ordering;
        let listener = std::net::TcpListener::bind(("127.0.0.1", port))
            .map_err(|e| format!("Port {port} is busy or blocked, maybe another Learning Circles window has it switched on ({e})"))?;
        let port = listener.local_addr().map(|a| a.port()).unwrap_or(port);
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = stop.clone();
        std::thread::spawn(move || {
            while !flag.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        std::thread::spawn(move || {
                            let _ = serve_http(stream);
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(40));
                    }
                    Err(_) => std::thread::sleep(std::time::Duration::from_millis(200)),
                }
            }
        });
        Ok(HttpServer { stop, port })
    }
}

/// Only pages and programs on this computer may talk to the window.
fn local_origin(origin: &str) -> bool {
    let o = origin.trim().to_ascii_lowercase();
    o == "null"
        || ["http://localhost", "https://localhost", "http://127.0.0.1", "https://127.0.0.1", "http://[::1]", "https://[::1]"]
            .iter()
            .any(|p| o == *p || o.starts_with(&format!("{p}:")))
}

fn serve_http(mut stream: std::net::TcpStream) -> std::io::Result<()> {
    use std::io::Read;
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(std::time::Duration::from_secs(10)))?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    // Read the head.
    let head_end = loop {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if buf.len() > 64 * 1024 {
            return respond(&mut stream, 431, "text/plain", "Request header too large");
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.split("\r\n");
    let first = lines.next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("").to_string();
    let mut length = 0usize;
    let mut origin = None;
    let mut host = String::new();
    for l in lines {
        if let Some((k, v)) = l.split_once(':') {
            match k.trim().to_ascii_lowercase().as_str() {
                "content-length" => length = v.trim().parse().unwrap_or(0),
                "origin" => origin = Some(v.trim().to_string()),
                "host" => host = v.trim().to_ascii_lowercase(),
                _ => {}
            }
        }
    }
    // Refuse web pages from elsewhere (and look-alike host names).
    if origin.as_deref().is_some_and(|o| !local_origin(o)) {
        return respond(&mut stream, 403, "text/plain", "Only programs on this computer may connect");
    }
    let host_name = host.rsplit_once(':').map(|(h, _)| h.to_string()).unwrap_or(host.clone());
    if !host.is_empty() && !["127.0.0.1", "localhost", "[::1]"].contains(&host_name.as_str()) {
        return respond(&mut stream, 403, "text/plain", "Only programs on this computer may connect");
    }
    let path = target.split('?').next().unwrap_or("");
    if path != "/mcp" && path != "/" {
        return respond(&mut stream, 404, "text/plain", "Not found: use /mcp");
    }
    match method.as_str() {
        "POST" => {
            if length > 8 * 1024 * 1024 {
                return respond(&mut stream, 413, "text/plain", "Too large");
            }
            let mut body = buf[head_end..].to_vec();
            while body.len() < length {
                let n = stream.read(&mut chunk)?;
                if n == 0 {
                    break;
                }
                body.extend_from_slice(&chunk[..n]);
            }
            body.truncate(length);
            let text = String::from_utf8_lossy(&body).to_string();
            match reply_to(&text) {
                Some(r) => respond(&mut stream, 200, "application/json", &r.to_string()),
                None => respond(&mut stream, 202, "application/json", ""),
            }
        }
        "GET" | "DELETE" => respond(&mut stream, 405, "text/plain", "Use POST"),
        _ => respond(&mut stream, 405, "text/plain", "Use POST"),
    }
}

fn respond(stream: &mut std::net::TcpStream, code: u16, kind: &str, body: &str) -> std::io::Result<()> {
    let reason = match code {
        200 => "OK",
        202 => "Accepted",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        _ => "Error",
    };
    let allow = if code == 405 { "Allow: POST\r\n" } else { "" };
    let msg = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n{allow}Connection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(msg.as_bytes())?;
    stream.flush()
}

fn handle(msg: &Value) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or(json!({}));
    let id = id?; // notifications get no answer
    let result: Result<Value, (i64, String)> = match method {
        "initialize" => {
            let version = params.get("protocolVersion").and_then(Value::as_str).unwrap_or("2025-06-18");
            Ok(json!({
                "protocolVersion": version,
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": "learning-circles", "version": env!("CARGO_PKG_VERSION")},
                "instructions": "Learning Circles: flash cards learned with a 5-step repeat schedule (10 min, 1 day, 1 week, 1 month, 6 months). Cards live in card sets; each set has a mind map whose core node is the set's name, and each card can have its own small mind map. Cards are addressed by their number, sets by name or index (default: the open set)."
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": tools()})),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("").to_string();
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            Ok(match call(&name, &args) {
                Ok(v) => json!({"content": [{"type": "text", "text": serde_json::to_string_pretty(&v).unwrap_or_default()}], "isError": false}),
                Err(e) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
            })
        }
        "resources/list" => Ok(json!({"resources": []})),
        "prompts/list" => Ok(json!({"prompts": []})),
        _ => Err((-32601, format!("Unknown method: {method}"))),
    };
    Some(match result {
        Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
        Err((code, m)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": m}}),
    })
}

// ---------------------------------------------------------------------- tool list

fn tool(name: &str, description: &str, props: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {"type": "object", "properties": props, "required": required}
    })
}

fn tools() -> Vec<Value> {
    let set = json!({"type": ["string", "integer"], "description": "Card set name or index (default: the open set)."});
    let card = json!({"type": "integer", "description": "Card number (as shown on the card)."});
    let map_of = json!({"type": "integer", "description": "Use this card's own mind map instead of the set's map."});
    let stage = json!({"type": "string", "enum": ["new", "learn_now", "10min", "1day", "1week", "1month", "6months", "learned"]});
    let choices = json!({"type": "array", "items": {"type": "object", "properties": {"text": {"type": "string"}, "correct": {"type": "boolean"}}, "required": ["text"]}, "description": "Multiple choice answers (any number may be correct)."});
    let pairs = json!({"type": "array", "items": {"type": "object", "properties": {"left": {"type": "string"}, "right": {"type": "string"}}, "required": ["left", "right"]}, "description": "Pairs to match (left item belongs to right item)."});
    vec![
        tool("list_sets", "List the card sets and which one is open.", json!({}), &[]),
        tool("create_set", "Create a new, empty card set.", json!({"name": {"type": "string"}, "open": {"type": "boolean", "description": "Also open it (default false)."}}), &["name"]),
        tool("rename_set", "Rename a card set (its mind map core follows).", json!({"set": set, "name": {"type": "string"}}), &["name"]),
        tool("delete_set", "Delete a card set with all its cards (the last set can't be deleted).", json!({"set": set}), &["set"]),
        tool("open_set", "Open a card set in the app.", json!({"set": set}), &["set"]),
        tool("learning_time", "Read or change the learning time in minutes (1 to 60; the standard is 60).", json!({"set": set, "minutes": {"type": "integer", "minimum": 1, "maximum": 60}}), &[]),
        tool("next_day", "Move a set one day on, as if a day had passed (like the Next day button): answers of the running session move into their circles, cards waiting a day become due, cards waiting a week have one day less to go.", json!({"set": set}), &[]),
        tool("practice_exams", "The results of the practice exam runs of a set (newest first): when, how many right out of how many, and each card marked right or not.", json!({"set": set}), &[]),
        tool("list_cards", "List the cards of a set with their circle (stage) and when they are due.", json!({"set": set, "stage": stage}), &[]),
        tool("list_due", "Cards due to be learned or repeated now.", json!({"set": set}), &[]),
        tool("get_card", "Everything about one card, with its learning history.", json!({"set": set, "card": card}), &["card"]),
        tool("create_card", "Create a card (a learning task). kind: basic (question and answer), choice (multiple choice) or match (pairs).", json!({"set": set, "title": {"type": "string", "description": "Headline"}, "question": {"type": "string", "description": "Front side"}, "answer": {"type": "string", "description": "Back side (basic cards)"}, "kind": {"type": "string", "enum": ["basic", "choice", "match"]}, "choices": choices, "pairs": pairs, "stage": stage}), &["title"]),
        tool("update_card", "Change a card's text, choices, pairs or size (1, 2 or 4 times the normal card).", json!({"set": set, "card": card, "title": {"type": "string"}, "question": {"type": "string"}, "answer": {"type": "string"}, "choices": choices, "pairs": pairs, "size": {"type": "integer", "enum": [1, 2, 4]}}), &["card"]),
        tool("delete_card", "Delete a card.", json!({"set": set, "card": card}), &["card"]),
        tool("move_card", "Move a card to a circle: new (stack), learn_now (centre), 10min, 1day, 1week, 1month, 6months or learned.", json!({"set": set, "card": card, "stage": stage}), &["card", "stage"]),
        tool("answer_card", "Record an answer: right moves the card one circle out, wrong brings it back to learn now.", json!({"set": set, "card": card, "right": {"type": "boolean"}, "note": {"type": "string"}}), &["card", "right"]),
        tool("get_mindmap", "The set's mind map (or a card's): nodes with titles, parent, branch names, attached cards, and free connections.", json!({"set": set, "map_of_card": map_of}), &[]),
        tool("add_mindmap_node", "Add a headline under a parent node (default: the core). branch names the connection from the parent.", json!({"set": set, "map_of_card": map_of, "parent": {"type": "integer"}, "title": {"type": "string"}, "branch": {"type": "string"}}), &["title"]),
        tool("update_mindmap_node", "Rename a node, rename its branch, or move it (x, y relative to the core).", json!({"set": set, "map_of_card": map_of, "node": {"type": "integer"}, "title": {"type": "string"}, "branch": {"type": "string"}, "x": {"type": "number"}, "y": {"type": "number"}}), &["node"]),
        tool("delete_mindmap_node", "Delete a node and everything under it.", json!({"set": set, "map_of_card": map_of, "node": {"type": "integer"}}), &["node"]),
        tool("connect_mindmap_nodes", "Draw a free connection with a title between two nodes.", json!({"set": set, "map_of_card": map_of, "from": {"type": "integer"}, "to": {"type": "integer"}, "label": {"type": "string"}}), &["from", "to"]),
        tool("disconnect_mindmap_nodes", "Remove a free connection between two nodes.", json!({"set": set, "map_of_card": map_of, "from": {"type": "integer"}, "to": {"type": "integer"}}), &["from", "to"]),
        tool("attach_card_to_node", "Attach a card to a mind map node. Practice exam nodes only take multiple-choice cards.", json!({"set": set, "map_of_card": map_of, "node": {"type": "integer"}, "card": card}), &["node", "card"]),
        tool("set_node_practice_exam", "Make a node a practice exam node (only multiple-choice cards can be attached, and learning its cards is a practice exam) or a normal one, and set its learning timer in minutes (0 = no timer).", json!({"set": set, "map_of_card": map_of, "node": {"type": "integer"}, "practice_exam": {"type": "boolean"}, "timer_minutes": {"type": "integer", "minimum": 0, "maximum": 180}}), &["node"]),
        tool("detach_card_from_node", "Remove a card from a mind map node.", json!({"set": set, "map_of_card": map_of, "node": {"type": "integer"}, "card": card}), &["node", "card"]),
        tool("create_card_mindmap", "Give a card its own small mind map (its core is the card's headline).", json!({"set": set, "card": card}), &["card"]),
        tool("delete_card_mindmap", "Remove a card's own mind map.", json!({"set": set, "card": card}), &["card"]),
    ]
}

// ---------------------------------------------------------------------- helpers

fn s<'a>(a: &'a Value, k: &str) -> Option<&'a str> {
    a.get(k).and_then(Value::as_str)
}

fn n(a: &Value, k: &str) -> Option<u32> {
    a.get(k).and_then(Value::as_u64).map(|x| x as u32)
}

fn need(a: &Value, k: &str) -> Result<u32, String> {
    n(a, k).ok_or_else(|| format!("Missing number \"{k}\""))
}

pub fn stage_key(st: Stage) -> &'static str {
    match st {
        Stage::New => "new",
        Stage::Learning => "learn_now",
        Stage::Min10 => "10min",
        Stage::Day => "1day",
        Stage::Week => "1week",
        Stage::Month => "1month",
        Stage::HalfYear => "6months",
        Stage::Learned => "learned",
    }
}

fn parse_stage(t: &str) -> Result<Stage, String> {
    let k = t.trim().to_lowercase().replace([' ', '-'], "");
    Ok(match k.as_str() {
        "new" | "stack" => Stage::New,
        "learnnow" | "learn_now" | "learning" | "centre" | "center" => Stage::Learning,
        "10min" | "min10" => Stage::Min10,
        "1day" | "day" => Stage::Day,
        "1week" | "week" => Stage::Week,
        "1month" | "month" => Stage::Month,
        "6months" | "halfyear" => Stage::HalfYear,
        "learned" | "done" => Stage::Learned,
        _ => return Err(format!("Unknown stage \"{t}\"")),
    })
}

fn load() -> Library {
    let mut lib = model::load_library().unwrap_or_else(Library::fresh);
    lib.fix();
    lib
}

fn save(lib: &Library) -> Result<(), String> {
    model::save_library(lib).map_err(|e| format!("Could not save: {e}"))
}

fn set_index(lib: &Library, a: &Value) -> Result<usize, String> {
    match a.get("set") {
        None | Some(Value::Null) => Ok(lib.current),
        Some(Value::Number(x)) => {
            let i = x.as_u64().unwrap_or(u64::MAX) as usize;
            if i < lib.sets.len() {
                Ok(i)
            } else {
                Err(format!("There is no set number {i}"))
            }
        }
        Some(Value::String(name)) => lib
            .sets
            .iter()
            .position(|st| st.name == *name)
            .or_else(|| lib.sets.iter().position(|st| st.name.eq_ignore_ascii_case(name.trim())))
            .ok_or_else(|| format!("There is no set called \"{name}\"")),
        _ => Err("\"set\" must be a name or an index".into()),
    }
}

fn card_id(store: &Store, number: u32) -> Result<u32, String> {
    store.by_number(number).map(|c| c.id).ok_or_else(|| format!("There is no card #{number}"))
}

fn summary(c: &Card, t: f64) -> Value {
    let due = if c.stage.is_waiting() { model::until(c.due - t) } else { String::new() };
    json!({
        "card": c.number,
        "title": c.title,
        "kind": kind_key(c.kind),
        "stage": stage_key(c.stage),
        "due": due,
        "is_due": c.is_due(t),
        "has_mindmap": c.mindmap.is_some(),
        "answered_this_session": c.pending.as_ref().map(|p| if p.right { "right" } else { "wrong" }),
    })
}

fn kind_key(k: Kind) -> &'static str {
    match k {
        Kind::Basic => "basic",
        Kind::Choice => "choice",
        Kind::Match => "match",
    }
}

fn full(c: &Card, t: f64) -> Value {
    let mut v = summary(c, t);
    v["question"] = json!(c.front);
    v["answer"] = json!(c.back);
    v["choices"] = json!(c.choices.iter().map(|x| json!({"text": x.text, "correct": x.correct})).collect::<Vec<_>>());
    v["pairs"] = json!(c.pairs.iter().map(|x| json!({"left": x.left, "right": x.right})).collect::<Vec<_>>());
    v["right_answers"] = json!(c.right);
    v["wrong_answers"] = json!(c.wrong);
    v["has_picture"] = json!(c.image.is_some());
    v["size"] = json!(c.size);
    let hist: Vec<Value> = c
        .history
        .iter()
        .rev()
        .take(30)
        .map(|e| json!({"at": e.at, "what": format!("{:?}", e.kind), "from": stage_key(e.from), "to": stage_key(e.to), "detail": e.detail, "seconds_to_answer": e.secs}))
        .collect();
    v["history_newest_first"] = json!(hist);
    v
}

fn read_choices(a: &Value) -> Option<Vec<Choice>> {
    a.get("choices").and_then(Value::as_array).map(|l| {
        l.iter()
            .filter_map(|x| {
                let text = x.get("text").and_then(Value::as_str)?.to_string();
                Some(Choice { text, correct: x.get("correct").and_then(Value::as_bool).unwrap_or(false) })
            })
            .collect()
    })
}

fn read_pairs(a: &Value) -> Option<Vec<Pair>> {
    a.get("pairs").and_then(Value::as_array).map(|l| {
        l.iter()
            .filter_map(|x| Some(Pair { left: x.get("left")?.as_str()?.to_string(), right: x.get("right")?.as_str()?.to_string() }))
            .collect()
    })
}

fn check_card(c: &Card) -> Result<(), String> {
    match c.kind {
        Kind::Basic => Ok(()),
        Kind::Choice => {
            if c.choices.len() < 2 {
                Err("A choice card needs at least two choices".into())
            } else if !c.choices.iter().any(|x| x.correct) {
                Err("Mark at least one choice as correct".into())
            } else {
                Ok(())
            }
        }
        Kind::Match => {
            if c.pairs.len() < 2 {
                Err("A match card needs at least two pairs".into())
            } else {
                Ok(())
            }
        }
    }
}

/// The map a call works on: the set's, or a card's own (`map_of_card`).
fn with_map<R>(lib: &mut Library, a: &Value, create: bool, f: impl FnOnce(&mut MindMap, &Store) -> Result<R, String>) -> Result<R, String> {
    let i = set_index(lib, a)?;
    let set_name = lib.sets[i].name.clone();
    let store = &mut lib.sets[i].store;
    match n(a, "map_of_card") {
        None => {
            store.mindmap.ensure_core(&set_name);
            let mut m = std::mem::take(&mut store.mindmap);
            let r = f(&mut m, store);
            store.mindmap = m;
            r
        }
        Some(num) => {
            let id = card_id(store, num)?;
            let title = store.get(id).map(|c| c.title.clone()).unwrap_or_default();
            let existing = store.get_mut(id).and_then(|c| c.mindmap.take());
            let mut m = match existing {
                Some(m) => m,
                None if create => MindMap::with_core(&title),
                None => return Err(format!("Card #{num} has no mind map yet (use create_card_mindmap)")),
            };
            m.ensure_core(&title);
            let r = f(&mut m, store);
            if let Some(c) = store.get_mut(id) {
                c.mindmap = Some(m);
            }
            r
        }
    }
}

fn map_json(m: &MindMap, store: &Store, core_title: &str) -> Value {
    let nodes: Vec<Value> = m
        .nodes
        .iter()
        .map(|nd| {
            let cards: Vec<Value> = nd
                .cards
                .iter()
                .filter_map(|id| store.get(*id))
                .map(|c| json!({"card": c.number, "title": c.title}))
                .collect();
            json!({
                "node": nd.id,
                "title": if nd.parent.is_none() { core_title.to_string() } else { nd.title.clone() },
                "parent": nd.parent,
                "branch": nd.branch,
                "depth": m.depth(nd.id),
                "x": nd.x, "y": nd.y,
                "cards": cards,
                "practice_exam": nd.exam,
                "timer_minutes": nd.minutes,
            })
        })
        .collect();
    let links: Vec<Value> = m.links.iter().map(|l| json!({"from": l.from, "to": l.to, "label": l.label})).collect();
    json!({"nodes": nodes, "connections": links})
}

fn node_exists(m: &MindMap, id: u32) -> Result<(), String> {
    if m.node(id).is_some() {
        Ok(())
    } else {
        Err(format!("There is no node {id} in this mind map"))
    }
}

// ---------------------------------------------------------------------- the tools

fn call(name: &str, a: &Value) -> Result<Value, String> {
    // Read, change and write the database in one go, never while the window writes it.
    let _lock = model::lock_library();
    let mut lib = load();
    let t = now();
    let r = match name {
        "list_sets" => {
            let l: Vec<Value> = lib
                .sets
                .iter()
                .enumerate()
                .map(|(i, st)| json!({"index": i, "name": st.name, "cards": st.store.cards.len(), "open": i == lib.current}))
                .collect();
            return Ok(json!({"sets": l}));
        }
        "create_set" => {
            let nm = s(a, "name").map(str::trim).filter(|x| !x.is_empty()).ok_or("Give the set a name")?.to_string();
            if lib.sets.iter().any(|st| st.name == nm) {
                return Err(format!("A set called \"{nm}\" exists already"));
            }
            lib.sets.push(CardSet { name: nm.clone(), created: t, store: Store { session_minutes: model::DEFAULT_SESSION, session_v2: true, ..Default::default() } });
            if a.get("open").and_then(Value::as_bool).unwrap_or(false) {
                lib.current = lib.sets.len() - 1;
            }
            json!({"created": nm, "index": lib.sets.len() - 1})
        }
        "rename_set" => {
            let i = set_index(&lib, a)?;
            let nm = s(a, "name").map(str::trim).filter(|x| !x.is_empty()).ok_or("Give the new name")?.to_string();
            lib.sets[i].name = nm.clone();
            json!({"renamed": nm})
        }
        "delete_set" => {
            let i = set_index(&lib, a)?;
            if lib.sets.len() <= 1 {
                return Err("The last card set can't be deleted".into());
            }
            let gone = lib.sets.remove(i);
            if lib.current >= lib.sets.len() || lib.current > i || (lib.current == i && i > 0) {
                lib.current = lib.current.saturating_sub(1);
            }
            lib.fix();
            json!({"deleted": gone.name, "cards_deleted": gone.store.cards.len()})
        }
        "open_set" => {
            let i = set_index(&lib, a)?;
            if i != lib.current {
                lib.sets[lib.current].store.finish_session(t);
            }
            lib.current = i;
            json!({"open": lib.sets[i].name})
        }
        "next_day" => {
            let i = set_index(&lib, a)?;
            let (moved, due) = lib.sets[i].store.next_day(t);
            json!({"answers_moved_on": moved, "due_now": due})
        }
        "practice_exams" => {
            let i = set_index(&lib, a)?;
            let runs: Vec<Value> = lib.sets[i]
                .store
                .exams
                .iter()
                .rev()
                .map(|r| {
                    json!({
                        "at": chrono::DateTime::from_timestamp(r.at as i64, 0).map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default(),
                        "right": r.right(),
                        "out_of": r.items.len(),
                        "cards": r.items.iter().map(|it| json!({"card": it.number, "title": it.title, "right": it.right})).collect::<Vec<_>>()
                    })
                })
                .collect();
            json!({"practice_exam_mode": lib.sets[i].store.exam_mode, "runs": runs})
        }
        "learning_time" => {
            let i = set_index(&lib, a)?;
            if let Some(m) = n(a, "minutes") {
                if !(1..=60).contains(&m) {
                    return Err("The learning time must be between 1 and 60 minutes".into());
                }
                lib.sets[i].store.session_minutes = m;
            } else {
                return Ok(json!({"minutes": lib.sets[i].store.session_minutes}));
            }
            json!({"minutes": lib.sets[i].store.session_minutes})
        }
        "list_cards" | "list_due" => {
            let i = set_index(&lib, a)?;
            let filter = match s(a, "stage") {
                Some(x) => Some(parse_stage(x)?),
                None => None,
            };
            let l: Vec<Value> = lib.sets[i]
                .store
                .cards
                .iter()
                .filter(|c| filter.is_none_or(|f| c.stage == f))
                .filter(|c| name != "list_due" || c.is_due(t) || (c.stage == Stage::Learning && c.pending.is_none()))
                .map(|c| summary(c, t))
                .collect();
            return Ok(json!({"set": lib.sets[i].name, "cards": l}));
        }
        "get_card" => {
            let i = set_index(&lib, a)?;
            let st = &lib.sets[i].store;
            let id = card_id(st, need(a, "card")?)?;
            return Ok(full(st.get(id).unwrap(), t));
        }
        "create_card" => {
            let i = set_index(&lib, a)?;
            let title = s(a, "title").unwrap_or("").trim().to_string();
            let q = s(a, "question").unwrap_or("").to_string();
            if title.is_empty() && q.trim().is_empty() {
                return Err("Give the card a title or a question".into());
            }
            let mut c = Card::new(&title, &q, s(a, "answer").unwrap_or(""));
            c.kind = match s(a, "kind").unwrap_or("basic") {
                "choice" | "multiple_choice" => Kind::Choice,
                "match" | "pairs" => Kind::Match,
                _ => Kind::Basic,
            };
            c.choices = read_choices(a).unwrap_or_default();
            c.pairs = read_pairs(a).unwrap_or_default();
            check_card(&c)?;
            let stage = match s(a, "stage") {
                Some(x) => Some(parse_stage(x)?),
                None => None,
            };
            let st = &mut lib.sets[i].store;
            let id = st.add(c);
            if let Some(sg) = stage.filter(|x| *x != Stage::New) {
                if let Some(c) = st.get_mut(id) {
                    c.move_to(sg, t);
                }
            }
            let c = st.get(id).unwrap();
            json!({"created": summary(c, t)})
        }
        "update_card" => {
            let i = set_index(&lib, a)?;
            let st = &mut lib.sets[i].store;
            let id = card_id(st, need(a, "card")?)?;
            let c = st.get_mut(id).unwrap();
            let mut copy = c.clone();
            if let Some(x) = s(a, "title") {
                copy.title = x.to_string();
            }
            if let Some(x) = s(a, "question") {
                copy.front = x.to_string();
            }
            if let Some(x) = s(a, "answer") {
                copy.back = x.to_string();
            }
            if let Some(x) = read_choices(a) {
                copy.choices = x;
            }
            if let Some(x) = read_pairs(a) {
                copy.pairs = x;
            }
            if let Some(z) = n(a, "size") {
                if ![1, 2, 4].contains(&z) {
                    return Err("The size must be 1, 2 or 4".into());
                }
                copy.size = z as u8;
            }
            check_card(&copy)?;
            *c = copy;
            json!({"updated": summary(c, t)})
        }
        "delete_card" => {
            let i = set_index(&lib, a)?;
            let st = &mut lib.sets[i].store;
            let id = card_id(st, need(a, "card")?)?;
            let c = st.delete(id).unwrap();
            if let Some(img) = &c.image {
                model::remove_picture(img);
            }
            json!({"deleted": c.number})
        }
        "move_card" => {
            let i = set_index(&lib, a)?;
            let sg = parse_stage(s(a, "stage").ok_or("Missing \"stage\"")?)?;
            let st = &mut lib.sets[i].store;
            let id = card_id(st, need(a, "card")?)?;
            let c = st.get_mut(id).unwrap();
            c.pending = None;
            if c.stage != sg {
                c.move_to(sg, t);
            }
            json!({"moved": summary(c, t)})
        }
        "answer_card" => {
            let i = set_index(&lib, a)?;
            let right = a.get("right").and_then(Value::as_bool).ok_or("Missing \"right\" (true or false)")?;
            let st = &mut lib.sets[i].store;
            let id = card_id(st, need(a, "card")?)?;
            let c = st.get_mut(id).unwrap();
            c.pending = None;
            c.answer(right, t, s(a, "note").unwrap_or("answered by the assistant").to_string());
            json!({"answered": summary(c, t)})
        }
        "get_mindmap" => {
            let i = set_index(&lib, a)?;
            let set_name = lib.sets[i].name.clone();
            let core = match n(a, "map_of_card") {
                Some(num) => {
                    let st = &lib.sets[i].store;
                    st.by_number(num).map(|c| c.title.clone()).ok_or(format!("There is no card #{num}"))?
                }
                None => set_name,
            };
            return with_map(&mut lib, a, false, |m, st| Ok(map_json(m, st, &core)));
        }
        "add_mindmap_node" => {
            let title = s(a, "title").map(str::trim).filter(|x| !x.is_empty()).ok_or("Give the node a title")?.to_string();
            let branch = s(a, "branch").unwrap_or("").to_string();
            let parent = n(a, "parent");
            with_map(&mut lib, a, true, |m, _| {
                let p = match parent {
                    Some(p) => {
                        node_exists(m, p)?;
                        p
                    }
                    None => m.core().map(|c| c.id).ok_or("The map has no core")?,
                };
                let id = m.add_child(p, &title, &branch).ok_or("Could not add the node")?;
                Ok(json!({"node": id, "parent": p}))
            })?
        }
        "update_mindmap_node" => {
            let id = need(a, "node")?;
            with_map(&mut lib, a, false, |m, _| {
                node_exists(m, id)?;
                let (dx, dy) = {
                    let nd = m.node(id).unwrap();
                    (a.get("x").and_then(Value::as_f64).map(|x| x as f32 - nd.x), a.get("y").and_then(Value::as_f64).map(|y| y as f32 - nd.y))
                };
                if dx.is_some() || dy.is_some() {
                    for k in m.subtree(id) {
                        if let Some(nd) = m.node_mut(k) {
                            nd.x += dx.unwrap_or(0.0);
                            nd.y += dy.unwrap_or(0.0);
                        }
                    }
                }
                let nd = m.node_mut(id).unwrap();
                if let Some(x) = s(a, "title") {
                    nd.title = x.to_string();
                }
                if let Some(x) = s(a, "branch") {
                    nd.branch = x.to_string();
                }
                Ok(json!({"updated": id}))
            })?
        }
        "delete_mindmap_node" => {
            let id = need(a, "node")?;
            with_map(&mut lib, a, false, |m, _| {
                node_exists(m, id)?;
                let gone = m.subtree(id).len();
                if !m.remove(id) {
                    return Err("The core node can't be deleted".into());
                }
                Ok(json!({"deleted_nodes": gone}))
            })?
        }
        "connect_mindmap_nodes" => {
            let (f, to) = (need(a, "from")?, need(a, "to")?);
            let label = s(a, "label").unwrap_or("").to_string();
            with_map(&mut lib, a, false, |m, _| {
                node_exists(m, f)?;
                node_exists(m, to)?;
                if !m.connect(f, to, &label) {
                    if let Some(l) = m.links.iter_mut().find(|l| (l.from == f && l.to == to) || (l.from == to && l.to == f)) {
                        l.label = label.clone();
                        return Ok(json!({"relabelled": [f, to], "label": label}));
                    }
                    return Err("These nodes can't be connected".into());
                }
                Ok(json!({"connected": [f, to], "label": label}))
            })?
        }
        "disconnect_mindmap_nodes" => {
            let (f, to) = (need(a, "from")?, need(a, "to")?);
            with_map(&mut lib, a, false, |m, _| {
                let before = m.links.len();
                m.links.retain(|l| !((l.from == f && l.to == to) || (l.from == to && l.to == f)));
                if m.links.len() == before {
                    return Err("There is no connection between these nodes".into());
                }
                Ok(json!({"disconnected": [f, to]}))
            })?
        }
        "attach_card_to_node" | "detach_card_from_node" => {
            let node = need(a, "node")?;
            let num = need(a, "card")?;
            let i = set_index(&lib, a)?;
            let cid = card_id(&lib.sets[i].store, num)?;
            let attach = name == "attach_card_to_node";
            with_map(&mut lib, a, false, |m, st| {
                node_exists(m, node)?;
                if attach {
                    let choice = st.get(cid).is_some_and(|c| c.kind == Kind::Choice);
                    if m.node(node).is_some_and(|x| x.exam) && !choice {
                        return Err(format!("Node {node} is a practice exam node: only multiple-choice cards can be attached, and card #{num} is not one"));
                    }
                    m.attach_card(node, cid);
                    Ok(json!({"attached": num, "node": node}))
                } else {
                    m.node_mut(node).unwrap().cards.retain(|c| *c != cid);
                    Ok(json!({"detached": num, "node": node}))
                }
            })?
        }
        "set_node_practice_exam" => {
            let node = need(a, "node")?;
            let exam = a.get("practice_exam").and_then(Value::as_bool);
            let mins = n(a, "timer_minutes");
            with_map(&mut lib, a, false, |m, st| {
                node_exists(m, node)?;
                let nd = m.node_mut(node).unwrap();
                if let Some(e) = exam {
                    nd.exam = e;
                }
                if let Some(x) = mins {
                    nd.minutes = if x == 0 { None } else { Some(x.min(180)) };
                }
                // Turning a node into a practice exam node keeps only its multiple-choice cards.
                let mut removed = Vec::new();
                if nd.exam {
                    nd.cards.retain(|id| {
                        let ok = st.get(*id).is_some_and(|c| c.kind == Kind::Choice);
                        if !ok {
                            if let Some(c) = st.get(*id) {
                                removed.push(c.number);
                            }
                        }
                        ok
                    });
                }
                Ok(json!({"node": node, "practice_exam": nd.exam, "timer_minutes": nd.minutes, "detached_cards_not_multiple_choice": removed}))
            })?
        }
        "create_card_mindmap" => {
            let i = set_index(&lib, a)?;
            let st = &mut lib.sets[i].store;
            let id = card_id(st, need(a, "card")?)?;
            let c = st.get_mut(id).unwrap();
            if c.mindmap.is_none() {
                c.mindmap = Some(MindMap::with_core(&c.title));
            }
            let core = c.mindmap.as_ref().and_then(|m| m.core()).map(|n| n.id);
            json!({"card": c.number, "core_node": core})
        }
        "delete_card_mindmap" => {
            let i = set_index(&lib, a)?;
            let st = &mut lib.sets[i].store;
            let id = card_id(st, need(a, "card")?)?;
            let c = st.get_mut(id).unwrap();
            let had = c.mindmap.take().is_some();
            json!({"card": c.number, "removed": had})
        }
        _ => return Err(format!("Unknown tool \"{name}\"")),
    };
    save(&lib)?;
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn post(port: u16, body: &str, origin: Option<&str>) -> String {
        use std::io::Read;
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let o = origin.map(|o| format!("Origin: {o}\r\n")).unwrap_or_default();
        let req = format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\n{o}Content-Length: {}\r\n\r\n{body}",
            body.len()
        );
        s.write_all(req.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }

    #[test]
    fn http_server_in_the_window() {
        // A free port of its own: never the one a running window may be using.
        let srv = HttpServer::start_on(0).expect("a free port");
        let port = srv.port;
        let r = post(port, r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#, None);
        assert!(r.starts_with("HTTP/1.1 200"), "{r}");
        assert!(r.contains("learning-circles"));
        let r = post(port, r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#, Some("http://localhost:3000"));
        assert!(r.contains("next_day") && r.contains("create_card"));
        let r = post(port, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, None);
        assert!(r.starts_with("HTTP/1.1 202"), "{r}");
        // A web page from elsewhere is refused.
        let r = post(port, r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#, Some("https://evil.example"));
        assert!(r.starts_with("HTTP/1.1 403"), "{r}");
        drop(srv);
        std::thread::sleep(std::time::Duration::from_millis(150));
        assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err(), "stops when switched off");
    }

    #[test]
    fn protocol_basics() {
        let init = handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}})).unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        assert!(handle(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).is_none());
        let list = handle(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})).unwrap();
        assert!(list["result"]["tools"].as_array().unwrap().len() > 20);
        let bad = handle(&json!({"jsonrpc": "2.0", "id": 3, "method": "nope"})).unwrap();
        assert_eq!(bad["error"]["code"], -32601);
        assert_eq!(parse_stage("1 week").unwrap(), Stage::Week);
    }
}
