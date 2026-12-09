use std::{io, process::Command};

pub(super) fn prompt(app: &super::App<'_>) -> String {
    use super::Screen;
    let course = if app.screen == Screen::Catalog {
        &app.courses[app.selection]
    } else {
        app.course()
    };
    let mut prompt = format!(
        "Tutor me on {} ({}). Use the supplied material, keep your first response brief, then wait for my follow-up.",
        course.title, course.lang
    );
    let lesson = match app.screen {
        Screen::Study | Screen::Read => app.lesson(),
        Screen::Outline if app.selection > 0 => &course.lessons[app.selection - 1],
        _ => {
            prompt.push_str("\n\nCourse outline");
            for lesson in &course.lessons {
                prompt.push_str(&format!("\n- {}", lesson.title));
            }
            return prompt;
        }
    };
    prompt.push_str(&format!(
        "\n\nLesson: {}\n{}\n{}",
        lesson.title, lesson.intro, lesson.reference
    ));
    if app.screen != Screen::Study {
        for card in &lesson.cards {
            append(
                &mut prompt,
                card.title.as_deref().unwrap_or_else(|| card.instruction()),
                &card.prompt,
            );
        }
        return prompt;
    }
    let card = app.card();
    append(
        &mut prompt,
        card.title.as_deref().unwrap_or_else(|| card.instruction()),
        &card.prompt,
    );
    append(&mut prompt, "Setup", &card.setup);
    append(&mut prompt, "Example", &card.code);
    append(&mut prompt, "Checks", &card.check);
    if let Some((answer, feedback)) = &app.last_miss {
        append(&mut prompt, "Most recent incorrect submission", answer);
        append(&mut prompt, "Grader feedback for that submission", feedback);
    }
    if app.current().pending {
        let draft = app.draft.text();
        let (answer, solution) = if card.compile_error {
            ("Doesn’t compile", "Doesn’t compile")
        } else {
            (draft.as_str(), card.solution.as_str())
        };
        append(&mut prompt, "My accepted answer", answer);
        append(&mut prompt, "Course answer", solution);
        append(&mut prompt, "Course explanation", &card.explanation);
        prompt.push_str("\nExplain why the example behaves this way.");
    } else {
        append(&mut prompt, "Current draft", &app.draft.text());
        if app.job.is_some() {
            prompt.push_str("\nThe current submission is being graded.");
        }
        prompt.push_str("\nHelp me reason through this exercise. Start with a hint and give the solution only if I ask.");
    }
    if !app
        .last_miss
        .as_ref()
        .is_some_and(|(_, msg)| msg == &app.feedback)
    {
        append(&mut prompt, "On-screen feedback", &app.feedback);
    }
    prompt
}

fn append(prompt: &mut String, heading: &str, content: &str) {
    if !content.is_empty() {
        prompt.push_str(&format!("\n\n{heading}\n{content}"));
    }
}

pub(super) fn ask(prompt: String) -> Result<(), String> {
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
        Err(format!(
            "Codex exited with {status}. Press Ctrl-T to try again."
        ))
    }
}
