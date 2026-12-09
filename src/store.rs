mod badge;
mod pacing;

use rusqlite::{Connection, OptionalExtension, params};
use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const INTERVALS: [i64; 6] = [1, 3, 7, 14, 30, 60];
const DAY: i64 = 86_400;

#[derive(Debug, Default)]
pub struct Progress {
    pub draft: Option<String>,
    pub pending: bool,
    pub due: Option<i64>,
    step: usize,
}

impl Progress {
    pub fn is_due(&self) -> bool {
        self.due.is_some_and(|due| due <= now())
    }

    pub fn next_days(&self) -> i64 {
        INTERVALS[self.step]
    }
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn data_dir(xdg: Option<OsString>, home: Option<OsString>) -> std::io::Result<PathBuf> {
    xdg.map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            home.map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|p| p.join(".local/share"))
        })
        .map(|p| p.join("execute-rust"))
        .ok_or_else(|| {
            std::io::Error::other(
                "Set HOME or an absolute XDG_DATA_HOME to save your learning progress",
            )
        })
}

pub struct Store(Connection);

impl Store {
    pub fn ephemeral() -> rusqlite::Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    pub fn open() -> Result<Self, Box<dyn Error>> {
        let dir = data_dir(env::var_os("XDG_DATA_HOME"), env::var_os("HOME"))?;
        std::fs::create_dir_all(&dir)?;
        Ok(Self::init(Connection::open(dir.join("progress.sqlite3"))?)?)
    }

