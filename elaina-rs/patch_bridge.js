const fs = require('fs');

const path = 'Web/src/Service/useCompanionEventBridge.ts';
let content = fs.readFileSync(path, 'utf8');

const target_regex = /audio\.playWav\(\s*effect\.ttsWavPath,\s*\(\) => \{\s*\/\/\s*onDone: audio playback finished\s*if \(dialogueStream\.getCurrentTurnId\(\) === activeTurnId\) \{\s*setStatusText\("ready"\);\s*bubbles\.scheduleBubbleHide\(1500\);\s*\}\s*\},\s*\(\) => \{\s*\/\/\s*onStart: audio playback confirmed.*?\s*dialogueStream\.startReveal\(activeTurnId\);\s*\},\s*\);/s;

const replacement = `audio.playWav(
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
        );`;

if (target_regex.test(content)) {
    content = content.replace(target_regex, replacement);
    fs.writeFileSync(path, content, 'utf8');
    console.log('SUCCESS');
} else {
    console.log('TARGET NOT FOUND');
}
