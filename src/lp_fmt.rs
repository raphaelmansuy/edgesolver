//! Linear CPLEX LP subset. Every non-comment token must be consumed.
//! Unsupported constructs must fail before the solver or proof exporter runs.
use crate::{Result, lp::LinearProgram, mps::ParsedMps};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sec {
    Start,
    Obj,
    Rows,
    Bounds,
    General,
    Binary,
    End,
}

fn section(word: &str) -> Option<(Sec, bool)> {
    Some(match word.to_ascii_lowercase().as_str() {
        "minimize" | "minimum" | "min" => (Sec::Obj, false),
        "maximize" | "maximum" | "max" => (Sec::Obj, true),
        "subject" | "such" | "st" | "st." | "s.t." => (Sec::Rows, false),
        "bounds" | "bound" => (Sec::Bounds, false),
        "general" | "generals" | "gen" | "integer" | "integers" => (Sec::General, false),
        "binary" | "binaries" | "bin" => (Sec::Binary, false),
        "end" => (Sec::End, false),
        _ => return None,
    })
}

fn name(s: &str) -> Result<&str> {
    if s.is_empty()
        || s.starts_with(|c: char| c.is_ascii_digit() || c == '.')
        || section(s).is_some()
        || matches!(
            s.to_ascii_lowercase().as_str(),
            "free"
                | "inf"
                | "infinity"
                | "nan"
                | "sos"
                | "semi"
                | "semis"
                | "semi-continuous"
                | "semicontinuous"
                | "sos1"
                | "sos2"
                | "lazy"
                | "user"
                | "pwl"
        )
        || !s
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.$(),#@?!%&'{}~".contains(&b))
    {
        return Err(format!("invalid or unsupported LP name '{s}'"));
    }
    Ok(s)
}

// Keep the exponent sign only inside a number. A trailing 'e' in a column
// name must never turn the following subtraction into part of its name.
fn tokens(mut s: &str) -> Result<Vec<&str>> {
    if !s.is_ascii() {
        return Err("non-ASCII LP tokens are unsupported".into());
    }
    let mut out = vec![];
    while !s.trim_start().is_empty() {
        s = s.trim_start();
        let b = s.as_bytes();
        let mut i = 1;
        match b[0] {
            b'<' | b'>' => {
                if b.get(1) == Some(&b'=') {
                    i += 1
                } else {
                    return Err(format!("expected <= or >= in '{s}'"));
                }
            }
            b'+' | b'-' | b'=' | b':' => (),
            _ => {
                while i < b.len() && !b[i].is_ascii_whitespace() {
                    if b"+-".contains(&b[i])
                        && matches!(b[i - 1], b'e' | b'E')
                        && (b[0].is_ascii_digit() || b[0] == b'.')
                    {
                        i += 1;
                        continue;
                    }
                    if b"+-<>=:".contains(&b[i]) {
                        break;
                    }
                    i += 1;
                }
            }
        }
        out.push(&s[..i]);
        s = &s[i..];
    }
    Ok(out)
}

// Compare base-ten significands without first rounding the input to f64.
fn normalized(s: &str) -> Result<(String, i64)> {
    let (base, exp) = s.split_once(['e', 'E']).unwrap_or((s, "0"));
    let exp = i64::from(exp.parse::<i32>().map_err(|_| "invalid decimal exponent")?);
    let places = base.split_once('.').map_or(0, |(_, tail)| tail.len());
    let digits = base.replace('.', "");
    let body = digits.trim_end_matches('0');
    if body.is_empty() {
        return Ok((String::new(), 0));
    }
    Ok((
        body.trim_start_matches('0').to_owned(),
        exp - places as i64 + (digits.len() - body.len()) as i64,
    ))
}

struct Cursor<'a> {
    t: &'a [&'a str],
    proof: bool,
}
impl<'a> Cursor<'a> {
    fn pop(&mut self) -> Result<&'a str> {
        let (word, rest) = self.t.split_first().ok_or("incomplete LP expression")?;
        self.t = rest;
        Ok(word)
    }
    fn sign(&mut self) -> f64 {
        match self.t.first() {
            Some(&"+") => {
                self.t = &self.t[1..];
                1.
            }
            Some(&"-") => {
                self.t = &self.t[1..];
                -1.
            }
            _ => 1.,
        }
    }
    fn number(&mut self, infinite: bool) -> Result<f64> {
        let sign = self.sign();
        let word = self.pop()?;
        if infinite && (word.eq_ignore_ascii_case("inf") || word.eq_ignore_ascii_case("infinity")) {
            return Ok(sign * f64::INFINITY);
        }
        let x = word
            .parse::<f64>()
            .map_err(|_| format!("invalid LP number '{word}'"))?;
        if !x.is_finite()
            || (x == 0.
                && word
                    .split(['e', 'E'])
                    .next()
                    .unwrap()
                    .contains(['1', '2', '3', '4', '5', '6', '7', '8', '9']))
        {
            return Err(format!("out of range LP number '{word}'"));
        }
        if self.proof && normalized(word)? != normalized(&x.to_string())? {
            return Err(format!("LP proof would round source decimal '{word}'"));
        }
        Ok(sign * x)
    }
    fn end(self) -> Result<()> {
        if self.t.is_empty() {
            Ok(())
        } else {
            Err(format!("unexpected LP tokens {:?}", self.t))
        }
    }
}

