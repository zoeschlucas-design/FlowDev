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

#[derive(Clone)]
pub struct Expr {
    pub p: Pos,
    pub kind: Kind,
    pub ty: Option<Ty>,
}

#[derive(Clone)]
pub enum Kind {
    List(Ty, Vec<Expr>),
    Item(Box<Expr>, Box<Expr>),
    Length(Box<Expr>),
    Byte(Box<Expr>, Box<Expr>),
    Map(Ty, Ty, Vec<(Expr, Expr)>),
    MapGet(Box<Expr>, Box<Expr>),
    MapHas(Box<Expr>, Box<Expr>),
    Count(Box<Expr>),
    RecordNew(String, Vec<(String, Expr)>),
    Field(String, Box<Expr>),
    EnumLit(String, String),
    Lit(Value),
    Read(String),
    Call(String, Vec<Expr>),
    QualifiedCall(String, String, Vec<Expr>),
    Apply(Op, Vec<Expr>),
}

impl Expr {
    pub fn new(p: Pos, kind: Kind) -> Self {
        Self { p, kind, ty: None }
    }
}

pub type Block = Vec<(Pos, Stmt)>;

#[derive(Clone)]
pub enum Stmt {
    Append(String, Expr),
    SetField(String, String, Expr),
    SetEntry(String, Expr, Expr),
    RemoveEntry(String, Expr),
    Say(Expr),
    Set(String, Option<Ty>, Expr),
    Ask(String, String, Ty),
    If(Vec<(Option<Expr>, Block)>),
    Match(Expr, Vec<(String, Block)>, Option<Block>),
    Loop(bool, Expr, Block),
    Run(String, Vec<Expr>),
    QualifiedRun(String, String, Vec<Expr>),
    Return(Option<Expr>),
    Fail(Expr, Expr),
    Try(Block, String, Block),
    Break,
    Continue,
    Halt,
}
#[derive(Clone)]
pub struct Import {
    pub p: Pos,
    pub package: String,
    pub alias: String,
}
#[derive(Clone)]
pub struct Export {
    pub p: Pos,
    pub name: String,
}

#[derive(Clone)]
pub struct Def {
    pub p: Pos,
    pub params: Vec<(String, Ty)>,
    pub result: Option<Ty>,
    pub body: Block,
}

#[derive(Clone)]
pub struct RecordDef {
    pub p: Pos,
    pub fields: Vec<(String, Ty)>,
}

#[derive(Clone)]
pub struct EnumDef {
    pub p: Pos,
    pub variants: Vec<String>,
}

#[derive(Clone)]
pub struct Program {
    pub body: Block,
    pub defs: HashMap<String, Def>,
    pub order: Vec<String>,
    pub imports: Vec<Import>,
    pub exports: Vec<Export>,
    pub records: HashMap<String, RecordDef>,
    pub record_order: Vec<String>,
    pub enums: HashMap<String, EnumDef>,
    pub enum_order: Vec<String>,
}
