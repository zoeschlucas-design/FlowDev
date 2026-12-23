#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pos {
    pub file: u32,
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

pub struct SourceTable(Vec<(String, String)>);

impl SourceTable {
    pub fn new(path: impl Into<String>, source: impl Into<String>) -> Self {
        Self(vec![(path.into(), source.into())])
    }
    pub fn push(&mut self, path: impl Into<String>, source: impl Into<String>) -> u32 {
        let id = self.0.len() as u32;
        self.0.push((path.into(), source.into()));
        id
    }
    pub fn get(&self, file: u32) -> (&str, &str) {
        self.0
            .get(file as usize)
            .map(|(p, s)| (p.as_str(), s.as_str()))
            .unwrap_or(("<unknown>", ""))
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
    pub fn render_in(self, sources: &SourceTable) -> String {
        let (path, source) = sources.get(self.0.file);
        self.render(path, source)
    }
}
