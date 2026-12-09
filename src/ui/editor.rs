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

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Operator {
    Change,
    Delete,
}
impl Operator {
    pub fn key(self) -> char {
        match self {
            Self::Change => 'c',
            Self::Delete => 'd',
        }
    }
}

#[derive(Default)]
pub struct Buffer {
    pub value: String,
    pub pos: usize,
    pub normal: bool,
    pub operator: Option<Operator>,
    pub last_j: Option<std::time::Instant>,
}
impl Buffer {
    pub fn new(value: String) -> Self {
        Self {
            pos: value.len(),
            value,
            ..Self::default()
        }
    }
    /// Keep a normal-mode cursor on a character, or at the start of an empty line.
    pub fn clamp_normal(&mut self) {
        if self.normal
            && self.char_here().is_none_or(|c| c == '\n')
            && self.pos > 0
            && !self.value[..self.pos].ends_with('\n')
        {
            self.left();
        }
    }
    fn char_here(&self) -> Option<char> {
        self.value[self.pos..].chars().next()
    }

    pub fn type_char(&mut self, key: char, now: std::time::Instant) {
        let previous = self.last_j.take();
        if key == 'k'
            && previous
                .is_some_and(|j| now.duration_since(j) <= std::time::Duration::from_millis(400))
        {
            self.backspace();
            self.normal = true;
            if self.pos > 0 && !self.value[..self.pos].ends_with('\n') {
                self.left();
            }
        } else {
            self.insert(&key.to_string());
            if key == 'j' {
                self.last_j = Some(now);
            }
        }
    }

    // Vim small-word motions distinguish identifier characters from punctuation.
    fn word_class(c: char) -> u8 {
        if c.is_whitespace() {
            0
        } else if c.is_alphanumeric() || c == '_' {
            1
        } else {
            2
        }
    }
    fn word_forward(&mut self) {
        if let Some(c) = self.char_here() {
            let class = Self::word_class(c);
            while self
                .char_here()
                .is_some_and(|c| Self::word_class(c) == class)
            {
                self.right();
            }
            while self.char_here().is_some_and(char::is_whitespace) {
                self.right();
            }
        }
    }
    fn word_back(&mut self) {
        self.left();
        while self.pos > 0 && self.char_here().is_some_and(char::is_whitespace) {
            self.left();
        }
        let class = self.char_here().map(Self::word_class);
        while self.value[..self.pos]
            .chars()
            .next_back()
            .map(Self::word_class)
            .is_some_and(|c| Some(c) == class)
        {
            self.left();
        }
    }

    fn line_operator(&mut self, operator: Operator, motion: char) -> bool {
        let original = self.pos;
        self.home();
        let mut start = self.pos;
        self.end();
        let mut end = self.pos;
        match motion {
            'j' if end < self.value.len() => {
                self.right();
                self.end();
                end = self.pos;
            }
            'k' if start > 0 => {
                self.pos = start - 1;
                self.home();
                start = self.pos;
            }
            'j' | 'k' => {
                self.pos = original;
                return false;
            }
            _ => {}
        }
        self.apply_lines(operator, start, end)
    }

    fn apply_lines(&mut self, operator: Operator, mut start: usize, mut end: usize) -> bool {
        // A change keeps the first line’s indentation; a deletion removes the entire line.
        if operator == Operator::Change {
            start += self.value[start..end]
                .bytes()
                .take_while(|&b| b == b' ' || b == b'\t')
                .count();
        } else {
            if end < self.value.len() {
                end += 1;
            } else {
                start = start.saturating_sub(1);
            }
        }
        self.value.drain(start..end);
        self.pos = start;
        if operator == Operator::Change {
            self.normal = false;
        } else {
            self.home();
            while matches!(self.char_here(), Some(' ' | '\t')) {
                self.right();
            }
            self.clamp_normal();
        }
        start != end
    }

    fn apply_operator(&mut self, operator: Operator, motion: char) -> bool {
        if motion == operator.key() || matches!(motion, 'j' | 'k') {
            return self.line_operator(operator, motion);
        }
        let origin = self.pos;
        match motion {
            '0' => self.home(),
            '$' => self.end(),
            'h' => {
                if !self.value[..origin].ends_with('\n') {
                    self.left();
                }
            }
            'l' if self.char_here().is_some_and(|c| c != '\n') => self.right(),
            'b' => {
                if origin == 0 {
                    return false;
                }
                self.word_back();
                // An exclusive backward motion from column zero ends on the previous line.
                if self.value[..origin].ends_with('\n') {
                    let target = self.pos;
                    self.home();
                    if self.value[self.pos..target].trim().is_empty() {
                        return self.apply_lines(operator, self.pos, origin - 1);
                    }
                    self.pos = target;
                    self.value.drain(target..origin - 1);
                    self.normal = operator == Operator::Delete;
                    self.clamp_normal();
                    return target != origin - 1;
                }
            }
            'w' if self.char_here() == Some('\n') => {
                return self.line_operator(operator, operator.key());
            }
            // cw ends just after the current word, leaving its following whitespace.
            'w' if operator == Operator::Change
                && self.char_here().is_some_and(|c| !c.is_whitespace()) =>
            {
                let class = self.char_here().map(Self::word_class);
                while self.char_here().map(Self::word_class) == class {
                    self.right();
                }
            }
            'w' => {
                self.word_forward();
                // On a nonempty line the last operated word excludes the newline.
                if let Some(len) = self.value[origin..self.pos].find('\n')
                    && len > 0
                {
                    self.pos = origin + len;
                }
            }
            _ => return false,
        }
        let start = origin.min(self.pos);
        let end = origin.max(self.pos);
        self.value.drain(start..end);
        self.pos = start;
        self.normal = operator == Operator::Delete;
        self.clamp_normal();
        start != end
    }

