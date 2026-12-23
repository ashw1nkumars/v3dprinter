//! Tokens. Newlines end statements except inside brackets and before a line that continues
//! the expression with an operator.

use crate::diag::{Diagnostic, Span};

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Num(f64),
    Ident(String),
    Let,
    Eq,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Comma,
    Plus,
    Minus,
    Star,
    Slash,
    Amp,
    Pipe,
    Newline,
    Eof,
}

impl Tok {
    pub fn describe(&self) -> String {
        match self {
            Tok::Num(_) => "a number".into(),
            Tok::Ident(n) => format!("`{n}`"),
            Tok::Let => "`let`".into(),
            Tok::Eq => "`=`".into(),
            Tok::LParen => "`(`".into(),
            Tok::RParen => "`)`".into(),
            Tok::LBracket => "`[`".into(),
            Tok::RBracket => "`]`".into(),
            Tok::Comma => "`,`".into(),
            Tok::Plus => "`+`".into(),
            Tok::Minus => "`-`".into(),
            Tok::Star => "`*`".into(),
            Tok::Slash => "`/`".into(),
            Tok::Amp => "`&`".into(),
            Tok::Pipe => "`|>`".into(),
            Tok::Newline => "the end of the line".into(),
            Tok::Eof => "the end of the file".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    pub start: usize,
    pub end: usize,
}

pub fn lex(src: &str) -> Result<Vec<Token>, Vec<Diagnostic>> {
    let bytes = src.as_bytes();
    let mut out: Vec<Token> = Vec::new();
    let mut errors = Vec::new();
    let mut depth = 0i32;
    let mut i = 0;
    let push = |out: &mut Vec<Token>, tok, start, end| out.push(Token { tok, start, end });
    while i < bytes.len() {
        let c = bytes[i];
        match c {
            b' ' | b'\t' | b'\r' => i += 1,
            b'#' => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'\n' => {
                if depth == 0
                    && !continues(src, i + 1)
                    && out.last().is_some_and(|t| t.tok != Tok::Newline)
                {
                    push(&mut out, Tok::Newline, i, i + 1);
                }
                i += 1;
            }
            b'(' | b'[' => {
                depth += 1;
                let t = if c == b'(' {
                    Tok::LParen
                } else {
                    Tok::LBracket
                };
                push(&mut out, t, i, i + 1);
                i += 1;
            }
            b')' | b']' => {
                depth = (depth - 1).max(0);
                let t = if c == b')' {
                    Tok::RParen
                } else {
                    Tok::RBracket
                };
                push(&mut out, t, i, i + 1);
                i += 1;
            }
            b',' => {
                push(&mut out, Tok::Comma, i, i + 1);
                i += 1;
            }
            b'=' => {
                push(&mut out, Tok::Eq, i, i + 1);
                i += 1;
            }
            b'+' => {
                push(&mut out, Tok::Plus, i, i + 1);
                i += 1;
            }
            b'-' => {
                push(&mut out, Tok::Minus, i, i + 1);
                i += 1;
            }
            b'*' => {
                push(&mut out, Tok::Star, i, i + 1);
                i += 1;
            }
            b'/' => {
                push(&mut out, Tok::Slash, i, i + 1);
                i += 1;
            }
            b'&' => {
                push(&mut out, Tok::Amp, i, i + 1);
                i += 1;
            }
            b'|' => {
                if bytes.get(i + 1) == Some(&b'>') {
                    push(&mut out, Tok::Pipe, i, i + 2);
                    i += 2;
                } else {
                    let mut d = Diagnostic::new(Span::new(src, i, i + 1), "unexpected `|`");
                    d.hint = Some("the pipe operator is written `|>`".into());
                    errors.push(d);
                    i += 1;
                }
            }
            b'0'..=b'9' | b'.' if c != b'.' || bytes.get(i + 1).is_some_and(u8::is_ascii_digit) => {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                    i += 1;
                }
                if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
                    let mut j = i + 1;
                    if j < bytes.len() && (bytes[j] == b'+' || bytes[j] == b'-') {
                        j += 1;
                    }
                    if j < bytes.len() && bytes[j].is_ascii_digit() {
                        while j < bytes.len() && bytes[j].is_ascii_digit() {
                            j += 1;
                        }
                        i = j;
                    }
                }
                let text = &src[start..i];
                let value = text.parse::<f64>();
                let unit_start = i;
                while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                    i += 1;
                }
                let unit = &src[unit_start..i];
                if !matches!(unit, "" | "mm" | "deg") {
                    let mut d = Diagnostic::new(
                        Span::new(src, unit_start, i),
                        format!("unknown unit `{unit}`"),
                    );
                    d.hint = Some(
                        "lengths are in mm (write `12` or `12mm`) and angles are in degrees".into(),
                    );
                    errors.push(d);
                }
                match value {
                    Ok(v) => push(&mut out, Tok::Num(v), start, i),
                    Err(_) => errors.push(Diagnostic::new(
                        Span::new(src, start, unit_start),
                        format!("`{text}` is not a valid number"),
                    )),
                }
            }
            _ if c.is_ascii_alphabetic() || c == b'_' => {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                let word = &src[start..i];
                let tok = if word == "let" {
                    Tok::Let
                } else {
                    Tok::Ident(word.to_string())
                };
                push(&mut out, tok, start, i);
            }
            _ => {
                let ch = src[i..].chars().next().unwrap_or('?');
                errors.push(Diagnostic::new(
                    Span::new(src, i, i + ch.len_utf8()),
                    format!("unexpected character `{ch}`"),
                ));
                i += ch.len_utf8();
            }
        }
    }
    if out.last().is_some_and(|t| t.tok == Tok::Newline) {
        out.pop();
    }
    push(&mut out, Tok::Eof, src.len(), src.len());
    if errors.is_empty() {
        Ok(out)
    } else {
        Err(errors)
    }
}

