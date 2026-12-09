use crate::{Card, Course, Lesson};
use std::{io, process::Command};

pub(super) fn ask(
    course: &Course,
    lesson: &Lesson,
    card: &Card,
    draft: &str,
) -> Result<(), String> {
    let mut prompt = format!(
        "Tutor me on this completed {} exercise from {}, lesson {}. Explain briefly why the example behaves this way, then wait for my follow-up. Use the supplied material.\n\n{}\n{}",
        course.lang,
        course.title,
        lesson.title,
        card.title.as_deref().unwrap_or_else(|| card.instruction()),
        card.prompt
    );
    let (answer, solution) = if card.compile_error {
        ("Doesn’t compile", "Doesn’t compile")
    } else {
        (draft, card.solution.as_str())
    };
    for (heading, content) in [
        ("Setup", card.setup.as_str()),
        ("Example", &card.code),
        ("Checks", &card.check),
        ("My accepted answer", answer),
        ("Course answer", solution),
        ("Course explanation", &card.explanation),
        ("Lesson reference", &lesson.reference),
    ] {
        if !content.is_empty() {
            prompt.push_str(&format!("\n\n{heading}\n{content}"));
        }
    }
    let directory =
        tempfile::tempdir().map_err(|e| format!("Couldn’t create tutor directory: {e}"))?;
    let status = Command::new("codex")
        .current_dir(directory.path())
        .args(["--sandbox", "read-only", "--ask-for-approval", "never"])
        .arg(prompt)
        .status()
        .map_err(|e| {
            if e.kind() == io::ErrorKind::NotFound {
                "Install the Codex CLI and put codex on your PATH to ask about this card."
                    .to_owned()
            } else {
                format!("Couldn’t start Codex: {e}")
            }
        })?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Codex exited with {status}. Press c to try again."))
    }
}
