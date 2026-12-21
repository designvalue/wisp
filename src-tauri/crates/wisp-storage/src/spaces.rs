//! Spaces: groups the user creates to organise meetings. "My Space" is
//! built in; a meeting without a space is in it (see `migration_011.sql`).

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::{new_id, now, Db, Result, StorageError};

/// The built-in space every meeting starts in.
pub const MY_SPACE: &str = "my-space";
const MAX_SPACES: i64 = 100;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Space {
    pub id: String,
    pub name: String,
    pub position: i64,
    /// Meetings in it, not counting archived ones.
    pub meetings: i64,
}

fn clean_name(name: &str) -> Result<String> {
    let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err(StorageError::Invalid("Give the space a name.".into()));
    }
    if name.chars().count() > 60 {
        return Err(StorageError::Invalid("Space names can be up to 60 characters.".into()));
    }
    Ok(name)
}

impl Db {
    pub fn list_spaces(&self) -> Result<Vec<Space>> {
        let mut stmt = self.conn.prepare(
            "SELECT s.id, s.name, s.position,
                    (SELECT COUNT(*) FROM meetings m
                      WHERE COALESCE(m.space_id, 'my-space') = s.id AND m.archived = 0)
               FROM spaces s ORDER BY s.position, s.created_at",
        )?;
        let rows = stmt
            .query_map([], |r| Ok(Space { id: r.get(0)?, name: r.get(1)?, position: r.get(2)?, meetings: r.get(3)? }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    fn name_taken(&self, name: &str, except: Option<&str>) -> Result<bool> {
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM spaces WHERE lower(name) = lower(?1) AND id != COALESCE(?2, '')",
            params![name, except],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    }

    pub fn create_space(&self, name: &str) -> Result<Space> {
        let name = clean_name(name)?;
        if self.name_taken(&name, None)? {
            return Err(StorageError::Invalid(format!("There's already a space called “{name}”.")));
        }
        let (count, next): (i64, i64) =
            self.conn.query_row("SELECT COUNT(*), COALESCE(MAX(position), 0) + 1 FROM spaces", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
        if count >= MAX_SPACES {
            return Err(StorageError::Invalid("That's the most spaces Wisp keeps. Delete one first.".into()));
        }
        let id = new_id();
        self.conn.execute("INSERT INTO spaces (id, name, position, created_at) VALUES (?1, ?2, ?3, ?4)", params![id, name, next, now()])?;
        Ok(Space { id, name, position: next, meetings: 0 })
    }

    pub fn rename_space(&self, id: &str, name: &str) -> Result<()> {
        let name = clean_name(name)?;
        if self.name_taken(&name, Some(id))? {
            return Err(StorageError::Invalid(format!("There's already a space called “{name}”.")));
        }
        if self.conn.execute("UPDATE spaces SET name = ?2 WHERE id = ?1", params![id, name])? == 0 {
            return Err(StorageError::NotFound(format!("space {id}")));
        }
        Ok(())
    }

    /// Deletes a space; its meetings move to My Space. My Space can't be deleted.
    pub fn delete_space(&self, id: &str) -> Result<()> {
        if id == MY_SPACE {
            return Err(StorageError::Invalid("My Space can't be deleted.".into()));
        }
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("UPDATE meetings SET space_id = NULL WHERE space_id = ?1", [id])?;
        if tx.execute("DELETE FROM spaces WHERE id = ?1", [id])? == 0 {
            return Err(StorageError::NotFound(format!("space {id}")));
        }
        tx.commit()?;
        Ok(())
    }

    fn space_exists(&self, id: &str) -> Result<bool> {
        Ok(self.conn.query_row("SELECT 1 FROM spaces WHERE id = ?1", [id], |_| Ok(())).optional()?.is_some())
    }

    /// Moves meetings to a space (My Space when `space_id` is `MY_SPACE`).
    pub fn move_meetings_to_space(&self, meeting_ids: &[String], space_id: &str) -> Result<()> {
        if !self.space_exists(space_id)? {
            return Err(StorageError::NotFound(format!("space {space_id}")));
        }
        let value = (space_id != MY_SPACE).then_some(space_id);
        let tx = self.conn.unchecked_transaction()?;
        for id in meeting_ids {
            tx.execute("UPDATE meetings SET space_id = ?2, updated_at = ?3 WHERE id = ?1", params![id, value, now()])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The space a new meeting should go to, if it still exists.
    pub fn valid_space(&self, id: Option<&str>) -> Result<Option<String>> {
        match id {
            Some(id) if id != MY_SPACE && self.space_exists(id)? => Ok(Some(id.to_string())),
            _ => Ok(None),
        }
    }
}

impl Db {
    /// Points recordings at `recordings_dir` after the data folder moved:
    /// each path outside it becomes `recordings_dir/<file name>` when that
    /// file exists there (recordings are kept flat in that folder). Returns
    /// how many changed.
    pub fn relocate_recordings(&self, recordings_dir: &std::path::Path) -> Result<usize> {
        let rows: Vec<(String, String)> = {
            let mut stmt = self.conn.prepare("SELECT id, path FROM recordings")?;
            let r = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
            r
        };
        let tx = self.conn.unchecked_transaction()?;
        let mut changed = 0;
        for (id, path) in rows {
            let old = std::path::Path::new(&path);
            if old.starts_with(recordings_dir) {
                continue;
            }
            // The path may come from another system (a restored backup), so
            // split on both kinds of separator.
            let Some(name) = path.rsplit(['/', '\\']).next().filter(|n| !n.is_empty() && *n != "..") else { continue };
            let new = recordings_dir.join(name);
            if new.exists() {
                tx.execute("UPDATE recordings SET path = ?2 WHERE id = ?1", params![id, new.to_string_lossy()])?;
                changed += 1;
            }
        }
        tx.commit()?;
        Ok(changed)
    }
}