    fn init(db: Connection) -> rusqlite::Result<Self> {
        db.busy_timeout(Duration::from_secs(3))?;
        db.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS cards (
                course TEXT NOT NULL, lesson TEXT NOT NULL, card TEXT NOT NULL,
                draft TEXT, pending INTEGER NOT NULL DEFAULT 0,
                due INTEGER, step INTEGER NOT NULL DEFAULT 0 CHECK(step BETWEEN 0 AND 5),
                touched INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY(course, lesson, card)
            );
            CREATE INDEX IF NOT EXISTS cards_due ON cards(due) WHERE due IS NOT NULL;
            CREATE TABLE IF NOT EXISTS reviews (
                course TEXT NOT NULL, lesson TEXT NOT NULL, card TEXT NOT NULL,
                scheduled_at INTEGER NOT NULL, due INTEGER NOT NULL, tomorrow INTEGER NOT NULL
            );",
        )?;
        Self::init_pacing(&db)?;
        Ok(Self(db))
    }

    pub fn get(&self, c: &str, l: &str, q: &str) -> rusqlite::Result<Progress> {
        self.0.query_row(
            "SELECT draft,pending,due,step FROM cards WHERE course=?1 AND lesson=?2 AND card=?3",
            params![c,l,q],
            |r| Ok(Progress { draft:r.get(0)?, pending:r.get(1)?, due:r.get(2)?, step:r.get(3)? }),
        ).optional().map(Option::unwrap_or_default)
    }

    pub fn resume(&self) -> rusqlite::Result<Option<(String, String, String)>> {
        self.0.query_row(
            "SELECT course,lesson,card FROM cards WHERE draft IS NOT NULL ORDER BY touched DESC LIMIT 1",
            [], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)),
        ).optional()
    }

    pub fn draft(&self, c: &str, l: &str, q: &str, answer: &str) -> rusqlite::Result<()> {
        self.save_answer(c, l, q, answer, false)
    }

    pub fn solved(&self, c: &str, l: &str, q: &str, answer: &str) -> rusqlite::Result<()> {
        self.save_answer(c, l, q, answer, true)
    }

    fn save_answer(
        &self,
        c: &str,
        l: &str,
        q: &str,
        answer: &str,
        pending: bool,
    ) -> rusqlite::Result<()> {
        self.0.execute(
            "INSERT INTO cards(course,lesson,card,draft,pending,touched)
             VALUES(?1,?2,?3,?4,?5,(SELECT COALESCE(MAX(touched),0)+1 FROM cards))
             ON CONFLICT(course,lesson,card) DO UPDATE SET
             draft=excluded.draft, pending=excluded.pending, touched=excluded.touched
             WHERE cards.pending=0",
            params![c, l, q, answer, pending],
        )?;
        Ok(())
    }

    pub fn schedule(&self, c: &str, l: &str, q: &str, tomorrow: bool) -> rusqlite::Result<()> {
        self.schedule_at(c, l, q, tomorrow, now())
    }

    fn schedule_at(
        &self,
        c: &str,
        l: &str,
        q: &str,
        tomorrow: bool,
        at: i64,
    ) -> rusqlite::Result<()> {
        let tx = self.0.unchecked_transaction()?;
        // Claim the pending choice before reading its interval. A repeated submission
        // can neither advance the schedule twice nor duplicate the review history.
        let claimed = tx.execute(
            "UPDATE cards SET draft=NULL,pending=0
            WHERE course=?1 AND lesson=?2 AND card=?3 AND pending=1",
            params![c, l, q],
        )?;
        if claimed == 1 {
            let progress = self.get(c, l, q)?;
            let days = if tomorrow { 1 } else { progress.next_days() };
            let due = at + DAY * days;
            let step = if tomorrow {
                progress.step
            } else {
                (progress.step + 1).min(INTERVALS.len() - 1)
            };
            tx.execute(
                "UPDATE cards SET due=?4,step=?5 WHERE course=?1 AND lesson=?2 AND card=?3",
                params![c, l, q, due, step],
            )?;
            tx.execute("INSERT INTO reviews(course,lesson,card,scheduled_at,due,tomorrow) VALUES(?1,?2,?3,?4,?5,?6)",
                params![c,l,q,at,due,tomorrow])?;
        }
        tx.commit()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durable_retries_resume_and_idempotent_choices() -> Result<(), Box<dyn Error>> {
        let directory = tempfile::tempdir()?;
        let file = directory.path().join("test.db");
        let open = || Store::init(Connection::open(&file)?);
        let s = open()?;
        s.solved("rust", "move", "copy", "3")?;
        s.schedule_at("rust", "move", "copy", false, 0)?;
        s.draft("rust", "move", "copy", "2 +")?;
        s.draft("rust", "move", "copy", "2 + 2")?;
        assert_eq!(s.get("rust", "move", "copy")?.due, Some(DAY));
        drop(s);
        let s = open()?;
        assert_eq!(
            s.resume()?,
            Some(("rust".into(), "move".into(), "copy".into()))
        );
        assert_eq!(
            s.get("rust", "move", "copy")?.draft.as_deref(),
            Some("2 + 2")
        );
        s.solved("rust", "move", "copy", "1 + 2")?;
        drop(s);
        let s = open()?;
        let p = s.get("rust", "move", "copy")?;
        assert!(p.pending);
        assert_eq!(p.next_days(), 3);
        s.schedule_at("rust", "move", "copy", true, DAY)?;
        s.schedule_at("rust", "move", "copy", false, 10 * DAY)?;
        let p = s.get("rust", "move", "copy")?;
        assert_eq!(p.due, Some(2 * DAY));
        assert_eq!(p.next_days(), 3);
        assert_eq!(s.resume()?, None);
        for expected in [3, 7, 14, 30, 60, 60] {
            s.solved("rust", "move", "copy", "3")?;
            s.schedule_at("rust", "move", "copy", false, 0)?;
            assert_eq!(s.get("rust", "move", "copy")?.due, Some(expected * DAY));
        }
        Ok(())
    }

    #[test]
    fn xdg_directory_selection() {
        let home = Some(OsString::from("/users/me"));
        for invalid in [None, Some("".into()), Some("relative".into())] {
            assert_eq!(
                data_dir(invalid, home.clone()).unwrap(),
                PathBuf::from("/users/me/.local/share/execute-rust")
            );
        }
        assert_eq!(
            data_dir(Some("/study".into()), None).unwrap(),
            PathBuf::from("/study/execute-rust")
        );
    }
}