#[derive(Default)]
struct Columns {
    ids: HashMap<String, usize>,
    names: Vec<String>,
    lo: Vec<f64>,
    hi: Vec<f64>,
    int: Vec<bool>,
    binary: Vec<bool>,
    specified: Vec<[bool; 2]>,
}
impl Columns {
    fn id(&mut self, s: &str) -> Result<usize> {
        if let Some(&j) = self.ids.get(s) {
            return Ok(j);
        }
        let j = self.names.len();
        self.names.push(name(s)?.to_owned());
        self.ids.insert(s.to_owned(), j);
        self.lo.push(0.);
        self.hi.push(f64::INFINITY);
        self.int.push(false);
        self.binary.push(false);
        self.specified.push([false; 2]);
        Ok(j)
    }
    fn side(&mut self, j: usize, op: &str, v: f64) -> Result<()> {
        let side = match op {
            ">=" => 0,
            "<=" => 1,
            "=" => {
                self.side(j, ">=", v)?;
                1
            }
            _ => return Err(format!("invalid LP bound operator '{op}'")),
        };
        if (side == 0 && v == f64::INFINITY) || (side == 1 && v == f64::NEG_INFINITY) {
            return Err("invalid infinite endpoint".into());
        }
        let end = if side == 0 {
            &mut self.lo[j]
        } else {
            &mut self.hi[j]
        };
        if self.specified[j][side] && *end != v {
            return Err(format!("ambiguous repeated bound for {}", self.names[j]));
        }
        self.specified[j][side] = true;
        *end = v;
        Ok(())
    }
    fn bound(&mut self, t: &[&str], proof: bool) -> Result<()> {
        let mut c = Cursor { t, proof };
        if name(t[0]).is_ok() {
            let j = self.id(c.pop()?)?;
            let op = c.pop()?;
            if op.eq_ignore_ascii_case("free") {
                self.side(j, ">=", f64::NEG_INFINITY)?;
                self.side(j, "<=", f64::INFINITY)?;
            } else {
                self.side(j, op, c.number(true)?)?;
            }
        } else {
            let left = c.number(true)?;
            let op = c.pop()?;
            let j = self.id(c.pop()?)?;
            self.side(
                j,
                match op {
                    "<=" => ">=",
                    ">=" => "<=",
                    "=" => "=",
                    _ => return Err("invalid LP bound".into()),
                },
                left,
            )?;
            if !c.t.is_empty() {
                if c.pop()? != op || op == "=" {
                    return Err("invalid LP bound chain".into());
                }
                self.side(j, op, c.number(true)?)?;
            }
        }
        c.end()
    }
    fn expression(&mut self, t: &[&str], proof: bool) -> Result<(Vec<(usize, f64)>, f64)> {
        let body = match t {
            [label, ":", rest @ ..] => {
                name(label)?;
                rest
            }
            _ => t,
        };
        if body.is_empty() {
            return Err("empty LP expression".into());
        }
        let mut c = Cursor { t: body, proof };
        let mut terms = vec![];
        let mut seen = HashSet::new();
        let mut constant = 0.;
        while !c.t.is_empty() {
            if c.t.len() != body.len() && !matches!(c.t[0], "+" | "-") {
                return Err(format!("missing LP operator before '{}'", c.t[0]));
            }
            let sign = c.sign();
            let first = c.t.first().ok_or("trailing sign in LP expression")?;
            let coef = if first.starts_with(|ch: char| ch.is_ascii_digit() || ch == '.') {
                let v = sign * c.number(false)?;
                if c.t.is_empty() || matches!(c.t[0], "+" | "-") {
                    if proof && v != 0. {
                        return Err("nonzero expression constants unsupported in LP proofs".into());
                    }
                    constant += v;
                    continue;
                }
                v
            } else {
                sign
            };
            let j = self.id(c.pop()?)?;
            if proof && !seen.insert(j) {
                return Err("repeated terms require aggregation before LP proof export".into());
            }
            terms.push((j, coef));
        }
        if !constant.is_finite() {
            return Err("LP constant overflow".into());
        }
        Ok((terms, constant))
    }
}

/// Read a numerical model.
pub fn parse(src: &str) -> Result<ParsedMps> {
    read(src, false)
}

