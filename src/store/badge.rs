use super::{Store, data_dir, now};
use rusqlite::{Connection, ErrorCode, OpenFlags};
use std::{env, error::Error, path::Path, time::Duration};

impl Store {
    pub fn review_badge() -> Result<bool, Box<dyn Error>> {
        let dir = data_dir(env::var_os("XDG_DATA_HOME"), env::var_os("HOME"))?;
        has_due(&dir.join("progress.sqlite3"), now())
    }
}

fn has_due(path: &Path, at: i64) -> Result<bool, Box<dyn Error>> {
    if !path.try_exists()? {
        return Ok(false);
    }
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(Duration::ZERO)?;
    let due = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM cards WHERE due <= ?1)",
        [at],
        |row| row.get(0),
    );
    match due {
        Err(e)
            if matches!(
                e.sqlite_error_code(),
                Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked)
            ) =>
        {
            Ok(false)
        }
        other => Ok(other?),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_and_due_progress() -> Result<(), Box<dyn Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("progress.sqlite3");
        assert!(!has_due(&path, 100)?);
        assert!(!path.exists());
        let store = Store::init(Connection::open(&path)?)?;
        store.draft("course", "lesson", "new", "a")?;
        assert!(!has_due(&path, 100)?);
        store.solved("course", "lesson", "new", "a")?;
        store.schedule_at("course", "lesson", "new", true, 0)?;
        assert!(!has_due(&path, super::super::DAY - 1)?);
        assert!(has_due(&path, super::super::DAY)?);
        store.0.execute_batch("BEGIN EXCLUSIVE")?;
        assert!(!has_due(&path, super::super::DAY)?);
        store.0.execute_batch("ROLLBACK")?;
        Ok(())
    }
}
