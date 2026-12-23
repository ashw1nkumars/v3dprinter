//! Recursive descent parser. Precedence, loosest first: `+ -`, `&`, `* /`, `|>`.

use crate::ast::*;
use crate::diag::{Diagnostic, Span};
use crate::lexer::{lex, Tok, Token};

const MAX_DEPTH: u32 = 200;

pub fn parse(src: &str) -> Result<Vec<Stmt>, Vec<Diagnostic>> {
    let tokens = lex(src)?;
    let mut p = Parser {
        src,
        tokens,
        pos: 0,
    };
    let mut stmts = Vec::new();
    let mut errors = Vec::new();
    loop {
        while p.peek() == &Tok::Newline {
            p.pos += 1;
        }
        if p.peek() == &Tok::Eof {
            break;
        }
        match p.statement() {
            Ok(s) => stmts.push(s),
            Err(e) => {
                errors.push(e);
                p.recover();
            }
        }
    }
    if errors.is_empty() {
        Ok(stmts)
    } else {
        Err(errors)
    }
}

struct Parser<'a> {
    src: &'a str,
    tokens: Vec<Token>,
    pos: usize,
}

type PResult<T> = Result<T, Diagnostic>;

impl Parser<'_> {
    fn peek(&self) -> &Tok {
        &self.tokens[self.pos].tok
    }

    fn here(&self) -> &Token {
        &self.tokens[self.pos]
    }

    fn bump(&mut self) -> Token {
        let t = self.tokens[self.pos].clone();
        if t.tok != Tok::Eof {
            self.pos += 1;
        }
        t
    }

    fn error(&self, at: &Token, expected: &str) -> Diagnostic {
        let mut d = Diagnostic::new(
            Span::new(self.src, at.start, at.end.max(at.start)),
            format!("expected {expected}, found {}", at.tok.describe()),
        );
        d.expected = Some(expected.to_string());
        d.actual = Some(at.tok.describe());
        d
    }

    fn expect(&mut self, tok: Tok, what: &str) -> PResult<Token> {
        if *self.peek() == tok {
            Ok(self.bump())
        } else {
            Err(self.error(self.here(), what))
        }
    }

    /// Skip to the next statement boundary after an error.
    fn recover(&mut self) {
        while !matches!(self.peek(), Tok::Newline | Tok::Eof) {
            self.pos += 1;
        }
    }

    fn statement(&mut self) -> PResult<Stmt> {
        let stmt = if *self.peek() == Tok::Let {
            self.bump();
            let name_tok = self.bump();
            let Tok::Ident(name) = name_tok.tok.clone() else {
                return Err(self.error(&name_tok, "a name after `let`"));
            };
            self.expect(Tok::Eq, "`=` after the name")?;
            let value = self.expr()?;
            Stmt::Let { name, value }
        } else {
            Stmt::Expr(self.expr()?)
        };
        match self.peek() {
            Tok::Newline | Tok::Eof => Ok(stmt),
            _ => Err(self.error(self.here(), "the end of the statement")),
        }
    }

    fn mk(&self, kind: ExprKind, span: Range, depth: u32) -> PResult<Expr> {
        if depth > MAX_DEPTH {
            return Err(Diagnostic::new(
                Span::new(self.src, span.0, span.1),
                "this expression is too long or too deeply nested",
            ));
        }
        Ok(Expr { kind, span, depth })
    }

    fn bin(&self, op: Op, a: Expr, b: Expr) -> PResult<Expr> {
        let (span, depth) = ((a.span.0, b.span.1), a.depth.max(b.depth) + 1);
        self.mk(ExprKind::Bin(op, Box::new(a), Box::new(b)), span, depth)
    }

    fn expr(&mut self) -> PResult<Expr> {
        let mut lhs = self.intersect()?;
        loop {
            let op = match self.peek() {
                Tok::Plus => Op::Add,
                Tok::Minus => Op::Sub,
                _ => return Ok(lhs),
            };
            self.bump();
            let rhs = self.intersect()?;
            lhs = self.bin(op, lhs, rhs)?;
        }
    }

    fn intersect(&mut self) -> PResult<Expr> {
        let mut lhs = self.product()?;
        while *self.peek() == Tok::Amp {
            self.bump();
            let rhs = self.product()?;
            lhs = self.bin(Op::And, lhs, rhs)?;
        }
        Ok(lhs)
    }

    fn product(&mut self) -> PResult<Expr> {
        let mut lhs = self.pipe()?;
        loop {
            let op = match self.peek() {
                Tok::Star => Op::Mul,
                Tok::Slash => Op::Div,
                _ => return Ok(lhs),
            };
            self.bump();
            let rhs = self.pipe()?;
            lhs = self.bin(op, lhs, rhs)?;
        }
    }

    fn pipe(&mut self) -> PResult<Expr> {
        let mut lhs = self.unary()?;
        while *self.peek() == Tok::Pipe {
            self.bump();
            let call = self.call_after_pipe()?;
            let (span, depth) = ((lhs.span.0, call.span.1), lhs.depth + 1);
            lhs = self.mk(ExprKind::Pipe(Box::new(lhs), call), span, depth)?;
        }
        Ok(lhs)
    }

    fn call_after_pipe(&mut self) -> PResult<Call> {
        let t = self.bump();
        let Tok::Ident(name) = t.tok.clone() else {
            return Err(self.error(&t, "a function name after `|>`"));
        };
        if *self.peek() == Tok::LParen {
            self.call(name, (t.start, t.end))
        } else {
            Ok(Call {
                name,
                name_span: (t.start, t.end),
                args: Vec::new(),
                span: (t.start, t.end),
            })
        }
    }

    fn unary(&mut self) -> PResult<Expr> {
        if *self.peek() == Tok::Minus {
            let t = self.bump();
            let inner = self.unary()?;
            let (span, depth) = ((t.start, inner.span.1), inner.depth + 1);
            return self.mk(ExprKind::Neg(Box::new(inner)), span, depth);
        }
        self.primary()
    }

    fn primary(&mut self) -> PResult<Expr> {
        let t = self.bump();
        let span = (t.start, t.end);
        match t.tok.clone() {
            Tok::Num(v) => self.mk(ExprKind::Num(v), span, 1),
            Tok::Ident(name) => {
                if *self.peek() == Tok::LParen {
                    let call = self.call(name, span)?;
                    let sp = call.span;
                    let depth = 1 + call.args.iter().map(|a| a.value.depth).max().unwrap_or(0);
                    self.mk(ExprKind::Call(call), sp, depth)
                } else {
                    self.mk(ExprKind::Var(name), span, 1)
                }
            }
            Tok::LParen => {
                let inner = self.expr()?;
                let close = self.expect(Tok::RParen, "`)`")?;
                let depth = inner.depth + 1;
                let mut e = self.mk(inner.kind, (t.start, close.end), depth)?;
                e.span = (t.start, close.end);
                Ok(e)
            }
            Tok::LBracket => {
                let mut items = Vec::new();
                while *self.peek() != Tok::RBracket {
                    items.push(self.expr()?);
                    if *self.peek() == Tok::Comma {
                        self.bump();
                    } else {
                        break;
                    }
                }
                let close = self.expect(Tok::RBracket, "`,` or `]`")?;
                let depth = 1 + items.iter().map(|i| i.depth).max().unwrap_or(0);
                self.mk(ExprKind::List(items), (t.start, close.end), depth)
            }
            _ => Err(self.error(&t, "a value (a number, a name, a call or a list)")),
        }
    }

    /// Arguments after the name; the cursor is on `(`.
    fn call(&mut self, name: String, name_span: Range) -> PResult<Call> {
        self.expect(Tok::LParen, "`(`")?;
        let mut args = Vec::new();
        while *self.peek() != Tok::RParen {
            let named = matches!(
                (self.peek(), self.tokens.get(self.pos + 1).map(|t| &t.tok)),
                (Tok::Ident(_), Some(Tok::Eq))
            );
            let arg_name = if named {
                let t = self.bump();
                self.bump();
                let Tok::Ident(n) = t.tok else { unreachable!() };
                Some((n, (t.start, t.end)))
            } else {
                None
            };
            let value = self.expr()?;
            args.push(Arg {
                name: arg_name,
                value,
            });
            if *self.peek() == Tok::Comma {
                self.bump();
            } else {
                break;
            }
        }
        let close = self.expect(Tok::RParen, "`,` or `)`")?;
        Ok(Call {
            name,
            name_span,
            args,
            span: (name_span.0, close.end),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(e: &Expr) -> String {
        match &e.kind {
            ExprKind::Num(v) => format!("{v}"),
            ExprKind::Var(n) => n.clone(),
            ExprKind::Neg(a) => format!("(-{})", shape(a)),
            ExprKind::Bin(op, a, b) => format!("({} {} {})", shape(a), op.symbol(), shape(b)),
            ExprKind::Pipe(a, c) => format!("({} |> {})", shape(a), c.name),
            ExprKind::Call(c) => format!("{}({})", c.name, c.args.len()),
            ExprKind::List(l) => format!("[{}]", l.len()),
        }
    }

    fn first(src: &str) -> String {
        match &parse(src).unwrap()[0] {
            Stmt::Expr(e) => shape(e),
            Stmt::Let { value, .. } => shape(value),
        }
    }

    #[test]
    fn precedence_follows_the_documented_order() {
        assert_eq!(first("a + b & c * d |> f"), "(a + (b & (c * (d |> f))))");
        assert_eq!(first("a - b - c"), "((a - b) - c)");
        assert_eq!(first("-a + 2"), "((-a) + 2)");
        assert_eq!(first("(a + b) & c"), "((a + b) & c)");
    }

    #[test]
    fn calls_named_arguments_and_lists() {
        let s = parse("let p = polygon([[0, 0], [1, 0], [0, 1]], h=2)").unwrap();
        let Stmt::Let { value, .. } = &s[0] else {
            panic!()
        };
        let ExprKind::Call(c) = &value.kind else {
            panic!()
        };
        assert_eq!(c.args.len(), 2);
        assert_eq!(c.args[1].name.as_ref().unwrap().0, "h");
    }

    #[test]
    fn multi_line_expression_with_leading_operators() {
        let s = parse("a\n  + b\n  - c |> f(1)\nlet z = 1").unwrap();
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn errors_name_expected_and_found_and_recovery_continues() {
        let e = parse("let = 3\nbox(1, 2\nsphere(4)").unwrap_err();
        assert!(e.len() >= 2, "{e:?}");
        assert!(e[0].message.contains("expected a name after `let`"));
        assert_eq!(e[0].span.line, 1);
        assert!(e.iter().any(|d| d.span.line == 3));
    }

    #[test]
    fn trailing_garbage_is_an_error() {
        let e = parse("box(1) sphere(2)").unwrap_err();
        assert!(e[0].message.contains("the end of the statement"));
    }

    #[test]
    fn very_long_chains_are_rejected_not_overflowed() {
        let src = (0..500).map(|_| "a").collect::<Vec<_>>().join(" + ");
        let e = parse(&src).unwrap_err();
        assert!(e[0].message.contains("too long"));
    }
}
