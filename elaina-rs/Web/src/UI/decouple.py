import os

filepath = r'f:\Elaina\elaina-rs\Web\src\UI\FocusedDialoguePanel.tsx'
if not os.path.exists(filepath):
    print("File not found!")
    exit(1)

with open(filepath, 'r', encoding='utf-8', errors='ignore') as f:
    content = f.read()

print(f"Original content length: {len(content)}")

# 1. Replace the lobby navigation and setups states
old_states = """  // Character pool & World book states
  const [characterPool, setCharacterPool] = useState<Record<string, CharacterCard>>(AGENT_PRESETS);
  const [worldBookEntries, setWorldBookEntries] = useState<any[]>([]);
  const [showWorldBookModal, setShowWorldBookModal] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  const [summoning, setSummoning] = useState(false);
  const [summonStatus, setSummonStatus] = useState("");

  // Lobby navigation setup views: "modes" | "setup_free_chat" | "setup_trpg" | "setup_werewolf"
  const [lobbySubView, setLobbySubView] = useState<"modes" | "setup_free_chat" | "setup_trpg" | "setup_werewolf">("modes");

  // Game setups
  const [wwPlayerCount, setWwPlayerCount] = useState(5);
  const [wwSelectedAgents, setWwSelectedAgents] = useState<string[]>(["elaina", "saya", "amnesia", "sheila"]);
  const [trpgCompanionCount, setTrpgCompanionCount] = useState(1);
  const [trpgSelectedAgents, setTrpgSelectedAgents] = useState<string[]>(["elaina"]);
  const [chatSelectedAgents, setChatSelectedAgents] = useState<string[]>(["elaina", "saya"]);"""

new_states = """  // Character pool & World book states
  const [characterPool, setCharacterPool] = useState<Record<string, CharacterCard>>(AGENT_PRESETS);
  const [showWorldBookModal, setShowWorldBookModal] = useState(false);"""

assert old_states in content
content = content.replace(old_states, new_states)
print("Replaced states.")

# 2. Find and remove local helper functions: getPresetMatch, handleSummonCharacter, parseStateChange, simulateAiWolves, simulateAiSeer, checkWerewolfVictory
# Let's locate the helpers region. It starts at `  // Helper: match world book entry to a known preset` and ends at `  // Transition to day phase`
start_marker = "  // Helper: match world book entry to a known preset"
end_marker = "  // Transition to day phase"

start_idx = content.find(start_marker)
end_idx = content.find(end_marker)

assert start_idx != -1
assert end_idx != -1

content = content[:start_idx] + content[end_idx:]
print("Removed helper functions.")

# 3. Update simulateAiWolves and simulateAiSeer calls in handleWerewolfAction
old_skip_night_wolves = "const victim = await simulateAiWolves(werewolfState);"
new_skip_night_wolves = "const victim = await simulateAiWolves(werewolfState, characterPool, fetchAgentResponse);"

old_skip_night_seer = "const insp = await simulateAiSeer(werewolfState);"
new_skip_night_seer = "const insp = await simulateAiSeer(werewolfState, fetchAgentResponse);"

# Replace both occurrences (inside skip_night and other werewolf actions)
content = content.replace(old_skip_night_wolves, new_skip_night_wolves)
content = content.replace(old_skip_night_seer, new_skip_night_seer)
print("Updated simulateAi calls.")

# 4. Replace the Lobby JSX block
# The lobby block is:
# `{view === "lobby" && (` ... up to `{/* ORIGINAL DIALOGUE HISTORY VIEW */}`
# Let's locate them
lobby_start = '{view === "lobby" && ('
lobby_end = '{/* ORIGINAL DIALOGUE HISTORY VIEW */}'

lobby_start_idx = content.find(lobby_start)
lobby_end_idx = content.find(lobby_end)

assert lobby_start_idx != -1
assert lobby_end_idx != -1

new_lobby_jsx = """{view === "lobby" && (
        <GameSetupLobby characterPool={characterPool} onStartGame={handleStartGame} />
      )}

      """

content = content[:lobby_start_idx] + new_lobby_jsx + content[lobby_end_idx:]
print("Replaced Lobby JSX block.")

# 5. Replace the World Book Summon Modal JSX block
# It starts at `{/* World Book Summon Modal */}` and goes until `</div>\n  );\n}`
# Wait, let's locate `{/* World Book Summon Modal */}`
modal_start = '{/* World Book Summon Modal */}'
modal_start_idx = content.find(modal_start)
assert modal_start_idx != -1

# Let's keep content up to modal_start_idx, append the new modal tag, and then append the final closing tags of the file
new_modal_jsx = """{/* World Book Summon Modal */}
      <WorldBookSummonModal
        show={showWorldBookModal}
        onClose={() => setShowWorldBookModal(false)}
        characterPool={characterPool}
        onSummonSuccess={(card) => {
          setCharacterPool((prev) => ({
            ...prev,
            [card.id]: card,
          }));
        }}
      />
    </div>
  );
}
"""

content = content[:modal_start_idx] + new_modal_jsx
print("Replaced World Book Summon Modal JSX block.")

with open(filepath, 'w', encoding='utf-8') as f:
    f.write(content)

print("Decoupling of FocusedDialoguePanel.tsx complete!")
