import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  theaterApi,
  type TheaterSyncReport,
  type TheaterSyncStatusResponse,
} from "../../../Service/theaterApi";
import { GrimoireButton, GrimoireCheckbox } from "../../Grimoire/GrimoireControls";
import { theaterFoley } from "../theaterFoley";
import { buildQrSvgPath, encodeQrMatrix } from "../utils/miniQrSvg";

export const SyncArrowsIcon: React.FC<{ className?: string; spinning?: boolean }> = ({
  className = "h-3.5 w-3.5",
  spinning = false,
}) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={`${className} ${spinning ? "animate-spin" : ""}`}
  >
    <path d="M13 6.25A5.25 5.25 0 0 0 3.9 4.5" />
    <polyline points="13 3.25 13 6.25 10 6.25" />
    <path d="M3 9.75A5.25 5.25 0 0 0 12.1 11.5" />
    <polyline points="3 12.75 3 9.75 6 9.75" />
  </svg>
);

const WifiServerIcon: React.FC<{ className?: string }> = ({ className = "h-3.5 w-3.5" }) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={className}
  >
    <path d="M2.5 6.25a8 8 0 0 1 11 0" />
    <path d="M4.75 8.75a4.75 4.75 0 0 1 6.5 0" />
    <circle cx="8" cy="11.75" r="1" fill="currentColor" />
  </svg>
);

const CloudSyncIcon: React.FC<{ className?: string }> = ({ className = "h-3.5 w-3.5" }) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={className}
  >
    <path d="M4.5 12.25h7.25a2.5 2.5 0 0 0 .35-4.97 3.75 3.75 0 0 0-7.2-.95A2.75 2.75 0 0 0 4.5 12.25Z" />
  </svg>
);

const CopyLinearIcon: React.FC<{ className?: string }> = ({ className = "h-3 w-3" }) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={className}
  >
    <rect x="5.5" y="5.5" width="7.5" height="7.5" rx="1.25" />
    <path d="M10.5 5.5V4a1 1 0 0 0-1-1H4a1 1 0 0 0-1 1v5.5a1 1 0 0 0 1 1h1.5" />
  </svg>
);

const CloseLinearIcon: React.FC<{ className?: string }> = ({ className = "h-3.5 w-3.5" }) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={className}
  >
    <line x1="4.25" y1="4.25" x2="11.75" y2="11.75" />
    <line x1="11.75" y1="4.25" x2="4.25" y2="11.75" />
  </svg>
);

const QrScanIcon: React.FC<{ className?: string }> = ({ className = "h-3.5 w-3.5" }) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={className}
  >
    <path d="M2.5 5.5V3.5a1 1 0 0 1 1-1h2" />
    <path d="M10.5 2.5h2a1 1 0 0 1 1 1v2" />
    <path d="M13.5 10.5v2a1 1 0 0 1-1 1h-2" />
    <path d="M5.5 13.5h-2a1 1 0 0 1-1-1v-2" />
    <line x1="3.5" y1="8" x2="12.5" y2="8" />
  </svg>
);

const ImageScanIcon: React.FC<{ className?: string }> = ({ className = "h-3.5 w-3.5" }) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={className}
  >
    <rect x="2.25" y="3" width="11.5" height="10" rx="1.5" />
    <circle cx="5.75" cy="6.25" r="1" />
    <path d="M3.25 11.5l3-3 2 2 2.25-2.5 2.25 3.5" />
  </svg>
);

export function parseElainaSyncPairingUri(raw: string): { url: string; token: string } | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  try {
    const normalized = trimmed.replace(/^elaina-sync:\/\//i, "http://");
    const parsed = new URL(normalized);
    const url = parsed.searchParams.get("url")?.trim() ?? "";
    const token = parsed.searchParams.get("token")?.trim() ?? "";
    if (!url && !token) return null;
    return { url, token };
  } catch {
    return null;
  }
}

import type { TheaterPcPeerStatus } from "../stores";

export interface TheaterSyncModalProps {
  open: boolean;
  isMobileRuntime: boolean;
  autoStartScanner?: boolean;
  pcPeerStatus?: TheaterPcPeerStatus;
  pcRemoteTtsReady?: boolean;
  onClose: () => void;
  onSyncCompleted: () => void;
  onShowNotice: (msg: string) => void;
}

type TheaterSyncStatusWithError = TheaterSyncStatusResponse & {
  lanServerError?: string | null;
};

/**
 * PC <-> Android Bidirectional Story-Tree Sync & Offline SVG QR Pairing Modal.
 * Supports LAN / Tailscale direct HTTP pairing and WebDAV cloud incremental sync.
 */