/// Reject source numbers and reductions whose exact meaning may change
/// under VIPR's shortest round-trip decimal convention.
pub fn parse_for_proof(src: &str) -> Result<ParsedMps> {
    read(src, true)
}

fn read(src: &str, proof: bool) -> Result<ParsedMps> {
    let mut sec = Sec::Start;
    let mut maximize = false;
    let mut cols = Columns::default();
    let mut obj = vec![];
    let mut rows = vec![];
    let mut current = vec![];
    let mut bounds = vec![];
    let mut domains = vec![];
    for (line_idx, line) in src.lines().enumerate() {
        let text = line.split('\\').next().unwrap().trim();
        if text.is_empty() {
            continue;
        }
        let mut t = tokens(text)?;
        if sec == Sec::End {
            return Err("unexpected LP text after End".into());
        }
        if let Some((next, max)) = section(t[0]) {
            let header = t.remove(0);
            if header.eq_ignore_ascii_case("subject") || header.eq_ignore_ascii_case("such") {
                let suffix = if header.eq_ignore_ascii_case("subject") {
                    "to"
                } else {
                    "that"
                };
                if t.is_empty() || !t.remove(0).eq_ignore_ascii_case(suffix) {
                    return Err("invalid LP constraint header".into());
                }
            }
            if !current.is_empty() {
                return Err("unfinished LP constraint".into());
            }
            let valid = match next {
                Sec::Obj => sec == Sec::Start,
                Sec::Rows => sec == Sec::Obj,
                Sec::Bounds | Sec::General | Sec::Binary | Sec::End => sec != Sec::Start,
                Sec::Start => false,
            };
            if !valid {
                return Err(format!("unexpected LP section on line {}", line_idx + 1));
            }
            if next == Sec::Obj {
                maximize = max
            }
            sec = next;
        }
        if t.is_empty() {
            continue;
        }
        match sec {
            Sec::Start | Sec::End => {
                return Err(format!("unexpected LP text on line {}", line_idx + 1));
            }
            Sec::Obj => obj.extend(t),
            Sec::Rows => {
                current.extend(t);
                if let Some(p) = current.iter().position(|s| matches!(*s, "<=" | ">=" | "="))
                    && current.len() > p + 1
                    && !matches!(current.last(), Some(&"+") | Some(&"-"))
                {
                    rows.push((std::mem::take(&mut current), p));
                }
            }
            Sec::Bounds => bounds.push(t),
            Sec::Binary | Sec::General => domains.push((sec, t)),
        }
    }
    if !current.is_empty() {
        return Err("unfinished LP constraint".into());
    }
    if sec != Sec::End {
        return Err("missing LP End marker".into());
    }
    let (cost, offset) = cols.expression(&obj, proof)?;
    let mut lc = vec![];
    let mut uc = vec![];
    let mut triplets = vec![];
    for (r, (row, p)) in rows.into_iter().enumerate() {
        let (terms, c0) = cols.expression(&row[..p], proof)?;
        let mut rhs = Cursor {
            t: &row[p + 1..],
            proof,
        };
        let b = rhs.number(false)? - c0;
        rhs.end()?;
        if !b.is_finite() {
            return Err("LP row bound overflow".into());
        }
        lc.push(if row[p] == "<=" { f64::NEG_INFINITY } else { b });
        uc.push(if row[p] == ">=" { f64::INFINITY } else { b });
        triplets.extend(terms.into_iter().map(|(j, v)| (r, j, v)));
    }
    for t in bounds {
        cols.bound(&t, proof)?
    }
    for (kind, t) in domains {
        for word in t {
            let j = cols.id(word)?;
            cols.int[j] = true;
            cols.binary[j] |= kind == Sec::Binary;
        }
    }
    let n = cols.names.len();
    if n == 0 {
        return Err("empty LP model".into());
    }
    for j in 0..n {
        if cols.binary[j] {
            cols.lo[j] = cols.lo[j].max(0.);
            cols.hi[j] = cols.hi[j].min(1.)
        }
    }
    let sign = if maximize { -1. } else { 1. };
    let mut c = vec![0.; n];
    for (j, v) in cost {
        c[j] += sign * v
    }
    let integer_obj = offset.fract() == 0.
        && c.iter()
            .enumerate()
            .all(|(j, &v)| v == 0. || (cols.int[j] && v.fract() == 0.));
    let lp = LinearProgram::from_triplets(
        n,
        lc.len(),
        sign * offset,
        c,
        cols.lo,
        cols.hi,
        lc,
        uc,
        cols.int,
        cols.names,
        triplets,
    );
    if !lp.c.iter().chain(&lp.row_val).all(|v| v.is_finite()) {
        return Err("LP coefficient overflow".into());
    }
    Ok(ParsedMps {
        name: "LP".into(),
        maximize,
        integer_obj,
        lp,
    })
}
