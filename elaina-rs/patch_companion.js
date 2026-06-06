const fs = require('fs');

let cs = fs.readFileSync('Web/src/UI/CompanionStage.tsx', 'utf8');

const target2 = `        <SpeechBubble
            bubbleVisible={bubbleVisible || isLayoutEditable}
            bubbleText={bubbleText || (isLayoutEditable ? "这是一条魔女气泡示例，用于调整布局位置。" : "")}
            actionText={bubbleActionText}
          />`;

const replacement2 = `        <SpeechBubble
            bubbleVisible={bubbleVisible || isLayoutEditable}
            bubbleText={bubbleText || (isLayoutEditable ? "这是一条魔女气泡示例，用于调整布局位置。" : "")}
            actionText={bubbleActionText}
            onStopAudio={actions.onStopAudio}
            hasActiveAudio={model.hasActiveAudio}
          />`;

// Use regex for flexibility because of the chinese characters possibly matching differently
const regex = /<SpeechBubble\s+bubbleVisible=\{bubbleVisible \|\| isLayoutEditable\}\s+bubbleText=\{bubbleText[^}]*\}\s+actionText=\{bubbleActionText\}\s*\/>/s;

if (regex.test(cs)) {
    cs = cs.replace(regex, replacement2);
    fs.writeFileSync('Web/src/UI/CompanionStage.tsx', cs, 'utf8');
    console.log('PATCHED CompanionStage');
} else {
    console.log('CompanionStage regex not found');
}
