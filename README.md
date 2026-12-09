# SRS

Learn Rust in a terminal by predicting what short programs evaluate to and repairing code. The course starts with ownership and borrowing, then branches into collections, error handling, traits, iterators, concurrency, and other topics from [The Rust Programming Language](https://doc.rust-lang.org/book/). A small JavaScript course teaches array transformations using the same interface.

The Rust course has 112 cards across 14 lessons. Each lesson revisits a small example through value predictions, compiler-error predictions, and focused repairs. For instance, in borrowing you try a shared reference, move its last use across a mutation, and repair a function that needs a mutable reference.

## Try a demo

Run `cargo run --locked -- demo` from this checkout, or `srs demo` after installation. You'll enter a two-question Rust lesson on reading a pair of scores and repairing a function signature. Demo progress lives in memory. Press Ctrl-C to leave and run the command again for a fresh session.

## Play

From this checkout, run `cargo run --release --locked`. You'll need a Rust 2024 toolchain with a system linker. Install Node if you want to play the JavaScript lesson. Once the application is built, studying works offline.

Use the arrow keys and Enter to open a course and an unlocked lesson. Type an expression for a prediction or edit the starter for a repair. Run with **Ctrl-S**. An equivalent expression counts, so you can answer with `(1 + 2, false)` when the result is `(3, false)`. Use **Ctrl-P** to predict a compilation error. **Ctrl-G** reveals the author’s answer. Ctrl-U and Ctrl-D scroll through the lesson and feedback.

The answer box starts in Insert mode. Enter carries the line’s indentation forward and adds one level after an opening code brace. Tree-sitter uses the course language to recognize braces in code, comments, and strings. Press Enter between `{}` to put the closing brace on its own line and start typing inside the block. Type **jk** within 400 ms to enter Normal mode. The editor uses `edtui` for motions, counts, operators, Visual selection, undo, and redo. For example, **ciw** changes a word and **ci(** changes the text inside parentheses. Use **u** to undo and **Ctrl-R** to redo in Normal mode. Paste inserts literal text, including `jk`.

**Ctrl-E** opens the current draft in `$EDITOR` (`vi` by default). The prompt and example appear as comments. Keep the answer marker, edit below it, then save and exit to submit. Esc cancels an active run, exits an editing mode, or returns to the course from idle Normal mode. Ctrl-C exits.

Press **Ctrl-T** anywhere to ask Codex about the current card, lesson, or course. On an open card, Codex starts with a hint and receives your current draft, most recent incorrect submission in this visit, and its grader feedback. On a solved card, **c** also works and the session includes the accepted answer and course explanation. Use `/quit` to return where you left off. This uses the installed `codex` on your PATH and your usual Codex login.

The tutor suggests a pause after two new lessons each local calendar day across all courses. To keep going, highlight an available lesson marked **tomorrow** and press **n** to start it now. Each additional start is a separate choice. You can always resume a started lesson, review due questions, or browse a completed lesson. New starts unlock at local midnight.

A miss keeps the card and your draft open for unlimited retries. Solving a new card schedules it for tomorrow and advances automatically. On later reviews, press Enter for the displayed interval or T to review tomorrow. Returning to a completed lesson opens a reference view. Quitting with an unfinished card or a pending scheduling choice saves your place.

## Local files

Progress and review history live in `$XDG_DATA_HOME/srs/progress.sqlite3`, defaulting to `~/.local/share/srs/progress.sqlite3`. Back up this database to keep your history. Reference compilation checks use `$XDG_CACHE_HOME/srs/`, defaulting to `~/.cache/srs/`.

## Author a course

Use [the JavaScript lesson](courses/javascript/course.toml) as a small complete example, or see [the Rust course](courses/rust/course.toml) for reusable setup and compile-error predictions. Run either command with a course file or a directory containing `course.toml`.

```sh
cargo run -- check-course courses/rust
cargo run -- study courses/rust
```

Each version 1 manifest has a stable course ID, language, title, and ordered lessons. Put prerequisites before the lessons that require them. Keep course, lesson, and card IDs stable across edits because together they identify saved progress. A card’s optional `title` supplies its inline heading. Each lesson has an introduction, reference link, and ordered cards. Define named snippets in `[lessons.setups]` and reference one via `use_setup` on a card. Its optional `setup` follows the shared snippet.

- **Prediction** cards contain a prompt, code, solution expression, and explanation. Each run evaluates the reference and the answer with independent setup. Rust answers use equality and debug formatting. JavaScript uses Node’s deep strict equality. Choose deterministic expressions. For an intentional Rust compilation failure, set `compile_error = true` and omit the solution.
- **Repair** cards add `kind = "repair"` and `check`. Supply a failing starter in `code`, a working replacement in `solution`, and assertions in `check`. Rust uses the standard library and JavaScript checks can use Node’s strict assertion module as `assert`.

Courses and submissions execute as local programs with your account’s permissions. Use trusted course files. To run the regression tests and grade every bundled exercise, use `cargo test --locked` and `cargo run --locked -- check-course`.

## Starship badge

`srs badge` prints a small ◌ when a review is due and stays silent otherwise. It checks the existing database read-only. With the binary on your PATH, add this to `~/.config/starship.toml`:

```toml
[custom.review]
when = true
shell = ["sh"]
command = "exec srs badge"
format = "([$output]($style) )"
style = "dimmed cyan"
```

Starship's default prompt includes custom modules. For a custom prompt layout, add `${custom.review}` to its format string.

## Install with Homebrew

Tap this repository by URL and install the CLI from `main`:

```sh
brew tap dbalatero/srs https://github.com/dbalatero/srs.git
brew install --HEAD dbalatero/srs/srs
srs demo
```

The formula installs Rust and Node to grade exercises in both languages. To pick up newer commits, run `brew upgrade --fetch-HEAD dbalatero/srs/srs`.

## Install with Nix

From this checkout, run `nix run . -- demo` to try the packaged demo, or `nix profile install .` to install the CLI. The flake includes the Rust compiler, linker, and Node. It exposes packages for Apple Silicon macOS and x86-64 and ARM64 Linux.

To use the overlay from another flake, declare this input (replace the path with your checkout location):

```nix
inputs.srs.url = "path:/Users/dbalatero/code/srs";
```

Add the overlay and package to a NixOS or nix-darwin module where `inputs` and `pkgs` are in scope:

```nix
nixpkgs.overlays = [ inputs.srs.overlays.default ];
environment.systemPackages = [ pkgs.srs ];
```

For Home Manager, use `home.packages = [ pkgs.srs ];` with the same overlay. A remote flake input can use `github:dbalatero/srs` once the commits are pushed.
