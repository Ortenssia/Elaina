---
name: character-creator
description: Orchestrates the pipeline to add, configure, and train a new character persona (Prompt, Voice, Live2D, Database isolation) in the companion framework, utilizing an interactive human-in-the-loop task list and visual inspection system.
---

# Character Creator Skill Instructions

This skill enables the AI assistant to act as a **Character Production Engineer (角色量产工程师)**. It coordinates the creation, prompt engineering, voice cloning, database initialization, and Live2D asset mapping of a new character companion. 

Because character production involves external audio/visual files, this skill utilizes a strict **Human-in-the-Loop Pipeline (人机协同流水线)** with an interactive **Task Checklist** and a **Visual/Auditory Inspection System (视检与听检系统)**.

---

## 1. Interaction Pipeline Workflow

The production pipeline is divided into 5 chronological gates. The AI and the User MUST sign off on each gate before moving to the next:

```mermaid
graph TD
    Gate1["Gate 1: Asset Prep (User)"] -->|Pass| Gate2["Gate 2: Prompt Cloning (AI)"]
    Gate2 -->|Pass| Gate3["Gate 3: Voice Training (AI+User)"]
    Gate3 -->|Pass| Gate4["Gate 4: DB & Config (AI)"]
    Gate4 -->|Pass| Gate5["Gate 5: Live2D Sync (AI)"]
    Gate5 -->|Pass| Inspect["Visual Inspection System (User)"]
```

---

## 2. Interactive Task List (任务清单)

When executing this skill, the AI must create and maintain a `character_production_task.md` file in the user's workspace (or output it in the chat) to track progress:

```markdown
- `[ ]` **Phase 1: Raw Asset Assembly [Human-Led]**
  - `[ ]` Collect Live2D model assets into `Models/{char_name}/`
  - `[ ]` Extract 5-10 seconds of pristine wave audio to `Voice/reference_{char_name}.wav`
  - `[ ]` Gather 2-3 pages of character dialogue/backstory text for language modeling
- `[ ]` **Phase 2: Linguistic Profile Cloning [AI-Led]**
  - `[ ]` Parse text corpus to extract tone, catchphrases, and sentence endings
  - `[ ]` Generate `Config/persona/{char_name}.yaml` with full中日双语 prompts
- `[ ]` **Phase 3: Database & Config Mounting [AI-Led]**
  - `[ ]` Run DB initializer to seed `Config/{char_name}_memory.db` (Seeding initial Intimacy: 20.0, Mood: Normal)
  - `[ ]` Wire character selection switches in `elaina_companion.py`
- `[ ]` **Phase 4: Live2D Animation Tuning [AI-Led]**
  - `[ ]` Verify `.model3.json` motion catalog maps to Idle, Tap, and Flick groups
  - `[ ]` Link dialogue emotional states to corresponding physical gestures in GUI
- `[ ]` **Phase 5: Automated Testing & Gate Verification [AI-Led]**
  - `[ ]` Write standard integration test cases in `Tool/debug/unit/character/test_{char_name}_system.py`
  - `[ ]` Run pytest suite to confirm zero-regression
```

---

## 3. Visual & Auditory Inspection System (视检与听检系统)

Before launching the character into production, the User and AI must complete the following visual/auditory gates. **Any check failure triggers a roll-back to the corresponding stage.**

### A. Auditory Inspection (听检)
* [ ] **Timbre Clarity Check**: Synthesize a test sentence (e.g. *"こんにちは、旅人さん"*). Is the voice clean of statics, humming, or background music leakage?
* [ ] **Emotional Inflection Check**: Does the tone match the active mood? (e.g., higher pitch for `Happy`, trailing pitch/pauses for `Sulking`).
* [ ] **Language Consistency**: Does the model output correct pronunciation for both Japanese (TTS) and Chinese (Display)?

### B. Visual Inspection (视检)
* [ ] **Transparency WA_TranslucentBackground Check**: Does the character render with a borderless, transparent frame on the desktop?
* [ ] **Dynamic Eye Tracking Check**: Does the Live2D character's gaze smoothly follow the mouse pointer with zero lag?
* [ ] **State Motion Trigger Check**: 
  1. Trigger `Happy` state manually -> Verify Live2D plays the designated `Tap` (smile wave) animation.
  2. Trigger `Sulking` state manually -> Verify Live2D plays the `Flick` (angry pout) animation.

### C. System Logic Inspection (系统视检)
* [ ] **Database Sandboxing**: Verify that talking to the new character updates `{char_name}_memory.db` but leaves `elaina_memory.db` completely unchanged.
* [ ] **Consolidation Loop**: Verify that after a dialogue turn, the background thread correctly writes facts and intimacy scores to SQLite.

---

## 4. Initialization Script Template

To execute Phase 3 automatically, the AI can run this lightweight script to bootstrap a clean SQLite database for the new character:

```python
# Save as: Tool/character/init_character_db.py
import sys
import sqlite3
from pathlib import Path

def init_db(char_name: str):
    db_path = Path(__file__).resolve().parents[2] / "Config" / f"{char_name}_memory.db"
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
```

---

## 5. Execution Directives for the AI Assistant
1. **Never skip a Gate**: If the user has not provided assets, halt execution and explicitly request them.
2. **Present the Task List**: In every milestone update, reprint the Interactive Task List showing completed `[x]`, in-progress `[/]`, and pending `[ ]` tasks.
3. **Conduct the Inspection**: Do not declare success until you have asked the user to complete both Auditory and Visual Inspections, receiving explicit confirmation.
