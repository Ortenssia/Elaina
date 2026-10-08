import type { StardustBackupConfig } from "./tts";

export interface StardustBackupReport {
  path: string;
  createdAt: string;
  appVersion: string;
  tables: number;
  rows: number;
  blobs: number;
  blobBytes: number;
  archiveBytes: number;
}

export interface StardustBackupStatus {
  running: boolean;
  lastSuccess: StardustBackupReport | null;
  lastAttempt: string | null;
  error: string | null;
  retentionWarning: string | null;
  nextDue: string | null;
}

export function stardustBackupConfigError(config: StardustBackupConfig): string {
  if (!Number.isInteger(config.keep) || config.keep < 1 || config.keep > 100) return "保留数量须为 1–100 的整数。";
  if (config.schedule !== "off" && !config.directory.trim()) return "启用定时备份前，请选择备份目录。";
  return "";
}
