use std::{
    env, fs,
    io::{self, Write},
    process::Command,
};

use crate::Card;

const MARKER: &str = "// --- Your answer below ---";

pub fn edit(lang: &str, card: &Card, draft: &str) -> Result<String, String> {
    let mut file = tempfile::Builder::new()
        .prefix("execute-rust-")
        .suffix(if lang == "rust" { ".rs" } else { ".js" })
        .tempfile()
        .map_err(|e| e.to_string())?;
    for section in [&card.prompt, &card.setup, &card.code, &card.check] {
        for line in section.lines() {
            writeln!(file, "// {line}").map_err(|e| e.to_string())?;
        }
    }
    writeln!(file, "{MARKER}").map_err(|e| e.to_string())?;
    write!(file, "{draft}").map_err(|e| e.to_string())?;
    file.flush().map_err(|e| e.to_string())?;
    let editor = env::var("EDITOR")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "vi".into());
    let args = shell_words::split(&editor).map_err(|e| e.to_string())?;
    let (cmd, args) = args.split_first().ok_or("Empty editor command")?;
    let status = Command::new(cmd)
        .args(args)
        .arg(file.path())
        .status()
        .map_err(|e| format!("Could not launch {cmd}: {e}"))?;
    if !status.success() {
        return Err(format!("Editor exited with {status}. Draft preserved."));
    }
    answer(&fs::read_to_string(file.path()).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn answer(contents: &str) -> io::Result<String> {
    let normalized = contents.replace("\r\n", "\n");
    let mut lines = normalized.split('\n');
    if lines.any(|s| s == MARKER) {
        Ok(lines.collect::<Vec<_>>().join("\n"))
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Answer marker missing. Draft preserved.",
        ))
    }
}

#[derive(Default)]
pub struct Buffer {
    pub value: String,
    pub pos: usize,
}
impl Buffer {
    pub fn new(value: String) -> Self {
        Self {
            pos: value.len(),
            value,
        }
    }
    pub fn insert(&mut self, s: &str) {
        self.value.insert_str(self.pos, s);
        self.pos += s.len();
    }
    pub fn left(&mut self) {
        if let Some(c) = self.value[..self.pos].chars().next_back() {
            self.pos -= c.len_utf8();
        }
    }
    pub fn right(&mut self) {
        if let Some(c) = self.value[self.pos..].chars().next() {
            self.pos += c.len_utf8();
        }
    }
    pub fn home(&mut self) {
        self.pos = self.value[..self.pos].rfind('\n').map_or(0, |i| i + 1);
    }
    pub fn end(&mut self) {
        self.pos += self.value[self.pos..]
            .find('\n')
            .unwrap_or(self.value.len() - self.pos);
    }
    pub fn vertical(&mut self, down: bool) {
        let end = self.pos;
        self.home();
        let col = self.value[self.pos..end].chars().count();
        if down {
            self.end();
            if self.pos == self.value.len() {
                self.pos = end;
                return;
            }
            self.pos += 1;
        } else {
            if self.pos == 0 {
                self.pos = end;
                return;
            }
            self.pos -= 1;
            self.home();
        }
        for _ in 0..col {
            if self.pos == self.value.len() || self.value.as_bytes()[self.pos] == b'\n' {
                break;
            }
            self.right();
        }
    }
    pub fn backspace(&mut self) {
        let end = self.pos;
        self.left();
        self.value.drain(self.pos..end);
    }
    pub fn delete(&mut self) {
        let start = self.pos;
        self.right();
        self.value.drain(start..self.pos);
        self.pos = start;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn external_buffer_preserves_comments_and_unicode() {
        assert_eq!(
            answer(&format!("// prompt\r\n{MARKER}\r\n// mine\r\nλ")).unwrap(),
            "// mine\nλ"
        );
        assert!(answer("lost marker").is_err());
    }
    #[test]
    fn editing_multiline_unicode() {
        let mut b = Buffer::new("αβ\nx".into());
        b.vertical(false);
        b.backspace();
        assert_eq!(b.value, "β\nx");
        b.end();
        b.vertical(true);
        b.insert("y");
        assert_eq!(b.value, "β\nxy");
    }
}
