//! Forward-only migrations keyed by `PRAGMA user_version`.
//! Append new entries; never edit a migration that has shipped.

use rusqlite::Connection;

const MIGRATIONS: &[&str] = &[include_str!("schema.sql"), include_str!("migration_002.sql"), include_str!("migration_003.sql"), include_str!("migration_004.sql"), include_str!("migration_005.sql"), include_str!("migration_006.sql"), include_str!("migration_007.sql"), include_str!("migration_008.sql"), include_str!("migration_009.sql"), include_str!("migration_010.sql"), include_str!("migration_011.sql"), include_str!("migration_012.sql"), include_str!("migration_013.sql"), include_str!("migration_014.sql"), include_str!("migration_015.sql"), include_str!("migration_016.sql"), include_str!("migration_017.sql"), include_str!("migration_018.sql")];

pub fn run(conn: &Connection) -> rusqlite::Result<()> {
    let current: usize = conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? as usize;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(current) {
        let version = i + 1;
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", version as i64)?;
        tx.commit()?;
    }
    Ok(())
}
