use rusqlite::{params, Connection, Result};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const POC_KEY: &str = "p0-007-sqlcipher-test-key";
const MIGRATIONS: &[(i64, &str)] = &[
    (
        1,
        "
        CREATE TABLE memories (
            id INTEGER PRIMARY KEY,
            content TEXT NOT NULL,
            embedding_json TEXT NOT NULL
        );
        ",
    ),
    (
        2,
        "
        CREATE VIRTUAL TABLE memory_fts USING fts5(
            memory_id UNINDEXED,
            content,
            tokenize = 'unicode61 remove_diacritics 2'
        );
        ",
    ),
];

pub(crate) fn run_storage_poc() -> Result<StoragePocReport> {
    register_vec_extension();

    let path = unique_poc_database_path();
    let mut connection = Connection::open(&path)?;
    configure_cipher(&connection)?;
    let cipher_version: String =
        connection.query_row("PRAGMA cipher_version", [], |row| row.get(0))?;
    assert!(
        !cipher_version.is_empty(),
        "SQLCipher did not report a version"
    );

    let journal_mode: String =
        connection.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
    assert_eq!(journal_mode.to_lowercase(), "wal");

    apply_migrations(&mut connection)?;
    let migration_version: i64 = connection.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
        [],
        |row| row.get(0),
    )?;
    assert_eq!(migration_version, 2);

    connection.execute_batch(
        "
        INSERT INTO memories (id, content, embedding_json) VALUES
            (1, '阿洛娜喜欢整理长期记忆。', '[1.0, 0.0, 0.0, 0.0]'),
            (2, '桌宠会在用户许可后理解屏幕。', '[0.0, 1.0, 0.0, 0.0]');
        INSERT INTO memory_fts (memory_id, content) VALUES
            (1, 'local memory stays private'),
            (2, 'screen understanding needs consent');
        ",
    )?;

    let fts_matches: i64 = connection.query_row(
        "SELECT COUNT(*) FROM memory_fts WHERE memory_fts MATCH 'memory'",
        [],
        |row| row.get(0),
    )?;
    assert_eq!(fts_matches, 1);

    rebuild_vector_index(&connection)?;
    let nearest_memory_id: i64 = connection.query_row(
        "SELECT memory_id FROM memory_vec WHERE embedding MATCH ?1 AND k = 1",
        params!["[0.9, 0.1, 0.0, 0.0]"],
        |row| row.get(0),
    )?;
    assert_eq!(nearest_memory_id, 1);

    assert_failed_migration_rolls_back(&mut connection)?;
    connection.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")?;
    drop(connection);

    assert_database_requires_the_right_key(&path)?;
    let bytes = fs::read(&path).expect("read SQLCipher PoC database");
    assert!(!contains_bytes(
        &bytes,
        "阿洛娜喜欢整理长期记忆。".as_bytes()
    ));

    Ok(StoragePocReport {
        database_path: path,
        cipher_version,
        migration_version,
        fts_matches,
        nearest_memory_id,
    })
}

#[derive(Debug)]
pub(crate) struct StoragePocReport {
    pub(crate) database_path: PathBuf,
    pub(crate) cipher_version: String,
    pub(crate) migration_version: i64,
    pub(crate) fts_matches: i64,
    pub(crate) nearest_memory_id: i64,
}

fn register_vec_extension() {
    unsafe {
        let result = rusqlite::ffi::sqlite3_auto_extension(Some(std::mem::transmute(
            sqlite_vec::sqlite3_vec_init as *const (),
        )));
        assert_eq!(result, rusqlite::ffi::SQLITE_OK);
    }
}

fn configure_cipher(connection: &Connection) -> Result<()> {
    connection.pragma_update(None, "key", POC_KEY)?;
    connection.execute_batch("PRAGMA foreign_keys = ON; PRAGMA trusted_schema = OFF;")?;
    Ok(())
}

fn apply_migrations(connection: &mut Connection) -> Result<()> {
    connection.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );
        ",
    )?;

    for (version, sql) in MIGRATIONS {
        let already_applied: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = ?1)",
            params![version],
            |row| row.get(0),
        )?;
        if already_applied {
            continue;
        }

        let transaction = connection.transaction()?;
        transaction.execute_batch(sql)?;
        transaction.execute(
            "INSERT INTO schema_migrations (version) VALUES (?1)",
            params![version],
        )?;
        transaction.commit()?;
    }
    Ok(())
}

fn rebuild_vector_index(connection: &Connection) -> Result<()> {
    connection.execute_batch(
        "
        DROP TABLE IF EXISTS memory_vec;
        CREATE VIRTUAL TABLE memory_vec USING vec0(
            memory_id INTEGER PRIMARY KEY,
            embedding float[4]
        );
        ",
    )?;

    let mut statement =
        connection.prepare("SELECT id, embedding_json FROM memories ORDER BY id")?;
    let rows = statement.query_map([], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (memory_id, embedding_json) = row?;
        connection.execute(
            "INSERT INTO memory_vec (memory_id, embedding) VALUES (?1, ?2)",
            params![memory_id, embedding_json],
        )?;
    }
    Ok(())
}

fn assert_failed_migration_rolls_back(connection: &mut Connection) -> Result<()> {
    let transaction = connection.transaction()?;
    transaction.execute_batch("CREATE TABLE must_not_persist (id INTEGER PRIMARY KEY)")?;
    let error = transaction
        .execute_batch("THIS IS INVALID SQL")
        .unwrap_err();
    assert!(error.to_string().contains("near"));
    drop(transaction);

    let table_exists: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'must_not_persist')",
        [],
        |row| row.get(0),
    )?;
    assert!(!table_exists);
    Ok(())
}

fn assert_database_requires_the_right_key(path: &Path) -> Result<()> {
    let wrong_key_connection = Connection::open(path)?;
    wrong_key_connection.pragma_update(None, "key", "incorrect-key")?;
    assert!(wrong_key_connection
        .query_row::<i64, _, _>("SELECT COUNT(*) FROM memories", [], |row| row.get(0))
        .is_err());

    let correct_key_connection = Connection::open(path)?;
    configure_cipher(&correct_key_connection)?;
    let count: i64 =
        correct_key_connection.query_row("SELECT COUNT(*) FROM memories", [], |row| row.get(0))?;
    assert_eq!(count, 2);
    Ok(())
}

fn unique_poc_database_path() -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system time before Unix epoch")
        .as_nanos();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace root")
        .join(".tmp-p0-007");
    fs::create_dir_all(&root).expect("create SQLCipher PoC directory");
    root.join(format!("storage-poc-{}-{nonce}.db", std::process::id()))
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sqlcipher_fts5_vec_and_migrations_work_together() {
        let report = run_storage_poc().expect("run storage PoC");

        assert_eq!(report.migration_version, 2);
        assert_eq!(report.fts_matches, 1);
        assert_eq!(report.nearest_memory_id, 1);
        assert!(!report.cipher_version.is_empty());
        assert!(report.database_path.exists());
    }
}
