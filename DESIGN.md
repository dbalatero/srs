# Design decisions

## 2026-12-09 · First release

- Build an offline Rust terminal application. Use Ratatui and Crossterm for interactive input and syntax highlighting. The course catalog suggests due reviews and offers a prerequisite-based lesson outline.
- Represent courses as versioned TOML with stable identifiers, short explanatory steps, and self-contained exercises. Resolve shared setup when loading a course so a card plays identically in lessons and review.
- Teach Rust from ownership onward using original exercises based on selected Rust Book topics through chapter 20. Keep structs and enums brief and omit chapters 1–3, chapter 7, and large projects. Ship one JavaScript lesson to exercise both card types through another backend.
- Grade predictions as equivalent expressions in the course language. Offer a separate compilation-error prediction. Grade repairs with executable assertions. Run Rust and Node subprocesses on background workers and cancel obsolete submissions.
- Provide an external editor round trip for both card types. Include context as comments, accept editor arguments, and import the marked answer after a successful exit.
- Allow unlimited retries. Misses and reveals preserve the draft and schedule. When the normal interval is one day, automatically take the normal scheduling step and advance. For longer intervals, the learner chooses the normal interval or tomorrow. Normal intervals advance through 1, 3, 7, 14, 30, and 60 days. Choosing tomorrow retains the current step.
- Store the learning record under XDG data and disposable runner artifacts under XDG cache. Commit scheduling decisions and review history together. Persist drafts and pending scheduling choices across restarts.
- Use laptop-friendly letter shortcuts for every study action. Ctrl-S runs, Ctrl-E opens the editor, Ctrl-G reveals the answer, Ctrl-P predicts a compiler error, and Ctrl-U/D scroll.
- Open the two-card Rust demo directly with a fresh in-memory store. It uses the normal grading and review choices and never opens the learner's progress database.
- Admit two new lesson starts per local calendar day across courses. Record starts with their first drafts atomically and grandfather existing lessons. Resumes, reviews, and reference browsing stay available at the limit.
- Serve the Starship badge with a single indexed, read-only due-card query, returning an empty prompt segment when nothing is due or the database is busy.
- Package the tutor as a Nix flake with a default app, package, and nixpkgs overlay. Include the grading toolchains so users can run both languages from the installed application.
- Use edtui to interpret editing commands, including text objects, counts, and undo/redo. A quick jk enters Normal mode, the panel shows the mode, and app-level shortcuts remain available.
- Pair demo predictions with repairs that reuse the same concept. The functions demo moves from evaluating a tuple comparison to declaring the input and output types of that comparison.
- Compose inline change and delete commands with the supported motions. Repeating an operator acts on a whole line; changing opens Insert mode at the replacement site.
- Use Catppuccin Mocha truecolor syntax highlighting for course code and the inline editor.
- Show the Vim mode as a rectangular color fill behind the plain mode name on the answer box’s bottom border. Use Mocha Blue for Normal and Green for Insert, with the key hint alongside.
- Bottom-align short study questions above the answer box. Longer questions fill the panel and scroll from the active step.
- In interactive lessons, render preceding questions and their answers in muted Mocha gray so the current question has visual priority.
- Reserve Ctrl-R for Vim redo. Use Ctrl-S as the sole submit shortcut. Separate the global shortcut help from the answer box with a blank row.
- In the Solved panel, color the Enter key Mocha Green and the T key Mocha Peach. Render their action labels in regular white text.
- Keep the lesson name beside the app badge. Give each question a descriptive inline heading in Mocha Peach above its prompt, with completed headings dimmed alongside their questions.
- Teach Rust Book concepts as sequences of small, independently reviewable examples. Pair working cases with a nearby counterexample or repair before asking learners to combine concepts.
- At the daily pacing limit, let the learner explicitly start one selected, prerequisite-eligible lesson with n. Apply the usual limit again at the next new lesson.
- On a solved card, c opens an optional interactive Codex session scoped to that exercise, with the learner’s accepted answer and the course explanation. Run it in a temporary directory with a read-only sandbox and return to the pending scheduling choice on exit.
- Ctrl-T opens Codex on any screen. Active cards provide hints using the current draft and the latest failed submission with its diagnostic, even after edits. Catalog and outline views supply the selected course or lesson. Keep plain c as a shortcut on solved cards.
- In the shortcut footer, use Mocha Yellow for key combinations and the existing neutral color for action descriptions.
- Use SRS as the application name and header, and `srs` for the CLI, Nix package, and XDG application directories.
- Host the Homebrew tap in the application repository. Build from `main` and keep Rust and Node as runtime dependencies for grading.
- On Insert-mode Enter after a brace, parse the draft with the active course’s Tree-sitter grammar and indent for an opening code delimiter. Add four spaces after an opening brace, or a tab when continuing tab indentation. Between adjacent braces, align the closing brace with the original line.
