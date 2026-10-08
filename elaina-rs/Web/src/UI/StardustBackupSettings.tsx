import { useState } from "react";
import type { StardustBackupConfig } from "../Service/tts";
import { stardustBackupConfigError } from "../Service/stardustBackupTypes";
import { useStardustBackup } from "../Service/useStardustBackup";
import { Button } from "./ui/button";
import { Input } from "./ui/input";
import { Select } from "./ui/select";

const dateLabel = (value: string) => {
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? value : date.toLocaleString();
};
const bytesLabel = (value: number) => value < 1_048_576 ? `${Math.ceil(value / 1024)} KB` : `${(value / 1_048_576).toFixed(1)} MB`;
// Single-quoted PowerShell literals preserve spaces, apostrophes and metacharacters.
const powerShellQuote = (value: string) => `'${value.replace(/'/g, "''")}'`;
const posixQuote = (value: string) => `'${value.replace(/'/g, "'\\''")}'`;

export default function StardustBackupSettings({ config, disabled, onChange, onBusyChange }: {
  config: StardustBackupConfig;
  disabled: boolean;
  onChange: (config: StardustBackupConfig) => void;
  onBusyChange?: (busy: boolean) => void;
}) {
  const backup = useStardustBackup(disabled, onBusyChange);
  const [archivePath, setArchivePath] = useState("");
  const locked = disabled || backup.busy;
  const validation = stardustBackupConfigError(config);
  const success = backup.status?.lastSuccess;
  const restoreCommand = archivePath.trim() ? `& '.\\elaina-tauri-debug.exe' --restore-workbench ${powerShellQuote(archivePath)} --confirm-restore` : "";
  const posixCommand = archivePath.trim() ? `'./elaina-tauri' --restore-workbench ${posixQuote(archivePath)} --confirm-restore` : "";

  return <section data-stardust-backup-settings className="rounded-3xl border border-violet-300/15 bg-gradient-to-br from-violet-950/25 via-[#160c2b]/50 to-[#0e071c]/80 p-6 shadow-sm">
    <div className="flex flex-wrap items-center justify-between gap-3">
      <h3 className="font-serif text-base font-semibold text-zinc-100">备份与恢复</h3>
      <Button size="sm" disabled={backup.reading} onClick={() => void backup.refresh()}>刷新备份状态</Button>
    </div>
    <p className="mt-1.5 text-xs leading-6 text-zinc-400">备份工作区记录与附件。定时备份仅在 Elaina 运行时执行，启动时及运行期间每小时检查一次；关闭期间错过的备份将在下次检查时补做。</p>
    <fieldset disabled={locked} className="mt-4 grid min-w-0 gap-4 md:grid-cols-2">
      <label className="space-y-1.5 md:col-span-2"><span className="text-xs text-zinc-300">备份目录</span>
        <div className="flex flex-wrap items-center gap-2">
          <Input aria-label="备份目录" value={config.directory} className="min-w-48 flex-1" placeholder="选择专用的备份文件夹"
            onChange={(event) => onChange({ ...config, directory: event.target.value })} />
          <Button disabled={locked || backup.reading} onClick={() => void backup.chooseDirectory(config.directory).then((path) => { if (path !== null) onChange({ ...config, directory: path }); })}>{backup.pending === "directory" ? "正在选择…" : "选择备份目录"}</Button>
        </div>
      </label>
      <div className="space-y-1.5"><span className="text-xs text-zinc-300">定时备份</span>
        <Select aria-label="定时备份" value={config.schedule} disabled={locked} className="w-full"
          options={[{ value: "off", label: "关闭" }, { value: "daily", label: "每天" }, { value: "weekly", label: "每周" }]}
          onChange={(schedule) => onChange({ ...config, schedule: schedule as StardustBackupConfig["schedule"] })} />
      </div>
      <label className="space-y-1.5"><span className="text-xs text-zinc-300">保留备份数量（1–100）</span>
        <Input aria-label="保留备份数量" type="number" min={1} max={100} step={1} value={Number.isFinite(config.keep) ? config.keep : ""}
          onChange={(event) => onChange({ ...config, keep: event.target.value === "" ? NaN : Number(event.target.value) })} />
      </label>
    </fieldset>
    <p className="mt-3 text-xs leading-6 text-zinc-500">请使用独立备份目录。只有定时备份成功后，才按保留数量清理该目录内本应用生成的旧备份；其他文件保持原样。此设置随「保存全部默认设置」一起保存。</p>
    {validation && <p role="alert" className="mt-2 text-xs text-rose-300">{validation}</p>}
    <div className="mt-4 flex flex-wrap items-center gap-3">
      <Button variant="primary" disabled={locked || backup.reading || !config.directory.trim()} onClick={() => void backup.create(config.directory)}>{backup.pending === "backup" || backup.status?.running ? "正在备份…" : "立即备份"}</Button>
      <span className="text-xs text-zinc-500">立即备份使用当前目录，不需要先保存，也不会清理旧备份。</span>
    </div>
    <div role="status" aria-live="polite" className="mt-4 space-y-2 rounded-2xl border border-violet-300/10 bg-black/20 p-4 text-xs leading-6">
      <p className="text-violet-200">{backup.busy ? (backup.pending === "directory" ? "正在选择备份目录…" : "正在创建备份，请稍候。") : backup.message || (backup.reading ? "正在读取备份状态…" : "备份状态已更新。")}</p>
      <p>上次成功：{success ? dateLabel(success.createdAt) : "尚无成功记录"}</p>
      {success && <><p className="break-all text-zinc-400">{success.path}</p><p className="text-zinc-500">{bytesLabel(success.archiveBytes)} · {success.rows} 条记录 · {success.blobs} 个附件 · 版本 {success.appVersion}</p></>}
      {backup.status?.lastAttempt && <p>上次尝试：{dateLabel(backup.status.lastAttempt)}</p>}
      <p>下次计划：{backup.status?.nextDue ? `${dateLabel(backup.status.nextDue)}（到期后的首次检查）` : "暂无计划"}</p>
    </div>
    {(backup.readError || backup.actionError || backup.status?.error || backup.status?.retentionWarning) && <div role="alert" className="mt-3 space-y-1 text-xs leading-6 text-rose-300">
      {backup.readError && <p>{backup.readError}</p>}
      {backup.actionError && <p>{backup.actionError}</p>}
      {backup.status?.error && <p>最近备份错误：{backup.status.error}</p>}
      {backup.status?.retentionWarning && <p className="text-amber-200">备份已保存，旧备份清理遇到问题：{backup.status.retentionWarning}</p>}
    </div>}
    <details className="mt-5 rounded-2xl border border-violet-300/10 bg-black/20 p-4 text-xs leading-6 text-zinc-400">
      <summary className="cursor-pointer font-serif text-sm font-semibold text-violet-200/90">如何从备份恢复</summary>
      <ol className="mt-3 list-decimal space-y-2 pl-5">
        <li>先关闭 Elaina，并保留现有数据。</li>
        <li>使用备份时相同版本的 Elaina。运行命令前，将终端的 ELAINA_ROOT 设为独立恢复目录，将 ELAINA_DATABASE_URL 设为新建的空数据库连接。附件会写入恢复目录下的 Data/Runtime/Stardust/blobs。终端中已有的环境变量优先于恢复目录的 .env；请核对目标，保留原数据库和数据目录。</li>
        <li>不要先正常启动应用；恢复要求数据库为空，且数据库结构版本与备份一致。</li>
        <li>在 Elaina 程序所在目录打开终端，使用备份文件的绝对路径运行对应命令。请按当前安装替换程序文件名：Windows Startup 发布为 elaina-tauri-debug.exe，其他 Windows 构建可能为 elaina-tauri.exe。恢复不会覆盖已有数据，工具授权不会恢复，之后需要重新授权。</li>
      </ol>
      <label className="mt-4 block space-y-1.5"><span>待恢复的备份文件</span><Input aria-label="待恢复的备份文件" value={archivePath} onChange={(event) => setArchivePath(event.target.value)} placeholder="输入备份文件的绝对路径" /></label>
      {restoreCommand ? <div className="mt-3 space-y-2"><p>Windows PowerShell</p><pre aria-label="PowerShell 离线恢复命令" className="overflow-x-auto whitespace-pre-wrap break-all rounded-lg bg-black/30 p-3 text-zinc-200">{restoreCommand}</pre><p>Linux / macOS 终端</p><pre aria-label="POSIX 离线恢复命令" className="overflow-x-auto whitespace-pre-wrap break-all rounded-lg bg-black/30 p-3 text-zinc-200">{posixCommand}</pre></div> : <p className="mt-2">填写路径后可查看恢复命令；本页面不会执行恢复。</p>}
    </details>
  </section>;
}
