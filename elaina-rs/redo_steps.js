const fs = require('fs');
const path = require('path');

function walkDir(dir, callback) {
    fs.readdirSync(dir).forEach(f => {
        let dirPath = path.join(dir, f);
        let isDirectory = fs.statSync(dirPath).isDirectory();
        isDirectory ? walkDir(dirPath, callback) : callback(path.join(dir, f));
    });
}

// 1. Rename inputDisabled -> submissionLocked
walkDir('Web/src', (filePath) => {
    if (!filePath.endsWith('.ts') && !filePath.endsWith('.tsx')) return;
    let content = fs.readFileSync(filePath, 'utf8');
    let changed = false;
    
    if (content.includes('inputDisabled')) {
        content = content.replace(/inputDisabled/g, 'submissionLocked');
        changed = true;
    }
    if (content.includes('setInputDisabled')) {
        content = content.replace(/setInputDisabled/g, 'setSubmissionLocked');
        changed = true;
    }
    
    if (changed) {
        fs.writeFileSync(filePath, content, 'utf8');
    }
});

function patch(filePath, regex, repl) {
    let content = fs.readFileSync(filePath, 'utf8');
    if (regex.test(content)) {
        fs.writeFileSync(filePath, content.replace(regex, repl), 'utf8');
    } else {
        console.log('NOT FOUND: ' + regex + ' IN ' + filePath);
    }
}

// 2. Remove audioContext penalty
patch('Web/src/Service/useCompanionChatController.ts', /void commandBus\.interruptDialogue\(\);\s*nextOptions\.audioContext[^;]+;\s*\}/, 'void commandBus.interruptDialogue();\n    }');

// 3. Update audio.ts
patch('Web/src/Service/audio.ts', /onStart\?: \(\) => void,\s*\): AudioPlaybackHandle => \{/, 'onStart?: () => void,\n  onTimeUpdate?: (currentTime: number, duration: number) => void,\n  onErrorCallback?: () => void,\n): AudioPlaybackHandle => {');

patch('Web/src/Service/audio.ts', /audio\.onended = finalize;\s*audio\.onerror = \(\) => finalize\(\);\s*audio\.play\(\)\.catch\(\(\) => finalize\(\)\);/, `audio.ontimeupdate = () => {
    if (onTimeUpdate && audio.duration) {
      onTimeUpdate(audio.currentTime, audio.duration);
    }
  };
  audio.onended = finalize;
  audio.onerror = () => {
    onErrorCallback?.();
    finalize();
  };
  audio.play().catch((e) => {
    console.error("Audio playback error:", e);
    onErrorCallback?.();
    finalize();
  });`);

// 4. Update useCompanionAudio.ts
patch('Web/src/Service/useCompanionAudio.ts', /const queueRef = useRef<\{\s*wavPath: string;\s*onDone\?: \(\) => void;\s*onStart\?: \(\) => void\s*\}\[\]>\(\[\]\);/, `const queueRef = useRef<{ wavPath: string; onDone?: () => void; onStart?: () => void; onTimeUpdate?: (currentTime: number, duration: number) => void; onError?: () => void }[]>([]);`);

patch('Web/src/Service/useCompanionAudio.ts', /next\.onStart,\s*\);/, `next.onStart,
      next.onTimeUpdate,
      next.onError
    );`);

patch('Web/src/Service/useCompanionAudio.ts', /\(wavPath: string, onDone\?: \(\) => void, onStart\?: \(\) => void\) => \{/, `(wavPath: string, onDone?: () => void, onStart?: () => void, onTimeUpdate?: (currentTime: number, duration: number) => void, onError?: () => void) => {`);

patch('Web/src/Service/useCompanionAudio.ts', /queueRef\.current\.push\(\{ wavPath, onDone, onStart \}\);/, `queueRef.current.push({ wavPath, onDone, onStart, onTimeUpdate, onError });`);

// 5. Update useCompanionDialogueStream.ts
patch('Web/src/Service/useCompanionDialogueStream.ts', /const revealNext = \(\) => \{[\s\S]*?revealNext\(\);\s*\}, \[bubbles, clearReveal\]\);/, `if (pendingSegmentsRef.current.length > 0) {
      revealedSegmentsRef.current.push(pendingSegmentsRef.current.shift()!);
      bubbles.setBubbleText(revealedSegmentsRef.current.join(""));
      bubbles.setBubbleVisible(true);
    }
  }, [bubbles, clearReveal]);

  const updateRevealPacing = useCallback((operationId: string, currentTime: number, duration: number) => {
    if (!currentTurnIdRef.current || operationId !== currentTurnIdRef.current) return;
    if (pendingSegmentsRef.current.length === 0) return;

    const totalText = pendingBubbleTextRef.current;
    if (!totalText) return;

    const ratio = Math.min(1.0, currentTime / duration);
    const targetLength = Math.floor(totalText.length * ratio);

    let currentLength = revealedSegmentsRef.current.join("").length;

    let updated = false;
    while (pendingSegmentsRef.current.length > 0) {
      const nextSegmentLength = pendingSegmentsRef.current[0].length;
      if (currentLength + (nextSegmentLength / 2) <= targetLength || ratio > 0.95) {
        revealedSegmentsRef.current.push(pendingSegmentsRef.current.shift()!);
        currentLength += nextSegmentLength;
        updated = true;
      } else {
        break;
      }
    }

    if (updated) {
      bubbles.setBubbleText(revealedSegmentsRef.current.join(""));
    }
  }, [bubbles]);`);

