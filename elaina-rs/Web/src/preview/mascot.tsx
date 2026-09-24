import { useEffect, useRef, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { useSampleAnimation } from '../Renderer/PsdSample/useSampleAnimation';
import { SAMPLE_ACTIONS } from '../Renderer/PsdSample/AnimationRuntime';
import { sampleBaseUrl } from '../Renderer/PsdSample/sampleAssets';
import type { Pose, SampleState } from '../Renderer/PsdSample/types';
import './mascot.css';

const STATES: [SampleState, string, string][] = [
  ['idle', '安静待机', '呼吸与自然眨眼'], ['listening', '倾听', '轻微侧头，注意用户'],
  ['thinking', '思考', '视线移开，眉毛抬起'], ['speaking', '说话', '无声口型演示'],
  ['reacting', '回应触碰', '放松眼睛与微笑'],
];
const ACTION_NAMES: Record<string, string> = { nod: '点头', shake_head: '摇头', tilt_head: '歪头', wink: '眨单眼', look_away: '移开视线', Tap: '摸摸头' };
interface TestApi {
  inspect(): unknown; step(seconds: number): void; action(name: string): void;
  hit(x: number, y: number): string | null; regions(): unknown;
}
declare global { interface Window { __psdSampleTest?: TestApi } }

function Preview() {
  const canvas = useRef<HTMLCanvasElement | null>(null);
  const [state, setState] = useState<SampleState>('idle');
  const [mood, setMood] = useState('Normal');
  const [paused, setPaused] = useState(false);
  const [speed, setSpeed] = useState(1);
  const [portrait, setPortrait] = useState(true);
  const [debug, setDebug] = useState(false);
  const [original, setOriginal] = useState(false);
  const [manual, setManual] = useState(false);
  const [headRoll, setHeadRoll] = useState(0);
  const [mouth, setMouth] = useState(0);
  const [eyes, setEyes] = useState(1);
  const [pose, setPose] = useState<Partial<Pose>>({});
  const serial = useRef(0);
  const signal = useRef<{ read: () => number }>({ read: () => 0 });
  const [stageSize, setStageSize] = useState({ width: 700, height: 630 });
  const voice = useRef({ state, manual, mouth }); voice.current = { state, manual, mouth };
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const audioState = useRef<{ context: AudioContext; analyser: AnalyserNode; data: Uint8Array<ArrayBuffer>; url: string } | null>(null);
  signal.current.read = () => {
    const audio = audioState.current;
    if (audio && audioRef.current && !audioRef.current.paused) {
      audio.analyser.getByteTimeDomainData(audio.data);
      let sum = 0;
      for (const byte of audio.data) sum += ((byte - 128) / 128) ** 2;
      return Math.min(1, Math.max(0, Math.sqrt(sum / audio.data.length) - 0.005) * 22);
    }
    if (voice.current.manual) return voice.current.mouth;
    if (voice.current.state !== 'speaking') return 0;
    const t = performance.now() / 1000;
    return Math.sin(t * 1.3) > -0.55 ? Math.max(0, Math.sin(t * 12) * 0.5 + Math.sin(t * 5.7) * 0.3) : 0;
  };
  const sample = useSampleAnimation(canvas, { input: { state, mood, mouth: 0,
    overrides: manual ? { headRoll, eyeLeft: eyes, eyeRight: eyes } : undefined },
    mouthSignal: signal.current, paused, speed, portrait, debug });
  const fire = (name: string) => sample.runtime.current.playAction(++serial.current, name);
  useEffect(() => {
    if (!canvas.current) return;
    const node = canvas.current;
    const observer = new ResizeObserver(() => setStageSize({ width: node.clientWidth, height: node.clientHeight }));
    observer.observe(node);
    return () => observer.disconnect();
  }, []);
  const sourceBounds = portrait ? [480, 0, 350, 390] : [474, -3, 389, 1228];
  const sourceScale = Math.min(stageSize.width * 0.94 / sourceBounds[2], stageSize.height * 0.94 / sourceBounds[3]);
  useEffect(() => {
    const timer = window.setInterval(() => setPose({ ...sample.runtime.current.pose }), 150);
    return () => clearInterval(timer);
  }, [sample.runtime]);
  useEffect(() => {
    window.__psdSampleTest = {
      inspect: () => ({ ...sample.status, pose: { ...sample.runtime.current.pose }, time: sample.runtime.current.time,
        actionCount: sample.runtime.current.actionCount, activeAction: sample.runtime.current.activeAction,
        mouthTexture: canvas.current?.dataset.sampleMouth, closedEyeTextures: Number(canvas.current?.dataset.sampleClosedEyes ?? 0),
        frames: Number(canvas.current?.dataset.sampleFrames ?? 0) }),
      step: seconds => { for (let t = 0; t < seconds; t += 1 / 120) sample.advance(Math.min(1 / 120, seconds - t)); },
      action: fire,
      hit: (x, y) => sample.renderer.current?.hitTest(x, y) ?? null,
      regions: () => sample.renderer.current?.regions() ?? [],
    };
    return () => { delete window.__psdSampleTest; };
  });
  useEffect(() => () => {
    audioRef.current?.pause();
    if (audioState.current) { void audioState.current.context.close(); URL.revokeObjectURL(audioState.current.url); }
  }, []);
  return <main>
    <header><div className="brand"><span className="brand-star">✧</span><div>ELAINA <span>CHARACTER STUDY / 01</span></div></div>
      <span className="sample-tag">PSD 动画样板 · 私服</span></header>
    <section className="intro"><p className="eyebrow">A LITTLE MORE ALIVE</p><h1>让每一个小动作，<em>都有回应。</em></h1>
      <p>从原画出发，观察眼神、口型与动作之间的衔接。{sample.status.reason || '正在检查样板资源。'} · 观感待验收</p></section>
    <div className="workspace">
      <section className="stage-card">
        <div className="stage-toolbar"><div className="segmented"><button className={!original ? 'selected' : ''} onClick={() => setOriginal(false)}>动画样板</button>
          <button className={original ? 'selected' : ''} onClick={() => setOriginal(true)}>原始立绘</button></div>
          <button className="text-button" onClick={() => setPortrait(!portrait)}>{portrait ? '查看全身' : '面部特写'}</button></div>
        <div className={`stage ${portrait ? 'portrait' : ''}`}>
          <div className="stage-halo" />
          <canvas ref={canvas} style={{ visibility: original ? 'hidden' : 'visible' }}
            onPointerMove={event => {
              const rect = event.currentTarget.getBoundingClientRect();
              sample.gaze.current = { x: (event.clientX - rect.left - rect.width / 2) / (rect.width / 2), y: (event.clientY - rect.top - rect.height * 0.4) / (rect.height / 2) };
            }} onPointerLeave={() => { sample.gaze.current = undefined; }}
            onClick={event => {
              const rect = event.currentTarget.getBoundingClientRect();
              if (sample.renderer.current?.hitTest(event.clientX - rect.left, event.clientY - rect.top)) fire('Tap');
            }} />
          {original && <div className="original-frame"><img src={new URL('original.png', sampleBaseUrl()).href} alt="未添加动画的私服原始立绘" style={{
            width: 1280 * sourceScale, height: 1280 * sourceScale,
            left: stageSize.width / 2 - (sourceBounds[0] + sourceBounds[2] / 2) * sourceScale,
            top: stageSize.height / 2 - (sourceBounds[1] + sourceBounds[3] / 2) * sourceScale,
          }} /></div>}
          {sample.status.support === 'loading' && <div className="stage-message">正在整理图层与纹理…</div>}
          {sample.status.support === 'degraded' && <div className="stage-message error">样板不可用<br /><small>{sample.status.reason}</small></div>}
          <div className="stage-caption"><span className={`status-dot ${sample.status.support}`} />{original ? '原始 PSD 合成图' : sample.status.support === 'supported' ? '移动鼠标吸引注意 · 点击角色触发回应' : '正在准备样板'}</div>
        </div>
        <div className="transport"><button aria-label={paused ? '播放' : '暂停'} onClick={() => setPaused(!paused)}>{paused ? '▶ 播放' : 'Ⅱ 暂停'}</button>
          <button disabled={!paused} onClick={() => sample.advance(1 / 60)}>前进一帧</button>
          <label>速度 <select value={speed} onChange={e => setSpeed(Number(e.target.value))}><option value="0.25">0.25×</option><option value="0.5">0.5×</option><option value="1">1×</option></select></label>
          <label className="debug-switch"><input type="checkbox" checked={debug} onChange={e => setDebug(e.target.checked)} />显示绑定</label></div>
      </section>
      <aside>
        <section className="control-card"><p className="section-label">01 / 持续状态</p><div className="states">{STATES.map(([key, name, description]) =>
          <button key={key} className={state === key ? 'active' : ''} onClick={() => { setState(key); setManual(false); }}><span>{name}</span><small>{description}</small></button>)}</div>
          <label className="field">表情<select value={mood} onChange={e => setMood(e.target.value)}>{[['Normal','平静'],['Happy','开心'],['Gentle','温柔'],['Tired','困倦'],['Angry','不满']].map(([value,label]) => <option key={value} value={value}>{label}</option>)}</select></label></section>
        <section className="control-card"><p className="section-label">02 / 一次动作</p><div className="actions">{SAMPLE_ACTIONS.map(action => <button key={action} onClick={() => fire(action)}>{ACTION_NAMES[action]}</button>)}</div><p className="hint">可连续点击同一动作，或在中途切换另一个动作。</p></section>
        <section className="control-card"><p className="section-label">03 / 参数与语音</p>
          <label className="check"><input type="checkbox" checked={manual} onChange={e => setManual(e.target.checked)} />手动调节</label>
          <label className="slider">歪头 <input aria-label="歪头参数" type="range" min="-0.085" max="0.085" step="0.001" value={manual ? headRoll : pose.headRoll ?? 0} disabled={!manual} onChange={e => setHeadRoll(Number(e.target.value))} /></label>
          <label className="slider">眼睛 <input aria-label="眼睛参数" type="range" min="0" max="1" step="0.01" value={manual ? eyes : pose.eyeLeft ?? 1} disabled={!manual} onChange={e => setEyes(Number(e.target.value))} /></label>
          <label className="slider">开口 <input aria-label="开口参数" type="range" min="0" max="1" step="0.01" value={manual ? mouth : pose.mouth ?? 0} disabled={!manual} onChange={e => setMouth(Number(e.target.value))} /></label>
          <label className="audio-file">选择本地语音<input type="file" accept="audio/*" onChange={async event => {
            const file = event.target.files?.[0]; if (!file) return;
            if (audioState.current) { await audioState.current.context.close(); URL.revokeObjectURL(audioState.current.url); }
            // Replace the media element: Web Audio permits one source per element.
            const audio = new Audio(); audioRef.current?.pause(); audioRef.current = audio;
            const context = new AudioContext(); const analyser = context.createAnalyser(); analyser.fftSize = 256;
            context.createMediaElementSource(audio).connect(analyser); analyser.connect(context.destination);
            const url = URL.createObjectURL(file); audio.src = url;
            audioState.current = { context, analyser, data: new Uint8Array(analyser.fftSize), url };
            try { await context.resume(); await audio.play(); setState('speaking'); } catch (error) { console.warn(error); }
          }} /></label><button className="text-button" onClick={() => { audioRef.current?.pause(); setState('idle'); }}>停止语音</button>
          <p className="hint">文件仅在本机播放。未选择语音时，“说话”只演示口型。</p></section>
      </aside>
    </div>
    <footer>同一套动画运行时已接入桌面私服角色。其他服装继续使用原有渲染。<span>PSD → RIG → MOTION → WEBGL</span></footer>
  </main>;
}
createRoot(document.getElementById('root')!).render(<Preview />);
