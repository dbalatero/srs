mod editor;
mod view;

use crate::{
    Card, Course, Lesson, runner,
    store::{Progress, Store},
};
use crossterm::{
    event::{
        self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode as K, KeyEvent,
        KeyEventKind, KeyModifiers as M,
    },
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use editor::Buffer;
use ratatui::{Terminal, backend::CrosstermBackend};
use std::{
    collections::HashMap,
    error::Error,
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
type Res<T> = Result<T, Box<dyn Error>>;
type Term = Terminal<CrosstermBackend<io::Stdout>>;
type Position = (usize, usize, usize);

struct Console;
impl Console {
    fn enter() -> io::Result<()> {
        enable_raw_mode()?;
        execute!(io::stdout(), EnterAlternateScreen, EnableBracketedPaste)
    }
    fn leave() -> io::Result<()> {
        disable_raw_mode()?;
        execute!(
            io::stdout(),
            DisableBracketedPaste,
            LeaveAlternateScreen,
            crossterm::cursor::Show
        )
    }
}
impl Drop for Console {
    fn drop(&mut self) {
        let _ = Self::leave();
    }
}

struct Job {
    cancel: Arc<AtomicBool>,
    result: mpsc::Receiver<Result<(), String>>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[derive(PartialEq, Eq)]
enum Screen {
    Catalog,
    Outline,
    Study,
    Read,
}
struct App<'a> {
    courses: &'a [Course],
    store: &'a Store,
    progress: HashMap<Position, Progress>,
    screen: Screen,
    course: usize,
    lesson: usize,
    question: usize,
    selection: usize,
    starts_remaining: usize,
    review: bool,
    draft: Buffer,
    scroll: u16,
    feedback: String,
    job: Option<Job>,
}

impl App<'_> {
    fn course(&self) -> &Course {
        &self.courses[self.course]
    }
    fn lesson(&self) -> &Lesson {
        &self.course().lessons[self.lesson]
    }
    fn card(&self) -> &Card {
        &self.lesson().cards[self.question]
    }
    fn pos(&self) -> Position {
        (self.course, self.lesson, self.question)
    }
    fn current(&self) -> &Progress {
        &self.progress[&self.pos()]
    }
    fn complete(&self, c: usize, l: usize) -> bool {
        (0..self.courses[c].lessons[l].cards.len()).all(|q| self.progress[&(c, l, q)].due.is_some())
    }
    fn paced(&self, l: usize) -> bool {
        self.starts_remaining == 0
            && (0..self.course().lessons[l].cards.len()).all(|q| {
                let progress = &self.progress[&(self.course, l, q)];
                progress.draft.is_none() && progress.due.is_none()
            })
    }
    fn unlocked(&self, l: usize) -> bool {
        self.course().lessons[l].requires.iter().all(|id| {
            self.course()
                .lessons
                .iter()
                .enumerate()
                .any(|(i, x)| x.id == *id && self.complete(self.course, i))
        })
    }
    fn due(&self, c: usize) -> Vec<Position> {
        let mut cards: Vec<_> = self
            .progress
            .iter()
            .filter(|(p, s)| p.0 == c && s.is_due())
            .map(|(&p, s)| (s.due, p))
            .collect();
        cards.sort();
        cards.into_iter().map(|(_, p)| p).collect()
    }
    fn load(&mut self) -> Res<()> {
        for (c, course) in self.courses.iter().enumerate() {
            for (l, lesson) in course.lessons.iter().enumerate() {
                for (q, card) in lesson.cards.iter().enumerate() {
                    self.progress
                        .insert((c, l, q), self.store.get(&course.id, &lesson.id, &card.id)?);
                }
            }
        }
        Ok(())
    }
    fn refresh(&mut self) -> Res<()> {
        let p = self
            .store
            .get(&self.course().id, &self.lesson().id, &self.card().id)?;
        self.progress.insert(self.pos(), p);
        Ok(())
    }
    fn save(&self) -> Res<()> {
        self.store.draft(
            &self.course().id,
            &self.lesson().id,
            &self.card().id,
            &self.draft.value,
        )?;
        Ok(())
    }
    fn open(&mut self, pos: Position) -> Res<()> {
        (self.course, self.lesson, self.question) = pos;
        self.review = self.current().due.is_some();
        self.screen = Screen::Study;
        self.feedback.clear();
        self.scroll = u16::MAX;
        self.draft = Buffer::new(self.current().draft.clone().unwrap_or_else(|| {
            if self.card().kind == "repair" {
                self.card().code.clone()
            } else {
                String::new()
            }
        }));
        if !self.current().pending {
            if self.review {
                self.save()?;
            } else if !self.store.start_or_resume(
                &self.course().id,
                &self.lesson().id,
                &self.card().id,
                &self.draft.value,
            )? {
                self.starts_remaining = 0;
                self.outline();
            }
        }
        Ok(())
    }
    fn outline(&mut self) {
        self.screen = Screen::Outline;
        self.scroll = 0;
        self.job = None;
        self.selection = if !self.due(self.course).is_empty() {
            0
        } else {
            (0..self.course().lessons.len())
                .find(|&i| self.unlocked(i) && !self.paced(i) && !self.complete(self.course, i))
                .unwrap_or(0)
                + 1
        };
    }
    fn schedule(&mut self, tomorrow: bool) -> Res<()> {
        self.store.schedule(
            &self.course().id,
            &self.lesson().id,
            &self.card().id,
            tomorrow,
        )?;
        self.refresh()?;
        if self.review {
            if let Some(&p) = self.due(self.course).first() {
                return self.open(p);
            }
        } else if let Some(q) = (0..self.lesson().cards.len())
            .find(|&q| self.progress[&(self.course, self.lesson, q)].due.is_none())
        {
            return self.open((self.course, self.lesson, q));
        }
        self.outline();
        Ok(())
    }
    fn can_predict_error(&self) -> bool {
        self.card().kind == "predict" && self.course().lang == "rust"
    }
    fn submit(&mut self, error: bool) {
        self.job = None;
        let flag = Arc::new(AtomicBool::new(false));
        let cancel = flag.clone();
        let card = self.card().clone();
        let answer = self.draft.value.clone();
        let lang = self.course().lang.clone();
        let (tx, result) = mpsc::channel();
        let worker = thread::spawn(move || {
            let _ = tx.send(runner::grade(&lang, &card, &answer, error, &cancel));
        });
        self.feedback.clear();
        self.job = Some(Job {
            worker: Some(worker),
            cancel: flag,
            result,
        });
    }
    fn poll(&mut self) -> Res<()> {
        if let Some(job) = &self.job {
            let result = match job.result.try_recv() {
                Ok(x) => x,
                Err(mpsc::TryRecvError::Empty) => return Ok(()),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Err("The grading worker stopped. Submit to retry.".into())
                }
            };
            self.job = None;
            self.scroll = u16::MAX;
            match result {
                Ok(()) => {
                    self.store.solved(
                        &self.course().id,
                        &self.lesson().id,
                        &self.card().id,
                        &self.draft.value,
                    )?;
                    self.refresh()?;
                    self.draft.operator = None;
                    self.feedback.clear();
                }
                Err(msg) => self.feedback = msg,
            }
        }
        Ok(())
    }
    fn changed(&mut self) -> Res<()> {
        self.job = None;
        self.save()
    }
    fn key(&mut self, k: KeyEvent, terminal: &mut Term) -> Res<bool> {
        let ctrl = k.modifiers.contains(M::CONTROL);
        if k.code != K::Char('k') || !k.modifiers.is_empty() {
            self.draft.last_j = None;
        }
        if self.draft.operator.is_some() {
            if k.code == K::Esc {
                self.draft.operator = None;
                return Ok(true);
            }
            if ctrl
                || k.modifiers.contains(M::ALT)
                || !matches!(
                    k.code,
                    K::Char(_) | K::Left | K::Right | K::Up | K::Down | K::Home | K::End
                )
            {
                self.draft.operator = None;
            }
        }
        if ctrl && k.code == K::Char('c') {
            return Ok(false);
        }
        match self.screen {
            Screen::Catalog | Screen::Outline => {
                let catalog = self.screen == Screen::Catalog;
                let count = if catalog {
                    self.courses.len()
                } else {
                    self.course().lessons.len() + 1
                };
                match k.code {
                    K::Esc | K::Char('q') => {
                        if catalog {
                            return Ok(false);
                        }
                        self.screen = Screen::Catalog;
                        self.selection = self.course;
                    }
                    K::Down | K::Char('j') => {
                        self.selection = (self.selection + 1).min(count.saturating_sub(1))
                    }
                    K::Up | K::Char('k') => self.selection = self.selection.saturating_sub(1),
                    K::Enter if catalog => {
                        self.course = self.selection;
                        self.outline();
                    }
                    K::Enter if self.selection == 0 => {
                        if let Some(&p) = self.due(self.course).first() {
                            self.open(p)?;
                        }
                    }
                    K::Enter => {
                        let l = self.selection - 1;
                        if self.unlocked(l) {
                            self.lesson = l;
                            if let Some(q) = (0..self.lesson().cards.len())
                                .find(|&q| self.progress[&(self.course, l, q)].due.is_none())
                            {
                                self.open((self.course, l, q))?;
                            } else {
                                self.screen = Screen::Read;
                                self.scroll = 0;
                            }
                        }
                    }
                    _ => {}
                }
            }
            Screen::Read | Screen::Study => {
                match k.code {
                    K::Esc => {
                        if self.job.take().is_some() {
                            self.feedback = "Grading cancelled.".into();
                        } else {
                            if self.screen == Screen::Study {
                                self.refresh()?;
                            }
                            self.outline();
                        }
                        return Ok(true);
                    }
                    K::PageUp | K::Char('u') if ctrl || k.code == K::PageUp => {
                        self.scroll = self.scroll.saturating_sub(5);
                        return Ok(true);
                    }
                    K::PageDown | K::Char('d') if ctrl || k.code == K::PageDown => {
                        self.scroll = self.scroll.saturating_add(5);
                        return Ok(true);
                    }
                    _ => {}
                }
                if self.screen == Screen::Read {
                    return Ok(true);
                }
                if self.current().pending {
                    match k.code {
                        K::Enter => self.schedule(false)?,
                        K::Char('t') => self.schedule(true)?,
                        _ => {}
                    }
                    return Ok(true);
                }
                match k.code {
                    K::Char('r') if ctrl => self.submit(false),
                    K::Char('p') if ctrl && self.can_predict_error() => self.submit(true),
                    K::Char('e') if ctrl => {
                        self.job = None;
                        Console::leave()?;
                        let result =
                            editor::edit(&self.course().lang, self.card(), &self.draft.value);
                        Console::enter()?;
                        terminal.clear()?;
                        match result {
                            Ok(value) => {
                                self.draft = Buffer::new(value);
                                self.save()?;
                                self.submit(false);
                            }
                            Err(msg) => self.feedback = msg,
                        }
                    }
                    K::Char('g') if ctrl => {
                        self.job = None;
                        self.scroll = u16::MAX;
                        self.feedback = format!(
                            "Author’s answer\n{}\n{}",
                            if self.card().compile_error {
                                "Doesn’t compile"
                            } else {
                                &self.card().solution
                            },
                            self.card().explanation
                        );
                    }
                    _ if self.draft.normal => {
                        let motion = match k.code {
                            K::Left => Some('h'),
                            K::Right => Some('l'),
                            K::Up => Some('k'),
                            K::Down => Some('j'),
                            K::Home => Some('0'),
                            K::End => Some('$'),
                            K::Char(c) if !ctrl && !k.modifiers.contains(M::ALT) => Some(c),
                            _ => None,
                        };
                        if motion.is_some_and(|c| self.draft.normal_key(c)) {
                            self.changed()?;
                        }
                    }
                    K::Left => self.draft.left(),
                    K::Right => self.draft.right(),
                    K::Up => self.draft.vertical(false),
                    K::Down => self.draft.vertical(true),
                    K::Home => self.draft.home(),
                    K::End => self.draft.end(),
                    K::Backspace => {
                        self.draft.backspace();
                        self.changed()?;
                    }
                    K::Delete => {
                        self.draft.delete();
                        self.changed()?;
                    }
                    K::Enter => {
                        self.draft.insert("\n");
                        self.changed()?;
                    }
                    K::Tab => {
                        self.draft.insert("    ");
                        self.changed()?;
                    }
                    K::Char(c) if !ctrl && !k.modifiers.contains(M::ALT) => {
                        self.draft.type_char(c, std::time::Instant::now());
                        self.changed()?;
                    }
                    _ => {}
                }
            }
        }
        Ok(true)
    }
}