export const TheaterSyncModal: React.FC<TheaterSyncModalProps> = ({
  open,
  isMobileRuntime,
  autoStartScanner = false,
  pcPeerStatus = "unpaired",
  pcRemoteTtsReady = false,
  onClose,
  onSyncCompleted,
  onShowNotice,
}) => {
  const [tab, setTab] = useState<"lan" | "webdav">("lan");
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [syncing, setSyncing] = useState(false);
  const [status, setStatus] = useState<TheaterSyncStatusWithError | null>(null);
  const [lastReport, setLastReport] = useState<TheaterSyncReport | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);

  // Form drafts
  const [lanPortDraft, setLanPortDraft] = useState(17865);
  const [pairingPasteDraft, setPairingPasteDraft] = useState("");
  const [lanUrlDraft, setLanUrlDraft] = useState("");
  const [lanTokenDraft, setLanTokenDraft] = useState("");
  const [includeAvatars, setIncludeAvatars] = useState(true);
  const [includeApiKeys, setIncludeApiKeys] = useState(() => isMobileRuntime);
  const [webdavUrlDraft, setWebdavUrlDraft] = useState("");
  const [webdavUserDraft, setWebdavUserDraft] = useState("");
  const [webdavPassDraft, setWebdavPassDraft] = useState("");
  const [autoSyncDraft, setAutoSyncDraft] = useState(false);

  // Camera & image QR scanner state
  const [scannerOpen, setScannerOpen] = useState(false);
  const [scannerStatus, setScannerStatus] = useState<string>("");
  const scannerVideoRef = useRef<HTMLVideoElement | null>(null);
  const scannerStreamRef = useRef<MediaStream | null>(null);
  const scannerTimerRef = useRef<number | null>(null);
  const qrImageInputRef = useRef<HTMLInputElement | null>(null);
  const autoStartedScannerRef = useRef(false);
  const syncingRef = useRef(false);
  syncingRef.current = syncing;

  const stopQrCameraScan = useCallback(() => {
    if (scannerTimerRef.current !== null) {
      window.clearInterval(scannerTimerRef.current);
      scannerTimerRef.current = null;
    }
    if (scannerStreamRef.current) {
      for (const track of scannerStreamRef.current.getTracks()) {
        try {
          track.stop();
        } catch {
          // ignore
        }
      }
      scannerStreamRef.current = null;
    }
    if (scannerVideoRef.current) {
      scannerVideoRef.current.srcObject = null;
    }
    setScannerOpen(false);
    setScannerStatus("");
  }, []);

  useEffect(() => {
    if (!open) {
      stopQrCameraScan();
    }
    return () => {
      stopQrCameraScan();
    };
  }, [open, stopQrCameraScan]);

  const hydrateFromStatus = useCallback(
    (res: TheaterSyncStatusWithError) => {
      setStatus(res);
      setLanPortDraft(res.config?.lanPort || 17865);
      setLanUrlDraft(res.config?.lanUrl || "");
      // On desktop PC, config.lanToken is the local host server's own pairing token;
      // keep outbound peer token strictly in local component state so we never conflate or clobber it.
      if (isMobileRuntime) {
        setLanTokenDraft(res.config?.lanToken || "");
      }
      // On fresh unpaired Android install, default to full import (models + API keys) so 1-scan works out of the box.
      setIncludeApiKeys(
        isMobileRuntime && !res.config?.lanUrl
          ? true
          : Boolean(res.config?.syncApiKeys),
      );
      setWebdavUrlDraft(res.config?.webdavUrl || "");
      setWebdavUserDraft(res.config?.webdavUsername || "");
      setWebdavPassDraft("");
      setAutoSyncDraft(Boolean(res.config?.autoSyncOnFinish));
    },
    [isMobileRuntime],
  );

  const refreshStatus = useCallback(async () => {
    setLoading(true);
    setErrorText(null);
    try {
      const res = (await theaterApi.getSyncStatus()) as TheaterSyncStatusWithError;
      if (res && typeof res === "object" && res.config) {
        hydrateFromStatus(res);
        if (res.lanServerError) {
          setErrorText(`PC 局域网同步服务启动失败：${res.lanServerError}`);
        }
      }
    } catch (err) {
      setErrorText(`获取同步状态失败：${String(err)}`);
    } finally {
      setLoading(false);
    }
  }, [hydrateFromStatus]);

  const executeLanSync = useCallback(
    async (
      rawUrl: string,
      rawToken: string,
      opts?: { includeAvatars?: boolean; includeApiKeys?: boolean },
    ) => {
      const targetUrl = rawUrl.trim();
      const targetToken = rawToken.trim();
      if (!targetUrl || !targetToken) {
        setErrorText("请先填写对方设备的同步地址与配对密钥（或粘贴 elaina-sync:// 配对码）");
        return;
      }
      if (syncingRef.current) return;
      const syncAvatars = opts?.includeAvatars ?? includeAvatars;
      const syncKeys = opts?.includeApiKeys ?? includeApiKeys;
      setSyncing(true);
      setErrorText(null);
      try {
        await theaterApi.updateSyncConfig({
          lanUrl: targetUrl,
          ...(isMobileRuntime ? { lanToken: targetToken } : {}),
          syncApiKeys: syncKeys,
        });
        const report = await theaterApi.syncNow({
          target: "lan",
          lanUrl: targetUrl,
          pairingToken: targetToken,
          includeAvatars: syncAvatars,
          includeApiKeys: syncKeys,
        });
        setLastReport(report);
        onShowNotice(report.message || "局域网双向同步完成");
        onSyncCompleted();
        void refreshStatus();
      } catch (err) {
        setErrorText(`局域网同步失败：${String(err)}`);
      } finally {
        setSyncing(false);
      }
    },
    [includeApiKeys, includeAvatars, isMobileRuntime, onShowNotice, onSyncCompleted, refreshStatus],
  );

  const applyDecodedQrText = useCallback(
    (rawText: string): boolean => {
      const parsed = parseElainaSyncPairingUri(rawText);
      if (!parsed || (!parsed.url && !parsed.token)) {
        return false;
      }
      setPairingPasteDraft(rawText.trim());
      if (parsed.url) setLanUrlDraft(parsed.url);
      if (parsed.token) setLanTokenDraft(parsed.token);
      setIncludeAvatars(true);
      setIncludeApiKeys(true);
      setErrorText(null);
      stopQrCameraScan();
      if (parsed.url && parsed.token) {
        onShowNotice("扫码成功，正在自动配对并导入全部数据…");
        void executeLanSync(parsed.url, parsed.token, {
          includeAvatars: true,
          includeApiKeys: true,
        });
      } else {
        onShowNotice("扫码成功：已自动填入同步地址与密钥，点「立即双向同步」即可合并");
      }
      return true;
    },
    [executeLanSync, onShowNotice, stopQrCameraScan],
  );

  const decodeQrFromImageData = useCallback(async (imgData: ImageData): Promise<string | null> => {
    const mod = await import("jsqr");
    const decode = (mod.default ?? mod) as unknown as (
      data: Uint8ClampedArray,
      width: number,
      height: number,
      options?: { inversionAttempts?: string },
    ) => { data?: string } | null;
    const hit = decode(imgData.data, imgData.width, imgData.height, {
      inversionAttempts: "attemptBoth",
    });
    return hit?.data?.trim() || null;
  }, []);

  const startQrCameraScan = useCallback(async () => {
    theaterFoley.playClick("soft");
    setErrorText(null);
    if (
      typeof navigator === "undefined" ||
      !navigator.mediaDevices ||
      typeof navigator.mediaDevices.getUserMedia !== "function"
    ) {
      setErrorText("当前环境不支持摄像头扫码，请点「选图识别」或直接粘贴配对码");
      return;
    }
    setScannerOpen(true);
    setScannerStatus("正在启动后置摄像头…");
    try {
      const stream = await navigator.mediaDevices.getUserMedia({
        video: {
          facingMode: { ideal: "environment" },
          width: { ideal: 1280 },
          height: { ideal: 720 },
        },
        audio: false,
      });
      scannerStreamRef.current = stream;
      const video = scannerVideoRef.current;
      if (video) {
        video.srcObject = stream;
        await video.play().catch(() => {});
      }
      setScannerStatus("请将电脑端的配对二维码对准取景框");

      const canvas = document.createElement("canvas");
      const ctx = canvas.getContext("2d", { willReadFrequently: true });
      type NativeBarcodeDetector = {
        detect: (source: CanvasImageSource) => Promise<Array<{ rawValue?: string }>>;
      };
      const BarcodeDetectorCtor = (
        window as unknown as {
          BarcodeDetector?: new (opts: { formats: string[] }) => NativeBarcodeDetector;
        }
      ).BarcodeDetector;
      let nativeDetector: NativeBarcodeDetector | null = null;
      if (BarcodeDetectorCtor) {
        try {
          nativeDetector = new BarcodeDetectorCtor({ formats: ["qr_code"] });
        } catch {
          nativeDetector = null;
        }
      }

      let scanningFrame = false;
      scannerTimerRef.current = window.setInterval(() => {
        if (scanningFrame) return;
        const v = scannerVideoRef.current;
        if (!v || v.readyState < 2 || !v.videoWidth || !v.videoHeight) return;
        scanningFrame = true;
        void (async () => {
          try {
            if (nativeDetector) {
              const hits = await nativeDetector.detect(v);
              for (const h of hits) {
                if (h.rawValue && applyDecodedQrText(h.rawValue)) {
                  return;
                }
              }
            }
            if (ctx) {
              const maxSide = 720;
              const scale = Math.min(1, maxSide / Math.max(v.videoWidth, v.videoHeight));
              const w = Math.max(1, Math.round(v.videoWidth * scale));
              const h = Math.max(1, Math.round(v.videoHeight * scale));
              if (canvas.width !== w || canvas.height !== h) {
                canvas.width = w;
                canvas.height = h;
              }
              ctx.drawImage(v, 0, 0, w, h);
              const imgData = ctx.getImageData(0, 0, w, h);
              const text = await decodeQrFromImageData(imgData);
              if (text) {
                if (!applyDecodedQrText(text)) {
                  setScannerStatus("已识别二维码，但不是 Elaina 同步配对码，请对准电脑同步二维码");
                }
              }
            }
          } catch {
            // ignore transient frame errors
          } finally {
            scanningFrame = false;
          }
        })();
      }, 220);
    } catch (err) {
      stopQrCameraScan();
      setErrorText(
        `无法开启摄像头（${String(err)}）。请在系统设置允许相机权限，或点「选图识别」直接拍照/选二维码截图。`,
      );
    }
  }, [applyDecodedQrText, decodeQrFromImageData, stopQrCameraScan]);

  const handleQrImageSelected = useCallback(
    async (e: React.ChangeEvent<HTMLInputElement>) => {
      const file = e.target.files?.[0] ?? null;
      e.target.value = "";
      if (!file) return;
      setErrorText(null);
      try {
        const bitmap =
          typeof createImageBitmap === "function" ? await createImageBitmap(file) : null;
        const canvas = document.createElement("canvas");
        const ctx = canvas.getContext("2d", { willReadFrequently: true });
        if (!ctx) throw new Error("Canvas 不可用");
        if (bitmap) {
          const maxSide = 1280;
          const scale = Math.min(1, maxSide / Math.max(bitmap.width, bitmap.height));
          canvas.width = Math.max(1, Math.round(bitmap.width * scale));
          canvas.height = Math.max(1, Math.round(bitmap.height * scale));
          ctx.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
          bitmap.close();
        } else {
          const url = URL.createObjectURL(file);
          try {
            const img = await new Promise<HTMLImageElement>((resolve, reject) => {
              const el = new Image();
              el.onload = () => resolve(el);
              el.onerror = () => reject(new Error("无法读取所选图片"));
              el.src = url;
            });
            const maxSide = 1280;
            const scale = Math.min(1, maxSide / Math.max(img.naturalWidth, img.naturalHeight));
            canvas.width = Math.max(1, Math.round(img.naturalWidth * scale));
            canvas.height = Math.max(1, Math.round(img.naturalHeight * scale));
            ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
          } finally {
            URL.revokeObjectURL(url);
          }
        }
        const imgData = ctx.getImageData(0, 0, canvas.width, canvas.height);
        const text = await decodeQrFromImageData(imgData);
        if (!text) {
          setErrorText("未能从图片中识别出二维码，请确保二维码清晰完整");
          return;
        }
        if (!applyDecodedQrText(text)) {
          setErrorText("识别到的二维码不是 Elaina 配对码（需以 elaina-sync:// 开头）");
        }
      } catch (err) {
        setErrorText(`识别二维码图片失败：${String(err)}`);
      }
    },
    [applyDecodedQrText, decodeQrFromImageData],
  );

  useEffect(() => {
    if (!open) {
      autoStartedScannerRef.current = false;
      return;
    }
    void refreshStatus();
  }, [open, refreshStatus]);

  useEffect(() => {
    if (!open || !isMobileRuntime || !autoStartScanner) return;
    if (autoStartedScannerRef.current) return;
    autoStartedScannerRef.current = true;
    setTab("lan");
    void startQrCameraScan();
  }, [autoStartScanner, isMobileRuntime, open, startQrCameraScan]);

  const effectivePairingUri = useMemo(() => {
    if (!status?.lanServer?.running) return "";
    if (status.lanServer.pairingUri) return status.lanServer.pairingUri;
    const primaryUrl = status.lanServer.urls?.[0] || "";
    const token = status.lanServer.pairingToken || status.config?.lanToken || "";
    if (!primaryUrl || !token) return "";
    return `elaina-sync://pair?url=${encodeURIComponent(primaryUrl)}&token=${encodeURIComponent(token)}`;
  }, [status]);

  const qrSvg = useMemo(() => {
    if (!effectivePairingUri) return null;
    const matrix = encodeQrMatrix(effectivePairingUri, "L");
    return buildQrSvgPath(matrix.modules, 2);
  }, [effectivePairingUri]);

  if (!open) return null;

  const handleToggleLanServer = async (nextEnabled: boolean) => {
    setSaving(true);
    setErrorText(null);
    try {
      const res = (await theaterApi.updateSyncConfig({
        lanEnabled: nextEnabled,
        lanPort: lanPortDraft,
        ...(!isMobileRuntime && nextEnabled ? { syncApiKeys: true } : {}),
      })) as TheaterSyncStatusWithError;
      if (res?.config) hydrateFromStatus(res);
      if (nextEnabled) {
        if (res?.lanServerError || !res?.lanServer?.running) {
          const reason = res?.lanServerError || "服务未处于运行状态，请检查端口是否被占用";
          const msg = `开启 PC 局域网同步服务失败：${reason}`;
          setErrorText(msg);
          onShowNotice(msg);
        } else {
          onShowNotice("已开启 PC 局域网同步服务（已启用模型密钥同步与手机远程语音）");
        }
      } else if (res?.lanServerError) {
        const msg = `关闭 PC 局域网同步服务异常：${res.lanServerError}`;
        setErrorText(msg);
        onShowNotice(msg);
      } else {
        onShowNotice("已关闭 PC 局域网同步服务");
      }
    } catch (err) {
      setErrorText(`切换 PC 同步服务失败：${String(err)}`);
    } finally {
      setSaving(false);
    }
  };

  const handleToggleHostSyncApiKeys = async (nextAllowKeys: boolean) => {
    setIncludeApiKeys(nextAllowKeys);
    setSaving(true);
    setErrorText(null);
    try {
      const res = (await theaterApi.updateSyncConfig({
        syncApiKeys: nextAllowKeys,
      })) as TheaterSyncStatusWithError;
      if (res?.config) hydrateFromStatus(res);
    } catch (err) {
      setErrorText(`更新密钥同步选项失败：${String(err)}`);
    } finally {
      setSaving(false);
    }
  };

  const handleRegenerateToken = async () => {
    setSaving(true);
    setErrorText(null);
    try {
      const res = (await theaterApi.updateSyncConfig({
        regenerateToken: true,
      })) as TheaterSyncStatusWithError;
      if (res?.config) hydrateFromStatus(res);
      if (res?.lanServerError) {
        const msg = `刷新配对密钥后重启服务失败：${res.lanServerError}`;
        setErrorText(msg);
        onShowNotice(msg);
      } else {
        onShowNotice("已刷新配对密钥，旧二维码已失效");
      }
    } catch (err) {
      setErrorText(`刷新配对密钥失败：${String(err)}`);
    } finally {
      setSaving(false);
    }
  };

  const handleCopyText = async (text: string, notice: string) => {
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
      onShowNotice(notice);
    } catch {
      onShowNotice("复制失败，请手动选中复制");
    }
  };

  const handlePairingPaste = (raw: string) => {
    setPairingPasteDraft(raw);
    const parsed = parseElainaSyncPairingUri(raw);
    if (parsed) {
      if (parsed.url) setLanUrlDraft(parsed.url);
      if (parsed.token) setLanTokenDraft(parsed.token);
      onShowNotice("已自动解析配对码并填入地址与密钥");
    }
  };

  const handleRunLanSync = async () => {
    await executeLanSync(lanUrlDraft, lanTokenDraft);
  };

  const handleSaveWebdavConfig = async () => {
    setSaving(true);
    setErrorText(null);
    try {
      const res = await theaterApi.updateSyncConfig({
        webdavEnabled: Boolean(webdavUrlDraft.trim()),
        webdavUrl: webdavUrlDraft.trim(),
        webdavUsername: webdavUserDraft.trim(),
        ...(webdavPassDraft ? { webdavPassword: webdavPassDraft } : {}),
        syncApiKeys: includeApiKeys,
        autoSyncOnFinish: autoSyncDraft,
      });
      if (res?.config) hydrateFromStatus(res);
      onShowNotice("已保存 WebDAV 云端同步配置");
    } catch (err) {
      setErrorText(`保存 WebDAV 配置失败：${String(err)}`);
    } finally {
      setSaving(false);
    }
  };

  const handleRunWebdavSync = async () => {
    if (!webdavUrlDraft.trim()) {
      setErrorText("请先填写 WebDAV 服务地址");
      return;
    }
    setSyncing(true);
    setErrorText(null);
    try {
      await theaterApi.updateSyncConfig({
        webdavEnabled: true,
        webdavUrl: webdavUrlDraft.trim(),
        webdavUsername: webdavUserDraft.trim(),
        ...(webdavPassDraft ? { webdavPassword: webdavPassDraft } : {}),
        syncApiKeys: includeApiKeys,
        autoSyncOnFinish: autoSyncDraft,
      });
      const report = await theaterApi.syncNow({
        target: "webdav",
        includeAvatars,
        includeApiKeys,
      });
      setLastReport(report);
      onShowNotice(report.message || "WebDAV 云端增量同步完成");
      onSyncCompleted();
      void refreshStatus();
    } catch (err) {
      setErrorText(`WebDAV 同步失败：${String(err)}`);
    } finally {
      setSyncing(false);
    }
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="PC 与 Android 跨端故事树同步"
      data-testid="theater-sync-modal"
      onClick={onClose}
      className="absolute inset-0 z-50 flex items-end sm:items-center justify-center bg-[#18151B]/52 p-0 sm:p-4 backdrop-blur-[2px]"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        style={{
          paddingBottom: "env(safe-area-inset-bottom, 0px)",
        }}
        className="grimoire-sheet theater-subpanel flex max-h-[92dvh] w-full max-w-full sm:max-w-[576px] flex-col overflow-hidden rounded-t-2xl sm:rounded-2xl border border-[#C5A265]/70 bg-[#FAF4E8] text-[#2F2418] shadow-[0_22px_54px_rgba(32,20,10,0.34)]"
      >
        {/* Header */}
        <div className="flex items-center justify-between border-b border-[#D8C29B] bg-[#F4E9D6]/70 px-4 sm:px-5 py-3.5">
          <div className="min-w-0">
            <div className="flex items-center gap-2 text-[15.5px] font-semibold">
              <SyncArrowsIcon className="h-4 w-4 shrink-0" spinning={syncing} />
              <span className="truncate">跨端故事树同步</span>
            </div>
            <div className="mt-0.5 text-[12px] opacity-75 truncate">
              CRDT 分支树无损合并 · 本地 {status?.localCounts.cards ?? 0} 卡 /{" "}
              {status?.localCounts.sessions ?? 0} 篇 / {status?.localCounts.presets ?? 0} 预设
            </div>
          </div>
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              onClose();
            }}
            aria-label="关闭同步窗口"
            className="inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-lg opacity-75 hover:opacity-100 hover:bg-black/5 cursor-pointer"
          >
            <CloseLinearIcon />
          </button>
        </div>

        {/* Mode Tabs */}
        <div className="grimoire-subtab-bar px-4 sm:px-5 pt-2 bg-[#F8F1E2]/75">
          <button
            type="button"
            data-testid="sync-tab-lan"
            onClick={() => setTab("lan")}
            className={`grimoire-subtab ${tab === "lan" ? "active" : ""}`}
          >
            <WifiServerIcon />
            <span>局域网 / Tailscale 直连</span>
          </button>
          <button
            type="button"
            data-testid="sync-tab-webdav"
            onClick={() => setTab("webdav")}
            className={`grimoire-subtab ${tab === "webdav" ? "active" : ""}`}
          >
            <CloudSyncIcon />
            <span>云端 WebDAV 增量</span>
          </button>
        </div>

        {/* Body */}
        <div className="flex-1 min-h-0 overflow-y-auto p-4 sm:p-5 space-y-4 text-[12.5px]">
          {loading && !status && (
            <div className="py-6 text-center text-[12.5px] opacity-75">正在读取同步状态…</div>
          )}

          {errorText && (
            <div className="rounded-lg border border-[#9E3B49]/45 bg-[#9E3B49]/10 px-3.5 py-2.5 text-[12.5px] text-[#7A2A34]">
              {errorText}
            </div>
          )}

          {tab === "lan" ? (
            <div className="space-y-4">
              {/* PC Host Server & Offline SVG QR Pairing */}
              {!isMobileRuntime && (
                <div className="rounded-xl border border-[#D4BD95]/80 bg-[#FBF6EA]/85 p-4 space-y-3">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <label className="inline-flex items-center gap-2 cursor-pointer">
                      <GrimoireCheckbox
                        checked={Boolean(status?.lanServer?.running)}
                        disabled={saving}
                        ariaLabel="开启 PC 同步服务"
                        onChange={(next) => void handleToggleLanServer(next)}
                      />
                      <span className="font-semibold text-[13px]">开启 PC 同步服务</span>
                    </label>
                    <div className="flex items-center gap-2 text-[12px]">
                      <span className="opacity-75">端口</span>
                      <input
                        type="number"
                        min={1024}
                        max={65535}
                        value={lanPortDraft}
                        onChange={(e) => setLanPortDraft(Number(e.target.value) || 17865)}
                        className="grimoire-ledger-input !w-[84px] !py-1 !text-[12px] tabular-nums"
                      />
                    </div>
                  </div>

                  {effectivePairingUri && qrSvg ? (
                    <div className="flex flex-col sm:flex-row items-center gap-4 pt-1">
                      <div className="shrink-0 rounded-xl border border-slate-200 bg-white p-2 shadow-xs">
                        <svg
                          data-testid="sync-qr-svg"
                          viewBox={`0 0 ${qrSvg.viewBoxSize} ${qrSvg.viewBoxSize}`}
                          shapeRendering="crispEdges"
                          className="h-[136px] w-[136px]"
                          role="img"
                          aria-label="PC 与 Android 配对二维码"
                        >
                          <rect
                            width={qrSvg.viewBoxSize}
                            height={qrSvg.viewBoxSize}
                            fill="#ffffff"
                          />
                          <path d={qrSvg.pathData} fill="#111827" />
                        </svg>
                      </div>
                      <div className="min-w-0 flex-1 space-y-2.5 w-full">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span className="inline-flex items-center rounded-full border border-[#38487E]/30 bg-[#38487E]/10 px-2 py-0.5 text-[11px] font-medium text-[#2F3D6B]">
                            {status?.config?.syncApiKeys
                              ? "含模型与 API 密钥 · 支持手机远程语音"
                              : "支持手机远程语音（未包含 API 密钥）"}
                          </span>
                        </div>
                        <div className="text-[12px] leading-relaxed opacity-80">
                          手机端打开《妮可冒险谭》扫码即可一键自动配对并导入卡片、存档、预设与模型配置：
                        </div>
                        <label className="inline-flex items-center gap-2 cursor-pointer text-[12px]">
                          <GrimoireCheckbox
                            checked={Boolean(status?.config?.syncApiKeys)}
                            disabled={saving}
                            ariaLabel="允许手机同步模型与 API 密钥"
                            onChange={(next) => void handleToggleHostSyncApiKeys(next)}
                          />
                          <span>允许手机同步模型与 API 密钥</span>
                        </label>
                        {status?.lanServer?.urls && status.lanServer.urls.length > 0 && (
                          <div className="space-y-1.5">
                            {status.lanServer.urls.map((u) => (
                              <div
                                key={u}
                                className="truncate rounded border border-[#DECBA8]/75 bg-[#FFFDF8]/80 px-2.5 py-1 font-mono text-[12px]"
                              >
                                {u}
                              </div>
                            ))}
                          </div>
                        )}
                        <div className="flex flex-wrap items-center gap-2">
                          <GrimoireButton
                            variant="parchment"
                            size="xs"
                            onClick={() =>
                              void handleCopyText(effectivePairingUri, "已复制 elaina-sync:// 配对码")
                            }
                          >
                            <span className="inline-flex items-center gap-1">
                              <CopyLinearIcon />
                              <span>复制配对码</span>
                            </span>
                          </GrimoireButton>
                          <GrimoireButton
                            variant="parchment"
                            size="xs"
                            disabled={saving}
                            onClick={() => void handleRegenerateToken()}
                          >
                            刷新密钥
                          </GrimoireButton>
                        </div>
                      </div>
                    </div>
                  ) : (
                    <div className="text-[12px] opacity-75">
                      勾选「开启 PC 同步服务」后将自动生成本机局域网 / Tailscale 地址与离线配对二维码。
                    </div>
                  )}
                </div>
              )}

              {/* Connect to Peer & Bidirectional Sync */}
              <div className="rounded-xl border border-[#D4BD95]/80 bg-[#FBF6EA]/75 p-4 space-y-3">
                {isMobileRuntime && pcPeerStatus !== "unpaired" && (
                  <div
                    data-testid="sync-pc-peer-status"
                    className={`flex items-center justify-between gap-2 rounded-lg border px-3 py-2 text-[12px] ${
                      pcPeerStatus === "online"
                        ? "border-emerald-600/35 bg-emerald-600/10 text-emerald-900"
                        : "border-amber-700/30 bg-amber-600/10 text-amber-950"
                    }`}
                  >
                    <span className="inline-flex items-center gap-2 font-medium">
                      <span
                        className={`h-2 w-2 rounded-full ${
                          pcPeerStatus === "online" ? "bg-emerald-500" : "bg-amber-500"
                        }`}
                        aria-hidden="true"
                      />
                      <span>
                        {pcPeerStatus === "online"
                          ? pcRemoteTtsReady
                            ? "PC 已连接 · 远程语音朗读可用"
                            : "PC 已连接 · 可随时同步"
                          : "PC 当前离线 · 已自动切换为纯文本云端游玩"}
                      </span>
                    </span>
                  </div>
                )}
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="font-semibold text-[13px]">
                    {isMobileRuntime ? "连接 PC 同步服务" : "连接另一台设备双向同步"}
                  </div>
                  <div className="flex items-center gap-2">
                    <input
                      ref={qrImageInputRef}
                      type="file"
                      accept="image/*"
                      className="hidden"
                      onChange={(e) => void handleQrImageSelected(e)}
                    />
                    <GrimoireButton
                      variant={scannerOpen ? "seal" : "parchment"}
                      size="xs"
                      data-testid="sync-scan-qr-btn"
                      onClick={() => {
                        if (scannerOpen) {
                          stopQrCameraScan();
                        } else {
                          void startQrCameraScan();
                        }
                      }}
                    >
                      <span className="inline-flex items-center gap-1">
                        <QrScanIcon className="h-3.5 w-3.5" />
                        <span>{scannerOpen ? "停止扫码" : "扫码配对"}</span>
                      </span>
                    </GrimoireButton>
                    <GrimoireButton
                      variant="parchment"
                      size="xs"
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        qrImageInputRef.current?.click();
                      }}
                    >
                      <span className="inline-flex items-center gap-1">
                        <ImageScanIcon className="h-3.5 w-3.5" />
                        <span>选图识别</span>
                      </span>
                    </GrimoireButton>
                  </div>
                </div>

                {scannerOpen && (
                  <div
                    data-testid="sync-qr-scanner"
                    className="relative overflow-hidden rounded-xl border border-[#C5A265]/75 bg-[#121015] text-white"
                  >
                    <video
                      ref={scannerVideoRef}
                      playsInline
                      muted
                      autoPlay
                      className="block h-[220px] w-full object-cover"
                    />
                    <div
                      aria-hidden="true"
                      className="pointer-events-none absolute inset-0 flex items-center justify-center"
                    >
                      <div className="h-36 w-36 rounded-xl border-2 border-[#E7C686]/90 shadow-[0_0_0_9999px_rgba(12,10,16,0.38)]" />
                    </div>
                    <div className="flex items-center justify-between gap-2 bg-[#18151B]/90 px-3.5 py-2 text-[12px] text-[#E9DFC9]">
                      <span className="truncate">{scannerStatus || "对准电脑同步二维码…"}</span>
                      <button
                        type="button"
                        onClick={stopQrCameraScan}
                        className="shrink-0 rounded border border-white/25 px-2.5 py-0.5 text-[12px] hover:bg-white/10 cursor-pointer"
                      >
                        取消
                      </button>
                    </div>
                  </div>
                )}

                <label className="block space-y-1.5">
                  <span className="text-[12px] font-medium opacity-85">快捷粘贴配对码</span>
                  <input
                    type="text"
                    value={pairingPasteDraft}
                    onChange={(e) => handlePairingPaste(e.target.value)}
                    placeholder="粘贴 elaina-sync://pair?url=...&token=... 自动填入"
                    aria-label="粘贴配对码"
                    className="grimoire-ledger-input w-full !py-1.5 font-mono !text-[12.5px]"
                  />
                </label>

                <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                  <label className="block space-y-1.5">
                    <span className="text-[12px] font-medium opacity-85">对端地址 (LAN / Tailscale)</span>
                    <input
                      type="text"
                      value={lanUrlDraft}
                      onChange={(e) => setLanUrlDraft(e.target.value)}
                      placeholder="http://192.168.1.100:17865"
                      aria-label="同步服务地址"
                      className="grimoire-ledger-input w-full !py-1.5 font-mono !text-[12.5px]"
                    />
                  </label>
                  <label className="block space-y-1.5">
                    <span className="text-[12px] font-medium opacity-85">配对密钥 (Token)</span>
                    <input
                      type="text"
                      value={lanTokenDraft}
                      onChange={(e) => setLanTokenDraft(e.target.value)}
                      placeholder="32 位安全密钥"
                      aria-label="配对密钥"
                      className="grimoire-ledger-input w-full !py-1.5 font-mono !text-[12.5px]"
                    />
                  </label>
                </div>

                <div className="flex flex-wrap items-center gap-4 pt-1">
                  <label className="inline-flex items-center gap-2 cursor-pointer text-[12.5px]">
                    <GrimoireCheckbox
                      checked={includeAvatars}
                      ariaLabel="同步卡片头像"
                      onChange={setIncludeAvatars}
                    />
                    <span>同步卡片头像</span>
                  </label>
                  <label className="inline-flex items-center gap-2 cursor-pointer text-[12.5px]">
                    <GrimoireCheckbox
                      checked={includeApiKeys}
                      ariaLabel="同步 API 密钥"
                      onChange={setIncludeApiKeys}
                    />
                    <span>同步 API 密钥</span>
                  </label>
                </div>

                <div className="flex items-center justify-end pt-1">
                  <GrimoireButton
                    variant="seal"
                    size="sm"
                    disabled={syncing}
                    onClick={() => void handleRunLanSync()}
                  >
                    <span className="inline-flex items-center gap-1.5">
                      <SyncArrowsIcon className="h-3.5 w-3.5" spinning={syncing} />
                      <span>{syncing ? "双向同步中…" : "立即双向同步"}</span>
                    </span>
                  </GrimoireButton>
                </div>
              </div>
            </div>
          ) : (
            <div data-testid="sync-webdav-panel" className="space-y-4">
              <div className="rounded-xl border border-[#D4BD95]/80 bg-[#FBF6EA]/75 p-4 space-y-3">
                <div className="text-[12px] opacity-80 leading-relaxed">
                  支持坚果云、Nextcloud、群晖 NAS 等标准 WebDAV 网盘，PC 关机时也能跨端接续剧情与分支树。
                </div>

                <label className="block space-y-1.5">
                  <span className="text-[12px] font-medium opacity-85">WebDAV 地址</span>
                  <input
                    type="text"
                    value={webdavUrlDraft}
                    onChange={(e) => setWebdavUrlDraft(e.target.value)}
                    placeholder="https://dav.jianguoyun.com/dav/"
                    aria-label="WebDAV 地址"
                    className="grimoire-ledger-input w-full !py-1.5 font-mono !text-[12.5px]"
                  />
                </label>

                <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                  <label className="block space-y-1.5">
                    <span className="text-[12px] font-medium opacity-85">用户名</span>
                    <input
                      type="text"
                      value={webdavUserDraft}
                      onChange={(e) => setWebdavUserDraft(e.target.value)}
                      placeholder="账号 / 邮箱"
                      aria-label="WebDAV 用户名"
                      className="grimoire-ledger-input w-full !py-1.5 !text-[12.5px]"
                    />
                  </label>
                  <label className="block space-y-1.5">
                    <span className="text-[12px] font-medium opacity-85">应用密码</span>
                    <input
                      type="password"
                      value={webdavPassDraft}
                      onChange={(e) => setWebdavPassDraft(e.target.value)}
                      placeholder={
                        status?.config.webdavPasswordSet
                          ? "已保存密码（留空保持不变）"
                          : "输入应用专用密码"
                      }
                      aria-label="WebDAV 密码"
                      className="grimoire-ledger-input w-full !py-1.5 !text-[12.5px]"
                    />
                  </label>
                </div>

                <div className="flex flex-wrap items-center gap-4 pt-1">
                  <label className="inline-flex items-center gap-2 cursor-pointer text-[12.5px]">
                    <GrimoireCheckbox
                      checked={autoSyncDraft}
                      ariaLabel="自动同步"
                      onChange={setAutoSyncDraft}
                    />
                    <span>回合后自动同步</span>
                  </label>
                  <label className="inline-flex items-center gap-2 cursor-pointer text-[12.5px]">
                    <GrimoireCheckbox
                      checked={includeAvatars}
                      ariaLabel="WebDAV 同步卡片头像"
                      onChange={setIncludeAvatars}
                    />
                    <span>同步卡片头像</span>
                  </label>
                  <label className="inline-flex items-center gap-2 cursor-pointer text-[12.5px]">
                    <GrimoireCheckbox
                      checked={includeApiKeys}
                      ariaLabel="WebDAV 同步 API 密钥"
                      onChange={setIncludeApiKeys}
                    />
                    <span>同步 API 密钥</span>
                  </label>
                </div>

                <div className="flex flex-wrap items-center justify-end gap-2 pt-1">
                  <GrimoireButton
                    variant="parchment"
                    size="sm"
                    disabled={saving || syncing}
                    onClick={() => void handleSaveWebdavConfig()}
                  >
                    {saving ? "保存中…" : "保存配置"}
                  </GrimoireButton>
                  <GrimoireButton
                    variant="seal"
                    size="sm"
                    disabled={syncing}
                    onClick={() => void handleRunWebdavSync()}
                  >
                    <span className="inline-flex items-center gap-1.5">
                      <SyncArrowsIcon className="h-3.5 w-3.5" spinning={syncing} />
                      <span>{syncing ? "云端同步中…" : "立即云端同步"}</span>
                    </span>
                  </GrimoireButton>
                </div>
              </div>
            </div>
          )}

          {/* Merge Summary Report */}
          {lastReport && (
            <div
              data-testid="sync-merge-report"
              className="rounded-xl border border-[#38487E]/35 bg-[#38487E]/8 p-3.5 space-y-2 text-[12.5px]"
            >
              <div className="font-semibold">
                最近一次同步结果（{lastReport.target.toUpperCase()}）
              </div>
              <div className="grid grid-cols-2 sm:grid-cols-3 gap-2 text-[12px] tabular-nums">
                <span>拉取卡片：{lastReport.pulledCards}</span>
                <span>推送卡片：{lastReport.pushedCards}</span>
                <span>同步头像：{lastReport.pulledAvatars}</span>
                <span>合并存档：{lastReport.mergedSessions}</span>
                <span>保留双端分支：{lastReport.preservedBranches}</span>
                <span>预设/世界书：{lastReport.syncedConfigBundle ? "已同步" : "未变更"}</span>
              </div>
              {lastReport.message && <div className="text-[12px] opacity-85">{lastReport.message}</div>}
              <div className="flex items-center justify-end pt-1">
                <GrimoireButton
                  variant="seal"
                  size="xs"
                  data-testid="sync-enter-theater-btn"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    onClose();
                  }}
                >
                  进入剧场
                </GrimoireButton>
              </div>
            </div>
          )}

          {status?.config.lastSyncAt && !lastReport && (
            <div className="text-[12px] opacity-70 text-right">
              上次同步：{status.config.lastSyncAt}
              {status.config.lastSyncSummary ? ` · ${status.config.lastSyncSummary}` : ""}
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
