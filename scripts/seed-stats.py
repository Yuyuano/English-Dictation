# Seed the SQLite stats DB with plausible demo data for screenshots.
# Usage: python seed-stats.py <appdata-dir>
import json
import sqlite3
import sys
import time
from datetime import datetime, timedelta
from pathlib import Path

appdata = Path(sys.argv[1])
libraries_dir = appdata / "libraries"
db_path = appdata / "stats.db"

libraries = {
    name: [entry["word"] for entry in json.loads((libraries_dir / f"{name}.json").read_text(encoding="utf-8"))["words"]]
    for name in ("四级核心词", "日常短语", "雅思高频词")
}

# Deterministic weak words (exercise the "薄弱词重练" button).
weak = {"ambiguous", "deteriorate", "mitigate", "obsolete", "vulnerable", "inadequate"}

db_path.unlink(missing_ok=True)
for suffix in ("-wal", "-shm"):
    (appdata / f"stats.db{suffix}").unlink(missing_ok=True)

con = sqlite3.connect(db_path)
con.executescript(
    """
    CREATE TABLE record (
        lib_name TEXT,
        word     TEXT,
        correct  INTEGER DEFAULT 0,
        total    INTEGER DEFAULT 0,
        PRIMARY KEY (lib_name, word)
    );
    CREATE TABLE attempt (
        id       INTEGER PRIMARY KEY AUTOINCREMENT,
        lib_name TEXT NOT NULL,
        word     TEXT NOT NULL,
        correct  INTEGER NOT NULL,
        at       INTEGER NOT NULL
    );
    CREATE INDEX idx_attempt_lib_at ON attempt (lib_name, at);
    PRAGMA user_version = 1;
    """
)

now = datetime.now()
rng_state = 20261211


def rand() -> float:
    global rng_state
    rng_state = (rng_state * 1103515245 + 12345) % (2**31)
    return rng_state / (2**31)


today = now.date()
for lib_name, words in libraries.items():
    for word in words:
        if lib_name == "雅思高频词":
            attempts = 2 + int(rand() * 3)
        else:
            attempts = 3 + int(rand() * 4)
        correct_ratio = 0.45 + rand() * 0.5
        if word in weak:
            correct_ratio = 0.25 + rand() * 0.2
        correct = 0
        for index in range(attempts):
            is_correct = rand() < correct_ratio + 0.15 * index  # improves over time
            correct += int(is_correct)
            day = today - timedelta(days=int(rand() * 7))
            hour = 9 + int(rand() * 10)
            minute = int(rand() * 60)
            at = datetime(day.year, day.month, day.day, hour, minute, tzinfo=now.tzinfo).timestamp()
            con.execute(
                "INSERT INTO attempt (lib_name, word, correct, at) VALUES (?, ?, ?, ?)",
                (lib_name, word, int(is_correct), int(at)),
            )
        con.execute(
            "INSERT INTO record (lib_name, word, correct, total) VALUES (?, ?, ?, ?)",
            (lib_name, word, correct, attempts),
        )

con.commit()
rows = con.execute("SELECT COUNT(*) FROM record").fetchone()[0]
attempts = con.execute("SELECT COUNT(*) FROM attempt").fetchone()[0]
con.close()
print(f"seeded stats.db: {rows} word rows, {attempts} attempts")
