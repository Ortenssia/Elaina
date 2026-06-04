import { useState } from "react";
import {
  commandBus,
  type SecurityAuditEntry,
  type SecurityGrant,
} from "../commandBus";
import type { SettingsRuntimeController, NoticeFn } from "./settingsControllerTypes";

interface UseSecuritySettingsParams {
  setMemoryCounts: SettingsRuntimeController["setMemoryCounts"];
  showSystemNotice: NoticeFn;
}

export function useSecuritySettings({
  setMemoryCounts,
  showSystemNotice,
}: UseSecuritySettingsParams) {
  const [securityAuditLog, setSecurityAuditLog] = useState<SecurityAuditEntry[]>([]);
  const [securityGrants, setSecurityGrants] = useState<SecurityGrant[]>([]);

  const refreshSecurityAuditLog = async () => {
    const auditData = await commandBus.getSecurityAuditLog();
    setSecurityAuditLog(auditData);
    const grantData = await commandBus.getSecurityGrants();
    setSecurityGrants(grantData);
    const memoryData = await commandBus.getMemoryInfo();
    setMemoryCounts(memoryData.counts);
  };

  const grantSecurityCapability = async (source: string, target: string, reason: string) => {
    try {
      await commandBus.grantSecurityCapability(source, target, reason);
      await refreshSecurityAuditLog();
      showSystemNotice(`已授权 ${source} 调用 ${target}`, 3000);
    } catch (err) {
      showSystemNotice(`授权失败: ${err}`, 5000);
    }
  };

  const revokeSecurityCapability = async (source: string, target: string) => {
    try {
      await commandBus.revokeSecurityCapability(source, target);
      await refreshSecurityAuditLog();
      showSystemNotice(`已撤销 ${source} 对 ${target} 的授权`, 3000);
    } catch (err) {
      showSystemNotice(`撤销授权失败: ${err}`, 5000);
    }
  };

  return {
    securityAuditLog,
    securityGrants,
    setSecurityAuditLog,
    setSecurityGrants,
    refreshSecurityAuditLog,
    grantSecurityCapability,
    revokeSecurityCapability,
  };
}
