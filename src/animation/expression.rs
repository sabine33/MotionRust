use anyhow::{bail, Result};
use std::collections::BTreeMap;

/// Deterministic context of variables available to animation expressions.
#[derive(Debug, Clone, Default)]
pub struct ExpressionContext {
    pub vars: BTreeMap<String, f64>,
}

impl ExpressionContext {
    pub fn set(&mut self, name: impl Into<String>, value: f64) {
        self.vars.insert(name.into(), value);
    }

    pub fn get(&self, name: &str) -> Option<f64> {
        self.vars.get(name).copied()
    }

    /// Merge derived audio channels (`audio.*` and the bare aliases
    /// `mouth_open`/`energy`/…) into this context, so expressions can react to
    /// the voice track — e.g. `-4*audio.energy`.
    pub fn merge_audio_channels(&mut self, channels: &AudioChannels) {
        self.set("audio.energy", channels.energy as f64);
        self.set("audio.mouth_open", channels.mouth_open as f64);
        self.set("audio.mouth_wide", channels.mouth_wide as f64);
        self.set("audio.mouth_round", channels.mouth_round as f64);
        // Bare aliases read more naturally in expressions.
        self.set("energy", channels.energy as f64);
        self.set("mouth_open", channels.mouth_open as f64);
        self.set("mouth_wide", channels.mouth_wide as f64);
        self.set("mouth_round", channels.mouth_round as f64);
    }
}

/// Per-frame audio-derived channels available to expressions and rigs.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AudioChannels {
    pub energy: f32,
    pub mouth_open: f32,
    pub mouth_wide: f32,
    pub mouth_round: f32,
}

/// Maximum nested user-function call depth (guards against runaway recursion).
const MAX_CALL_DEPTH: usize = 64;
/// Maximum evaluation steps per expression evaluation.
const MAX_STEPS: usize = 200_000;

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    Bang,
    Question,
    Colon,
    Comma,
    LParen,
    RParen,
    LBrace,
    RBrace,
    Semicolon,
    Assign,
    EqEq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    AndAnd,
    OrOr,
}

fn tokenize(input: &str) -> Result<Vec<Token>> {
    let chars: Vec<char> = input.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        // `#` starts a comment that runs to the end of the line.
        if c == '#' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit())
        {
            let start = i;
            i += 1;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            // Optional scientific notation (1e-3, 2.5E+4).
            if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
                let mut j = i + 1;
                if j < chars.len() && (chars[j] == '+' || chars[j] == '-') {
                    j += 1;
                }
                if j < chars.len() && chars[j].is_ascii_digit() {
                    let exp_start = i;
                    i = j;
                    while i < chars.len() && chars[i].is_ascii_digit() {
                        i += 1;
                    }
                    let _ = exp_start;
                }
            }
            let num_str: String = chars[start..i].iter().collect();
            let val: f64 = num_str
                .parse()
                .map_err(|_| anyhow::anyhow!("invalid number '{num_str}' in expression"))?;
            tokens.push(Token::Number(val));
            continue;
        }
        if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            i += 1;
            while i < chars.len()
                && (chars[i].is_ascii_alphanumeric() || chars[i] == '_' || chars[i] == '.')
            {
                i += 1;
            }
            let ident: String = chars[start..i].iter().collect();
            tokens.push(Token::Ident(ident));
            continue;
        }
        let next = chars.get(i + 1).copied();
        match (c, next) {
            ('=', Some('=')) => {
                tokens.push(Token::EqEq);
                i += 2;
            }
            ('!', Some('=')) => {
                tokens.push(Token::NotEq);
                i += 2;
            }
            ('<', Some('=')) => {
                tokens.push(Token::Le);
                i += 2;
            }
            ('>', Some('=')) => {
                tokens.push(Token::Ge);
                i += 2;
            }
            ('&', Some('&')) => {
                tokens.push(Token::AndAnd);
                i += 2;
            }
            ('|', Some('|')) => {
                tokens.push(Token::OrOr);
                i += 2;
            }
            ('=', _) => {
                tokens.push(Token::Assign);
                i += 1;
            }
            ('+', _) => {
                tokens.push(Token::Plus);
                i += 1;
            }
            ('-', _) => {
                tokens.push(Token::Minus);
                i += 1;
            }
            ('*', _) => {
                tokens.push(Token::Star);
                i += 1;
            }
            ('/', _) => {
                tokens.push(Token::Slash);
                i += 1;
            }
            ('%', _) => {
                tokens.push(Token::Percent);
                i += 1;
            }
            ('^', _) => {
                tokens.push(Token::Caret);
                i += 1;
            }
            ('!', _) => {
                tokens.push(Token::Bang);
                i += 1;
            }
            ('?', _) => {
                tokens.push(Token::Question);
                i += 1;
            }
            (':', _) => {
                tokens.push(Token::Colon);
                i += 1;
            }
            (',', _) => {
                tokens.push(Token::Comma);
                i += 1;
            }
            ('(', _) => {
                tokens.push(Token::LParen);
                i += 1;
            }
            (')', _) => {
                tokens.push(Token::RParen);
                i += 1;
            }
            ('{', _) => {
                tokens.push(Token::LBrace);
                i += 1;
            }
            ('}', _) => {
                tokens.push(Token::RBrace);
                i += 1;
            }
            (';', _) => {
                tokens.push(Token::Semicolon);
                i += 1;
            }
            ('<', _) => {
                tokens.push(Token::Lt);
                i += 1;
            }
            ('>', _) => {
                tokens.push(Token::Gt);
                i += 1;
            }
            _ => bail!("unexpected character '{c}' in expression '{input}'"),
        }
    }
    Ok(tokens)
}

