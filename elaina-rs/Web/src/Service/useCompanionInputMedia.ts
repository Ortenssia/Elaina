import { useEffect, useRef, useState } from "react";
import { blobTo16kPcm } from "./audio";
import { commandBus } from "./commandBus";

interface CompanionInputMediaOptions {
  onStopAudio: () => void;
  setStatusText: (statusText: string) => void;
  showSystemNotice: (text: string, durationMs?: number) => void;
}

export const useCompanionInputMedia = ({
  onStopAudio,
  setStatusText,
  showSystemNotice,
}: CompanionInputMediaOptions) => {
  const [micActive, setMicActive] = useState(false);
  const [cameraOpen, setCameraOpen] = useState(false);
  const [mediaBusy, setMediaBusy] = useState(false);
  const mediaRecorderRef = useRef<MediaRecorder | null>(null);
  const micChunksRef = useRef<Blob[]>([]);
  const cameraVideoRef = useRef<HTMLVideoElement | null>(null);
  const cameraStreamRef = useRef<MediaStream | null>(null);

  useEffect(() => {
    if (cameraOpen && cameraVideoRef.current && cameraStreamRef.current) {
      cameraVideoRef.current.srcObject = cameraStreamRef.current;
      void cameraVideoRef.current.play();
    }
  }, [cameraOpen]);

  useEffect(() => {
    return () => {
      cameraStreamRef.current?.getTracks().forEach((track) => track.stop());
      mediaRecorderRef.current?.stop();
    };
  }, []);

  const handleDesktopVision = async (includeMascot: boolean) => {
    try {
      setMediaBusy(true);
      setStatusText("thinking");
      showSystemNotice(includeMascot ? "我会连同自己一起看一眼桌面。" : "我先藏起来看一眼你的桌面。", 3000);
      const imagePath = await commandBus.captureDesktop({ include_mascot: includeMascot });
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
    }
  };

  const toggleCamera = async () => {
    if (cameraOpen) {
      cameraStreamRef.current?.getTracks().forEach((track) => track.stop());
      cameraStreamRef.current = null;
      setCameraOpen(false);
      return;
    }
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ video: true, audio: false });
      cameraStreamRef.current = stream;
      setCameraOpen(true);
      setTimeout(() => {
        if (cameraVideoRef.current) {
          cameraVideoRef.current.srcObject = stream;
          void cameraVideoRef.current.play();
        }
      }, 0);
    } catch (err) {
      showSystemNotice("摄像头打开失败：" + err, 8000);
    }
  };

  const captureCameraFrame = async () => {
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
      const path = await commandBus.saveCameraFrame({ data_url: canvas.toDataURL("image/png") });
      await commandBus.analyzeVision({
        instruction: "请用中文简短描述摄像头画面，并以伊蕾娜的毒舌但不失礼貌的语气给一句回应。",
        image_paths: [path],
      });
    } catch (err) {
      setMediaBusy(false);
      showSystemNotice("摄像头画面分析失败：" + err, 8000);
    }
  };

  const toggleMicRecording = async () => {
    if (mediaRecorderRef.current && micActive) {
      mediaRecorderRef.current.stop();
      return;
    }

    onStopAudio();

    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      const recorder = new MediaRecorder(stream);
      micChunksRef.current = [];
      recorder.ondataavailable = (event) => {
        if (event.data.size > 0) micChunksRef.current.push(event.data);
      };
      recorder.onstop = async () => {
        stream.getTracks().forEach((track) => track.stop());
        setMicActive(false);
        setStatusText("thinking");
        try {
          const blob = new Blob(micChunksRef.current, { type: recorder.mimeType });
          const pcm = await blobTo16kPcm(blob);
          await commandBus.sendDialogueAudio(Array.from(pcm));
        } catch (err) {
          setStatusText("ready");
          showSystemNotice("语音输入失败：" + err, 7000);
        }
      };
      mediaRecorderRef.current = recorder;
      recorder.start();
      setMicActive(true);
      setStatusText("ready");
      showSystemNotice("我在听。说完后再点一次麦克风。", 5000);
    } catch (err) {
      setMicActive(false);
      showSystemNotice("麦克风打开失败：" + String(err), 8000);
    }
  };

  return {
    cameraOpen,
    cameraVideoRef,
    captureCameraFrame,
    handleDesktopVision,
    mediaBusy,
    micActive,
    setMediaBusy,
    toggleCamera,
    toggleMicRecording,
  };
};