    /// Returns true when the draft text changed.
    pub fn normal_key(&mut self, key: char) -> bool {
        if let Some(operator) = self.operator.take() {
            return self.apply_operator(operator, key);
        }
        match key {
            'c' => self.operator = Some(Operator::Change),
            'd' => self.operator = Some(Operator::Delete),
            'h' if !self.value[..self.pos].ends_with('\n') => self.left(),
            'l' if self.char_here().is_some_and(|c| c != '\n') => self.right(),
            'j' | 'k' => self.vertical(key == 'j'),
            'w' => self.word_forward(),
            'b' => self.word_back(),
            '0' => self.home(),
            '$' => self.end(),
            'i' => self.normal = false,
            'a' => {
                if self.char_here().is_some_and(|c| c != '\n') {
                    self.right();
                }
                self.normal = false;
            }
            'A' => {
                self.end();
                self.normal = false;
            }
            'x' if self.char_here().is_some_and(|c| c != '\n') => {
                self.delete();
                self.clamp_normal();
                return true;
            }
            _ => {}
        }
        self.clamp_normal();
        false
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
    fn jk_enters_normal_and_late_k_stays_literal() {
        let mut b = Buffer::new("α".into());
        let t = std::time::Instant::now();
        b.type_char('j', t);
        b.type_char('k', t + std::time::Duration::from_millis(60));
        assert!(b.normal);
        assert_eq!((&b.value, b.pos), (&"α".to_string(), 0));
        b.normal_key('a');
        b.type_char('j', t);
        b.type_char('k', t + std::time::Duration::from_secs(1));
        assert_eq!(b.value, "αjk");
        assert!(!b.normal);
    }

    #[test]
    fn motions_cross_words_and_keep_normal_cursor_within_lines() {
        let mut b = Buffer::new("cat::名\nab".into());
        b.normal = true;
        b.pos = 0;
        for (key, expected) in [
            ('w', 3),
            ('w', 5),
            ('w', 9),
            ('b', 5),
            ('$', 5),
            ('l', 5),
            ('j', 10),
            ('0', 9),
            ('h', 9),
        ] {
            b.normal_key(key);
            assert_eq!(b.pos, expected, "{key}");
        }
        assert!(b.normal_key('x'));
        assert_eq!(b.value, "cat::名\nb");
    }
    #[test]
    fn operators_edit_words_lines_and_unicode_scalars() {
        // A pipe marks the cursor before and after the two-key operation.
        for (keys, before, after) in [
            ("cc", "left\n  na|me\nright", "left\n  |\nright"),
            ("dd", "left\n  na|me\nright", "left\n|right"),
            ("dd", "left\n|名", "|left"),
            ("dd", "|名", "|"),
            ("dw", "|αβ  cat", "|cat"),
            ("dw", "let |αβ\n  cat", "let| \n  cat"),
            ("dw", "|\n  cat", "  |cat"),
            ("cw", "|αβ  cat", "|  cat"),
            ("cw", "foo|::bar", "foo|bar"),
            ("cw", "foo|  bar", "foo|bar"),
            ("cw", "|\nnext", "|\nnext"),
            ("db", "foo αβ|xy", "foo |xy"),
            ("db", "foo αβ\n|xy", "foo| \nxy"),
            ("cb", "foo αβ|xy", "foo |xy"),
            ("d0", "foo|xy", "|xy"),
            ("c0", "foo|xy", "|xy"),
            ("d$", "α|xy\nz", "|α\nz"),
            ("c$", "α|xy\nz", "α|\nz"),
            ("dh", "α|β", "|β"),
            ("ch", "α|β", "|β"),
            ("dl", "α|β", "|α"),
            ("cl", "α|β", "α|"),
            ("dj", "a\n|b\nc\nd", "a\n|d"),
            ("ck", "a\n  b\n|c\nd", "a\n  |\nd"),
        ] {
            let mut b = Buffer::new(before.replace('|', ""));
            b.normal = true;
            b.pos = before.find('|').unwrap();
            let mut chars = keys.chars();
            assert!(!b.normal_key(chars.next().unwrap()));
            assert!(b.operator.is_some());
            b.normal_key(chars.next().unwrap());
            assert!(b.operator.is_none());
            assert_eq!(b.normal, keys.starts_with('d'), "{keys} mode");
            b.value.insert(b.pos, '|');
            assert_eq!(b.value, after, "{keys} on {before}");
        }
    }

    #[test]
    fn incomplete_or_invalid_operator_keeps_the_draft() {
        let mut b = Buffer::new("stay".into());
        b.normal = true;
        b.pos = 0;
        for key in ['d', 'z', 'c', 'k'] {
            assert!(!b.normal_key(key));
        }
        assert_eq!(b.value, "stay");
        assert!(b.normal && b.operator.is_none());
    }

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