/// True when the next non-blank, non-comment text starts with a binary operator, so the
/// expression carries on over the line break.
fn continues(src: &str, from: usize) -> bool {
    let mut rest = &src[from..];
    loop {
        rest = rest.trim_start_matches([' ', '\t', '\r', '\n']);
        if rest.starts_with('#') {
            rest = rest.split_once('\n').map_or("", |(_, r)| r);
        } else {
            break;
        }
    }
    rest.starts_with(['+', '-', '*', '/', '&']) || rest.starts_with("|>")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<Tok> {
        lex(src).unwrap().into_iter().map(|t| t.tok).collect()
    }

    #[test]
    fn numbers_units_and_operators() {
        assert_eq!(
            kinds("12mm + 3.5 - .5e1deg"),
            vec![
                Tok::Num(12.0),
                Tok::Plus,
                Tok::Num(3.5),
                Tok::Minus,
                Tok::Num(5.0),
                Tok::Eof
            ]
        );
    }

    #[test]
    fn unknown_unit_is_reported_with_a_hint() {
        let e = lex("box(10cm, 1, 1)").unwrap_err();
        assert!(e[0].message.contains("unknown unit `cm`") && e[0].hint.is_some());
        assert_eq!((e[0].span.line, e[0].span.col), (1, 7));
    }

    #[test]
    fn newline_ends_a_statement_but_operators_continue_it() {
        let t = kinds("let a = 1\nlet b = a\n  + 2\n  |> f\nb");
        assert_eq!(t.iter().filter(|t| **t == Tok::Newline).count(), 2);
    }

    #[test]
    fn newlines_inside_brackets_and_comments_are_ignored() {
        let t = kinds("f(1,\n  2) # trailing\n# whole line\n\n g");
        assert_eq!(t.iter().filter(|t| **t == Tok::Newline).count(), 1);
    }

    #[test]
    fn lone_pipe_and_stray_characters_are_errors() {
        assert!(lex("a | b").unwrap_err()[0]
            .hint
            .as_deref()
            .unwrap()
            .contains("|>"));
        assert!(lex("a @ b").unwrap_err()[0]
            .message
            .contains("unexpected character"));
    }
}