/// A local `let` binding inside a block.
#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    Let { name: String, value: Expr },
}

/// A user-defined function (`fn name(a, b) = body`).
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDef {
    pub name: String,
    pub params: Vec<String>,
    pub body: Expr,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Number(f64),
    Var(String),
    UnaryNeg(Box<Expr>),
    UnaryNot(Box<Expr>),
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Ternary {
        cond: Box<Expr>,
        then_expr: Box<Expr>,
        else_expr: Box<Expr>,
    },
    Call {
        name: String,
        args: Vec<Expr>,
    },
    /// `{ let a = 1; let b = 2; a + b }` — a scoped sequence of bindings
    /// followed by a result expression.
    Block {
        statements: Vec<Stmt>,
        result: Box<Expr>,
    },
    /// `if cond { .. } else { .. }` / `if (cond) a else b`.
    If {
        cond: Box<Expr>,
        then_expr: Box<Expr>,
        else_expr: Option<Box<Expr>>,
    },
    /// A complete script: zero or more function definitions plus a body.
    Program {
        functions: Vec<FunctionDef>,
        body: Box<Expr>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

/// Parses an arithmetic/math expression (or script) into a reusable AST.
///
/// Supports `let` bindings, `{ ... }` blocks, `if ... else ...`, user-defined
/// functions (`fn f(x) = x * 2; f(3)`) and the ternary operator.
pub fn parse_expression(input: &str) -> Result<Expr> {
    let tokens = tokenize(input)?;
    let mut parser = Parser { tokens, pos: 0 };
    let mut functions = Vec::new();
    while let Some(Token::Ident(kw)) = parser.peek() {
        if kw == "fn" || kw == "function" {
            functions.push(parser.parse_function_def()?);
        } else {
            break;
        }
    }
    let body = parser.parse_block_body(true)?;
    if parser.pos < parser.tokens.len() {
        bail!("unexpected trailing token in expression '{input}'");
    }
    Ok(Expr::Program {
        functions,
        body: Box::new(body),
    })
}

/// Evaluates an expression string directly against `ctx`.
pub fn eval_expression_str(input: &str, ctx: &ExpressionContext) -> Result<f64> {
    let expr = parse_expression(input)?;
    eval_expr(&expr, ctx)
}

pub fn eval_expr(expr: &Expr, ctx: &ExpressionContext) -> Result<f64> {
    let mut evaluator = Evaluator::new(ctx);
    let mut env = BTreeMap::new();
    evaluator.eval(expr, &mut env)
}

struct Evaluator<'a> {
    ctx: &'a ExpressionContext,
    functions: BTreeMap<String, FunctionDef>,
    steps: usize,
}

impl<'a> Evaluator<'a> {
    fn new(ctx: &'a ExpressionContext) -> Self {
        Self {
            ctx,
            functions: BTreeMap::new(),
            steps: 0,
        }
    }

    fn tick(&mut self) -> Result<()> {
        self.steps += 1;
        if self.steps > MAX_STEPS {
            bail!("expression exceeded maximum evaluation steps (possible infinite recursion)");
        }
        Ok(())
    }

    fn eval(&mut self, expr: &Expr, env: &mut BTreeMap<String, f64>) -> Result<f64> {
        self.tick()?;
        match expr {
            Expr::Number(n) => Ok(*n),
            Expr::Var(name) => match name.as_str() {
                "pi" | "PI" => Ok(std::f64::consts::PI),
                "tau" | "TAU" => Ok(std::f64::consts::TAU),
                "e" | "E" => Ok(std::f64::consts::E),
                other => {
                    if let Some(v) = env.get(other) {
                        return Ok(*v);
                    }
                    self.ctx
                        .get(other)
                        .ok_or_else(|| anyhow::anyhow!("unknown variable '{other}' in expression"))
                }
            },
            Expr::UnaryNeg(inner) => Ok(-self.eval(inner, env)?),
            Expr::UnaryNot(inner) => Ok(if self.eval(inner, env)? == 0.0 {
                1.0
            } else {
                0.0
            }),
            Expr::Binary { op, lhs, rhs } => {
                let l = self.eval(lhs, env)?;
                let r = self.eval(rhs, env)?;
                Ok(match op {
                    BinOp::Add => l + r,
                    BinOp::Sub => l - r,
                    BinOp::Mul => l * r,
                    BinOp::Div => {
                        if r.abs() < 1e-12 {
                            0.0
                        } else {
                            l / r
                        }
                    }
                    BinOp::Rem => {
                        if r.abs() < 1e-12 {
                            0.0
                        } else {
                            l % r
                        }
                    }
                    BinOp::Pow => l.powf(r),
                    BinOp::Eq => {
                        if (l - r).abs() < 1e-9 {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    BinOp::Ne => {
                        if (l - r).abs() >= 1e-9 {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    BinOp::Lt => {
                        if l < r {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    BinOp::Le => {
                        if l <= r {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    BinOp::Gt => {
                        if l > r {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    BinOp::Ge => {
                        if l >= r {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    BinOp::And => {
                        if l != 0.0 && r != 0.0 {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    BinOp::Or => {
                        if l != 0.0 || r != 0.0 {
                            1.0
                        } else {
                            0.0
                        }
                    }
                })
            }
            Expr::Ternary {
                cond,
                then_expr,
                else_expr,
            } => {
                if self.eval(cond, env)? != 0.0 {
                    self.eval(then_expr, env)
                } else {
                    self.eval(else_expr, env)
                }
            }
            Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                if self.eval(cond, env)? != 0.0 {
                    self.eval(then_expr, env)
                } else if let Some(e) = else_expr {
                    self.eval(e, env)
                } else {
                    Ok(0.0)
                }
            }
            Expr::Block { statements, result } => {
                // Blocks get a child scope so `let` bindings never leak out.
                let mut scope = env.clone();
                for stmt in statements {
                    match stmt {
                        Stmt::Let { name, value } => {
                            let v = self.eval(value, &mut scope)?;
                            scope.insert(name.clone(), v);
                        }
                    }
                }
                self.eval(result, &mut scope)
            }
            Expr::Program { functions, body } => {
                let mut scope = env.clone();
                let mut prev_functions = std::mem::take(&mut self.functions);
                // Nested programs inherit outer definitions, then add their own.
                for f in prev_functions.values() {
                    self.functions.insert(f.name.clone(), f.clone());
                }
                for f in functions {
                    self.functions.insert(f.name.clone(), f.clone());
                }
                let out = self.eval(body, &mut scope);
                self.functions = prev_functions;
                prev_functions = BTreeMap::new();
                let _ = prev_functions;
                out
            }
            Expr::Call { name, args } => {
                if let Some(f) = self.functions.get(name).cloned() {
                    if f.params.len() != args.len() {
                        bail!(
                            "function '{name}' expects {} argument(s), got {}",
                            f.params.len(),
                            args.len()
                        );
                    }
                    let mut vals = Vec::with_capacity(args.len());
                    for a in args {
                        vals.push(self.eval(a, env)?);
                    }
                    if self.steps > MAX_STEPS * 4 {
                        bail!("function '{name}' recursion limit exceeded");
                    }
                    // Depth is bounded by the step budget plus an explicit
                    // depth counter stored in a child scope.
                    let depth = env.get("__depth").copied().unwrap_or(0.0) as usize;
                    if depth >= MAX_CALL_DEPTH {
                        bail!("function '{name}' recursion depth limit exceeded");
                    }
                    let mut scope = BTreeMap::new();
                    scope.insert("__depth".to_string(), (depth + 1) as f64);
                    for (p, v) in f.params.iter().zip(vals) {
                        scope.insert(p.clone(), v);
                    }
                    return self.eval(&f.body, &mut scope);
                }
                let mut vals = Vec::with_capacity(args.len());
                for a in args {
                    vals.push(self.eval(a, env)?);
                }
                eval_builtin(name, &vals)
            }
        }
    }
}

/// Deterministic 1D hash in [0, 1).
fn hash_unit(n: f64) -> f64 {
    let x = (n * 12.9898 + 0.12345).sin() * 43758.5453123;
    x - x.floor()
}

/// Deterministic 2D hash in [0, 1).
fn hash_unit2(x: f64, y: f64) -> f64 {
    let v = (x * 127.1 + y * 311.7).sin() * 43758.5453123;
    v - v.floor()
}

/// Deterministic 2D value noise in [-1, 1] with smooth interpolation.
fn value_noise2(x: f64, y: f64) -> f64 {
    let x0 = x.floor();
    let y0 = y.floor();
    let fx = x - x0;
    let fy = y - y0;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash_unit2(x0, y0);
    let b = hash_unit2(x0 + 1.0, y0);
    let c = hash_unit2(x0, y0 + 1.0);
    let d = hash_unit2(x0 + 1.0, y0 + 1.0);
    let top = a + (b - a) * ux;
    let bottom = c + (d - c) * ux;
    (top + (bottom - top) * uy) * 2.0 - 1.0
}

fn eval_builtin(name: &str, args: &[f64]) -> Result<f64> {
    let need = |n: usize| -> Result<()> {
        if args.len() != n {
            bail!(
                "function '{name}' expects {n} argument(s), got {}",
                args.len()
            );
        }
        Ok(())
    };
    match name {
        "sin" => {
            need(1)?;
            Ok(args[0].sin())
        }
        "cos" => {
            need(1)?;
            Ok(args[0].cos())
        }
        "tan" => {
            need(1)?;
            Ok(args[0].tan())
        }
        "asin" => {
            need(1)?;
            Ok(args[0].clamp(-1.0, 1.0).asin())
        }
        "acos" => {
            need(1)?;
            Ok(args[0].clamp(-1.0, 1.0).acos())
        }
        "atan" => {
            need(1)?;
            Ok(args[0].atan())
        }
        "atan2" => {
            need(2)?;
            Ok(args[0].atan2(args[1]))
        }
        "abs" => {
            need(1)?;
            Ok(args[0].abs())
        }
        "sign" => {
            need(1)?;
            Ok(if args[0] > 0.0 {
                1.0
            } else if args[0] < 0.0 {
                -1.0
            } else {
                0.0
            })
        }
        "floor" => {
            need(1)?;
            Ok(args[0].floor())
        }
        "ceil" => {
            need(1)?;
            Ok(args[0].ceil())
        }
        "round" => {
            need(1)?;
            Ok(args[0].round())
        }
        "trunc" => {
            need(1)?;
            Ok(args[0].trunc())
        }
        "fract" => {
            need(1)?;
            Ok(args[0] - args[0].floor())
        }
        "sqrt" => {
            need(1)?;
            Ok(args[0].max(0.0).sqrt())
        }
        "hypot" => {
            need(2)?;
            Ok(args[0].hypot(args[1]))
        }
        "dist" => {
            need(4)?;
            Ok((args[2] - args[0]).hypot(args[3] - args[1]))
        }
        "exp" => {
            need(1)?;
            Ok(args[0].exp())
        }
        "exp2" => {
            need(1)?;
            Ok(args[0].exp2())
        }
        "log" => {
            need(1)?;
            Ok(args[0].max(1e-300).ln())
        }
        "log10" => {
            need(1)?;
            Ok(args[0].max(1e-300).log10())
        }
        "log2" => {
            need(1)?;
            Ok(args[0].max(1e-300).log2())
        }
        "deg" => {
            need(1)?;
            Ok(args[0].to_degrees())
        }
        "rad" => {
            need(1)?;
            Ok(args[0].to_radians())
        }
        "min" => {
            if args.len() < 2 {
                bail!(
                    "function 'min' expects at least 2 argument(s), got {}",
                    args.len()
                );
            }
            Ok(args.iter().copied().fold(f64::INFINITY, f64::min))
        }
        "max" => {
            if args.len() < 2 {
                bail!(
                    "function 'max' expects at least 2 argument(s), got {}",
                    args.len()
                );
            }
            Ok(args.iter().copied().fold(f64::NEG_INFINITY, f64::max))
        }
        "pow" => {
            need(2)?;
            Ok(args[0].powf(args[1]))
        }
        "clamp" => {
            need(3)?;
            Ok(args[0].clamp(args[1], args[2]))
        }
        "clamp01" => {
            need(1)?;
            Ok(args[0].clamp(0.0, 1.0))
        }
        "lerp" => {
            need(3)?;
            Ok(args[0] + (args[1] - args[0]) * args[2])
        }
        "remap" => {
            need(5)?;
            let (x, a, b, c, d) = (args[0], args[1], args[2], args[3], args[4]);
            let denom = (b - a).abs().max(1e-9);
            let t = ((x - a) / if b < a { -denom } else { denom }).clamp(0.0, 1.0);
            Ok(c + (d - c) * t)
        }
        "step" => {
            need(2)?;
            Ok(if args[1] >= args[0] { 1.0 } else { 0.0 })
        }
        "smoothstep" => {
            need(3)?;
            let denom = (args[1] - args[0]).abs().max(1e-9);
            let t = ((args[2] - args[0]) / denom).clamp(0.0, 1.0);
            Ok(t * t * (3.0 - 2.0 * t))
        }
        "ease_in" => {
            need(1)?;
            let x = args[0].clamp(0.0, 1.0);
            Ok(x * x * x)
        }
        "ease_out" => {
            need(1)?;
            let x = 1.0 - args[0].clamp(0.0, 1.0);
            Ok(1.0 - x * x * x)
        }
        "ease_in_out" => {
            need(1)?;
            let x = args[0].clamp(0.0, 1.0);
            Ok(if x < 0.5 {
                4.0 * x * x * x
            } else {
                1.0 - (-2.0 * x + 2.0).powi(3) / 2.0
            })
        }
        "mod" => {
            need(2)?;
            let m = args[1];
            if m.abs() < 1e-12 {
                Ok(0.0)
            } else {
                Ok(args[0].rem_euclid(m))
            }
        }
        "wrap" => {
            need(3)?;
            let (x, lo, hi) = (args[0], args[1], args[2]);
            let span = hi - lo;
            if span.abs() < 1e-12 {
                Ok(lo)
            } else {
                Ok(lo + (x - lo).rem_euclid(span))
            }
        }
        "pingpong" => {
            need(2)?;
            let x = args[0].abs();
            let len = args[1].abs().max(1e-9);
            let t = x.rem_euclid(2.0 * len);
            Ok(if t <= len { t } else { 2.0 * len - t })
        }
        "hash" | "rand" | "random" => {
            if args.is_empty() || args.len() > 3 {
                bail!(
                    "function '{name}' expects 1 to 3 argument(s), got {}",
                    args.len()
                );
            }
            let mut v = hash_unit(args[0]);
            if args.len() >= 2 {
                v = hash_unit2(args[0] + v * 0.0, args[1]);
            }
            if args.len() == 3 {
                v = hash_unit2(args[1] + 17.17, args[2] + 3.7).mul_add(0.5, v * 0.5);
            }
            Ok(v)
        }
        "hash2" => {
            need(2)?;
            Ok(hash_unit2(args[0], args[1]))
        }
        "noise" => {
            need(1)?;
            // Deterministic 1D value noise in [-1.0, 1.0]
            let x = args[0];
            let i0 = x.floor();
            let f = x - i0;
            let u = f * f * (3.0 - 2.0 * f);
            let hash = |n: f64| -> f64 { ((n * 12.9898).sin() * 43758.5453).fract() * 2.0 - 1.0 };
            let a = hash(i0);
            let b = hash(i0 + 1.0);
            Ok(a + (b - a) * u)
        }
        "noise2" => {
            need(2)?;
            Ok(value_noise2(args[0], args[1]))
        }
        "fbm" => {
            if args.is_empty() || args.len() > 2 {
                bail!(
                    "function 'fbm' expects 1 or 2 argument(s), got {}",
                    args.len()
                );
            }
            let octaves = if args.len() == 2 {
                args[1].round().clamp(1.0, 12.0) as u32
            } else {
                4
            };
            let x = args[0];
            let mut amp = 0.5;
            let mut freq = 1.0;
            let mut sum = 0.0;
            let mut norm = 0.0;
            for _ in 0..octaves {
                sum += amp * value_noise2(x * freq, freq * 1.7);
                norm += amp;
                amp *= 0.5;
                freq *= 2.0;
            }
            Ok(if norm > 0.0 { sum / norm } else { 0.0 })
        }
        _ => bail!("unknown function '{name}' in expression"),
    }
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn peek_ident(&self, word: &str) -> bool {
        matches!(self.peek(), Some(Token::Ident(s)) if s == word)
    }

    fn next(&mut self) -> Option<Token> {
        let t = self.tokens.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn parse_function_def(&mut self) -> Result<FunctionDef> {
        // Consume `fn` / `function` keyword.
        self.next();
        let name = match self.next() {
            Some(Token::Ident(n)) => n,
            other => bail!("expected function name after 'fn', got {other:?}"),
        };
        if !matches!(self.next(), Some(Token::LParen)) {
            bail!("expected '(' after function name '{name}'");
        }
        let mut params = Vec::new();
        if !matches!(self.peek(), Some(Token::RParen)) {
            loop {
                match self.next() {
                    Some(Token::Ident(p)) => params.push(p),
                    other => bail!("expected parameter name in function '{name}', got {other:?}"),
                }
                if matches!(self.peek(), Some(Token::Comma)) {
                    self.next();
                } else {
                    break;
                }
            }
        }
        if !matches!(self.next(), Some(Token::RParen)) {
            bail!("expected ')' after parameters of function '{name}'");
        }
        if !matches!(self.next(), Some(Token::Assign)) {
            bail!("expected '=' after function signature '{name}'");
        }
        // Function body: a block or an expression.
        let body = if matches!(self.peek(), Some(Token::LBrace)) {
            self.parse_block()?
        } else {
            self.parse_ternary()?
        };
        if matches!(self.peek(), Some(Token::Semicolon)) {
            self.next();
        }
        Ok(FunctionDef { name, params, body })
    }

    /// Parses zero or more `let` statements followed by a result expression.
    /// When `top_level` is true the sequence runs to EOF; otherwise it ends at `}`.
    fn parse_block_body(&mut self, top_level: bool) -> Result<Expr> {
        let mut statements = Vec::new();
        loop {
            if self.peek_ident("let") {
                self.next();
                let name = match self.next() {
                    Some(Token::Ident(n)) => n,
                    other => bail!("expected variable name after 'let', got {other:?}"),
                };
                if name.contains('.') {
                    bail!("invalid 'let' variable name '{name}'");
                }
                if !matches!(self.next(), Some(Token::Assign)) {
                    bail!("expected '=' after 'let {name}'");
                }
                let value = self.parse_ternary()?;
                statements.push(Stmt::Let { name, value });
                if matches!(self.peek(), Some(Token::Semicolon)) {
                    self.next();
                } else if !top_level && !matches!(self.peek(), Some(Token::RBrace)) {
                    bail!("expected ';' after 'let' binding");
                }
                continue;
            }
            break;
        }
        let at_end = if top_level {
            self.pos >= self.tokens.len()
        } else {
            matches!(self.peek(), Some(Token::RBrace))
        };
        if at_end {
            if top_level && statements.is_empty() {
                bail!("empty expression");
            }
            return Ok(Expr::Block {
                statements,
                result: Box::new(Expr::Number(0.0)),
            });
        }
        let result = self.parse_ternary()?;
        if statements.is_empty() {
            // Avoid an extra block wrapper for plain expressions so simple
            // expressions keep a minimal AST shape.
            return Ok(result);
        }
        Ok(Expr::Block {
            statements,
            result: Box::new(result),
        })
    }

    fn parse_block(&mut self) -> Result<Expr> {
        if !matches!(self.next(), Some(Token::LBrace)) {
            bail!("expected '{{'");
        }
        let body = self.parse_block_body(false)?;
        if !matches!(self.next(), Some(Token::RBrace)) {
            bail!("expected '}}' to close block");
        }
        Ok(body)
    }

    fn parse_ternary(&mut self) -> Result<Expr> {
        let cond = self.parse_or()?;
        if matches!(self.peek(), Some(Token::Question)) {
            self.next();
            let then_expr = self.parse_ternary()?;
            if !matches!(self.next(), Some(Token::Colon)) {
                bail!("expected ':' in ternary expression");
            }
            let else_expr = self.parse_ternary()?;
            Ok(Expr::Ternary {
                cond: Box::new(cond),
                then_expr: Box::new(then_expr),
                else_expr: Box::new(else_expr),
            })
        } else {
            Ok(cond)
        }
    }

    fn parse_or(&mut self) -> Result<Expr> {
        let mut lhs = self.parse_and()?;
        while matches!(self.peek(), Some(Token::OrOr)) {
            self.next();
            let rhs = self.parse_and()?;
            lhs = Expr::Binary {
                op: BinOp::Or,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_and(&mut self) -> Result<Expr> {
        let mut lhs = self.parse_eq()?;
        while matches!(self.peek(), Some(Token::AndAnd)) {
            self.next();
            let rhs = self.parse_eq()?;
            lhs = Expr::Binary {
                op: BinOp::And,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_eq(&mut self) -> Result<Expr> {
        let mut lhs = self.parse_cmp()?;
        while let Some(op) = match self.peek() {
            Some(Token::EqEq) => Some(BinOp::Eq),
            Some(Token::NotEq) => Some(BinOp::Ne),
            _ => None,
        } {
            self.next();
            let rhs = self.parse_cmp()?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_cmp(&mut self) -> Result<Expr> {
        let mut lhs = self.parse_add()?;
        while let Some(op) = match self.peek() {
            Some(Token::Lt) => Some(BinOp::Lt),
            Some(Token::Le) => Some(BinOp::Le),
            Some(Token::Gt) => Some(BinOp::Gt),
            Some(Token::Ge) => Some(BinOp::Ge),
            _ => None,
        } {
            self.next();
            let rhs = self.parse_add()?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_add(&mut self) -> Result<Expr> {
        let mut lhs = self.parse_mul()?;
        while let Some(op) = match self.peek() {
            Some(Token::Plus) => Some(BinOp::Add),
            Some(Token::Minus) => Some(BinOp::Sub),
            _ => None,
        } {
            self.next();
            let rhs = self.parse_mul()?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self) -> Result<Expr> {
        let mut lhs = self.parse_pow()?;
        while let Some(op) = match self.peek() {
            Some(Token::Star) => Some(BinOp::Mul),
            Some(Token::Slash) => Some(BinOp::Div),
            Some(Token::Percent) => Some(BinOp::Rem),
            _ => None,
        } {
            self.next();
            let rhs = self.parse_pow()?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_pow(&mut self) -> Result<Expr> {
        let lhs = self.parse_unary()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.next();
            let rhs = self.parse_pow()?;
            Ok(Expr::Binary {
                op: BinOp::Pow,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            })
        } else {
            Ok(lhs)
        }
    }

    fn parse_unary(&mut self) -> Result<Expr> {
        match self.peek() {
            Some(Token::Minus) => {
                self.next();
                Ok(Expr::UnaryNeg(Box::new(self.parse_unary()?)))
            }
            Some(Token::Bang) => {
                self.next();
                Ok(Expr::UnaryNot(Box::new(self.parse_unary()?)))
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Result<Expr> {
        match self.next() {
            Some(Token::Number(n)) => Ok(Expr::Number(n)),
            Some(Token::Ident(ident)) => {
                if ident == "if" {
                    return self.parse_if();
                }
                if matches!(self.peek(), Some(Token::LParen)) {
                    self.next();
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Some(Token::RParen)) {
                        loop {
                            args.push(self.parse_ternary()?);
                            if matches!(self.peek(), Some(Token::Comma)) {
                                self.next();
                            } else {
                                break;
                            }
                        }
                    }
                    if !matches!(self.next(), Some(Token::RParen)) {
                        bail!("expected ')' after arguments to '{ident}'");
                    }
                    Ok(Expr::Call { name: ident, args })
                } else {
                    Ok(Expr::Var(ident))
                }
            }
            Some(Token::LParen) => {
                let expr = self.parse_ternary()?;
                if !matches!(self.next(), Some(Token::RParen)) {
                    bail!("expected closing ')'");
                }
                Ok(expr)
            }
            Some(Token::LBrace) => {
                // Re-enter block parsing with the opening brace already consumed.
                let body = self.parse_block_body(false)?;
                if !matches!(self.next(), Some(Token::RBrace)) {
                    bail!("expected '}}' to close block");
                }
                Ok(body)
            }
            other => bail!("unexpected token {other:?} in expression"),
        }
    }

    fn parse_if(&mut self) -> Result<Expr> {
        let cond = if matches!(self.peek(), Some(Token::LParen)) {
            self.next();
            let c = self.parse_ternary()?;
            if !matches!(self.next(), Some(Token::RParen)) {
                bail!("expected ')' after if condition");
            }
            c
        } else {
            // Condition runs until the `{` block or `else` keyword.
            self.parse_or()?
        };
        let then_expr = if matches!(self.peek(), Some(Token::LBrace)) {
            self.parse_block()?
        } else {
            self.parse_ternary()?
        };
        let else_expr = if self.peek_ident("else") {
            self.next();
            let e = if matches!(self.peek(), Some(Token::LBrace)) {
                self.parse_block()?
            } else {
                self.parse_ternary()?
            };
            Some(Box::new(e))
        } else if matches!(self.peek(), Some(Token::Ident(s)) if s == "if") {
            // `else if` chain.
            self.next();
            Some(Box::new(self.parse_if()?))
        } else {
            None
        };
        Ok(Expr::If {
            cond: Box::new(cond),
            then_expr: Box::new(then_expr),
            else_expr,
        })
    }
}
