use std::{
    env, fs,
    io::{self, Write},
    process::Command,
};

use crate::Card;

const MARKER: &str = "// --- Your answer below ---";

pub fn edit(lang: &str, card: &Card, draft: &str) -> Result<String, String> {
    let mut file = tempfile::Builder::new()
        .prefix("srs-")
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

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use edtui::{
    EditorEventHandler, EditorMode, EditorState, Lines,
    actions::{
        Action, Chainable, Composed, DeleteChar, DeleteCharForward, DeleteLine, DeleteWordBackward,
        DeleteWordForward, InsertChar, LineBreak, MoveToFirst, SwitchMode,
        delete::DeleteToEndOfLine,
    },
    events::{KeyEventRegister, KeyInput},
};
use std::time::{Duration, Instant};

pub struct Buffer {
    state: EditorState,
    events: EditorEventHandler,
    parser: tree_sitter::Parser,
    // Hold incomplete Normal-mode chords outside the engine so Esc and app
    // shortcuts can cancel them without accidentally executing a partial command.
    prefix: String,
    count: Option<usize>,
    motion_count: Option<usize>,
    last_j: Option<(Instant, EditorState)>,
}

impl Buffer {
    pub fn new(value: String, lang: &str) -> Self {
        let language = match lang {
            "rust" => tree_sitter_rust::LANGUAGE,
            "javascript" => tree_sitter_javascript::LANGUAGE,
            _ => unreachable!("course language validated when loading"),
        };
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&language.into())
            .expect("compatible bundled grammar");
        let mut state = EditorState::new(Lines::from(&value));
        state.execute(SwitchMode(EditorMode::Insert));
        state.cursor.row = state.lines.len().saturating_sub(1);
        state.cursor.col = state.lines.len_col(state.cursor.row).unwrap_or(0);
        Self {
            state,
            parser,
            events: EditorEventHandler::vim_mode(),
            prefix: String::new(),
            count: None,
            motion_count: None,
            last_j: None,
        }
    }
    pub fn text(&self) -> String {
        self.state.lines.to_string()
    }
    pub fn editor_mut(&mut self) -> &mut EditorState {
        &mut self.state
    }
    pub fn mode_label(&self) -> String {
        self.state.mode.name().to_uppercase()
    }
    pub fn pending_hint(&self) -> String {
        format!(
            "{}{}{}",
            self.count.map(|n| n.to_string()).unwrap_or_default(),
            self.prefix,
            self.motion_count.map(|n| n.to_string()).unwrap_or_default()
        )
    }
    pub fn is_normal_idle(&self) -> bool {
        self.state.mode == EditorMode::Normal && self.prefix.is_empty() && self.count.is_none()
    }
    pub fn cancel_pending(&mut self) {
        self.prefix.clear();
        self.count = None;
        self.motion_count = None;
        self.last_j = None;
    }

    fn input(ch: char) -> KeyInput {
        if ch.is_ascii_uppercase() {
            KeyInput::shift(ch)
        } else {
            KeyInput::new(ch)
        }
    }

    /// EdTUI's native operator table covers words and text objects. Compose its
    /// existing actions for the additional two-key shortcuts shipped by this app.
    fn extra_binding(&self, seq: &str, n: usize) -> Option<Action> {
        let insert = SwitchMode(EditorMode::Insert);
        let col = self.state.cursor.col;
        let len = self.state.lines.len_col(self.state.cursor.row).unwrap_or(0);
        let action: Action = match seq {
            "db" => DeleteWordBackward(n).into(),
            "cb" => insert.chain(DeleteWordBackward(n)).into(),
            "d$" => DeleteToEndOfLine.into(),
            "c$" => insert.chain(DeleteToEndOfLine).into(),
            "d0" => DeleteChar(col).into(),
            "c0" => insert.chain(DeleteChar(col)).into(),
            "dh" => DeleteChar(n.min(col)).into(),
            "ch" => insert.chain(DeleteChar(n.min(col))).into(),
            "dl" => DeleteCharForward(n.min(len.saturating_sub(col))).into(),
            "cl" => insert
                .chain(DeleteCharForward(n.min(len.saturating_sub(col))))
                .into(),
            "cc" | "dj" | "dk" | "cj" | "ck" => {
                let row = self.state.cursor.row;
                let last = self.state.lines.len().saturating_sub(1);
                let first = if seq.ends_with('k') {
                    row.saturating_sub(n)
                } else {
                    row
                };
                let end = match seq {
                    "cc" => row.saturating_add(n - 1).min(last),
                    "cj" | "dj" => row.saturating_add(n).min(last),
                    _ => row,
                };
                if end == first && seq != "cc" {
                    return Some(Composed(vec![]).into());
                }
                let mut edits = Vec::new();
                if first < row {
                    edits.push(edtui::actions::MoveUp(row - first).into());
                }
                if seq.starts_with('d') {
                    edits.push(DeleteLine(end - first + 1).into());
                } else {
                    if end > first {
                        edits.extend([
                            edtui::actions::MoveDown(1).into(),
                            DeleteLine(end - first).into(),
                        ]);
                        if end < last {
                            edits.push(edtui::actions::MoveUp(1).into());
                        }
                    }
                    edits.extend([
                        MoveToFirst().into(),
                        insert.into(),
                        DeleteToEndOfLine.into(),
                    ]);
                }
                Composed(edits).into()
            }
            "cw" => edtui::actions::ChangeWord(n).into(),
            "dd" => DeleteLine(n).into(),
            "dw" => DeleteWordForward(n).into(),
            "x" => edtui::actions::RemoveChar(n).into(),
            _ => return None,
        };
        Some(action)
    }

    fn chord(&mut self, ch: char) {
        let count = if self.prefix.is_empty() {
            Some(&mut self.count)
        } else if matches!(self.prefix.as_str(), "c" | "d" | "y") {
            Some(&mut self.motion_count)
        } else {
            None
        };
        if let Some(slot) = count
            && let Some(digit) = ch.to_digit(10)
            && (digit > 0 || slot.is_some())
        {
            *slot = Some(
                slot.unwrap_or(0)
                    .saturating_mul(10)
                    .saturating_add(digit as usize),
            );
            return;
        }
        self.prefix.push(ch);
        let pending = match self.state.mode {
            EditorMode::Normal => matches!(
                self.prefix.as_str(),
                "d" | "c" | "y" | "g" | "f" | "t" | "di" | "ci" | "df" | "dt" | "cf" | "ct"
            ),
            EditorMode::Visual => matches!(self.prefix.as_str(), "g" | "i" | "f" | "t"),
            _ => false,
        };
        if pending {
            return;
        }
        let seq = std::mem::take(&mut self.prefix);
        // Counts are bounded by the draft's size; this keeps an accidental long
        // numeric prefix responsive even for motions already at a boundary.
        let n = self
            .count
            .take()
            .unwrap_or(1)
            .saturating_mul(self.motion_count.take().unwrap_or(1))
            .min(
                self.state
                    .lines
                    .iter_row()
                    .map(|l| l.len() + 1)
                    .sum::<usize>()
                    .max(1),
            );
        let mut repeats = n;
        let keys: Vec<_> = seq.chars().map(Self::input).collect();
        if self.state.mode == EditorMode::Normal
            && let Some(action) = self.extra_binding(&seq, n)
        {
            self.events
                .key_handler
                .insert(KeyEventRegister::n(keys.clone()), action);
            repeats = 1;
        }
        for _ in 0..repeats {
            for &key in &keys {
                self.events.on_key_event(key, &mut self.state);
            }
            if !matches!(self.state.mode, EditorMode::Visual | EditorMode::Normal) {
                break;
            }
        }
    }
    pub fn key(&mut self, key: KeyEvent) -> bool {
        self.key_at(key, Instant::now())
    }

    fn indented_newline(&mut self) {
        let cursor = self.state.cursor;
        let line = self
            .state
            .lines
            .iter_row()
            .nth(cursor.row)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let (left, right) = line.split_at(cursor.col.min(line.len()));
        let indent: String = left
            .iter()
            .take_while(|&&c| matches!(c, ' ' | '\t'))
            .collect();
        let prefix = left.iter().collect::<String>();
        let prefix = prefix.trim_end_matches([' ', '\t']);
        let opens_block = prefix.ends_with('{') && {
            // Tree-sitter columns count UTF-8 bytes, while edtui columns count characters.
            let start = tree_sitter::Point::new(cursor.row, prefix.len() - 1);
            let end = tree_sitter::Point::new(cursor.row, prefix.len());
            let source = self.text();
            self.parser.parse(source, None).is_some_and(|tree| {
                tree.root_node()
                    .descendant_for_point_range(start, end)
                    .is_some_and(|node| matches!(node.kind(), "{" | "${"))
            })
        };
        let between_braces = opens_block && right.first() == Some(&'}');

        self.state.execute(LineBreak(1));
        for c in indent.chars() {
            self.state.execute(InsertChar(c));
        }
        if opens_block {
            let unit = if indent.ends_with('\t') { "\t" } else { "    " };
            for c in unit.chars() {
                self.state.execute(InsertChar(c));
            }
        }
        if between_braces {
            let inside = self.state.cursor;
            self.state.execute(LineBreak(1));
            for c in indent.chars() {
                self.state.execute(InsertChar(c));
            }
            self.state.cursor = inside;
        }
    }
    fn key_at(&mut self, key: KeyEvent, now: Instant) -> bool {
        let previous = self.last_j.take();
        let before = self.state.lines.clone();
        let plain = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER);
        if self.state.mode == EditorMode::Insert
            && plain
            && key.code == KeyCode::Char('k')
            && let Some((at, snapshot)) = previous
            && now.duration_since(at) <= Duration::from_millis(400)
        {
            self.state = snapshot;
            self.events
                .on_key_event(KeyInput::new(KeyCode::Esc), &mut self.state);
        } else if self.state.mode == EditorMode::Insert
            && key.code == KeyCode::Enter
            && key.modifiers.is_empty()
        {
            self.indented_newline();
        } else if plain
            && let KeyCode::Char(c) = key.code
            && matches!(self.state.mode, EditorMode::Normal | EditorMode::Visual)
        {
            self.chord(c);
        } else {
            self.cancel_pending();
            if self.state.mode == EditorMode::Insert && plain && key.code == KeyCode::Char('j') {
                self.last_j = Some((now, self.state.clone()));
            }
            self.events.on_key_event(key, &mut self.state);
        }
        self.state.lines != before
    }
    pub fn paste(&mut self, text: &str) -> bool {
        self.cancel_pending();
        if text.is_empty() {
            return false;
        }
        if self.state.mode != EditorMode::Insert {
            self.state.execute(SwitchMode(EditorMode::Insert));
        }
        for c in text.replace("\r\n", "\n").chars() {
            if c == '\n' {
                self.state.execute(LineBreak(1));
            } else {
                self.state.execute(InsertChar(c));
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn char_key(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
    }
    fn normal(text: &str) -> Buffer {
        let mut b = Buffer::new(text.into(), "rust");
        b.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        b.state.cursor = edtui::Index2::new(0, 0);
        b
    }
    fn keys(b: &mut Buffer, seq: &str) {
        for c in seq.chars() {
            b.key(char_key(c));
        }
    }
    #[test]
    fn enter_indents_at_the_insert_cursor() {
        let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        for (left, right, expected) in [
            ("", "", "\nX"),
            ("    let ", "x = 1;", "    let \n    Xx = 1;"),
            ("if ready {", "", "if ready {\n    X"),
            ("\tif β {", "};", "\tif β {\n\t\tX\n\t};"),
        ] {
            let mut b = Buffer::new(format!("{left}{right}"), "rust");
            b.state.cursor.col = left.chars().count();
            b.key(enter);
            b.key(char_key('X'));
            assert_eq!(b.text(), expected);
            b.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
            keys(&mut b, "u");
            assert_eq!(b.text(), format!("{left}{right}"));
        }
    }

    #[test]
    fn brace_indentation_uses_the_course_grammar() {
        for (lang, left, right, inserted) in [
            ("rust", "// {", "}", "\n"),
            ("rust", "/* comment\n{", "} */", "\n"),
            ("rust", "let s = r#\"猫{", "}\"#;", "\n"),
            ("javascript", "const s = '猫{", "}';", "\n"),
            ("javascript", "const re = /[{", "}]/;", "\n"),
            ("javascript", "const s = `value {", "}`;", "\n"),
            ("javascript", "const s = `value ${", "}`;", "\n    \n"),
            ("javascript", "const f = () => {", "", "\n    "),
        ] {
            let mut b = Buffer::new(format!("{left}{right}"), lang);
            b.state.cursor.col = left.lines().last().unwrap().chars().count();
            b.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
            assert_eq!(
                b.text(),
                format!("{left}{inserted}{right}"),
                "{lang}: {left}"
            );
        }
    }

    #[test]
    fn text_objects_undo_redo_and_unicode() {
        let mut b = normal("sum(β + 2)");
        keys(&mut b, "4lci(");
        assert_eq!(b.text(), "sum()");
        keys(&mut b, "猫");
        b.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(b.text(), "sum(猫)");
        keys(&mut b, "u");
        assert_eq!(b.text(), "sum(β + 2)");
        b.key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL));
        assert_eq!(b.text(), "sum(猫)");
        keys(&mut b, "0ciw平均");
        assert_eq!(b.text(), "平均(猫)");
    }
    #[test]
    fn bracketed_paste_and_jk_preserve_literal_text() {
        let mut b = Buffer::new("α".into(), "rust");
        b.paste("jk\n\tλ");
        assert_eq!(b.text(), "αjk\n\tλ");
        let now = Instant::now();
        b.key_at(char_key('j'), now);
        b.key_at(char_key('k'), now + Duration::from_millis(250));
        assert!(b.is_normal_idle());
        assert_eq!(b.text(), "αjk\n\tλ");
        keys(&mut b, "A");
        b.key_at(char_key('j'), now);
        b.key_at(char_key('k'), now + Duration::from_secs(1));
        assert_eq!(b.text(), "αjk\n\tλjk");
    }
    #[test]
    fn line_and_word_commands() {
        let mut b = normal("foo one\ntwo\nthree\nfour");
        keys(&mut b, "wdb");
        assert_eq!(b.text(), "one\ntwo\nthree\nfour");
        keys(&mut b, "2dd");
        assert_eq!(b.text(), "three\nfour");
        keys(&mut b, "ccxyz");
        assert_eq!(b.text(), "xyz\nfour");
    }
    #[test]
    fn legacy_operator_motions_remain_available() {
        for (seq, before, after) in [
            ("ccX", "  nam|e\nnext", "  X\nnext"),
            ("chX", "α|β", "Xβ"),
            ("dh", "α|β", "β"),
            ("clX", "α|β", "αX"),
            ("dl", "α|β", "α"),
            ("c0X", "αβ|γ", "Xγ"),
            ("d0", "αβ|γ", "γ"),
            ("c$X", "α|βγ", "αX"),
            ("d$", "α|βγ", "α"),
            ("cbX", "ab |q", "Xq"),
            ("cjX", "  |ab\nnext\nlast", "  X\nlast"),
            ("ckX", "  first\n|second\nlast", "  X\nlast"),
            ("dk", "a\n|b\nlast", "last"),
            ("dj", "top\n|mid\nlast", "top"),
        ] {
            let (lead, tail) = before.split_once('|').unwrap();
            let mut b = normal(&format!("{lead}{tail}"));
            b.state.cursor = edtui::Index2::new(
                lead.bytes().filter(|&c| c == b'\n').count(),
                lead.rsplit('\n').next().unwrap().chars().count(),
            );
            keys(&mut b, seq);
            assert_eq!(b.text(), after, "{seq} on {before}");
        }
    }

    #[test]
    fn count_resets_and_incomplete_chords_cancel() {
        let mut b = normal("aa\nbb\ncc\ndd\nee");
        keys(&mut b, "2dddd");
        assert_eq!(b.text(), "dd\nee");
        keys(&mut b, "ci");
        assert_eq!(b.pending_hint(), "ci");
        b.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        keys(&mut b, "w");
        assert_eq!(b.text(), "dd\nee");
        assert!(b.is_normal_idle());
        keys(&mut b, "c");
        b.cancel_pending();
        keys(&mut b, "0");
        assert!(b.is_normal_idle());
        assert_eq!(b.state.mode, EditorMode::Normal);
        let mut b = normal("α beta gamma d");
        keys(&mut b, "d2w");
        assert_eq!(b.text(), "gamma d");
        keys(&mut b, "dw");
        assert_eq!(b.text(), "d");
    }
    #[test]
    fn external_buffer_preserves_comments_and_unicode() {
        assert_eq!(
            answer(&format!("// prompt\r\n{MARKER}\r\n// mine\r\nλ")).unwrap(),
            "// mine\nλ"
        );
        assert!(answer("lost marker").is_err());
    }
}