patch('Web/src/Service/useCompanionDialogueStream.ts', /startReveal,\s*clearReveal,/, `startReveal,
    updateRevealPacing,
    clearReveal,`);

// 6. Update useCompanionEventBridge.ts
const eb_target = /audio\.playWav\(\s*effect\.ttsWavPath,\s*\(\) => \{\s*\/\/\s*onDone: audio playback finished\s*if \(dialogueStream\.getCurrentTurnId\(\) === activeTurnId\) \{\s*setStatusText\("ready"\);\s*bubbles\.scheduleBubbleHide\(1500\);\s*\}\s*\},\s*\(\) => \{\s*\/\/\s*onStart: audio playback confirmed.*?\s*dialogueStream\.startReveal\(activeTurnId\);\s*\},\s*\);/s;

patch('Web/src/Service/useCompanionEventBridge.ts', eb_target, `audio.playWav(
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
        );`);

// 7. Update UI files for Stop Audio
patch('Web/src/UI/SpeechBubble.tsx', /interface SpeechBubbleProps \{/, 'interface SpeechBubbleProps {\n  onStopAudio?: () => void;\n  hasActiveAudio?: boolean;');

patch('Web/src/UI/SpeechBubble.tsx', /const \{ bubbleVisible, bubbleText, actionText \} = props;/, 'const { bubbleVisible, bubbleText, actionText, onStopAudio, hasActiveAudio } = props;');

patch('Web/src/UI/SpeechBubble.tsx', /\{\/\* Small tail pointing to Elaina \*\/\}/, `{(hasActiveAudio || onStopAudio) && (
        <button
          onClick={(e) => { e.stopPropagation(); onStopAudio?.(); }}
          title="婉拒 (停止当前语音及动画)"
          className={\`absolute -top-3 -right-3 p-1.5 rounded-full bg-[var(--elaina-bg-deep)] border border-[var(--elaina-border-glass)] text-[var(--elaina-text-muted)] hover:text-white hover:bg-red-500/80 transition-all shadow-md \${!hasActiveAudio ? "opacity-0 pointer-events-none" : "opacity-100 pointer-events-auto"}\`}
        >
          <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="6" width="12" height="12" /></svg>
        </button>
      )}
      {/* Small tail pointing to Elaina */}`);

patch('Web/src/UI/CompanionStage.tsx', /export interface CompanionStageActions \{/, 'export interface CompanionStageActions {\n  onStopAudio: () => void;');
patch('Web/src/UI/CompanionStage.tsx', /export interface CompanionStageModel \{/, 'export interface CompanionStageModel {\n  hasActiveAudio: boolean;');

patch('Web/src/UI/CompanionStage.tsx', /onSelectTtsProvider,\s*\}/, 'onSelectTtsProvider,\n      onStopAudio,\n    }');

const cs_sb = /<SpeechBubble\s+bubbleVisible=\{bubbleVisible \|\| isLayoutEditable\}\s+bubbleText=\{bubbleText \|\| \(isLayoutEditable \? "[^"]*" : ""\)\}\s+actionText=\{bubbleActionText\}\s*\/>/s;
patch('Web/src/UI/CompanionStage.tsx', cs_sb, `<SpeechBubble
            bubbleVisible={bubbleVisible || isLayoutEditable}
            bubbleText={bubbleText || (isLayoutEditable ? "这是一条魔女气泡示例，用于调整布局位置。" : "")}
            actionText={bubbleActionText}
            onStopAudio={actions.onStopAudio}
            hasActiveAudio={model.hasActiveAudio}
          />`);

patch('Web/src/Service/useCompanionStageBinding.ts', /onSelectTtsProvider: \(provider: string\) => void;/, 'onSelectTtsProvider: (provider: string) => void;\n  onStopAudio: () => void;\n  hasActiveAudio: boolean;');

patch('Web/src/Service/useCompanionStageBinding.ts', /onSelectTtsProvider,(\s*)\}: UseCompanionStageBindingParams/, 'onSelectTtsProvider,\n  onStopAudio,\n  hasActiveAudio,$1}: UseCompanionStageBindingParams');

patch('Web/src/Service/useCompanionStageBinding.ts', /activeTtsProvider,(\s*)\};(\s*)const refs: CompanionStageRefs/, 'activeTtsProvider,\n    hasActiveAudio,$1};\n$2const refs: CompanionStageRefs');

patch('Web/src/Service/useCompanionStageBinding.ts', /onSelectTtsProvider,(\s*)\};(\s*)return \{/, 'onSelectTtsProvider,\n    onStopAudio,$1};\n$2return {');

patch('Web/src/App.tsx', /const companionStage = useCompanionStageBinding\(\{/, 'const companionStage = useCompanionStageBinding({\n      onStopAudio: companionAudio.stopAudio,\n      hasActiveAudio: companionAudio.hasActiveAudio(),');

console.log("REDO SCRIPT COMPLETED");
