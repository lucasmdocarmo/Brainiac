//! Disposable single-writer crash matrix. Run with cargo run --example storage_probe.
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    fs::File,
    io,
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const STATE: &str = "state.db";
const TEMP: &str = "pending.tmp";
const PAYLOAD: &[u8] = b"fixture-check/v1\nexit-code=0\n";
const MAX_BYTES: u64 = 65536;

fn configure(db: &Connection) -> Result<()> {
    let mode: String = db.query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))?;
    db.execute_batch("PRAGMA synchronous=FULL; PRAGMA fullfsync=ON;")?;
    let sync: u32 = db.query_row("PRAGMA synchronous", [], |row| row.get(0))?;
    let fullfsync: bool = db.query_row("PRAGMA fullfsync", [], |row| row.get(0))?;
    if mode != "wal" || sync != 2 || !fullfsync {
        return Err("SQLite settings unavailable".into());
    }
    Ok(())
}

fn initialize(dir: &Path) -> Result<()> {
    fs::create_dir(dir.join("blobs"))?;
    let db = Connection::open(dir.join(STATE))?;
    configure(&db)?;
    db.execute_batch(
        "BEGIN IMMEDIATE;
         CREATE TABLE runs (
             id TEXT PRIMARY KEY NOT NULL,
             phase TEXT NOT NULL,
             digest TEXT,
             CHECK ((phase = 'prepared' AND digest IS NULL) OR
                    (phase = 'recorded' AND digest IS NOT NULL))
         );
         PRAGMA user_version=1;
         COMMIT;",
    )?;
    Ok(())
}

fn reopen(dir: &Path) -> Result<Connection> {
    let db = Connection::open_with_flags(dir.join(STATE), OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    let version: u32 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version != 1 {
        return Err("unsupported state schema".into());
    }
    configure(&db)?;
    Ok(db)
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn artifact_matches(path: &Path, expected: &str) -> Result<bool> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    Ok(bytes.len() as u64 <= MAX_BYTES && hash(&bytes) == expected)
}

// The parent kills a live writer, including when it holds an uncommitted transaction.
// EOF also stops the writer if the parent disappears while it is waiting.
fn checkpoint(dir: &Path, target: &str, point: &str) -> Result<()> {
    if point == target {
        File::create_new(dir.join("ready"))?;
        io::stdin().read_exact(&mut [0])?;
        return Err("unexpected input at crash checkpoint".into());
    }
    Ok(())
}

fn writer(dir: &Path, target: &str) -> Result<()> {
    let mut db = reopen(dir)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "INSERT INTO runs VALUES ('run:fixture','prepared',NULL)",
        [],
    )?;
    checkpoint(dir, target, "before-intent-commit")?;
    tx.commit()?;
    checkpoint(dir, target, "after-intent-commit")?;

    let blobs = dir.join("blobs");
    let temporary = blobs.join(TEMP);
    let digest = hash(PAYLOAD);
    let mut staged = File::create_new(&temporary)?;
    staged.write_all(PAYLOAD)?;
    staged.sync_all()?;
    drop(staged);
    if !artifact_matches(&temporary, &digest)? {
        return Err("staged artifact differs from its declared digest".into());
    }
    checkpoint(dir, target, "before-rename")?;
    // Fresh private store, one writer and one artifact per trial.
    fs::rename(&temporary, blobs.join(&digest))?;
    checkpoint(dir, target, "after-rename")?;
    File::open(&blobs)?.sync_all()?;
    checkpoint(dir, target, "after-directory-sync")?;

    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let changed = tx.execute(
        "UPDATE runs SET phase='recorded', digest=?1 WHERE id='run:fixture' AND phase='prepared'",
        [&digest],
    )?;
    if changed != 1 {
        return Err("expected one prepared run".into());
    }
    checkpoint(dir, target, "before-result-commit")?;
    tx.commit()?;
    checkpoint(dir, target, "after-result-commit")
}

