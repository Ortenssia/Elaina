import sys

path = 'Web/src/Service/useCompanionEventBridge.ts'
with open(path, 'r', encoding='utf-8') as f:
    content = f.read()

target = '''        audio.playWav(
          effect.ttsWavPath,
          () => {
            // onDone: audio playback finished
            if (dialogueStream.getCurrentTurnId() === activeTurnId) {
              setStatusText("ready");
              bubbles.scheduleBubbleHide(1500);
            }
          },
          () => {
            // onStart: audio playback confirmed \uFFFD?begin reveal
            dialogueStream.startReveal(activeTurnId);
          },
        );'''

# If the funny character got mangled, we should use a regex or replace parts
import re
target_regex = r'audio\.playWav\(\s*effect\.ttsWavPath,\s*\(\) => \{\s*// onDone: audio playback finished\s*if \(dialogueStream\.getCurrentTurnId\(\) === activeTurnId\) \{\s*setStatusText\("ready"\);\s*bubbles\.scheduleBubbleHide\(1500\);\s*\}\s*\},[\s\S]*?dialogueStream\.startReveal\(activeTurnId\);\s*\},\s*\);'

replacement = '''audio.playWav(
          effect.ttsWavPath,
          () => {
            if (dialogueStream.getCurrentTurnId() === activeTurnId) {
              dialogueStream.revealFullText();
              setStatusText("ready");
              bubbles.scheduleBubbleHide(1500);
            }
          },
          () => {
            dialogueStream.startReveal(activeTurnId);
          },
          (currentTime, duration) => {
            dialogueStream.updateRevealPacing(activeTurnId, currentTime, duration);
          },
          () => {
            if (dialogueStream.getCurrentTurnId() === activeTurnId) {
              dialogueStream.revealFullText();
              setStatusText("ready");
              bubbles.scheduleBubbleHide(1500);
            }
          }
        );'''

if re.search(target_regex, content):
    content = re.sub(target_regex, replacement, content)
    with open(path, 'w', encoding='utf-8') as f:
        f.write(content)
    print('SUCCESS')
else:
    print('TARGET NOT FOUND')
