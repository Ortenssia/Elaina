import { useEffect, useRef, useState } from "react";
import { blobTo16kPcm } from "./audio";
import { commandBus } from "./commandBus";
import type { RuntimeConfig } from "./tts";
import { isModelRouteEnabled } from "./settings/modelRoutePolicy";

interface CompanionInputMediaOptions {
  runtimeConfig: RuntimeConfig | null;
  suspended?: boolean;
  onStopAudio: () => void;
  setStatusText: (statusText: string) => void;
  showSystemNotice: (text: string, durationMs?: number) => void;
}

export const useCompanionInputMedia = ({
  runtimeConfig,
  suspended = false,
  onStopAudio,
  setStatusText,
  showSystemNotice,
}: CompanionInputMediaOptions) => {
  const [micActive, setMicActive] = useState(false);
  const [cameraOpen, setCameraOpen] = useState(false);
  const [mascotOnlyCapture, setMascotOnlyCapture] = useState(false);
  const [mediaBusy, setMediaBusy] = useState(false);
  const mediaRecorderRef = useRef<MediaRecorder | null>(null);
  const micChunksRef = useRef<Blob[]>([]);
  const micStreamRef = useRef<MediaStream | null>(null);
  const micStartedAtRef = useRef<number>(0);
  const silenceFrameRef = useRef<number | null>(null);
  const silenceAudioCtxRef = useRef<AudioContext | null>(null);
  const silenceSourceRef = useRef<MediaStreamAudioSourceNode | null>(null);
  const cameraVideoRef = useRef<HTMLVideoElement | null>(null);
  const cameraStartingRef = useRef(false);
  const cameraStreamRef = useRef<MediaStream | null>(null);
  // Ref 版本用于同步判断，避免 React state 异步导致的竞态
  const micActiveRef = useRef(false);
  const visionEnabled = isModelRouteEnabled(runtimeConfig?.vision_primary);
  const asrEnabled = isModelRouteEnabled(runtimeConfig?.asr_primary);
  const enabledRef = useRef({ vision: visionEnabled, asr: asrEnabled });
  enabledRef.current = { vision: visionEnabled, asr: asrEnabled };
  const suspendedRef = useRef(suspended);
  suspendedRef.current = suspended;
  // A generation also invalidates pending permission/conversion work if the
  // user disables then re-enables input before that work finishes.
  const visionGeneration = useRef(0);
  const cameraGeneration = useRef(0);
  const asrGeneration = useRef(0);

  useEffect(() => {
    if (visionEnabled) return;
    ++visionGeneration.current;
    ++cameraGeneration.current;
    cameraStartingRef.current = false;
    cameraStreamRef.current?.getTracks().forEach((track) => track.stop());
    cameraStreamRef.current = null;
    setCameraOpen(false);
  }, [visionEnabled]);

  const teardownSilenceMonitor = () => {
    if (silenceFrameRef.current !== null) {
      cancelAnimationFrame(silenceFrameRef.current);
      silenceFrameRef.current = null;
    }
    if (silenceSourceRef.current) {
      try {
        silenceSourceRef.current.disconnect();
      } catch {
        // Ignore already-disconnected source node
      }
      silenceSourceRef.current = null;
    }
    const ctx = silenceAudioCtxRef.current;
    if (ctx) {
      silenceAudioCtxRef.current = null;
      if (ctx.state !== "closed") {
        void ctx.close().catch(() => {});
      }
    }
  };

  useEffect(() => {
    if (asrEnabled) return;
    ++asrGeneration.current;
    micChunksRef.current = [];
    teardownSilenceMonitor();
    if (mediaRecorderRef.current?.state === "recording") mediaRecorderRef.current.stop();
    micStreamRef.current?.getTracks().forEach((track) => track.stop());
    micStreamRef.current = null;
    micActiveRef.current = false;
    setMicActive(false);
  }, [asrEnabled]);

  useEffect(() => {
    if (!suspended) return;
    ++visionGeneration.current;
    ++cameraGeneration.current;
    ++asrGeneration.current;
    cameraStartingRef.current = false;
    cameraStreamRef.current?.getTracks().forEach((track) => track.stop());
    cameraStreamRef.current = null;
    setCameraOpen(false);
    setMascotOnlyCapture(false);
    micChunksRef.current = [];
    teardownSilenceMonitor();
    if (mediaRecorderRef.current?.state === "recording") {
      mediaRecorderRef.current.stop();
    }
    mediaRecorderRef.current = null;
    micStreamRef.current?.getTracks().forEach((track) => track.stop());
    micStreamRef.current = null;
    micActiveRef.current = false;
    setMicActive(false);
    setMediaBusy(false);
    setStatusText("ready");
  }, [suspended, setStatusText]);

  const requireInput = (kind: "vision" | "asr") => {
    if (suspendedRef.current) return false;
    if (enabledRef.current[kind]) return true;
    showSystemNotice(`${kind === "vision" ? "视觉观测" : "语音听写"}未启用，请在魔力回路中选择模型并保存。`, 5000);
    return false;
  };

  useEffect(() => {
    if (cameraOpen && cameraVideoRef.current && cameraStreamRef.current) {
      cameraVideoRef.current.srcObject = cameraStreamRef.current;
      void cameraVideoRef.current.play().catch(error => console.warn("Camera preview playback failed:", error));
    }
  }, [cameraOpen]);

  useEffect(() => {
    return () => {
      ++visionGeneration.current;
      ++cameraGeneration.current;
      ++asrGeneration.current;
      cameraStreamRef.current?.getTracks().forEach((track) => track.stop());
      teardownSilenceMonitor();
      micStreamRef.current?.getTracks().forEach((track) => track.stop());
      if (mediaRecorderRef.current?.state === "recording") {
        mediaRecorderRef.current.stop();
      }
    };
  }, []);

  const stopMicRecording = () => {
    const recorder = mediaRecorderRef.current;
    if (!recorder || recorder.state !== "recording") return;
    setStatusText("transcribing");
    setMediaBusy(true);
    recorder.stop();
  };

  const armSilenceAutoStop = (stream: MediaStream) => {
    teardownSilenceMonitor();
    const AudioContextCtor = window.AudioContext || (window as any).webkitAudioContext;
    if (!AudioContextCtor) return;

    const audioContext = new AudioContextCtor();
    silenceAudioCtxRef.current = audioContext;
    let source: MediaStreamAudioSourceNode;
    let analyser: AnalyserNode;
    try {
      source = audioContext.createMediaStreamSource(stream);
      silenceSourceRef.current = source;
      analyser = audioContext.createAnalyser();
      analyser.fftSize = 1024;
      source.connect(analyser);
    } catch {
      teardownSilenceMonitor();
      return;
    }
    const data = new Uint8Array(analyser.fftSize);
    let quietSince = 0;

    const tick = () => {
      const recorder = mediaRecorderRef.current;
      if (!recorder || recorder.state !== "recording") {
        teardownSilenceMonitor();
        return;
      }

      analyser.getByteTimeDomainData(data);
      let sum = 0;
      for (let i = 0; i < data.length; i += 1) {
        const centered = (data[i] - 128) / 128;
        sum += centered * centered;
      }
      const rms = Math.sqrt(sum / data.length);
      const now = performance.now();
      const elapsed = now - micStartedAtRef.current;
      if (rms < 0.012 && elapsed > 1200) {
        quietSince = quietSince || now;
      } else {
        quietSince = 0;
      }
      if (quietSince && now - quietSince > 1400) {
        teardownSilenceMonitor();
        stopMicRecording();
        return;
      }
      if (elapsed > 30_000) {
        teardownSilenceMonitor();
        stopMicRecording();
        return;
      }
      silenceFrameRef.current = requestAnimationFrame(tick);
    };

    silenceFrameRef.current = requestAnimationFrame(tick);
  };

  const handleDesktopVision = async (includeMascot: boolean) => {
    if (!requireInput("vision")) return;
    const generation = visionGeneration.current;
    const stillEnabled = () =>
      !suspendedRef.current && enabledRef.current.vision && generation === visionGeneration.current;
    let captureUiSuppressed = false;
    try {
      setMediaBusy(true);
      setStatusText("thinking");
      showSystemNotice(includeMascot ? "我会连同自己一起看一眼桌面。" : "我先藏起来看一眼你的桌面。", 3000);
      if (includeMascot) {
        captureUiSuppressed = true;
        setMascotOnlyCapture(true);
        await new Promise((resolve) => window.setTimeout(resolve, 180));
      }
      if (!stillEnabled()) return;
      const imagePath = await commandBus.captureDesktop({ include_mascot: includeMascot });
      if (captureUiSuppressed) {
        captureUiSuppressed = false;
        setMascotOnlyCapture(false);
        await new Promise((resolve) => window.setTimeout(resolve, 40));
      }
      if (!stillEnabled()) return;
      await commandBus.analyzeVision({
        instruction: includeMascot
          ? "请用中文简短描述这张桌面截图，注意其中包含桌宠角色本身。"
          : "请用中文简短描述这张桌面截图，忽略桌宠角色本身，只关注用户桌面内容。",
        image_paths: [imagePath],
      });
    } catch (err) {
      setMediaBusy(false);
      setStatusText("ready");
      showSystemNotice("截屏或视觉分析失败：" + err, 8000);
    } finally {
      if (!stillEnabled()) { setMediaBusy(false); setStatusText("ready"); }
      if (captureUiSuppressed) {
        setMascotOnlyCapture(false);
      }
    }
  };

  const toggleCamera = async () => {
    if (cameraOpen || cameraStartingRef.current) {
      ++cameraGeneration.current;
      cameraStartingRef.current = false;
      cameraStreamRef.current?.getTracks().forEach((track) => track.stop());
      cameraStreamRef.current = null;
      setCameraOpen(false);
      return;
    }
    if (!requireInput("vision")) return;
    const generation = ++cameraGeneration.current;
    cameraStartingRef.current = true;
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ video: true, audio: false });
      if (suspendedRef.current || !enabledRef.current.vision || generation !== cameraGeneration.current) {
        stream.getTracks().forEach((track) => track.stop());
        return;
      }
      cameraStreamRef.current = stream;
      setCameraOpen(true);
    } catch (err) {
      if (generation === cameraGeneration.current) showSystemNotice("摄像头打开失败：" + err, 8000);
    } finally {
      if (generation === cameraGeneration.current) cameraStartingRef.current = false;
    }
  };

  const captureCameraFrame = async () => {
    if (!requireInput("vision")) return;
    const generation = visionGeneration.current;
    const video = cameraVideoRef.current;
    if (!video || video.videoWidth === 0) return;
    try {
      setMediaBusy(true);
      const canvas = document.createElement("canvas");
      canvas.width = video.videoWidth;
      canvas.height = video.videoHeight;
      const ctx = canvas.getContext("2d");
      if (!ctx) throw new Error("无法创建摄像头画布");
      ctx.drawImage(video, 0, 0, canvas.width, canvas.height);
      const path = await commandBus.saveCameraFrame({
        data_url: canvas.toDataURL("image/jpeg", 0.85),
      });
      if (suspendedRef.current || !enabledRef.current.vision || generation !== visionGeneration.current) {
        setMediaBusy(false);
        return;
      }
      await commandBus.analyzeVision({
        instruction: "请用中文简短、客观地描述摄像头画面，再以伊蕾娜自然、有观察力且尊重边界的口吻回应一句；不要强行吐槽，也不要推断画面外的信息。",
        image_paths: [path],
      });
    } catch (err) {
      setMediaBusy(false);
      showSystemNotice("摄像头画面分析失败：" + err, 8000);
    }
  };

  const toggleMicRecording = async () => {
    if (!requireInput("asr")) return;
    const generation = asrGeneration.current;
    const stillEnabled = () =>
      !suspendedRef.current && enabledRef.current.asr && generation === asrGeneration.current;
    // 使用 ref 同步判断，避免 React state 异步更新导致的竞态
    if (mediaRecorderRef.current && micActiveRef.current) {
      stopMicRecording();
      return;
    }

    // 防止 ASR 处理期间重复启动录音
    if (micActiveRef.current) {
      return;
    }

    onStopAudio();

    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      if (!stillEnabled()) {
        stream.getTracks().forEach((track) => track.stop());
        return;
      }
      micStreamRef.current = stream;
      const mimeType = MediaRecorder.isTypeSupported("audio/webm;codecs=opus")
        ? "audio/webm;codecs=opus"
        : undefined;
      const recorder = new MediaRecorder(stream, mimeType ? { mimeType } : undefined);
      micChunksRef.current = [];
      recorder.ondataavailable = (event) => {
        if (stillEnabled() && mediaRecorderRef.current === recorder && event.data.size > 0) {
          micChunksRef.current.push(event.data);
        }
      };
      recorder.onstop = async () => {
        stream.getTracks().forEach((track) => track.stop());
        if (mediaRecorderRef.current !== recorder) return;
        teardownSilenceMonitor();
        micStreamRef.current = null;
        mediaRecorderRef.current = null;
        // 同步更新 ref，state 异步更新
        micActiveRef.current = false;
        setMicActive(false);
        if (!stillEnabled()) {
          setMediaBusy(false);
          setStatusText("ready");
          return;
        }
        setStatusText("transcribing");
        setMediaBusy(true);
        try {
          const elapsed = performance.now() - micStartedAtRef.current;
          if (elapsed < 450 || micChunksRef.current.length === 0) {
            setStatusText("ready");
            setMediaBusy(false);
            showSystemNotice("录音太短，没有发送。", 2500);
            return;
          }
          const blob = new Blob(micChunksRef.current, { type: recorder.mimeType });
          const pcm = await blobTo16kPcm(blob);
          if (!stillEnabled()) {
            setStatusText("ready");
            setMediaBusy(false);
            return;
          }
          if (pcm.byteLength < 1600) {
            setStatusText("ready");
            setMediaBusy(false);
            showSystemNotice("没有检测到有效语音。", 2500);
            return;
          }
          setStatusText("transcribing");
          await commandBus.transcribeSpeech(Array.from(pcm));
        } catch (err) {
          setStatusText("ready");
          showSystemNotice("语音输入失败：" + err, 7000);
          setMediaBusy(false);
        }
      };
      mediaRecorderRef.current = recorder;
      micStartedAtRef.current = performance.now();
      recorder.start(250);
      // 同步更新 ref，避免 state 延迟
      micActiveRef.current = true;
      setMicActive(true);
      setStatusText("recording");
      setMediaBusy(false);
      armSilenceAutoStop(stream);
    } catch (err) {
      micActiveRef.current = false;
      setMicActive(false);
      setMediaBusy(false);
      setStatusText("ready");
      showSystemNotice("麦克风打开失败：" + String(err), 8000);
    }
  };

  return {
    cameraOpen,
    cameraVideoRef,
    captureCameraFrame,
    handleDesktopVision,
    mascotOnlyCapture,
    mediaBusy,
    micActive,
    setMediaBusy,
    toggleCamera,
    toggleMicRecording,
  };
};
