const fs = require('fs');

const path = 'Web/src/Service/useCompanionDialogueStream.ts';
let content = fs.readFileSync(path, 'utf8');

const target = `    const finalBubbleText = renderInteractionText(
      optionsRef.current.interactionLanguage,
      zhRef.current,
      jaRef.current,
    );
    if (!finalBubbleText) return;

    pendingBubbleTextRef.current = finalBubbleText;
    pendingSegmentsRef.current = splitIntoSegments(finalBubbleText);
    revealedSegmentsRef.current = [];

    const revealNext = () => {
      if (pendingSegmentsRef.current.length === 0) {
        revealTimerRef.current = null;
        return;
      }

      const segment = pendingSegmentsRef.current.shift()!;
      revealedSegmentsRef.current.push(segment);
      const currentShowText = revealedSegmentsRef.current.join("");

      bubbles.setBubbleText(currentShowText);
      bubbles.setBubbleVisible(true);

      const charCount = segment.length;
      const isLatin = /^[a-zA-Z0-9\\s,.'"-]+$/.test(segment);
      let delay = 1200;
      if (isLatin) {
        const wordCount = segment.split(/\\s+/).filter(Boolean).length;
        delay = Math.max(1200, wordCount * 300);
      } else {
        delay = Math.max(1200, charCount * 220);
      }

      revealTimerRef.current = window.setTimeout(revealNext, delay);
    };

    revealNext();
  }, [bubbles, clearReveal]);`;

const replacement = `    const finalBubbleText = renderInteractionText(
      optionsRef.current.interactionLanguage,
      zhRef.current,
      jaRef.current,
    );
    if (!finalBubbleText) return;

    pendingBubbleTextRef.current = finalBubbleText;
    pendingSegmentsRef.current = splitIntoSegments(finalBubbleText);
    revealedSegmentsRef.current = [];
    
    if (pendingSegmentsRef.current.length > 0) {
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
  }, [bubbles]);`;

if (content.includes(target)) {
    content = content.replace(target, replacement);
    
    const target2 = `    revealFullText,
    startReveal,
    clearReveal,`;
    const replacement2 = `    revealFullText,
    startReveal,
    updateRevealPacing,
    clearReveal,`;
    content = content.replace(target2, replacement2);
    
    fs.writeFileSync(path, content, 'utf8');
    console.log('SUCCESS');
} else {
    console.log('TARGET NOT FOUND');
}
