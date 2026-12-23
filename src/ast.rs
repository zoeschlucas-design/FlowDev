use super::*;
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Or,
    And,
    Not,
    Eq,
    Ne,
    Gt,
    Lt,
    Ge,
    Le,
    Concat,
    Plus,
    Minus,
    Times,
    Divide,
}
pub struct Expr {
    pub p: Pos,
    pub kind: Kind,
    pub ty: Option<Ty>,
}
pub enum Kind {
    List(Ty, Vec<Expr>),
    Item(Box<Expr>, Box<Expr>),
    Length(Box<Expr>),
    Byte(Box<Expr>, Box<Expr>),
    Lit(Value),
    Read(String),
    Call(String, Vec<Expr>),
    Apply(Op, Vec<Expr>),
}
impl Expr {
    pub fn new(p: Pos, kind: Kind) -> Self {
        Self { p, kind, ty: None }
    }
}
pub type Block = Vec<(Pos, Stmt)>;
pub enum Stmt {
    Append(String, Expr),
    Say(Expr),
    Set(String, Option<Ty>, Expr),
    Ask(String, String, Ty),
    If(Vec<(Option<Expr>, Block)>),
    Loop(bool, Expr, Block),
    Run(String, Vec<Expr>),
    Return(Option<Expr>),
    Break,
    Continue,
    Halt,
}
pub struct Def {
    pub p: Pos,
    pub params: Vec<(String, Ty)>,
    pub result: Option<Ty>,
    pub body: Block,
}
pub struct Program {
    pub body: Block,
    pub defs: HashMap<String, Def>,
    pub order: Vec<String>,
}