pub fn run(courses: &[Course], store: &mut Store) -> Res<()> {
    session(courses, store, false)
}
pub fn demo(courses: &[Course], store: &mut Store) -> Res<()> {
    session(courses, store, true)
}
fn session(courses: &[Course], store: &Store, demo: bool) -> Res<()> {
    let mut app = App {
        courses,
        store,
        progress: HashMap::new(),
        screen: Screen::Catalog,
        course: 0,
        lesson: 0,
        question: 0,
        selection: 0,
        starts_remaining: store.starts_remaining()?,
        review: false,
        draft: Buffer::default(),
        scroll: 0,
        feedback: String::new(),
        job: None,
    };
    app.load()?;
    if demo {
        app.open((0, 0, 0))?;
    } else if let Some((c, l, q)) = store.resume()? {
        let pos = app.progress.keys().copied().find(|&(ci, li, qi)| {
            let course = &courses[ci];
            let lesson = &course.lessons[li];
            course.id == c && lesson.id == l && lesson.cards[qi].id == q
        });
        if let Some(p) = pos {
            app.open(p)?;
        }
    }
    let _guard = Console;
    Console::enter()?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    loop {
        app.poll()?;
        if matches!(app.screen, Screen::Outline | Screen::Catalog) {
            app.starts_remaining = store.starts_remaining()?;
        }
        terminal.draw(|f| view::draw(f, &mut app))?;
        let refresh = if app.job.is_some() {
            Duration::from_millis(50)
        } else {
            Duration::from_secs(60)
        };
        if event::poll(refresh)? {
            match event::read()? {
                Event::Key(k) if k.kind == KeyEventKind::Press => {
                    if !app.key(k, &mut terminal)? {
                        break;
                    }
                }
                Event::Paste(text) if app.screen == Screen::Study && !app.current().pending => {
                    app.draft.operator = None;
                    app.draft.last_j = None;
                    app.draft.normal = false;
                    app.draft.insert(&text);
                    app.changed()?;
                }
                _ => {}
            }
        }
    }
    Ok(())
}
