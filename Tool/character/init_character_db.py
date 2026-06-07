import sys
import sqlite3
from pathlib import Path

def init_db(char_name: str):
    proj_root = Path(__file__).resolve().parents[2]
    char_title = char_name.capitalize()
    characters_dir = proj_root / "Characters"
    
    if characters_dir.exists():
        char_dir = characters_dir / char_title
        char_dir.mkdir(parents=True, exist_ok=True)
        db_path = char_dir / f"{char_title}_Memory.db"
    else:
        db_path = proj_root / "Config" / f"{char_name.lower()}_memory.db"
    db_path.parent.mkdir(parents=True, exist_ok=True)
    conn = sqlite3.connect(str(db_path))
    cursor = conn.cursor()
    
    # 1. Dialogue Table
    cursor.execute("""
        CREATE TABLE IF NOT EXISTS dialogue_history (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            timestamp DATETIME DEFAULT CURRENT_TIMESTAMP,
            sender TEXT NOT NULL,
            zh_text TEXT NOT NULL,
            ja_text TEXT DEFAULT '',
            mood_state TEXT DEFAULT ''
        );
    """)
    # 2. Facts Table
    cursor.execute("""
        CREATE TABLE IF NOT EXISTS user_facts (
            fact_key TEXT PRIMARY KEY,
            fact_value TEXT NOT NULL,
            confidence REAL DEFAULT 1.0,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );
    """)
    # 3. States Table
    cursor.execute("""
        CREATE TABLE IF NOT EXISTS character_state (
            key TEXT PRIMARY KEY,
            val_text TEXT DEFAULT '',
            val_num REAL DEFAULT 0.0,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );
    """)
    # Seed Initial States
    cursor.execute("INSERT OR IGNORE INTO character_state (key, val_text, val_num) VALUES (?, ?, ?)", ("intimacy", "normal", 20.0))
    cursor.execute("INSERT OR IGNORE INTO character_state (key, val_text, val_num) VALUES (?, ?, ?)", ("mood", "Normal", 0.0))
    
    # 4. World Book Table
    cursor.execute("""
        CREATE TABLE IF NOT EXISTS world_book (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL,
            is_active INTEGER DEFAULT 1,
            source TEXT DEFAULT 'manual'
        );
    """)
    conn.commit()
    conn.close()
    print(f"Successfully initialized isolated memory DB for {char_name.upper()} at {db_path}")

if __name__ == "__main__":
    if len(sys.argv) < 2:
        print("Usage: python init_character_db.py [character_name]")
    else:
        init_db(sys.argv[1].lower().strip())
