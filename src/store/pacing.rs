use super::{Store, now};
use rusqlite::{Connection, Result, params};

const DAILY_START_LIMIT: usize = 2;

impl Store {
    pub(super) fn init_pacing(db: &Connection) -> Result<()> {
        db.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS lesson_starts (
                course TEXT NOT NULL, lesson TEXT NOT NULL, local_day TEXT,
                PRIMARY KEY(course, lesson)
            );
            CREATE INDEX IF NOT EXISTS starts_by_day ON lesson_starts(local_day);
            INSERT OR IGNORE INTO lesson_starts(course, lesson)
                SELECT DISTINCT course, lesson FROM cards;
        ",
        )
    }

    pub fn starts_remaining(&self) -> Result<usize> {
        self.0.query_row(
            "SELECT MAX(0, ?1 - COUNT(*)) FROM lesson_starts
             WHERE local_day = DATE('now', 'localtime')",
            [DAILY_START_LIMIT],
            |r| r.get(0),
        )
    }

    pub fn start_or_resume(
        &self,
        c: &str,
        l: &str,
        q: &str,
        draft: &str,
        start_anyway: bool,
    ) -> Result<bool> {
        self.start_at(c, l, q, draft, now(), start_anyway)
    }

    fn start_at(
        &self,
        c: &str,
        l: &str,
        q: &str,
        draft: &str,
        at: i64,
        start_anyway: bool,
    ) -> Result<bool> {
        let tx = self.0.unchecked_transaction()?;
        // A single write statement serializes the quota check with a competing terminal.
        tx.execute(
            "INSERT OR IGNORE INTO lesson_starts(course,lesson,local_day)
                    SELECT ?1,?2,DATE(?3,'unixepoch','localtime')
                    WHERE ?5 OR (SELECT COUNT(*) FROM lesson_starts
                           WHERE local_day=DATE(?3,'unixepoch','localtime')) < ?4",
            params![c, l, at, DAILY_START_LIMIT, start_anyway],
        )?;
        let started: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM lesson_starts WHERE course=?1 AND lesson=?2)",
            [c, l],
            |r| r.get(0),
        )?;
        if started {
            self.draft(c, l, q, draft)?;
        }
        tx.commit()?;
        Ok(started)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn simultaneous_starts_share_one_quota() {
        use std::{sync::Barrier, thread};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pacing.db");
        let stores: Vec<_> = (0..3)
            .map(|_| Store::init(Connection::open(&path).unwrap()).unwrap())
            .collect();
        let barrier = Barrier::new(stores.len());
        let admitted = thread::scope(|scope| {
            let mut handles = Vec::new();
            for (i, store) in stores.into_iter().enumerate() {
                let ready = &barrier;
                handles.push(scope.spawn(move || {
                    ready.wait();
                    store
                        .start_at("rust", &i.to_string(), "card", "", 123456, false)
                        .unwrap()
                }));
            }
            handles
                .into_iter()
                .map(|h| h.join().unwrap())
                .filter(|ok| *ok)
                .count()
        });
        assert_eq!(admitted, 2);
    }

    #[test]
    fn daily_limit_spans_courses_and_grandfathers_existing_lessons() -> Result<()> {
        let db = Store::init(Connection::open_in_memory()?)?;
        db.draft("legacy", "borrows", "q", "old draft")?;
        Store::init_pacing(&db.0)?;
        let midnight: i64 =
            db.0.query_row("SELECT unixepoch('2026-12-10 00:00:00','utc')", [], |r| {
                r.get(0)
            })?;
        let day = midnight - 1;
        assert!(db.start_at("rust", "ownership", "q", "", day, false)?);
        assert!(db.start_at("js", "arrays", "q", "", day, false)?);
        assert!(!db.start_at("rust", "strings", "q", "", day, false)?);
        assert!(db.get("rust", "strings", "q")?.draft.is_none());
        assert!(db.start_at("legacy", "borrows", "q", "resumed", day, false)?);
        assert!(db.start_at("js", "arrays", "q", "resume JS", day, false)?);
        assert!(db.start_at("rust", "strings", "q", "", day, true)?);
        assert!(db.start_at("rust", "strings", "q", "resumed", day, false)?);
        assert!(!db.start_at("rust", "traits", "q", "", day, false)?);
        assert!(db.start_at("rust", "traits", "q", "", midnight, false)?);
        Ok(())
    }
}
