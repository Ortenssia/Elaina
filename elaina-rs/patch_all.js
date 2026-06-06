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

patch('Web/src/UI/SpeechBubble.tsx', /interface SpeechBubbleProps \{/, 'interface SpeechBubbleProps {\n  onStopAudio?: () => void;\n  hasActiveAudio?: boolean;');

patch('Web/src/UI/SpeechBubble.tsx', /const \{ bubbleVisible, bubbleText, actionText \} = props;/, 'const { bubbleVisible, bubbleText, actionText, onStopAudio, hasActiveAudio } = props;');

patch('Web/src/UI/SpeechBubble.tsx', /<div className=\"absolute top-\\[40px\\] -right-\\[6px\\]/, '{(hasActiveAudio || onStopAudio) && (\n        <button\n          onClick={(e) => { e.stopPropagation(); onStopAudio?.(); }}\n          title=\"婉拒 (停止当前语音及动画)\"\n          className={`absolute -top-2 -right-2 p-1.5 rounded-full bg-[var(--elaina-bg-deep)] border border-[var(--elaina-border-glass)] text-[var(--elaina-text-muted)] hover:text-white hover:bg-red-500/80 transition-all shadow-md ${!hasActiveAudio ? "opacity-0 pointer-events-none" : "opacity-100 pointer-events-auto"}`}\n        >\n          <svg width=\"12\" height=\"12\" viewBox=\"0 0 24 24\" fill=\"currentColor\"><rect x=\"6\" y=\"6\" width=\"12\" height=\"12\" /></svg>\n        </button>\n      )}\n      {/* Small tail pointing to Elaina */}\n      <div className=\"absolute top-[40px] -right-[6px]');

patch('Web/src/UI/CompanionStage.tsx', /export interface CompanionStageActions \{/, 'export interface CompanionStageActions {\n  onStopAudio: () => void;');

patch('Web/src/UI/CompanionStage.tsx', /export interface CompanionStageModel \{/, 'export interface CompanionStageModel {\n  hasActiveAudio: boolean;');

patch('Web/src/UI/CompanionStage.tsx', /onSelectTtsProvider,/, 'onSelectTtsProvider,\n      onStopAudio,');

patch('Web/src/UI/CompanionStage.tsx', /bubbleVisible=\{model\.bubbleVisible\}/, 'bubbleVisible={model.bubbleVisible}\n          onStopAudio={actions.onStopAudio}\n          hasActiveAudio={model.hasActiveAudio}');

patch('Web/src/Service/useCompanionStageBinding.ts', /onSelectTtsProvider: \(provider: string\) => void;/, 'onSelectTtsProvider: (provider: string) => void;\n  onStopAudio: () => void;\n  hasActiveAudio: boolean;');

patch('Web/src/Service/useCompanionStageBinding.ts', /onSelectTtsProvider,(\s*)\}: UseCompanionStageBindingParams/, 'onSelectTtsProvider,\n  onStopAudio,\n  hasActiveAudio,$1}: UseCompanionStageBindingParams');

patch('Web/src/Service/useCompanionStageBinding.ts', /activeTtsProvider,(\s*)\};(\s*)const refs: CompanionStageRefs/, 'activeTtsProvider,\n    hasActiveAudio,$1};\n$2const refs: CompanionStageRefs');

patch('Web/src/Service/useCompanionStageBinding.ts', /onSelectTtsProvider,(\s*)\};(\s*)return \{/, 'onSelectTtsProvider,\n    onStopAudio,$1};\n$2return {');

patch('Web/src/App.tsx', /const companionStage = useCompanionStageBinding\(\{/, 'const companionStage = useCompanionStageBinding({\n      onStopAudio: companionAudio.stopAudio,\n      hasActiveAudio: companionAudio.hasActiveAudio(),');
