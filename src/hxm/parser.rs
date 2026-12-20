//! Tokenize once, then retain source positions on the small expansion AST.
use crate::Result;
use std::{collections::BTreeMap, rc::Rc};

#[derive(Clone, Copy, Debug)]
pub(super) struct Position(usize, usize);
impl std::fmt::Display for Position {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.0, self.1)
    }
}

#[derive(Clone, Debug)]
pub(super) struct Token {
    pub s: String,
    pub at: Position,
}
#[derive(Debug)]
pub(super) struct Expr(pub Token, pub Kind);
#[derive(Debug)]
pub(super) enum Kind {
    Number(f64),
    Name(Vec<Expr>),
    Call(String, Vec<Expr>),
    Reduce(Vec<Bind>, Box<Expr>),
    Scan(Box<Bind>, String, Box<Expr>, Box<Expr>),
    Members(Box<Expr>, String, Box<Expr>),
    Array(Vec<Expr>),
    MapLit(Vec<(Expr, Expr)>),
    Lambda(Vec<String>, Rc<Expr>),
    Text(String),
    Member(Box<Expr>, String, Option<Vec<Expr>>),
    Index(Box<Expr>, Box<Expr>),
}
#[derive(Debug)]
pub(super) struct Bind(
    pub String,
    pub Expr,
    pub bool,
    pub Option<Expr>,
    pub Option<Expr>,
);
#[derive(Debug)]
pub(super) struct Stmt(pub Token, pub Action);
#[derive(Debug)]
pub(super) enum Action {
    Assign(Vec<Expr>, String, Expr, bool),
    SetField(String, Expr),
    For(Vec<Bind>, Vec<Stmt>),
    Root(Expr),
    If(Expr, Vec<Stmt>, Vec<Stmt>),
    Switch(Expr, Vec<(Expr, Vec<Stmt>)>, Vec<Stmt>),
    TryCatch(Vec<Stmt>, String, Vec<Stmt>),
    While(Expr, Vec<Stmt>, bool),
    Declare,
    Initial(Vec<Expr>, Expr),
    With(String, Option<Expr>, Vec<Stmt>),
    Return(Option<Expr>),
    Break,
    Continue,
    Throw(Expr),
    Eval(Expr),
    Print(Option<String>, bool, Vec<Bind>, Vec<Expr>),
}
#[derive(Debug)]
pub(super) struct Function {
    pub params: Vec<String>,
    pub body: Vec<Stmt>,
}
pub(super) type Program = BTreeMap<String, Rc<Function>>;

