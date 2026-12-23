/// Byte range in the source plus the 1-based line and column of both ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub col: usize,
    pub end_line: usize,
    pub end_col: usize,
}

impl Span {
    /// Columns count characters, not bytes.
    pub fn new(src: &str, start: usize, end: usize) -> Span {
        let (line, col) = line_col(src, start);
        let (end_line, end_col) = line_col(src, end);
        Span {
            start,
            end,
            line,
            col,
            end_line,
            end_col,
        }
    }
}

fn line_col(src: &str, offset: usize) -> (usize, usize) {
    let offset = offset.min(src.len());
    let before = &src[..offset];
    let line = before.matches('\n').count() + 1;
    let col = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    (line, col)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub span: Span,
    pub message: String,
    pub expected: Option<String>,
    pub actual: Option<String>,
    pub hint: Option<String>,
}

impl Diagnostic {
    pub fn new(span: Span, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            span,
            message: message.into(),
            expected: None,
            actual: None,
            hint: None,
        }
    }
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "error at line {}, column {}: {}",
            self.span.line, self.span.col, self.message
        )?;
        if let (Some(e), Some(a)) = (&self.expected, &self.actual) {
            write!(f, " (expected {e}, found {a})")?;
        }
        if let Some(h) = &self.hint {
            write!(f, "\n  hint: {h}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn span_reports_line_and_column() {
        let src = "let a = 1\nlet bb = 22\n";
        let start = src.find("bb").unwrap();
        let s = Span::new(src, start, start + 2);
        assert_eq!((s.line, s.col, s.end_line, s.end_col), (2, 5, 2, 7));
    }

    #[test]
    fn columns_count_characters() {
        let src = "# caf\u{e9}\nx";
        let s = Span::new(src, src.len() - 1, src.len());
        assert_eq!((s.line, s.col), (2, 1));
        let s2 = Span::new(src, src.find('\u{e9}').unwrap() + 2, src.len());
        assert_eq!((s2.line, s2.col), (1, 7));
    }

    #[test]
    fn display_includes_hint() {
        let mut d = Diagnostic::new(Span::new("abc", 0, 1), "unknown name");
        d.hint = Some("did you mean `box`?".into());
        let text = d.to_string();
        assert!(text.contains("line 1, column 1") && text.contains("did you mean"));
    }
}