#[derive(Debug, PartialEq, Eq)]
enum Recovery {
    Absent,
    Prepared,
    EvidenceIntact,
    EvidenceUnavailable,
}

fn recover(dir: &Path) -> Result<Recovery> {
    let db = reopen(dir)?;
    let integrity: String = db.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    if integrity != "ok" {
        return Err("SQLite integrity check failed".into());
    }
    let row: Option<(String, Option<String>)> = db
        .query_row(
            "SELECT phase, digest FROM runs WHERE id='run:fixture'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    match row {
        None => Ok(Recovery::Absent),
        Some((phase, None)) if phase == "prepared" => Ok(Recovery::Prepared),
        Some((phase, Some(digest))) if phase == "recorded" => {
            if digest.len() != 64
                || !digest
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            {
                return Err("invalid artifact reference".into());
            }
            if artifact_matches(&dir.join("blobs").join(&digest), &digest)? {
                Ok(Recovery::EvidenceIntact)
            } else {
                Ok(Recovery::EvidenceUnavailable)
            }
        }
        _ => Err("invalid run state".into()),
    }
}

fn interrupt(dir: &Path, point: &str) -> Result<()> {
    let mut child = Command::new(env::current_exe()?)
        .args(["writer", point])
        .arg(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()?;
    let deadline = Instant::now() + Duration::from_secs(10);
    while !dir.join("ready").exists() {
        if let Some(status) = child.try_wait()? {
            return Err(format!("writer exited before {point}: {status}").into());
        }
        if Instant::now() >= deadline {
            child.kill()?;
            child.wait()?;
            return Err(format!("timed out waiting for {point}").into());
        }
        thread::sleep(Duration::from_millis(2));
    }
    child.kill()?;
    let status = child.wait()?;
    if status.success() {
        return Err("writer completed before crash injection".into());
    }
    Ok(())
}

fn matrix() -> Result<()> {
    use Recovery::{Absent, EvidenceIntact, EvidenceUnavailable, Prepared};
    println!(
        "Embedded SQLite {} | WAL | synchronous=FULL | fullfsync=ON",
        rusqlite::version()
    );
    // Expected database state, temporary file and published blob after each kill.
    for (point, expected, temp, published) in [
        ("before-intent-commit", Absent, false, false),
        ("after-intent-commit", Prepared, false, false),
        ("before-rename", Prepared, true, false),
        ("after-rename", Prepared, false, true),
        ("after-directory-sync", Prepared, false, true),
        ("before-result-commit", Prepared, false, true),
        ("after-result-commit", EvidenceIntact, false, true),
    ] {
        let dir = tempfile::tempdir()?;
        initialize(dir.path())?;
        interrupt(dir.path(), point)?;
        let observed = recover(dir.path())?;
        let blobs = dir.path().join("blobs");
        let artifact = blobs.join(hash(PAYLOAD));
        if observed != expected
            || blobs.join(TEMP).try_exists()? != temp
            || artifact.try_exists()? != published
        {
            return Err(format!("unexpected state at {point}: {observed:?}").into());
        }
        println!("{point}: {observed:?}, temp={temp}, blob={published}");
        if observed == EvidenceIntact {
            fs::write(&artifact, vec![b'x'; PAYLOAD.len()])?;
            if recover(dir.path())? != EvidenceUnavailable {
                return Err("corrupt evidence accepted".into());
            }
            fs::remove_file(&artifact)?;
            if recover(dir.path())? != EvidenceUnavailable {
                return Err("missing evidence accepted".into());
            }
            println!("corrupt and missing committed evidence: unavailable");
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    match args.as_slice() {
        [] => matrix(),
        [mode, point, dir] if mode == "writer" => {
            writer(Path::new(dir), point.to_str().ok_or("invalid checkpoint")?)
        }
        _ => Err("usage: cargo run --example storage_probe".into()),
    }
}
