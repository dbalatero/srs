# Evolving specs

- Any time we agree on a behavior that an agent should take, update this AGENTS.md file to record it.
- Any time we agree on a design decision we should update the log in DESIGN.md.
- Any time we refine an overall shape decisions, we should update README.md to describe what this does.

# Keyboard shortcuts

- Use shortcuts that are accessible on a laptop without holding Fn. Prefer letter-based shortcuts for TUI actions and show them in the relevant screen.

# Version control

- Commit code and its documentation as you go, at coherent, tested checkpoints. Keep unrelated user changes out of each commit.
- Run `git push` after every commit.

# Course authoring

- Make the requested repair exercise the concept the lesson teaches. For a lesson on Rust functions, have learners reason about parameters, return types, or how callers use the function.
- Prefer several short cards per Rust lesson. Give each card one result to predict, one compiler rule to recognize, or one focused edit. Revisit a Book example’s underlying idea by changing a single detail, and include the setup needed for standalone review.

- Avoid Ctrl-O and Ctrl-H/J/K/L for TUI shortcuts because the learner uses these in tmux.
