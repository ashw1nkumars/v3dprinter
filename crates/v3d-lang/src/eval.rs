//! Evaluation of the syntax tree into a signed distance field.

use crate::ast::*;
use crate::builtins::{self, signature, Bound, Builtin, Def, CONSTANTS};
use crate::diag::{Diagnostic, Span};
use crate::suggest::closest;
use crate::value::{Kind, Value};
use std::collections::HashMap;
use v3d_core::Sdf;

const MAX_DIAGNOSTICS: usize = 20;

/// The result of compiling a source text.
pub struct Program {
    pub sdf: Sdf,
}

type EResult<T> = Result<T, Diagnostic>;

/// Compile source text into a part, or explain what is wrong.
pub fn compile(src: &str) -> Result<Program, Vec<Diagnostic>> {
    let stmts = crate::parser::parse(src)?;
    let mut ev = Evaluator {
        src,
        env: HashMap::new(),
    };
    let mut errors = Vec::new();
    let mut parts: Vec<Sdf> = Vec::new();
    let mut failed_lets: Vec<String> = Vec::new();
    for stmt in &stmts {
        match stmt {
            Stmt::Let { name, value, .. } => match ev.expr(value) {
                Ok(v) => {
                    ev.env.insert(name.clone(), v);
                }
                Err(d) => {
                    errors.push(d);
                    failed_lets.push(name.clone());
                }
            },
            Stmt::Expr(e) => {
                if mentions_failed(e, &failed_lets) {
                    continue;
                }
                match ev.expr(e) {
                    Ok(Value::Solid(s)) => parts.push(s),
                    Ok(other) => errors.push(
                        ev.diag(
                            e.span,
                            format!("this expression is {}, not a solid", other.describe()),
                            Some(
                                "a part is a solid: use extrude(...) or revolve() on a 2D profile"
                                    .into(),
                            ),
                        ),
                    ),
                    Err(d) => errors.push(d),
                }
            }
        }
        if errors.len() >= MAX_DIAGNOSTICS {
            break;
        }
    }
    if errors.is_empty() && parts.is_empty() {
        let mut d = Diagnostic::new(
            Span::new(src, 0, src.len().min(1)),
            "the program does not produce a part",
        );
        d.hint = Some(
            "end with an expression such as `box(20, 20, 5)`; `let` only gives a name to a value"
                .into(),
        );
        errors.push(d);
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut it = parts.into_iter();
    let first = it.next().expect("at least one part");
    Ok(Program {
        sdf: clip_to_plate(it.fold(first, |acc, s| acc.union(&s))),
    })
}

/// Parts sit on the build plate, so anything below z = 0 is cut away. Without this a smooth
/// blend or an offset of a flat base bulges under the plate and can seal a hole that is
/// drilled from the bottom.
fn clip_to_plate(sdf: Sdf) -> Sdf {
    if sdf.bounds().min.z >= 0.0 {
        return sdf;
    }
    const HALF: f64 = 1.0e5;
    sdf.intersection(
        &Sdf::cuboid(2.0 * HALF, 2.0 * HALF, HALF, 0.0).translate(v3d_core::vec3(
            0.0,
            0.0,
            HALF / 2.0,
        )),
    )
}

/// Names that failed to evaluate are skipped later so one mistake is reported once.
fn mentions_failed(e: &Expr, failed: &[String]) -> bool {
    match &e.kind {
        ExprKind::Var(n) => failed.contains(n),
        ExprKind::Call(c) => c.args.iter().any(|a| mentions_failed(&a.value, failed)),
        ExprKind::List(l) => l.iter().any(|x| mentions_failed(x, failed)),
        ExprKind::Neg(a) => mentions_failed(a, failed),
        ExprKind::Bin(_, a, b) => mentions_failed(a, failed) || mentions_failed(b, failed),
        ExprKind::Pipe(a, c) => {
            mentions_failed(a, failed) || c.args.iter().any(|x| mentions_failed(&x.value, failed))
        }
        ExprKind::Num(_) => false,
    }
}

struct Evaluator<'a> {
    src: &'a str,
    env: HashMap<String, Value>,
}

