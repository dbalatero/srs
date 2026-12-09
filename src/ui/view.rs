use super::{App, Screen};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap},
};

const ACCENT: Color = Color::LightCyan;
const DIM: Color = Color::Gray;
fn strong(c: Color) -> Style {
    Style::default().fg(c).add_modifier(Modifier::BOLD)
}
fn label(s: impl Into<String>) -> Line<'static> {
    Line::styled(s.into(), strong(ACCENT))
}
fn bordered_panel() -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::DarkGray))
}
fn panel(title: impl Into<String>) -> Block<'static> {
    bordered_panel().title(Span::styled(format!(" {} ", title.into()), strong(DIM)))
}
// Catppuccin Mocha · https://catppuccin.com/palette/
mod mocha {
    use super::Color;
    pub(super) const MAUVE: Color = Color::Rgb(203, 166, 247);
    pub(super) const GREEN: Color = Color::Rgb(166, 227, 161);
    pub(super) const PEACH: Color = Color::Rgb(250, 179, 135);
    pub(super) const YELLOW: Color = Color::Rgb(249, 226, 175);
    pub(super) const BASE: Color = Color::Rgb(30, 30, 46);
    pub(super) const BLUE: Color = Color::Rgb(137, 180, 250);
    pub(super) const SKY: Color = Color::Rgb(137, 220, 235);
    pub(super) const TEXT: Color = Color::Rgb(205, 214, 244);
    pub(super) const OVERLAY_1: Color = Color::Rgb(127, 132, 156);
    pub(super) const OVERLAY_2: Color = Color::Rgb(147, 153, 178);
}

fn pieces(source: &str) -> Line<'static> {
    let mut spans = Vec::new();
    let mut rest = source;
    while !rest.is_empty() {
        let c = rest.chars().next().unwrap();
        let (len, color) = if rest.starts_with("//") {
            (rest.len(), mocha::OVERLAY_2)
        } else if c == '"' || c == '\'' || c == '`' {
            let mut end = c.len_utf8();
            let mut escape = false;
            for ch in rest[end..].chars() {
                end += ch.len_utf8();
                if ch == c && !escape {
                    break;
                }
                escape = ch == '\\' && !escape;
            }
            (end, mocha::GREEN)
        } else if c.is_alphanumeric() || c == '_' {
            let n = rest
                .find(|ch: char| !ch.is_alphanumeric() && ch != '_')
                .unwrap_or(rest.len());
            let word = &rest[..n];
            let col = match word {
                "let" | "mut" | "fn" | "return" | "match" | "if" | "else" | "for" | "in"
                | "while" | "struct" | "enum" | "impl" | "trait" | "async" | "await" | "move"
                | "use" | "pub" | "as" | "dyn" | "where" | "type" | "unsafe" | "const"
                | "function" | "new" | "class" => mocha::MAUVE,
                "true" | "false" | "null" | "undefined" => mocha::PEACH,
                "bool" | "char" | "str" | "u8" | "u16" | "u32" | "u64" | "u128" | "usize"
                | "i8" | "i16" | "i32" | "i64" | "i128" | "isize" | "f32" | "f64" => mocha::YELLOW,
                _ if c.is_numeric() => mocha::PEACH,
                _ if c.is_uppercase() => mocha::YELLOW,
                _ if rest[n..].trim_start().starts_with('(')
                    || rest[n..].starts_with('!') && !rest[n..].starts_with("!=") =>
                {
                    mocha::BLUE
                }
                _ => mocha::TEXT,
            };
            (n, col)
        } else if "+-*/%=<>!&|^?".contains(c) {
            (c.len_utf8(), mocha::SKY)
        } else {
            (c.len_utf8(), mocha::TEXT)
        };
        spans.push(Span::styled(
            rest[..len].to_string(),
            Style::default().fg(color),
        ));
        rest = &rest[len..];
    }
    Line::from(spans)
}

