mod runner;
mod store;
mod ui;

use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    error::Error,
    fs,
    path::Path,
    sync::atomic::AtomicBool,
};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Course {
    pub version: u32,
    pub id: String,
    pub title: String,
    pub lang: String,
    pub lessons: Vec<Lesson>,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lesson {
    pub id: String,
    pub title: String,
    pub intro: String,
    pub reference: String,
    #[serde(default)]
    pub requires: Vec<String>,
    #[serde(default)]
    pub setups: HashMap<String, String>,
    pub cards: Vec<Card>,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Card {
    pub id: String,
    pub title: Option<String>,
    pub kind: String,
    pub prompt: String,
    pub setup: String,
    pub use_setup: Option<String>,
    pub code: String,
    pub solution: String,
    pub check: String,
    pub explanation: String,
    pub compile_error: bool,
}
impl Card {
    fn instruction(&self) -> &'static str {
        if self.kind == "repair" {
            "Repair the code"
        } else {
            "Predict the value"
        }
    }
}
impl Default for Card {
    fn default() -> Self {
        Self {
            title: None,
            kind: "predict".into(),
            id: String::new(),
            prompt: String::new(),
            setup: String::new(),
            use_setup: None,
            code: String::new(),
            solution: String::new(),
            check: String::new(),
            explanation: String::new(),
            compile_error: false,
        }
    }
}
fn parse(source: &str) -> Result<Course, Box<dyn Error>> {
    let mut course: Course = toml::from_str(source)?;
    if course.version != 1
        || !matches!(course.lang.as_str(), "rust" | "javascript")
        || course.id.is_empty()
        || course.lessons.is_empty()
    {
        return Err("expected version 1, a supported language, course id and lessons".into());
    }
    let mut seen = HashSet::new();
    for lesson in &mut course.lessons {
        if lesson.requires.iter().any(|id| !seen.contains(id)) {
            return Err(
                format!("{}: prerequisites must identify earlier lessons", lesson.id).into(),
            );
        }
        if lesson.id.is_empty() || !seen.insert(lesson.id.clone()) || lesson.cards.is_empty() {
            return Err(format!("invalid or duplicate lesson {}", lesson.id).into());
        }
        let mut cards = HashSet::new();
        for c in &mut lesson.cards {
            if let Some(key) = &c.use_setup {
                let shared = lesson
                    .setups
                    .get(key)
                    .ok_or_else(|| format!("unknown setup {key} in {}", lesson.id))?;
                c.setup = format!("{}\n{}", shared, c.setup).trim_end().to_owned();
            }
            if c.id.is_empty()
                || !cards.insert(&c.id)
                || c.prompt.is_empty()
                || c.code.is_empty()
                || !matches!(c.kind.as_str(), "predict" | "repair")
                || (c.kind == "repair" && (c.check.is_empty() || c.compile_error))
                || (!c.compile_error && c.solution.is_empty())
            {
                return Err(format!("invalid card {}/{}", lesson.id, c.id).into());
            }
        }
    }
    Ok(course)
}
fn check(course: &Course) -> Result<(), Box<dyn Error>> {
    let cancel = AtomicBool::new(false);
    for l in &course.lessons {
        for c in &l.cards {
            let grade = |a: &str, err| runner::grade(&course.lang, c, a, err, &cancel);
            grade(&c.solution, c.compile_error)
                .map_err(|e| format!("{}/{}/{}: {}", course.id, l.id, c.id, e))?;
            if c.kind == "repair" {
                match grade(&c.code, false) {
                    Ok(()) => {
                        return Err(format!("{}/{}: starter already passes", l.id, c.id).into());
                    }
                    Err(e) if e.starts_with("Runner: ") => {
                        return Err(format!("{}/{}: {e}", l.id, c.id).into());
                    }
                    Err(_) => {}
                }
            }
        }
    }
    println!(
        "Checked {} ({} lessons, {} cards)",
        course.title,
        course.lessons.len(),
        course.lessons.iter().map(|l| l.cards.len()).sum::<usize>()
    );
    Ok(())
}
fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let bundled = || -> Result<Vec<Course>, Box<dyn Error>> {
        [
            include_str!("../courses/rust/course.toml"),
            include_str!("../courses/javascript/course.toml"),
        ]
        .into_iter()
        .map(parse)
        .collect()
    };
    match args.as_slice() {
        [] => ui::run(&bundled()?, &mut store::Store::open()?),
        [cmd] if cmd == "demo" => ui::demo(
            &[parse(include_str!("../courses/demo/course.toml"))?],
            &mut store::Store::ephemeral()?,
        ),
        [cmd] if cmd == "badge" => {
            if store::Store::review_badge()? {
                println!("◌");
            }
            Ok(())
        }
        [cmd] if cmd == "check-course" => {
            bundled()?.iter().try_for_each(check)?;
            check(&parse(include_str!("../courses/demo/course.toml"))?)
        }
        [cmd, path] if cmd == "check-course" || cmd == "study" => {
            let p = Path::new(path);
            let c = parse(&fs::read_to_string(if p.is_dir() {
                p.join("course.toml")
            } else {
                p.into()
            })?)?;
            if cmd == "check-course" {
                check(&c)
            } else {
                ui::run(&[c], &mut store::Store::open()?)
            }
        }
        _ => Err("usage: execute-rust [demo | badge | check-course [path] | study <path>]".into()),
    }
}
