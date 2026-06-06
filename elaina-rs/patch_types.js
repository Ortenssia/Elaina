const fs = require('fs');

function patch(path, regex, repl) {
    let content = fs.readFileSync(path, 'utf8');
    if (regex.test(content)) {
        fs.writeFileSync(path, content.replace(regex, repl), 'utf8');
        console.log('PATCHED ' + path);
    } else {
        console.log('NOT FOUND ' + path);
    }
}

// 1. CompanionEventBridgeParams in useCompanionEventBridge.ts
patch('Web/src/Service/useCompanionEventBridge.ts', /playWav: \(wavPath: string, onDone\?: \(\) => void, onStart\?: \(\) => void\) => void;/, 'playWav: (wavPath: string, onDone?: () => void, onStart?: () => void, onTimeUpdate?: (currentTime: number, duration: number) => void, onError?: () => void) => void;');

// 2. CompanionDialogueStreamController in useCompanionDialogueStream.ts
// Oh wait, useCompanionDialogueStream.ts might not have an interface CompanionDialogueStreamController, maybe it's just the return type?
// Wait, the error is in useCompanionEventBridge.ts. Let's check where CompanionDialogueStreamController is defined.
// Wait, I will just write a general replacement in useCompanionEventBridge.ts
patch('Web/src/Service/useCompanionEventBridge.ts', /startReveal: \(operationId: string\) => void;/, 'startReveal: (operationId: string) => void;\n  updateRevealPacing: (operationId: string, currentTime: number, duration: number) => void;');

// 3. CompanionStage.tsx: remove unused onStopAudio
patch('Web/src/UI/CompanionStage.tsx', /onSelectTtsProvider,\s*onStopAudio,\s*\} = actions;/, 'onSelectTtsProvider\n    } = actions;');