pub(super) fn draw(f: &mut Frame, app: &mut App<'_>) {
    let area = f.area();
    let pause =
        matches!(app.screen, Screen::Catalog | Screen::Outline) && app.starts_remaining == 0;
    let help = help_lines(app, area.width.max(1) as usize);
    let regions = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(if pause && area.width < 82 {
                4
            } else if pause {
                3
            } else {
                2
            }),
            Constraint::Min(1),
            Constraint::Length(1),
            Constraint::Length(help.len() as u16),
        ])
        .split(area);
    let title = match app.screen {
        Screen::Catalog => "Courses",
        Screen::Outline => &app.course().title,
        Screen::Study | Screen::Read => &app.lesson().title,
    };
    let mut header = vec![Line::from(vec![
        Span::styled(" EXECUTE RUST ", strong(Color::Black).bg(ACCENT)),
        Span::styled(format!("  {title}"), strong(Color::Reset)),
    ])];
    if pause {
        header.push(Line::styled(
            "Daily lesson limit reached. Take a break, review, or choose one more lesson.",
            Style::default().fg(Color::LightGreen),
        ));
    }
    f.render_widget(
        Paragraph::new(header).wrap(Wrap { trim: false }),
        regions[0],
    );
    match app.screen {
        Screen::Catalog | Screen::Outline => {
            let catalog = app.screen == Screen::Catalog;
            let mut items = Vec::new();
            if catalog {
                for (i, c) in app.courses.iter().enumerate() {
                    let done = (0..c.lessons.len()).filter(|&l| app.complete(i, l)).count();
                    items.push(ListItem::new(vec![
                        Line::styled(c.title.clone(), strong(Color::Reset)),
                        Line::styled(
                            format!(
                                "   {done}/{} lessons   ·   {} due",
                                c.lessons.len(),
                                app.due(i).len()
                            ),
                            Style::default().fg(DIM),
                        ),
                        Line::raw(""),
                    ]));
                }
            } else {
                items.push(ListItem::new(label(format!(
                    "Review due questions   ·   {}",
                    app.due(app.course).len()
                ))));
                for (l, lesson) in app.course().lessons.iter().enumerate() {
                    let (status, color) = if app.complete(app.course, l) {
                        ("✓", Color::LightGreen)
                    } else if app.unlocked(l) {
                        ("○", ACCENT)
                    } else {
                        ("·", Color::DarkGray)
                    };
                    let unmet: Vec<_> = lesson
                        .requires
                        .iter()
                        .filter_map(|id| {
                            app.course()
                                .lessons
                                .iter()
                                .enumerate()
                                .find(|(i, x)| &x.id == id && !app.complete(app.course, *i))
                                .map(|(_, x)| x.title.as_str())
                        })
                        .collect();
                    let detail = if app.unlocked(l) && app.paced(l) {
                        "   (tomorrow · n to start now)".to_owned()
                    } else if app.unlocked(l) {
                        String::new()
                    } else {
                        format!("   (requires {})", unmet.join(", "))
                    };
                    items.push(ListItem::new(Line::from(vec![
                        Span::styled(format!("{status}  "), strong(color)),
                        Span::raw(lesson.title.clone()),
                        Span::styled(detail, Style::default().fg(DIM)),
                    ])));
                }
            }
            let mut state = ListState::default().with_selected(Some(app.selection));
            f.render_stateful_widget(
                List::new(items)
                    .block(panel(if catalog { "Course library" } else { "Lessons" }))
                    .highlight_symbol(" › ")
                    .highlight_style(Style::default().bg(Color::Indexed(237))),
                regions[1],
                &mut state,
            );
        }
        Screen::Study | Screen::Read => study(f, app, regions[1]),
    }
    f.render_widget(
        Paragraph::new(help).style(Style::default().fg(DIM)),
        regions[3],
    );
}

