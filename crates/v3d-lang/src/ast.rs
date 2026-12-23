/// Byte range in the source.
pub type Range = (usize, usize);

#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Range,
    /// Nesting depth, used to keep evaluation inside the stack.
    pub depth: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    And,
}

impl Op {
    pub fn symbol(self) -> &'static str {
        match self {
            Op::Add => "+",
            Op::Sub => "-",
            Op::Mul => "*",
            Op::Div => "/",
            Op::And => "&",
        }
    }
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Num(f64),
    Var(String),
    Call(Call),
    List(Vec<Expr>),
    Neg(Box<Expr>),
    Bin(Op, Box<Expr>, Box<Expr>),
    /// `value |> call`: the value becomes the first argument of the call.
    Pipe(Box<Expr>, Call),
}

#[derive(Clone, Debug)]
pub struct Call {
    pub name: String,
    pub name_span: Range,
    pub args: Vec<Arg>,
    pub span: Range,
}

#[derive(Clone, Debug)]
pub struct Arg {
    pub name: Option<(String, Range)>,
    pub value: Expr,
}

#[derive(Clone, Debug)]
pub enum Stmt {
    Let { name: String, value: Expr },
    Expr(Expr),
}
