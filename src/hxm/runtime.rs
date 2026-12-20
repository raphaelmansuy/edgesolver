//! Script values, text operations and caller-owned streams.
use super::*;

impl Compiler<'_> {
    pub(super) fn text(&mut self, s: String) -> Val {
        self.texts.push(s);
        Val::Text(self.texts.len() - 1)
    }
    pub(super) fn seq(&mut self, s: Vec<Val>) -> Val {
        self.sequences.push(Sequence::Items(s));
        Val::Seq(self.sequences.len() - 1)
    }
    pub(super) fn new_map(&mut self, entries: Vec<(String, Val)>) -> Val {
        self.maps.push(entries);
        Val::Map(self.maps.len() - 1)
    }
    pub(super) fn val_key(&self, v: Val) -> Result<String> {
        match v {
            Val::Text(i) => Ok(self.texts[i].clone()),
            Val::Num(x) if x.fract() == 0.0 => Ok(format!("{}", x as i64)),
            Val::Num(x) => Ok(format!("{x}")),
            _ => Err("map key must be string or number".into()),
        }
    }
    pub(super) fn map_get(&self, mid: usize, key: &str) -> Option<Val> {
        self.maps[mid]
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| *v)
    }
    pub(super) fn map_set(&mut self, mid: usize, key: String, val: Val) {
        if let Some((_, slot)) = self.maps[mid].iter_mut().find(|(k, _)| k == &key) {
            *slot = val;
        } else {
            self.maps[mid].push((key, val));
        }
    }
    pub(super) fn val_eq(&self, a: Val, b: Val) -> bool {
        match (a, b) {
            (Val::Num(x), Val::Num(y)) => x == y,
            (Val::Text(i), Val::Text(j)) => self.texts[i] == self.texts[j],
            (Val::Nil, Val::Nil) => true,
            _ => a == b,
        }
    }
    pub(super) fn invoke_lambda(&mut self, lid: usize, args: Vec<Val>) -> Result<Val> {
        if self.depth >= 64 {
            return Err("lambda recursion depth exceeded".into());
        }
        let (params, body) = self.lambdas[lid].clone();
        if params.len() != args.len() {
            return Err(format!(
                "lambda expected {} arguments, got {}",
                params.len(),
                args.len()
            ));
        }
        self.depth += 1;
        let frame: HashMap<String, Val> = params.into_iter().zip(args).collect();
        self.locals.push(frame);
        let res = self.eval(&body);
        self.locals.pop();
        self.depth -= 1;
        res
    }
    fn json_to_val(&mut self, jv: &serde_json::Value) -> Val {
        match jv {
            serde_json::Value::Null => Val::Nil,
            serde_json::Value::Bool(b) => Val::Num(if *b { 1.0 } else { 0.0 }),
            serde_json::Value::Number(n) => Val::Num(n.as_f64().unwrap_or(0.0)),
            serde_json::Value::String(s) => self.text(s.clone()),
            serde_json::Value::Array(arr) => {
                let items: Vec<Val> = arr.iter().map(|e| self.json_to_val(e)).collect();
                self.seq(items)
            }
            serde_json::Value::Object(obj) => {
                let mut entries = Vec::with_capacity(obj.len());
                for (k, v) in obj {
                    let mv = self.json_to_val(v);
                    entries.push((k.clone(), mv));
                }
                self.new_map(entries)
            }
        }
    }
    fn val_to_json(&self, v: Val) -> Result<serde_json::Value> {
        Ok(match v {
            Val::Nil => serde_json::Value::Null,
            Val::Num(x) => serde_json::json!(x),
            Val::Text(i) => serde_json::Value::String(self.texts[i].clone()),
            Val::Seq(i) => {
                let mut arr = Vec::with_capacity(self.sequences[i].len());
                for item in self.sequences[i].iter() {
                    arr.push(self.val_to_json(item)?);
                }
                serde_json::Value::Array(arr)
            }
            Val::Map(mid) => {
                let mut obj = serde_json::Map::new();
                for (k, mv) in &self.maps[mid] {
                    obj.insert(k.clone(), self.val_to_json(*mv)?);
                }
                serde_json::Value::Object(obj)
            }
            _ => return Err("cannot serialize model expression to JSON (use .value)".into()),
        })
    }
    fn next_rand(&mut self) -> f64 {
        self.rng_state = self.rng_state.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.rng_state;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((x ^ (x >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
    pub(super) fn show(&self, v: Val) -> Result<String> {
        let mut s = String::new();
        self.append(v, &mut s)?;
        Ok(s)
    }
    fn append(&self, v: Val, s: &mut String) -> Result<()> {
        use std::fmt::Write;
        match v {
            Val::Text(i) => s.push_str(&self.texts[i]),
            Val::Num(x) => write!(s, "{x}").unwrap(),
            Val::Nil => s.push_str("nil"),
            Val::Seq(i) => {
                for (j, item) in self.sequences[i].iter().enumerate() {
                    if j > 0 {
                        s.push(' ')
                    }
                    self.append(item, s)?;
                }
            }
            _ => return Err("expected printable data or .value".into()),
        }
        Ok(())
    }
    // A literal forces text concatenation. Leave numeric subexpressions intact.
    pub(super) fn print_item(&mut self, e: &Expr, s: &mut String) -> Result<()> {
        match &e.1 {
            Kind::Text(t) => {
                s.push_str(t);
                Ok(())
            }
            Kind::Call(op, a)
                if op == "+" && a.len() == 2 && a.iter().any(|e| matches!(e.1, Kind::Text(_))) =>
            {
                self.print_item(&a[0], s)?;
                self.print_item(&a[1], s)
            }
            _ => {
                let v = self.eval(e)?;
                self.append(v, s)
            }
        }
    }
    fn solved(&self, v: Val) -> Result<f64> {
        match v {
            Val::Num(x) => Ok(x),
            Val::Ref(i) => self
                .values
                .get(i)
                .copied()
                .ok_or_else(|| "missing result".into()),
            _ => Err("expected numeric expression".into()),
        }
    }
    fn value(&mut self, v: Val) -> Result<Val> {
        if self.phase == "param"
            && let Val::List(i) = v
        {
            return Ok(Val::Initial(i));
        }
        if self.phase != "output" {
            return Err(".value requires output()".into());
        }
        let key = match v {
            Val::List(i) => Some((true, i)),
            Val::Set(i) => Some((false, i)),
            _ => None,
        };
        if let Some(k) = key
            && let Some(&seq) = self.solved_collections.get(&k)
        {
            return Ok(seq);
        }
        let result: Result<Val> = match v {
            Val::List(i) => {
                let n = self.solved(self.lengths[i])? as usize;
                let seq = self.lists[i][..n]
                    .iter()
                    .map(|&v| self.solved(v).map(Val::Num))
                    .collect::<Result<_>>()?;
                Ok(self.seq(seq))
            }
            Val::Set(i) => {
                let mut items = vec![];
                for (j, &bit) in self.sets[i].iter().enumerate() {
                    if self.solved(bit)? == 1. {
                        items.push(Val::Num(j as f64))
                    }
                }
                Ok(self.seq(items))
            }
            Val::Optional(_, _, i) if self.values[i] == 0. => Ok(self.seq(vec![])),
            Val::Optional(a, z, _) | Val::Interval(a, z) => {
                Ok(self.seq(vec![Val::Num(self.values[a]), Val::Num(self.values[z])]))
            }
            _ => return Ok(Val::Num(self.solved(v)?)),
        };
        let result = result?;
        if let Some(k) = key {
            self.solved_collections.insert(k, result);
        }
        Ok(result)
    }
    // Consume whole tokens with the scalar reader's exact conversion and
    // trailing whitespace semantics. Keep the remainder for readln/eof.
    pub(super) fn read_numbers(&mut self, n: usize, integer: bool) -> Result<Vec<f64>> {
        let mut data = self.data.ok_or("closed input stream")?.trim_start();
        let mut cells = Vec::with_capacity(n);
        for _ in 0..n {
            let (token, tail) = next_token(data)?;
            cells.push(number(token, integer)?);
            data = tail;
        }
        self.data = Some(data);
        Ok(cells)
    }
    pub(super) fn member(&mut self, base: Val, name: &str, args: Option<&[Val]>) -> Result<Val> {
        if self.phase == "output" && matches!(name, "value" | "isUndefined") {
            self.m.extend_values(&mut self.values)?;
        }
        if name == "value" && args.is_none() {
            return self.value(base);
        }
        if args.is_none() {
            if let Val::Map(mid) = base {
                return Ok(self.map_get(mid, name).unwrap_or(Val::Nil));
            }
            if matches!(base, Val::Math) {
                return match name {
                    "PI" => Ok(Val::Num(std::f64::consts::PI)),
                    "E" => Ok(Val::Num(std::f64::consts::E)),
                    _ => Err(format!("unknown math constant {name}")),
                };
            }
            if let Val::Seq(i) = base
                && self.sequences[i].len() == 2
            {
                if name == "start" {
                    return Ok(self.sequences[i].get(0).unwrap());
                }
                if name == "end" {
                    return Ok(self.sequences[i].get(1).unwrap());
                }
            }
            return Err(format!("unsupported attribute {name}"));
        }
        let args = args.unwrap();
        // Full `math.*` module methods!
        if matches!(base, Val::Math) {
            if name == "random" && args.is_empty() {
                return Ok(Val::Num(self.next_rand()));
            }
            return self.call(name, args.to_vec());
        }
        // Full `json.*` module methods (`json.parse`, `json.stringify`)!
        if matches!(base, Val::Json) {
            return match (name, args) {
                ("parse", [Val::Text(i)]) => {
                    let parsed: serde_json::Value = serde_json::from_str(&self.texts[*i])
                        .map_err(|e| format!("json.parse: {e}"))?;
                    Ok(self.json_to_val(&parsed))
                }
                ("stringify", [v]) => {
                    let jv = self.val_to_json(*v)?;
                    let s = serde_json::to_string(&jv).map_err(|e| e.to_string())?;
                    Ok(self.text(s))
                }
                _ => Err(format!("unsupported json.{name}")),
            };
        }
        // Full `Val::Map` methods (`contains`, `keys`, `values`, `count`, `remove`, `clear`)!
        if let Val::Map(mid) = base {
            return match (name, args) {
                ("count" | "length", []) => Ok(Val::Num(self.maps[mid].len() as f64)),
                ("contains", [k]) => {
                    let ks = self.val_key(*k)?;
                    Ok(Val::Num(
                        usize::from(self.map_get(mid, &ks).is_some()) as f64
                    ))
                }
                ("keys", []) => {
                    let ks: Vec<String> = self.maps[mid].iter().map(|(k, _)| k.clone()).collect();
                    let vals: Vec<Val> = ks.into_iter().map(|s| self.text(s)).collect();
                    Ok(self.seq(vals))
                }
                ("values", []) => {
                    let vals: Vec<Val> = self.maps[mid].iter().map(|(_, v)| *v).collect();
                    Ok(self.seq(vals))
                }
                ("remove", [k]) => {
                    let ks = self.val_key(*k)?;
                    self.maps[mid].retain(|(mk, _)| mk != &ks);
                    Ok(Val::Nil)
                }
                ("clear", []) => {
                    self.maps[mid].clear();
                    Ok(Val::Nil)
                }
                _ => Err(format!("unsupported map method {name}")),
            };
        }
        match (base, name, args) {
            (Val::Ref(i), "isUndefined", []) if self.phase == "output" => Ok(Val::Num(
                (!self.solved(Val::Ref(i))?.is_finite()) as u8 as f64,
            )),
            (Val::Initial(i), "clear", []) => {
                self.m.hints.insert(self.m.lists[i][0], vec![]);
                Ok(Val::Nil)
            }
            (Val::Initial(i), "add", [v]) => {
                let key = self.m.lists[i][0];
                let hint = self.m.hints.entry(key).or_default();
                let j = v.int()? as usize;
                if j >= self.lists[i].len() || hint.contains(&j) {
                    return Err("invalid warm start element".into());
                }
                hint.push(j);
                Ok(Val::Nil)
            }
            (Val::Text(i), "split", []) => {
                let words: Vec<String> =
                    self.texts[i].split_whitespace().map(String::from).collect();
                let values = words.into_iter().map(|s| self.text(s)).collect();
                Ok(self.seq(values))
            }
            (Val::Io, "openRead", [v])
                if self.phase == "input"
                    && self.data.is_some()
                    && self.get("inFileName") == Some(*v) =>
            {
                Ok(Val::Reader)
            }
            (Val::Io, "openWrite", [v @ Val::Text(_)])
                if self.phase == "output"
                    && self.file.is_none()
                    && ["solFileName", "outFileName"]
                        .iter()
                        .any(|k| self.get(k) == Some(*v)) =>
            {
                self.file = Some(String::new());
                Ok(Val::Writer)
            }
            (Val::Reader, "close", []) => {
                self.data = None;
                Ok(Val::Nil)
            }
            (Val::Writer, "flush", []) if !self.writer_closed => Ok(Val::Nil),
            (Val::Writer, "close", []) => {
                self.writer_closed = true;
                Ok(Val::Nil)
            }
            (Val::Reader, method, []) => {
                let data = self.data.ok_or("closed input stream")?;
                if method == "eof" {
                    return Ok(Val::Num(data.is_empty() as u8 as f64));
                }
                if data.is_empty() {
                    return Err("unexpected end of input".into());
                }
                if method == "readln" {
                    let (line, rest) = data.split_once('\n').unwrap_or((data, ""));
                    self.data = Some(rest);
                    return Ok(self.text(line.trim_end_matches('\r').into()));
                }
                let (s, rest) = next_token(data.trim_start())?;
                self.data = Some(rest);
                match method {
                    "readString" => Ok(self.text(s.into())),
                    "readInt" | "readDouble" => Ok(Val::Num(number(s, method == "readInt")?)),
                    _ => Err(format!("unsupported method {method}")),
                }
            }
            (Val::Text(i), "trim", []) => Ok(self.text(self.texts[i].trim().into())),
            (Val::Text(i), "startsWith" | "endsWith" | "contains", [Val::Text(j)]) => {
                let (s, a) = (&self.texts[i], &self.texts[*j]);
                let b = match name {
                    "startsWith" => s.starts_with(a),
                    "endsWith" => s.ends_with(a),
                    _ => s.contains(a),
                };
                Ok(Val::Num(b as u8 as f64))
            }
            (Val::Text(i), "split", [Val::Text(j)]) => {
                let parts: Vec<String> = self.texts[i]
                    .split(&self.texts[*j])
                    .map(String::from)
                    .collect();
                let values = parts.into_iter().map(|s| self.text(s)).collect();
                Ok(self.seq(values))
            }
            (Val::Text(i), "toInt" | "toDouble", []) => {
                let s = self.texts[i].trim();
                let n = if name == "toInt" {
                    s.parse::<i64>()
                        .ok()
                        .filter(|i| i.unsigned_abs() <= 9_007_199_254_740_991)
                        .map(|i| i as f64)
                } else {
                    s.parse::<f64>().ok()
                };
                Ok(Val::Num(
                    n.filter(|x| x.is_finite())
                        .ok_or("invalid numeric conversion")?,
                ))
            }
            (Val::Text(i), "toLowerCase", []) => Ok(self.text(self.texts[i].to_lowercase())),
            (Val::Text(i), "toUpperCase", []) => Ok(self.text(self.texts[i].to_uppercase())),
            (Val::Text(i), "replace", [Val::Text(a), Val::Text(b)]) => {
                let s = self.texts[i].replace(&self.texts[*a], &self.texts[*b]);
                Ok(self.text(s))
            }
            (Val::Text(i), "substring", [a]) => {
                let start = a.int()?.max(0) as usize;
                let s: String = self.texts[i].chars().skip(start).collect();
                Ok(self.text(s))
            }
            (Val::Text(i), "substring", [a, b]) => {
                let start = a.int()?.max(0) as usize;
                let end = b.int()?.max(0) as usize;
                let s: String = self.texts[i]
                    .chars()
                    .skip(start)
                    .take(end.saturating_sub(start))
                    .collect();
                Ok(self.text(s))
            }
            (Val::Text(i), "indexOf", [Val::Text(sub)]) => {
                let pos = self.texts[i]
                    .find(&self.texts[*sub])
                    .map_or(-1.0, |p| p as f64);
                Ok(Val::Num(pos))
            }
            (Val::Text(i), "lastIndexOf", [Val::Text(sub)]) => {
                let pos = self.texts[i]
                    .rfind(&self.texts[*sub])
                    .map_or(-1.0, |p| p as f64);
                Ok(Val::Num(pos))
            }
            (Val::Seq(i), "count" | "length", []) => Ok(Val::Num(self.sequences[i].len() as f64)),
            (Val::Seq(i), "add" | "push", [v]) => {
                let mut items: Vec<Val> = self.sequences[i].iter().collect();
                items.push(*v);
                self.sequences[i] = Sequence::Items(items);
                Ok(Val::Nil)
            }
            (Val::Seq(i), "remove", [idx]) => {
                let mut items: Vec<Val> = self.sequences[i].iter().collect();
                let pos = idx.int()? as usize;
                if pos >= items.len() {
                    return Err("remove index out of range".into());
                }
                let removed = items.remove(pos);
                self.sequences[i] = Sequence::Items(items);
                Ok(removed)
            }
            (Val::Seq(i), "clear", []) => {
                self.sequences[i] = Sequence::Items(Vec::new());
                Ok(Val::Nil)
            }
            (Val::Seq(i), "reverse", []) => {
                let mut items: Vec<Val> = self.sequences[i].iter().collect();
                items.reverse();
                self.sequences[i] = Sequence::Items(items);
                Ok(Val::Seq(i))
            }
            (Val::Seq(i), "first", []) => self.sequences[i]
                .get(0)
                .ok_or_else(|| "empty sequence".into()),
            (Val::Seq(i), "last", []) => {
                let len = self.sequences[i].len();
                if len == 0 {
                    Err("empty sequence".into())
                } else {
                    Ok(self.sequences[i].get(len - 1).unwrap())
                }
            }
            (Val::Seq(i), "contains", [needle]) => {
                let hit = self.sequences[i].iter().any(|v| self.val_eq(v, *needle));
                Ok(Val::Num(usize::from(hit) as f64))
            }
            (Val::Seq(i), "indexOf", [needle]) => {
                let pos = self.sequences[i]
                    .iter()
                    .position(|v| self.val_eq(v, *needle))
                    .map_or(-1.0, |p| p as f64);
                Ok(Val::Num(pos))
            }
            (Val::Seq(i), "sort", []) => {
                let mut items: Vec<Val> = self.sequences[i].iter().collect();
                items.sort_by(|&a, &b| match (a, b) {
                    (Val::Num(x), Val::Num(y)) => x.total_cmp(&y),
                    (Val::Text(ta), Val::Text(tb)) => self.texts[ta].cmp(&self.texts[tb]),
                    _ => std::cmp::Ordering::Equal,
                });
                self.sequences[i] = Sequence::Items(items);
                Ok(Val::Seq(i))
            }
            (Val::Seq(i), "sort", [Val::Lambda(lid)]) => {
                let mut items: Vec<Val> = self.sequences[i].iter().collect();
                // Simple stable insertion sort using user comparator lambda `(a, b) => a < b` or `a - b`!
                for k in 1..items.len() {
                    let key_item = items[k];
                    let mut j = k;
                    while j > 0 {
                        let cmp = self
                            .invoke_lambda(*lid, vec![key_item, items[j - 1]])?
                            .number()?;
                        if cmp < 0.0 {
                            items[j] = items[j - 1];
                            j -= 1;
                        } else {
                            break;
                        }
                    }
                    items[j] = key_item;
                }
                self.sequences[i] = Sequence::Items(items);
                Ok(Val::Seq(i))
            }
            (Val::Seq(i), "map", [Val::Lambda(lid)]) => {
                let items: Vec<Val> = self.sequences[i].iter().collect();
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(self.invoke_lambda(*lid, vec![item])?);
                }
                Ok(self.seq(out))
            }
            (Val::Seq(i), "filter", [Val::Lambda(lid)]) => {
                let items: Vec<Val> = self.sequences[i].iter().collect();
                let mut out = Vec::new();
                for item in items {
                    if self.invoke_lambda(*lid, vec![item])?.truth()? {
                        out.push(item);
                    }
                }
                Ok(self.seq(out))
            }
            (Val::Text(i), "length" | "count", []) => {
                Ok(Val::Num(self.texts[i].chars().count() as f64))
            }
            _ => Err(format!("unsupported or unauthorized method {name}")),
        }
    }
}

fn next_token(data: &str) -> Result<(&str, &str)> {
    if data.is_empty() {
        return Err("unexpected end of input".into());
    }
    let (s, rest) = data.split_at(data.find(char::is_whitespace).unwrap_or(data.len()));
    Ok((s, rest.trim_start()))
}
fn number(s: &str, integer: bool) -> Result<f64> {
    let parsed = if integer {
        s.parse::<i64>()
            .ok()
            .filter(|i| i.unsigned_abs() <= 9_007_199_254_740_991)
            .map(|i| i as f64)
    } else {
        s.parse().ok().filter(|x: &f64| x.is_finite())
    };
    parsed.ok_or_else(|| format!("invalid input token {s}"))
}