fn help_lines(app: &App<'_>, width: usize) -> Vec<Line<'static>> {
    let mut shortcuts = Vec::new();
    match app.screen {
        Screen::Catalog | Screen::Outline => shortcuts.extend([
            ("↑/↓", "select"),
            ("Enter", "open"),
            ("Esc", "back"),
            ("Ctrl-C", "quit"),
        ]),
        Screen::Read => shortcuts.extend([("Ctrl-U/D", "scroll"), ("Esc", "back")]),
        Screen::Study if app.current().pending => shortcuts.extend([
            ("Enter", "continue"),
            ("T", "review tomorrow"),
            ("C", "ask Codex"),
            ("Ctrl-U/D", "scroll"),
            ("Esc", "back"),
        ]),
        Screen::Study => {
            shortcuts.extend([
                ("Ctrl-S", "run"),
                ("Ctrl-E", "editor"),
                ("Ctrl-G", "reveal"),
            ]);
            if app.can_predict_error() {
                shortcuts.push(("Ctrl-P", "doesn’t compile"));
            }
            shortcuts.extend([
                ("Ctrl-U/D", "scroll"),
                ("Esc", "normal/back/cancel"),
                ("Ctrl-C", "quit"),
            ]);
        }
    }
    shortcuts.push(("Ctrl-T", "ask Codex"));
    let mut lines = Vec::new();
    if let Some(error) = &app.tutor_error {
        lines.push(Line::raw(error.clone()));
    }
    let mut row = Line::default();
    for (key, action) in shortcuts {
        let key = Span::styled(key, Style::default().fg(mocha::YELLOW));
        let action = Span::raw(action);
        if !row.spans.is_empty() && row.width() + 4 + key.width() + action.width() > width {
            lines.push(std::mem::take(&mut row));
        }
        if !row.spans.is_empty() {
            row.push_span("   ");
        }
        row.push_span(key);
        row.push_span(" ");
        row.push_span(action);
    }
    lines.push(row);
    lines
}

fn study(f: &mut Frame, app: &mut App<'_>, area: Rect) {
    let read = app.screen == Screen::Read;
    let pending = !read && app.current().pending;
    let regions = Layout::vertical([
        Constraint::Min(3),
        Constraint::Length(if read {
            0
        } else if pending {
            3
        } else {
            (area.height / 3).clamp(4, 12)
        }),
    ])
    .split(area);
    let mut lines = vec![Line::raw(app.lesson().intro.clone()), Line::raw("")];
    let last = if read {
        app.lesson().cards.len() - 1
    } else {
        app.question
    };
    let first = if !read && app.review { last } else { 0 };
    let mut anchor = 0;
    let mut history_end = 0;
    for i in first..=last {
        if !read && i < last && app.progress[&(app.course, app.lesson, i)].due.is_none() {
            // A course update can insert an unseen question before a saved draft.
            continue;
        }
        let c = &app.lesson().cards[i];
        if i == last && i > 0 {
            anchor = lines.len();
            if !read && i > first {
                history_end = lines.len();
            }
        }
        let heading = c.title.as_deref().unwrap_or_else(|| c.instruction());
        lines.push(Line::styled(format!("# {heading}"), strong(mocha::PEACH)));
        lines.extend(c.prompt.lines().map(|s| Line::raw(s.to_owned())));
        for code in [&c.setup, &c.code, &c.check] {
            if !code.trim().is_empty() {
                lines.push(Line::raw(""));
                lines.extend(code.lines().map(pieces));
            }
        }
        if read || i < last || pending {
            lines.push(Line::raw(""));
            lines.push(label("Author’s answer"));
            if c.compile_error {
                lines.push(Line::raw("Doesn’t compile"));
            } else {
                lines.extend(c.solution.lines().map(pieces));
            }
            lines.push(Line::styled(
                c.explanation.clone(),
                Style::default().fg(Color::LightGreen),
            ));
        }
        if i < last || read || !app.feedback.is_empty() {
            lines.push(Line::raw(""));
        }
    }
    if read {
        lines.push(Line::raw(app.lesson().reference.clone()));
    }
    if !read && !app.feedback.is_empty() {
        anchor = lines.len();
        lines.push(label("Feedback"));
        lines.extend(app.feedback.lines().map(|s| Line::raw(s.to_owned())));
    }
    let title = if read {
        "Lesson reference".into()
    } else {
        format!(
            "{}   ·   Question {} of {}   ·   {}",
            if app.review { "Review" } else { "Lesson" },
            app.question + 1,
            app.lesson().cards.len(),
            app.card().instruction()
        )
    };
    let inner = panel(&title).inner(regions[0]);
    // Wrap once so page scrolling and the initial question anchor use rendered rows.
    let width = inner.width.max(1) as usize;
    let mut rows = Vec::new();
    let mut start = 0;
    for (i, line) in lines.into_iter().enumerate() {
        if i == anchor {
            start = rows.len();
        }
        let mut row = Vec::new();
        let mut size = 0;
        for span in line.spans {
            let style = if i < history_end {
                Style::default().fg(mocha::OVERLAY_1)
            } else {
                line.style.patch(span.style)
            };
            let mut chunk = String::new();
            for word in span.content.split_inclusive(char::is_whitespace) {
                let len = Line::raw(word).width();
                if size > 0 && size + len > width && len <= width {
                    row.push(Span::styled(std::mem::take(&mut chunk), style));
                    rows.push(Line::from(std::mem::take(&mut row)));
                    size = 0;
                }
                for ch in word.chars() {
                    let n = Line::raw(ch.to_string()).width();
                    if size + n > width {
                        row.push(Span::styled(std::mem::take(&mut chunk), style));
                        rows.push(Line::from(std::mem::take(&mut row)));
                        size = 0;
                    }
                    chunk.push(ch);
                    size += n;
                }
            }
            row.push(Span::styled(chunk, style));
        }
        rows.push(Line::from(row));
    }
    let max = rows
        .len()
        .saturating_sub(inner.height as usize)
        .min((u16::MAX - 1) as usize) as u16;
    if app.scroll == u16::MAX {
        app.scroll = (start as u16).min(max);
    }
    app.scroll = app.scroll.min(max);
    let mut content = inner;
    if !read {
        let visible_rows = rows.len().min(inner.height as usize) as u16;
        content.y += inner.height - visible_rows;
        content.height = visible_rows;
    }
    f.render_widget(panel(title), regions[0]);
    f.render_widget(Paragraph::new(rows).scroll((app.scroll, 0)), content);
    if read {
        return;
    }
    if pending {
        let days = app.current().next_days();
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled("Enter", strong(mocha::GREEN)),
                Span::raw(format!(
                    "  Continue in {} {}     ",
                    days,
                    if days == 1 { "day" } else { "days" }
                )),
                Span::styled("T", strong(mocha::PEACH)),
                Span::raw("  Review tomorrow"),
            ]))
            .style(Style::default().fg(Color::White))
            .block(panel("Solved")),
            regions[1],
        );
        return;
    }
    let mode_label = app.draft.mode_label();
    let pending_hint = app.draft.pending_hint();
    let editor = app.draft.editor_mut();
    let (color, hint) = match editor.mode {
        edtui::EditorMode::Insert => (mocha::GREEN, "jk or Esc normal".to_owned()),
        edtui::EditorMode::Normal => (mocha::BLUE, "i insert · v select".to_owned()),
        edtui::EditorMode::Visual => (mocha::MAUVE, "y yank · d delete · Esc normal".to_owned()),
        edtui::EditorMode::Search => (mocha::PEACH, format!("/{}", editor.search_pattern())),
    };
    let hint = if app.job.is_some() {
        "Running…".to_owned()
    } else if !pending_hint.is_empty() {
        format!("{pending_hint} · Esc cancel")
    } else {
        hint
    };
    let block = panel("Your answer").title_bottom(Line::from(vec![
        Span::styled(format!(" {mode_label} "), strong(mocha::BASE).bg(color)),
        Span::styled(format!(" {hint} "), strong(DIM)),
    ]));
    let input = block.inner(regions[1]);
    f.render_widget(block, regions[1]);
    if input.is_empty() {
        return;
    }
    render_answer(f, editor, input);
}