enum Src<'e> {
    Piped(Value, Range),
    Expr(&'e Expr),
}

impl Src<'_> {
    fn span(&self) -> Range {
        match self {
            Src::Piped(_, r) => *r,
            Src::Expr(e) => e.span,
        }
    }
}

impl Evaluator<'_> {
    fn diag(&self, at: Range, message: String, hint: Option<String>) -> Diagnostic {
        let mut d = Diagnostic::new(Span::new(self.src, at.0, at.1), message);
        d.hint = hint;
        d
    }

    fn mismatch(
        &self,
        at: Range,
        message: String,
        expected: &str,
        actual: &str,
        hint: Option<String>,
    ) -> Diagnostic {
        let mut d = self.diag(at, message, hint);
        d.expected = Some(expected.to_string());
        d.actual = Some(actual.to_string());
        d
    }

    fn expr(&mut self, e: &Expr) -> EResult<Value> {
        match &e.kind {
            ExprKind::Num(v) => Ok(Value::Num(*v)),
            ExprKind::Var(name) => self.variable(name, e.span),
            ExprKind::List(items) => Ok(Value::List(
                items.iter().map(|i| self.expr(i)).collect::<EResult<_>>()?,
            )),
            ExprKind::Neg(a) => match self.expr(a)? {
                Value::Num(v) => Ok(Value::Num(-v)),
                other => Err(self.mismatch(
                    e.span,
                    format!("cannot negate {}", other.describe()),
                    "a number",
                    other.describe(),
                    Some("use `a - b` to subtract solids and `at(...)` to move them".into()),
                )),
            },
            ExprKind::Bin(op, a, b) => {
                let (x, y) = (self.expr(a)?, self.expr(b)?);
                self.binary(*op, x, y, e.span)
            }
            ExprKind::Call(c) => self.call(c, None),
            ExprKind::Pipe(lhs, c) => {
                let v = self.expr(lhs)?;
                self.call(c, Some((v, lhs.span)))
            }
        }
    }

    fn variable(&self, name: &str, at: Range) -> EResult<Value> {
        if let Some(v) = self.env.get(name) {
            return Ok(v.clone());
        }
        if let Some((_, v, _)) = CONSTANTS.iter().find(|(n, _, _)| *n == name) {
            return Ok(Value::Num(*v));
        }
        if builtins::find(name).is_some() {
            return Err(self.diag(
                at,
                format!("`{name}` is a function and needs arguments"),
                Some(format!(
                    "call it like `{}`",
                    signature(builtins::find(name).unwrap())
                )),
            ));
        }
        Err(self.unknown(name, at, "name"))
    }

    fn unknown(&self, name: &str, at: Range, what: &str) -> Diagnostic {
        let candidates = self
            .env
            .keys()
            .map(String::as_str)
            .chain(builtins::BUILTINS.iter().map(|b| b.name))
            .chain(CONSTANTS.iter().map(|c| c.0));
        let near = closest(name, candidates);
        let hint = match near.as_slice() {
            [] => Some("see the language reference for the list of builtins".to_string()),
            [one] => Some(format!("did you mean `{one}`?")),
            many => Some(format!(
                "did you mean {}?",
                many.iter()
                    .take(3)
                    .map(|n| format!("`{n}`"))
                    .collect::<Vec<_>>()
                    .join(" or ")
            )),
        };
        self.diag(at, format!("unknown {what} `{name}`"), hint)
    }

    fn binary(&self, op: Op, a: Value, b: Value, at: Range) -> EResult<Value> {
        match (op, a, b) {
            (Op::Add, Value::Num(x), Value::Num(y)) => Ok(Value::Num(x + y)),
            (Op::Sub, Value::Num(x), Value::Num(y)) => Ok(Value::Num(x - y)),
            (Op::Mul, Value::Num(x), Value::Num(y)) => Ok(Value::Num(x * y)),
            (Op::Div, Value::Num(x), Value::Num(y)) => {
                if y == 0.0 {
                    Err(self.diag(at, "division by zero".into(), None))
                } else {
                    Ok(Value::Num(x / y))
                }
            }
            (Op::Add, Value::Solid(x), Value::Solid(y)) => Ok(Value::Solid(x.union(&y))),
            (Op::Sub, Value::Solid(x), Value::Solid(y)) => Ok(Value::Solid(x.difference(&y))),
            (Op::And, Value::Solid(x), Value::Solid(y)) => Ok(Value::Solid(x.intersection(&y))),
            (op, a, b) => {
                let (expected, hint) = match op {
                    Op::Mul | Op::Div => ("two numbers", "`*` and `/` work on numbers; scale a solid with `scale(...)`"),
                    Op::And => ("two solids", "`&` keeps the volume two solids share"),
                    _ => ("two solids or two numbers", "to move a solid use `at(...)`; to change its size use `scale(...)` or `offset(...)`"),
                };
                Err(self.mismatch(
                    at,
                    format!(
                        "cannot use `{}` between {} and {}",
                        op.symbol(),
                        a.describe(),
                        b.describe()
                    ),
                    expected,
                    &format!("{} and {}", a.describe(), b.describe()),
                    Some(hint.to_string()),
                ))
            }
        }
    }

    fn call(&mut self, call: &Call, piped: Option<(Value, Range)>) -> EResult<Value> {
        let Some(b) = builtins::find(&call.name) else {
            if let Some(v) = self.env.get(&call.name) {
                return Err(self.diag(
                    call.name_span,
                    format!("`{}` is {}, not a function", call.name, v.describe()),
                    Some("remove the parentheses to use its value".into()),
                ));
            }
            return Err(self.unknown(&call.name, call.name_span, "function"));
        };
        let params = b.params;
        let mut slots: Vec<Option<Src>> = (0..params.len()).map(|_| None).collect();

        for arg in call.args.iter().filter(|a| a.name.is_some()) {
            let (name, range) = arg.name.clone().expect("filtered");
            let Some(i) = params.iter().position(|p| p.name == name) else {
                return Err(self.unknown_argument(b, &name, range));
            };
            if slots[i].is_some() {
                return Err(self.diag(range, format!("argument `{name}` is given twice"), None));
            }
            slots[i] = Some(Src::Expr(&arg.value));
        }

        let free: Vec<usize> = (0..params.len())
            .filter(|&i| !params[i].named_only && slots[i].is_none())
            .collect();
        let mut rest: Vec<Src> = Vec::new();
        let positional = piped.into_iter().map(|(v, r)| Src::Piped(v, r)).chain(
            call.args
                .iter()
                .filter(|a| a.name.is_none())
                .map(|a| Src::Expr(&a.value)),
        );
        for (n, src) in positional.enumerate() {
            match free.get(n) {
                Some(&i) => slots[i] = Some(src),
                None if b.rest.is_some() => rest.push(src),
                None => {
                    let takes = params.iter().filter(|p| !p.named_only).count();
                    return Err(self.diag(
                        src.span(),
                        format!(
                            "too many arguments for `{}`: it takes at most {takes} positional",
                            b.name
                        ),
                        Some(format!("usage: {}", signature(b))),
                    ));
                }
            }
        }

        let mut vals: Vec<Option<Value>> = Vec::with_capacity(params.len());
        let mut spans: Vec<Option<Range>> = Vec::with_capacity(params.len());
        for (i, slot) in slots.into_iter().enumerate() {
            let p = &params[i];
            match slot {
                Some(src) => {
                    let at = src.span();
                    let v = self.arg_value(src, p.kind)?;
                    if !v.fits(p.kind) {
                        return Err(self.type_error(b, p.name, p.kind, &v, at));
                    }
                    vals.push(Some(v));
                    spans.push(Some(at));
                }
                None => {
                    spans.push(None);
                    match p.default {
                        Def::Required => {
                            return Err(self.diag(
                                call.name_span,
                                format!("missing argument `{}` for {}", p.name, b.name),
                                Some(format!("usage: {}   example: {}", signature(b), b.example)),
                            ));
                        }
                        Def::Value(v) => vals.push(Some(Value::Num(v))),
                        Def::Optional => vals.push(None),
                    }
                }
            }
        }
        let mut rest_vals = Vec::new();
        if let Some(kind) = b.rest {
            for src in rest {
                let at = src.span();
                let v = self.arg_value(src, kind)?;
                if !v.fits(kind) {
                    return Err(self.type_error(b, "extra argument", kind, &v, at));
                }
                rest_vals.push(v);
            }
        }
        let bound = Bound {
            builtin: b,
            vals,
            rest: rest_vals,
        };
        (b.build)(&bound).map_err(|issue| {
            let at = issue
                .arg
                .and_then(|a| params.iter().position(|p| p.name == a))
                .and_then(|i| spans[i])
                .unwrap_or(call.span);
            self.diag(at, format!("{}: {}", b.name, issue.message), issue.hint)
        })
    }

    fn arg_value(&mut self, src: Src, kind: Kind) -> EResult<Value> {
        match src {
            Src::Piped(v, _) => Ok(v),
            Src::Expr(e) => {
                if kind == Kind::Axis {
                    if let ExprKind::Var(n) = &e.kind {
                        if let Some(a) = ["x", "y", "z"].iter().position(|a| a == n) {
                            return Ok(Value::Axis(a));
                        }
                        if !self.env.contains_key(n) {
                            return Err(self.mismatch(
                                e.span,
                                format!("`{n}` is not an axis"),
                                "x, y or z",
                                n,
                                Some("write the axis as a bare letter: x, y or z".into()),
                            ));
                        }
                    }
                }
                self.expr(e)
            }
        }
    }

    fn type_error(&self, b: &Builtin, arg: &str, kind: Kind, got: &Value, at: Range) -> Diagnostic {
        let hint = match (kind, got) {
            (Kind::Solid, Value::Profile(_)) => {
                Some("turn the profile into a solid with extrude(...) or revolve()".to_string())
            }
            (Kind::Profile, Value::Solid(_)) => Some(
                "this needs a flat 2D shape such as rect(...), circle(...) or polygon(...)"
                    .to_string(),
            ),
            (Kind::Axis, _) => Some("write the axis as a bare letter: x, y or z".to_string()),
            _ => None,
        };
        self.mismatch(
            at,
            format!(
                "argument `{arg}` of {} must be a {}, found {}",
                b.name,
                kind.name(),
                got.describe()
            ),
            kind.name(),
            got.describe(),
            hint,
        )
    }

    fn unknown_argument(&self, b: &Builtin, name: &str, at: Range) -> Diagnostic {
        let names: Vec<&str> = b.params.iter().map(|p| p.name).collect();
        let mut near = closest(name, names.iter().copied());
        let aliases: &[&str] = match name {
            "radius" => &["r", "d"],
            "diameter" => &["d", "r"],
            "height" => &["h"],
            "width" => &["w"],
            _ => &[],
        };
        for a in aliases {
            if names.contains(a) && !near.contains(a) {
                near.push(a);
            }
        }
        let hint = match near.as_slice() {
            [] => format!("{} takes: {}", b.name, names.join(", ")),
            [one] => format!("did you mean `{one}`?"),
            many => format!(
                "did you mean {}?",
                many.iter()
                    .map(|n| format!("`{n}`"))
                    .collect::<Vec<_>>()
                    .join(" or ")
            ),
        };
        self.mismatch(
            at,
            format!("unknown argument `{name}` for {}", b.name),
            &format!("one of: {}", names.join(", ")),
            name,
            Some(hint),
        )
    }
}
