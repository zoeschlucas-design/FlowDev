use super::*;
#[derive(Clone, Debug)]
pub struct Token {
    pub p: Pos,
    pub raw: String,
    pub key: String,
    pub text: Option<String>,
}
pub fn lex(src: &str) -> Res<Vec<Vec<Token>>> {
    lex_in(src, 0, false)
}
pub fn lex_in(src: &str, file: u32, modules: bool) -> Res<Vec<Vec<Token>>> {
    let mut lines = vec![];
    let mut remaining = 250_000usize;
    for (i, line) in src.lines().enumerate() {
        let mut chars = line.char_indices().peekable();
        let mut col = 1;
        let mut tokens = vec![];
        let mut adjacent = false;
        while let Some((start, c)) = chars.next() {
            let p = Pos {
                file,
                line: i + 1,
                col,
            };
            col += 1;
            if c == '#' {
                break;
            }
            if matches!(c, ' ' | '\t') {
                adjacent = false;
                continue;
            }
            if adjacent && !"(),.".contains(c) && !(modules && c == '\'') {
                return Err(p.err(1001, "Separate words and literals with spaces"));
            }
            adjacent = !"(),.".contains(c);
            remaining = remaining
                .checked_sub(1)
                .ok_or_else(|| p.err(3008, "Source exceeds 250000 tokens"))?;
            if tokens.len() >= 257 {
                return Err(p.err(3008, "Too many tokens on one line"));
            }
            let mut text = None;
            match c {
                '"' => {
                    let mut s = String::new();
                    loop {
                        let (_, ch) = chars.next().ok_or_else(|| p.err(1001, "Unclosed string"))?;
                        col += 1;
                        match ch {
                            '"' => break,
                            '\r' => return Err(p.err(1001, "Raw carriage return in text")),
                            '\\' => {
                                col += 1;
                                s.push(match chars.next().map(|x| x.1) {
                                    Some('n') => '\n',
                                    Some('r') => '\r',
                                    Some('t') => '\t',
                                    Some('"') => '"',
                                    Some('\\') => '\\',
                                    _ => return Err(p.err(1001, "Invalid string escape")),
                                })
                            }
                            _ => s.push(ch),
                        }
                    }
                    if s.len() > 1048576 {
                        return Err(p.err(3008, "Text exceeds 1 MiB"));
                    }
                    text = Some(s);
                }
                '\'' if modules => {
                    if !matches!(chars.next(), Some((_, 's' | 'S'))) {
                        return Err(p.err(1001, "Expected possessive 's"));
                    }
                    col += 1;
                    if chars.peek().is_some_and(|(_, x)| x.is_ascii_alphanumeric()) {
                        return Err(p.err(1001, "Expected possessive 's"));
                    }
                }
                'a'..='z' | 'A'..='Z' => {
                    while chars.next_if(|(_, x)| x.is_ascii_alphanumeric()).is_some() {
                        col += 1
                    }
                }
                '0'..='9' | '-' => {
                    while chars.next_if(|(_, x)| x.is_ascii_digit()).is_some() {
                        col += 1
                    }
                    let mut probe = chars.clone();
                    if matches!(probe.next(), Some((_, '.')))
                        && probe.next().is_some_and(|(_, d)| d.is_ascii_digit())
                    {
                        chars.next();
                        col += 1;
                        while chars.next_if(|(_, x)| x.is_ascii_digit()).is_some() {
                            col += 1
                        }
                    }
                }
                '(' | ')' | ',' | '.' => (),
                _ => return Err(p.err(1001, format!("Invalid character {c:?}"))),
            }
            let end = chars.peek().map_or(line.len(), |x| x.0);
            let raw = &line[start..end];
            tokens.push(Token {
                p,
                raw: raw.into(),
                key: raw.to_ascii_lowercase(),
                text,
            });
        }
        if tokens.is_empty() {
            continue;
        }
        if tokens.last().unwrap().key == "." {
            tokens.pop();
        }
        tokens.push(Token {
            p: Pos {
                file,
                line: i + 1,
                col,
            },
            raw: String::new(),
            key: String::new(),
            text: None,
        });
        lines.push(tokens)
    }
    Ok(lines)
}
