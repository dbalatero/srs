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
            Constraint::Length(if area.width < 95 { 3 } else { 2 }),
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
        header.push(Line::styled("Two lessons started today. Take a break or revisit a lesson. New lessons open tomorrow.",Style::default().fg(Color::LightGreen)));
    }
    f.render_widget(Paragraph::new(header).wrap(Wrap { trim: true }), regions[0]);
    let keys = match app.screen {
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
                    let detail = if unmet.is_empty() && app.paced(l) {
                        "   (tomorrow)".to_owned()
                    } else if unmet.is_empty() {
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
            "↑/↓ select   Enter open   Esc back   Ctrl-C quit"
        }
        Screen::Study | Screen::Read => {
            study(f, app, regions[1]);
            if app.screen == Screen::Read {
                "Ctrl-U/D scroll   Esc back"
            } else if app.current().pending {
                "Enter continue   T review tomorrow   Ctrl-U/D scroll   Esc back"
            } else if !app.can_predict_error() {
                "Ctrl-R run   Ctrl-E editor   Ctrl-G reveal   Ctrl-U/D scroll   Esc back/cancel   Ctrl-C quit"
            } else {
                "Ctrl-R run   Ctrl-E editor   Ctrl-G reveal   Ctrl-P doesn’t compile   Ctrl-U/D scroll   Esc back/cancel   Ctrl-C quit"
            }
        }
    };
    f.render_widget(
        Paragraph::new(keys)
            .wrap(Wrap { trim: true })
            .style(Style::default().fg(DIM)),
        regions[2],
    );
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
        let c = &app.lesson().cards[i];
        if i == last && i > 0 {
            anchor = lines.len();
            if !read && i > first {
                history_end = lines.len();
            }
        }
        lines.push(label(if c.kind == "repair" {
            "Repair the code"
        } else {
            "Predict the value"
        }));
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
            "{}   ·   Question {} of {}",
            if app.review { "Review" } else { "Lesson" },
            app.question + 1,
            app.lesson().cards.len()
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
        f.render_widget(
            Paragraph::new(format!(
                "Enter  Continue in {} day(s)     T  Review tomorrow",
                app.current().next_days()
            ))
            .style(strong(Color::LightGreen))
            .block(panel("Solved")),
            regions[1],
        );
        return;
    }
    let (mode, background) = if app.draft.normal {
        ("[NORMAL]", mocha::BLUE)
    } else {
        ("[INSERT]", mocha::GREEN)
    };
    let hint = match app.draft.operator {
        Some(super::editor::Operator::Change) => "c… change · Esc cancel",
        Some(super::editor::Operator::Delete) => "d… delete · Esc cancel",
        None if app.job.is_some() => "Running…",
        None if app.draft.normal => "i insert",
        None => "jk normal",
    };
    let block = bordered_panel().title(Line::from(vec![
        Span::styled(" Your answer ", strong(DIM)),
        Span::styled(mode, strong(mocha::BASE).bg(background)),
        Span::styled(format!(" {hint} "), strong(DIM)),
    ]));
    let input = block.inner(regions[1]);
    let before = &app.draft.value[..app.draft.pos];
    let row = before
        .bytes()
        .filter(|&b| b == b'\n')
        .count()
        .min(u16::MAX as usize) as u16;
    let col = Line::raw(before.rsplit('\n').next().unwrap_or(""))
        .width()
        .min(u16::MAX as usize) as u16;
    let top = row.saturating_sub(input.height.saturating_sub(1));
    let left = col.saturating_sub(input.width.saturating_sub(1));
    f.render_widget(
        Paragraph::new(app.draft.value.split('\n').map(pieces).collect::<Vec<_>>())
            .block(block)
            .scroll((top, left)),
        regions[1],
    );
    if input.width > 0 && input.height > 0 {
        f.set_cursor_position((input.x + col - left, input.y + row - top));
    }
}