fn lex(src: &str) -> Result<Vec<Token>> {
    let mut s = src;
    let (mut line, mut col) = (1, 1);
    let mut tokens = Vec::new();
    while !s.is_empty() {
        let at = Position(line, col);
        let c = s.as_bytes()[0];
        let mut skip = false;
        let n = if c.is_ascii_whitespace() {
            skip = true;
            1
        } else if s.starts_with("//") {
            skip = true;
            s.find('\n').unwrap_or(s.len())
        } else if let Some(t) = s.strip_prefix("/*") {
            skip = true;
            t.find("*/")
                .ok_or_else(|| format!("{at}: unclosed comment"))?
                + 4
        } else if c == b'"' {
            let mut end = None;
            let mut escaped = false;
            for (i, b) in s.bytes().enumerate().skip(1) {
                if !escaped && b == b'"' {
                    end = Some(i + 1);
                    break;
                }
                escaped = !escaped && b == b'\\';
            }
            end.ok_or_else(|| format!("{at}: unterminated string"))?
        } else if c.is_ascii_alphabetic() || c == b'_' {
            s.bytes()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == b'_')
                .count()
        } else if c.is_ascii_digit() {
            let b = s.as_bytes();
            let mut j = 0;
            while b.get(j).is_some_and(u8::is_ascii_digit) {
                j += 1
            }
            if b.get(j) == Some(&b'.') && b.get(j + 1).is_some_and(u8::is_ascii_digit) {
                j += 1;
                while b.get(j).is_some_and(u8::is_ascii_digit) {
                    j += 1
                }
            }
            if matches!(b.get(j), Some(b'e' | b'E')) {
                j += 1;
                if matches!(b.get(j), Some(b'+' | b'-')) {
                    j += 1
                }
                while b.get(j).is_some_and(u8::is_ascii_digit) {
                    j += 1
                }
            }
            j
        } else if let Some(x) = [
            "...", "++", "--", "+=", "-=", "*=", "/=", "%=", "..", "<-", "=>", "==", "!=", "<=",
            ">=", "&&", "||",
        ]
        .iter()
        .find(|p| s.starts_with(**p))
        {
            x.len()
        } else if b"{}[]();=+-*/%<>!?:,.".contains(&c) {
            1
        } else {
            return Err(format!(
                "{at}: unsupported character {:?}",
                s.chars().next().unwrap()
            ));
        };
        if !skip {
            tokens.push(Token {
                s: s[..n].into(),
                at,
            })
        }
        for b in s[..n].bytes() {
            if b == b'\n' {
                line += 1;
                col = 1
            } else {
                col += 1
            }
        }
        s = &s[n..];
    }
    tokens.push(Token {
        s: "<end>".into(),
        at: Position(line, col),
    });
    Ok(tokens)
}
struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}
pub(super) fn parse(src: &str) -> Result<Program> {
    let mut p = Parser {
        tokens: lex(src)?,
        pos: 0,
    };
    let mut functions = BTreeMap::new();
    while p.s() != "<end>" {
        if p.eat("use") {
            let mod_name = p.ident()?;
            if !matches!(
                mod_name.s.as_str(),
                "io" | "math" | "json" | "string" | "csv"
            ) {
                return Err(format!("{}: unknown module {}", mod_name.at, mod_name.s));
            }
            p.need(";")?;
            continue;
        }
        p.need("function")?;
        let name = p.ident()?;
        if matches!(name.s.as_str(), "main" | "display") {
            return Err(format!("{}: unsupported entry point {}", name.at, name.s));
        }
        p.need("(")?;
        let mut params = vec![];
        if !p.eat(")") {
            loop {
                let id = p.ident()?.s;
                if params.contains(&id) {
                    return Err(p.err("duplicate argument"));
                }
                params.push(id);
                if p.eat(")") {
                    break;
                }
                p.need(",")?
            }
        }
        if !params.is_empty() && matches!(name.s.as_str(), "model" | "input" | "param" | "output") {
            return Err(p.err("phase takes no arguments"));
        }
        if functions
            .insert(
                name.s,
                Rc::new(Function {
                    params,
                    body: p.block()?,
                }),
            )
            .is_some()
        {
            return Err(format!("{}: duplicate function", name.at));
        }
    }
    if !functions.contains_key("model") {
        return Err("1:1: expected function model()".into());
    }
    Ok(functions)
}
impl Parser {
    fn s(&self) -> &str {
        &self.tokens[self.pos].s
    }
    fn take(&mut self) -> Token {
        let t = self.tokens[self.pos].clone();
        if t.s != "<end>" {
            self.pos += 1
        }
        t
    }
    fn eat(&mut self, s: &str) -> bool {
        if self.s() == s {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn err(&self, msg: &str) -> String {
        format!("{}: {msg}, got '{}'", self.tokens[self.pos].at, self.s())
    }
    fn need(&mut self, s: &str) -> Result<()> {
        if self.eat(s) {
            Ok(())
        } else {
            Err(self.err(&format!("expected '{s}'")))
        }
    }
    fn ident(&mut self) -> Result<Token> {
        if self
            .s()
            .starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        {
            Ok(self.take())
        } else {
            Err(self.err("expected identifier"))
        }
    }
    fn block(&mut self) -> Result<Vec<Stmt>> {
        self.need("{")?;
        let mut body = vec![];
        while !self.eat("}") {
            body.push(self.stmt()?)
        }
        Ok(body)
    }
    fn range(&mut self, key: String, start: Expr) -> Result<Bind> {
        let inclusive = self.eat("..");
        if !inclusive {
            self.need("...")?
        }
        Ok(Bind(key, start, inclusive, Some(self.expr(0)?), None))
    }
    fn binders(&mut self) -> Result<Vec<Bind>> {
        let mut binds = vec![];
        while self.s() == "[" && self.tokens.get(self.pos + 2).is_some_and(|t| t.s == "in") {
            self.take();
            let key = self.ident()?.s;
            self.need("in")?;
            let start = self.expr(0)?;
            let mut bind = if matches!(self.s(), ".." | "...") {
                self.range(key, start)?
            } else {
                Bind(key, start, false, None, None)
            };
            if self.eat(":") {
                bind.4 = Some(self.expr(0)?)
            }
            binds.push(bind);
            self.need("]")?;
        }
        Ok(binds)
    }
    fn indices(&mut self) -> Result<Vec<Expr>> {
        let mut ix = vec![];
        while self.eat("[") {
            ix.push(self.expr(0)?);
            self.need("]")?
        }
        Ok(ix)
    }
    fn body(&mut self) -> Result<Vec<Stmt>> {
        if self.s() == "{" {
            self.block()
        } else {
            Ok(vec![self.stmt()?])
        }
    }
    fn args(&mut self) -> Result<Vec<Expr>> {
        self.need("(")?;
        let mut args = vec![];
        if !self.eat(")") {
            loop {
                args.push(self.expr(0)?);
                if self.eat(")") {
                    break;
                }
                self.need(",")?
            }
        }
        Ok(args)
    }
    fn stmt(&mut self) -> Result<Stmt> {
        let local = self.eat("local");
        let mark = self.pos;
        let t = self.ident()?;
        let action = match t.s.as_str() {
            "for" => {
                let b = self.binders()?;
                if b.is_empty() {
                    return Err(self.err("expected loop bindings"));
                }
                return Ok(Stmt(t, Action::For(b, self.body()?)));
            }
            _ if local && self.s() == ";" => Action::Declare,
            "with" => {
                self.need("(")?;
                let var = self.ident()?.s;
                let value = if self.eat("=") {
                    Some(self.expr(0)?)
                } else {
                    None
                };
                self.need(")")?;
                return Ok(Stmt(t, Action::With(var, value, self.body()?)));
            }
            "do" => {
                let body = self.body()?;
                self.need("while")?;
                self.need("(")?;
                let condition = self.expr(0)?;
                self.need(")")?;
                Action::While(condition, body, true)
            }
            "if" | "while" => {
                self.need("(")?;
                let e = self.expr(0)?;
                self.need(")")?;
                let body = self.body()?;
                let a = if t.s == "while" {
                    Action::While(e, body, false)
                } else {
                    let otherwise = if self.eat("else") {
                        self.body()?
                    } else {
                        vec![]
                    };
                    Action::If(e, body, otherwise)
                };
                return Ok(Stmt(t, a));
            }
            "switch" => {
                self.need("(")?;
                let target = self.expr(0)?;
                self.need(")")?;
                self.need("{")?;
                let mut cases = Vec::new();
                let mut default_body = Vec::new();
                while !self.eat("}") {
                    if self.eat("case") {
                        let val = self.expr(0)?;
                        self.need(":")?;
                        let mut stmts = Vec::new();
                        while !matches!(self.s(), "case" | "default" | "}" | "<end>") {
                            stmts.push(self.stmt()?);
                        }
                        cases.push((val, stmts));
                    } else if self.eat("default") {
                        self.need(":")?;
                        while !matches!(self.s(), "case" | "default" | "}" | "<end>") {
                            default_body.push(self.stmt()?);
                        }
                    } else {
                        return Err(self.err("expected 'case' or 'default'"));
                    }
                }
                return Ok(Stmt(t, Action::Switch(target, cases, default_body)));
            }
            "try" => {
                let try_body = self.block()?;
                self.need("catch")?;
                let err_var = if self.eat("(") {
                    let v = self.ident()?.s;
                    self.need(")")?;
                    v
                } else {
                    String::new()
                };
                let catch_body = self.block()?;
                return Ok(Stmt(t, Action::TryCatch(try_body, err_var, catch_body)));
            }
            "return" => Action::Return(if self.s() == ";" {
                None
            } else {
                Some(self.expr(0)?)
            }),
            "throw" => Action::Throw(self.expr(0)?),
            "break" => Action::Break,
            "continue" => Action::Continue,
            "constraint" | "minimize" | "maximize" => Action::Root(self.expr(0)?),
            _ if matches!(t.s.as_str(), "print" | "println")
                || (self.s() == "."
                    && self
                        .tokens
                        .get(self.pos + 1)
                        .is_some_and(|v| matches!(v.s.as_str(), "print" | "println"))) =>
            {
                let (dst, line) = if self.eat(".") {
                    (Some(t.s.clone()), self.take().s == "println")
                } else {
                    (None, t.s == "println")
                };
                Action::Print(dst, line, self.binders()?, self.args()?)
            }
            _ if self.s() == "."
                && self
                    .tokens
                    .get(self.pos + 1)
                    .is_some_and(|t| t.s == "value")
                && self.tokens.get(self.pos + 2).is_some_and(|t| t.s == "=") =>
            {
                self.need(".")?;
                self.need("value")?;
                self.need("=")?;
                Action::Initial(vec![], self.expr(0)?)
            }
            _ if self.s() == "." && self.tokens.get(self.pos + 2).is_some_and(|t| t.s == "=") => {
                self.need(".")?;
                let field = self.ident()?.s;
                self.need("=")?;
                Action::SetField(field, self.expr(0)?)
            }
            _ if matches!(self.s(), "++" | "--") => {
                let inc = self.take().s == "++";
                Action::Assign(
                    vec![],
                    if inc { "+=" } else { "-=" }.into(),
                    Expr(t.clone(), Kind::Number(1.0)),
                    false,
                )
            }
            _ if matches!(self.s(), "(" | ".") => {
                self.pos = mark;
                Action::Eval(self.expr(0)?)
            }
            _ => {
                let mut bind = vec![];
                let mut ix = vec![];
                while self.s() == "[" {
                    let bs = self.binders()?;
                    if bs.is_empty() {
                        self.take();
                        ix.push(self.expr(0)?);
                        self.need("]")?
                    } else {
                        for b in bs {
                            ix.push(Expr(
                                Token {
                                    s: b.0.clone(),
                                    at: t.at,
                                },
                                Kind::Name(vec![]),
                            ));
                            bind.push(b)
                        }
                    }
                }
                if bind.is_empty() && self.eat(".") {
                    self.need("value")?;
                    self.need("=")?;
                    let e = self.expr(0)?;
                    self.need(";")?;
                    return Ok(Stmt(t, Action::Initial(ix, e)));
                }
                if !matches!(self.s(), "=" | "<-" | "+=" | "-=" | "*=" | "/=" | "%=") {
                    return Err(self.err("expected assignment"));
                }
                let op = self.take().s;
                let assign = Action::Assign(ix, op, self.expr(0)?, local);
                if bind.is_empty() {
                    assign
                } else {
                    Action::For(bind, vec![Stmt(t.clone(), assign)])
                }
            }
        };
        self.need(";")?;
        Ok(Stmt(t, action))
    }
    fn expr(&mut self, min: u8) -> Result<Expr> {
        let mut lhs = self.primary()?;
        loop {
            if self.eat(".") {
                let t = self.ident()?;
                let args = if self.s() == "(" {
                    Some(self.args()?)
                } else {
                    None
                };
                lhs = Expr(t.clone(), Kind::Member(Box::new(lhs), t.s, args));
            } else if self.eat("[") {
                let i = self.expr(0)?;
                self.need("]")?;
                lhs = Expr(i.0.clone(), Kind::Index(Box::new(lhs), Box::new(i)));
            } else {
                break;
            }
        }
        loop {
            let prec = match self.s() {
                "?" => 1,
                "||" => 2,
                "&&" => 3,
                "==" | "!=" => 4,
                "<" | ">" | "<=" | ">=" | "in" => 5,
                "+" | "-" => 6,
                "*" | "/" | "%" => 7,
                _ => break,
            };
            if prec < min {
                break;
            }
            let op = self.take();
            let args = if op.s == "?" {
                let yes = self.expr(0)?;
                self.need(":")?;
                vec![lhs, yes, self.expr(1)?]
            } else {
                vec![lhs, self.expr(prec + 1)?]
            };
            lhs = Expr(op.clone(), Kind::Call(op.s, args))
        }
        Ok(lhs)
    }
    fn primary(&mut self) -> Result<Expr> {
        let t = self.take();
        let kind = match t.s.as_str() {
            "(" => {
                // Check for multi-arg lambda `(a, b) => expr` or `() => expr`!
                let save = self.pos;
                let mut params = Vec::new();
                let mut is_lambda = false;
                if self.eat(")") {
                    if self.eat("=>") {
                        is_lambda = true;
                    }
                } else {
                    let mut ok_params = true;
                    loop {
                        if let Ok(id) = self.ident() {
                            params.push(id.s);
                            if self.eat(")") {
                                break;
                            }
                            if !self.eat(",") {
                                ok_params = false;
                                break;
                            }
                        } else {
                            ok_params = false;
                            break;
                        }
                    }
                    if ok_params && self.eat("=>") {
                        is_lambda = true;
                    }
                }
                if is_lambda {
                    let body = self.expr(0)?;
                    return Ok(Expr(t, Kind::Lambda(params, Rc::new(body))));
                }
                self.pos = save;
                let e = self.expr(0)?;
                self.need(")")?;
                return Ok(e);
            }
            "-" | "!" | "+" => {
                let e = self.expr(8)?;
                if t.s == "+" {
                    return Ok(e);
                }
                Kind::Call(if t.s == "-" { "neg".into() } else { "!".into() }, vec![e])
            }
            "{" => {
                if self.eat("}") {
                    Kind::Array(vec![])
                } else {
                    let first = self.expr(0)?;
                    if self.eat(":") {
                        // Map literal `{ k1: v1, k2: v2, ... }`!
                        let mut pairs = vec![(first, self.expr(0)?)];
                        while self.eat(",") {
                            if self.s() == "}" {
                                break;
                            }
                            let k = self.expr(0)?;
                            self.need(":")?;
                            let v = self.expr(0)?;
                            pairs.push((k, v));
                        }
                        self.need("}")?;
                        Kind::MapLit(pairs)
                    } else {
                        let mut a = vec![first];
                        while self.eat(",") {
                            if self.s() == "}" {
                                break;
                            }
                            a.push(self.expr(0)?);
                        }
                        self.need("}")?;
                        Kind::Array(a)
                    }
                }
            }
            "true" => Kind::Number(1.0),
            "false" => Kind::Number(0.0),
            s if s.starts_with('"') => Kind::Text(
                serde_json::from_str(s).map_err(|e| format!("{}: invalid string {e}", t.at))?,
            ),
            s if s.as_bytes()[0].is_ascii_digit() => Kind::Number(
                s.parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .ok_or_else(|| format!("{}: invalid number", t.at))?,
            ),
            s if s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') => {
                // Single-arg lambda `x => expr`!
                if self.eat("=>") {
                    let pname = s.to_owned();
                    let body = self.expr(0)?;
                    return Ok(Expr(t, Kind::Lambda(vec![pname], Rc::new(body))));
                }
                let b = self.binders()?;
                if !b.is_empty() {
                    self.need("(")?;
                    let body = self.expr(0)?;
                    self.need(")")?;
                    Kind::Reduce(b, Box::new(body))
                } else if self.eat("(") {
                    if self.eat(")") {
                        Kind::Call(s.into(), vec![])
                    } else {
                        let first = self.expr(0)?;
                        if matches!(self.s(), ".." | "...") {
                            let mut bind = self.range(String::new(), first)?;
                            self.need(",")?;
                            if s == "array" && self.eat("(") {
                                bind.0 = self.ident()?.s;
                                self.need(",")?;
                                let prev = self.ident()?.s;
                                if prev == bind.0 {
                                    return Err(self.err("duplicate scan parameter"));
                                }
                                self.need(")")?;
                                self.need("=>")?;
                                let body = self.expr(0)?;
                                let seed = if self.eat(",") {
                                    self.expr(0)?
                                } else {
                                    Expr(t.clone(), Kind::Number(0.))
                                };
                                self.need(")")?;
                                return Ok(Expr(
                                    t,
                                    Kind::Scan(
                                        Box::new(bind),
                                        prev,
                                        Box::new(body),
                                        Box::new(seed),
                                    ),
                                ));
                            }
                            bind.0 = self.ident()?.s;
                            self.need("=>")?;
                            let body = self.expr(0)?;
                            self.need(")")?;
                            Kind::Reduce(vec![bind], Box::new(body))
                        } else if self.s() == ","
                            && self.tokens.get(self.pos + 2).is_some_and(|t| t.s == "=>")
                        {
                            self.take();
                            let key = self.ident()?.s;
                            self.need("=>")?;
                            let body = self.expr(0)?;
                            self.need(")")?;
                            Kind::Members(Box::new(first), key, Box::new(body))
                        } else {
                            let mut args = vec![first];
                            while self.eat(",") {
                                args.push(self.expr(0)?)
                            }
                            self.need(")")?;
                            Kind::Call(s.into(), args)
                        }
                    }
                } else {
                    Kind::Name(self.indices()?)
                }
            }
            _ => return Err(format!("{}: expected expression, got '{}'", t.at, t.s)),
        };
        Ok(Expr(t, kind))
    }
}