fn render_answer(f: &mut Frame, editor: &mut edtui::EditorState, input: Rect) {
    // Only rows near the cursor can be visible in an unwrapped editor.
    let height = usize::from(input.height);
    let start = editor.cursor.row.saturating_sub(height);
    editor.highlights.clear();
    for (row, chars) in editor
        .lines
        .iter_row()
        .enumerate()
        .skip(start)
        .take(height * 2 + 1)
    {
        let source: String = chars.iter().collect();
        let mut col = 0;
        for span in pieces(&source).spans {
            let end = col + span.content.chars().count();
            if span.style.fg != Some(mocha::TEXT) {
                editor.highlights.push(edtui::Highlight::new(
                    edtui::Index2::new(row, col),
                    edtui::Index2::new(row, end - 1),
                    span.style,
                ));
            }
            col = end;
        }
    }
    let theme = edtui::EditorTheme::default()
        .base(Style::default().fg(mocha::TEXT))
        .selection_style(Style::default().fg(mocha::BASE).bg(mocha::MAUVE))
        .cursor_style(Style::default().fg(mocha::BASE).bg(mocha::TEXT))
        .hide_status_line();
    f.render_widget(
        edtui::EditorView::new(editor).theme(theme).wrap(false),
        input,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn editor_renders_selection_over_syntax_and_keeps_other_rows_highlighted() {
        let mut editor = edtui::EditorState::new(edtui::Lines::from("let α = 1;\nlet β = 2;"));
        edtui::EditorEventHandler::vim_mode().on_key_event(
            KeyEvent::new(KeyCode::Char('V'), KeyModifiers::SHIFT),
            &mut editor,
        );
        assert!(editor.selection.as_ref().unwrap().line_mode);
        let mut terminal = Terminal::new(TestBackend::new(24, 3)).unwrap();
        terminal
            .draw(|f| render_answer(f, &mut editor, f.area()))
            .unwrap();
        let rendered = terminal.backend().buffer();
        assert_eq!(rendered[(4, 0)].symbol(), "α");
        assert_eq!(rendered[(4, 0)].bg, mocha::MAUVE);
        assert_eq!(rendered[(0, 1)].fg, mocha::MAUVE);
        assert_eq!(rendered[(8, 1)].fg, mocha::PEACH);
    }
}
