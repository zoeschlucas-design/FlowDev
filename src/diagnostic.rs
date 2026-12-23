#[derive(Clone, Copy, Debug, Default)]
pub struct Pos {
    pub line: usize,
    pub col: usize,
}
#[derive(Debug)]
pub struct Error(pub Pos, pub u16, pub String);
pub type Res<T> = Result<T, Error>;
impl Pos {
    pub fn err(self, code: u16, msg: impl Into<String>) -> Error {
        Error(self, code, msg.into())
    }
}

impl Error {
    pub fn render(self, path: &str, source: &str) -> String {
        let Error(p, code, message) = self;
        let line = source.lines().nth(p.line.saturating_sub(1)).unwrap_or("");
        let start = p.col.saturating_sub(81);
        let mut excerpt: String = line.chars().skip(start).take(200).collect();
        if start > 0 {
            excerpt.insert(0, '…')
        }
        if line.chars().nth(start + 200).is_some() {
            excerpt.push('…')
        }
        format!(
            "Flow error F{code} — {message}\n{path}:{}:{}\n  {excerpt}",
            p.line, p.col
        )
    }
}
