const fs = require('fs');

let sb = fs.readFileSync('Web/src/UI/SpeechBubble.tsx', 'utf8');
const target = `{/* Small tail pointing to Elaina */}
      <div className="absolute top-[40px] -right-[6px] w-3 h-3 bg-[var(--elaina-bg-glass)] border-t border-r border-[var(--elaina-border-glass)] transform rotate-45 backdrop-blur-2xl"></div>`;
const replacement = `{(hasActiveAudio || onStopAudio) && (
        <button
          onClick={(e) => { e.stopPropagation(); onStopAudio?.(); }}
          title="婉拒 (停止当前语音及动画)"
          className={\`absolute -top-3 -right-3 p-1.5 rounded-full bg-[var(--elaina-bg-deep)] border border-[var(--elaina-border-glass)] text-[var(--elaina-text-muted)] hover:text-white hover:bg-red-500/80 transition-all shadow-md \${!hasActiveAudio ? "opacity-0 pointer-events-none" : "opacity-100 pointer-events-auto"}\`}
        >
          <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="6" width="12" height="12" /></svg>
        </button>
      )}
      {/* Small tail pointing to Elaina */}
      <div className="absolute top-[40px] -right-[6px] w-3 h-3 bg-[var(--elaina-bg-glass)] border-t border-r border-[var(--elaina-border-glass)] transform rotate-45 backdrop-blur-2xl"></div>`;

if (sb.includes(target)) {
    sb = sb.replace(target, replacement);
    fs.writeFileSync('Web/src/UI/SpeechBubble.tsx', sb, 'utf8');
    console.log('PATCHED SpeechBubble');
}

let cs = fs.readFileSync('Web/src/UI/CompanionStage.tsx', 'utf8');
const target2 = `        <SpeechBubble
          bubbleText={model.bubbleText}
          actionText={model.bubbleActionText}
          bubbleVisible={model.bubbleVisible}`;
const replacement2 = `        <SpeechBubble
          bubbleText={model.bubbleText}
          actionText={model.bubbleActionText}
          bubbleVisible={model.bubbleVisible}
          onStopAudio={actions.onStopAudio}
          hasActiveAudio={model.hasActiveAudio}`;

if (cs.includes(target2)) {
    cs = cs.replace(target2, replacement2);
    fs.writeFileSync('Web/src/UI/CompanionStage.tsx', cs, 'utf8');
    console.log('PATCHED CompanionStage');
}
