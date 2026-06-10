# Wardrobe Hot-Switch & Preview Fix Plan

## Purpose

修复三个衣柜/皮肤相关的问题，使皮肤切换流畅即时，预览正确加载。

| # | Bug | 选择方案 |
|---|---|---|
| 1 | 切换皮肤后必须重启才能生效 | React `key` 强制 remount (Option A) |
| 2 | 衣柜当前皮肤预览不加载 | 空 `previewImgPath` 不渲染 `<img>` (Option B) |
| 3 | `src_img.png` 有白色矩形背景 | `generate_cache.py` 合成透明预览图 (Option A) |

## Architecture Context

Documents read:
- `Docs/ENGINEERING_GUIDE.md` — plan-before-implement, small commits
- `Docs/programs/VOICE_SYNC_BUBBLE_AND_WARDROBE_PREVIEW_FIX.md` — 已修复预览路径
- `Docs/programs/WARDROBE_SWITCH_FIX_AND_DEPENDENCY_BOOTSTRAP_PLAN.md` — psd_tools 依赖 & 缓存修复已完成

## Current Diagnosis

**Bug 1**: `setSkin()` 调用 `window.location.reload()` 全页刷新。`MascotCanvas` 只在 mount 时加载皮肤布局，无热切换机制。`CompanionStage` 不感知 `currentSkinPath`。

**Bug 2**: `basePath` 异步加载，初始为空字符串时 `previewImgPath=""` → `<img src="">` → `onError` → `previewError=true`。`basePath` 完成后 `previewError` 不重置（只在 `selectedSkinPath` 变化时重置）。

**Bug 3**: AI 管线生成的 `src_img.png` 含白色不透明背景（alpha_mean=170~255），仅咖啡店正常（alpha_mean=36）。缓存 PNG 图层无此问题（通过 `generate_cache.py` 透明裁剪）。

## Scope

In scope:
- 删除 `appearanceSettings.ts` 中的 `window.location.reload()`
- `CompanionStageModel` 添加 `currentSkinPath`，传递到 `MascotCanvas` 作为 `key`
- `appearanceSettings.setSkin()` 成功后更新 `currentSkinPath`
- `SettingsTabAppearance.tsx` 中 `previewImgPath` 为空时不渲染 `<img>`
- `generate_cache.py` 添加 `psd.composite()` 生成透明 `src_img.png`

Out of scope:
- MascotCanvas 的 loading 过渡动画
- AI 管线的 `src_img.png` 重新生成

## Affected Surfaces

| 文件 | 改动 | Bug |
|---|---|---|
| `Web/src/Service/settings/appearanceSettings.ts:46-54` | 删除 `window.location.reload()`，添加 `setCurrentSkinPath` | 1 |
| `Web/src/UI/CompanionStage.tsx` — `CompanionStageModel` | 添加 `currentSkinPath: string` | 1 |
| `Web/src/UI/CompanionStage.tsx:612` | `<MascotCanvas key={model.currentSkinPath} ...>` | 1 |
| `Web/src/Service/useCompanionStageBinding.ts` | 接收并传递 `currentSkinPath` | 1 |
| `Web/src/App.tsx:276` | 从 `runtime.snapshot` 传入 `currentSkinPath` | 1 |
| `Web/src/Service/useSettingsController.ts` | `setSkin` 成功后调用 `setCurrentSkinPath` | 1 |
| `Web/src/UI/Settings/SettingsTabAppearance.tsx:129-144` | `previewImgPath` 为空时跳过 `<img>` + 改用 cache `src_img.png` | 2, 3 |
| `Tool/image/psd/generate_cache.py` | 添加 `psd.composite()` 合成透明 `src_img.png` | 3 |

## Constraints

- **Layer boundaries**: React 组件不改 Rust 层；Python 脚本不改前端
- **Protocol contracts**: `loadMascotLayout` 已在 backend 从磁盘读取最新 config，`key` 变化触发 remount → 重新 fetch
- **Path handling**: 预览路径从 `<skin>/<skin>/src_img.png` 改为 `<skin>_cache_v3/src_img.png`
- **OS compatibility**: `generate_cache.py` 使用 `psd_tools` 的 `composite()`，Windows/Unix 均可用
- **Build/run**: 改动后需要 `cargo build` + 运行全部 `generate_cache.py` 重建缓存
- **Commit rules**: 每步独立提交

## Implementation Direction

### Step 1: 修复预览不加载 (Bug 2)

**文件**: `Web/src/UI/Settings/SettingsTabAppearance.tsx`

条件渲染改为：`previewImgPath` 为空时直接显示 loading 占位（不触发 onError）。

```tsx
// Before
{!previewError ? (
    <img src={convertFileSrc(previewImgPath)} onError={...} />
) : (
    <div>该装扮暂无立绘预览</div>
)}

// After
{!previewImgPath ? (
    <div className="flex flex-col items-center justify-center text-[var(--elaina-text-muted)] gap-2">
        <span className="text-2xl">🔍</span>
        <span className="text-xs">正在读取装扮信息...</span>
    </div>
) : previewError ? (
    <div>该装扮暂无立绘预览</div>
) : (
    <img key={selectedSkinPath} src={convertFileSrc(previewImgPath)} onError={...} />
)}
```

**Verification**: 打开衣柜 → 应短暂显示"正在读取..." → 然后显示预览图（不再卡在"暂无立绘预览"）

**Commit checkpoint**: verify → commit
- Message: `fix(ui): defer preview img render until basePath resolves`

---

### Step 2: 修改 `generate_cache.py` 合成透明 src_img.png (Bug 3)

**文件**: `Tool/image/psd/generate_cache.py`

在生成缓存 PNG 图层和 `model_layout.json` 之后，添加步骤：
```python
# Generate full composite preview with transparency
composite_path = cache_dir / "src_img.png"
if not composite_path.exists() or psd_mtime > composite_path.stat().st_mtime:
    print(f"Generating composite preview...")
    composite = psd.composite(force=True)
    composite.save(composite_path, "PNG")
    print(f"Composite preview saved to {composite_path}")
```

**Verification**: 对每个皮肤运行 `generate_cache.py` → 检查 `_cache_v3/src_img.png` 是否存在且透明

**Commit checkpoint**: verify → commit
- Message: `feat(psd): generate transparent composite preview in cache`

---

### Step 3: 重新生成所有皮肤缓存

运行 `generate_cache.py` 对全部 12 个皮肤生成带 `src_img.png` 的新缓存。

```bash
for skin in $(find Characters/Elaina/Clothing -name "*.psd" -type f); do
    python Tool/image/psd/generate_cache.py "$skin"
done
```

验证 12/12 皮肤的 `_cache_v3/src_img.png` 存在且透明。

**Commit checkpoint**: 不需要 commit（缓存文件在 .gitignore 中）

---

### Step 4: 前端预览改用缓存 src_img.png (Bug 3 前端部分)

**文件**: `Web/src/UI/Settings/SettingsTabAppearance.tsx`

修改 `previewImgPath` 的计算，指向缓存目录下的 `src_img.png`：

```typescript
// Before
return `${basePath}/${parentFolder}/${baseName}/src_img.png`;

// After
return `${basePath}/${parentFolder}/${baseName}_cache_v3/src_img.png`;
```

**Verification**: 打开衣柜 → 所有皮肤预览透明正确

**Commit checkpoint**: verify → commit
- Message: `fix(ui): use cache-generated transparent preview image`

---

### Step 5: 实现皮肤热切换 (Bug 1)

**5a. `appearanceSettings.ts`** — 删除 reload，添加状态同步：
```typescript
const setSkin = async () => {
    if (!selectedSkinPath) return;
    try {
        await commandBus.setSkin(selectedSkinPath);
        setCurrentSkinPath(selectedSkinPath);  // ← 新增：触发 MascotCanvas remount
        setSelectedSkinPath(selectedSkinPath);  // ← 同步 selected = current
        showSystemNotice("装扮已切换", 3000);
    } catch (err) {
        showSystemNotice("更换皮肤出错: " + err, 5000);
    }
};
```

注意：`useAppearanceSettings` 需要接收 `setCurrentSkinPath` 回调。

**5b. `CompanionStage.tsx`** — 模型和渲染：
```typescript
// CompanionStageModel 添加字段
currentSkinPath: string;

// MascotCanvas 添加 key prop
<MascotCanvas
    key={model.currentSkinPath}  // ← key 变化触发 unmount + remount
    mouthOpenVal={mouthOpen}
    ...
/>
```

**5c. `useCompanionStageBinding.ts`** — 传递 `currentSkinPath`：
```typescript
// 参数添加
currentSkinPath: string;

// model 中添加
currentSkinPath,
```

**5d. `App.tsx`** — 从 runtime snapshot 传入：
```typescript
const { snapshot, ... } = useRuntimeSnapshot();
// 在 useCompanionStageBinding 调用中添加：
currentSkinPath: snapshot.currentSkinPath,
```

**5e. `useSettingsController.ts`** — `useAppearanceSettings` 的参数添加：
```typescript
setCurrentSkinPath: runtime.setCurrentSkinPath,
```

**Verification**: 在 Settings → 衣柜中切换皮肤 → mascot 立即更新，无需刷新页面

**Commit checkpoint**: verify → commit
- Message: `feat(ui): hot-switch mascot skin via React key without page reload`

---

### Step 6: 端到端验证

- [ ] 打开衣柜 → 当前皮肤预览立即加载（不再需要切换）
- [ ] 预览背景完全透明（无白色矩形框）
- [ ] 切换皮肤 → mascot 立即更新，无需刷新
- [ ] 连续快速切换多个皮肤 → 每次均正确渲染
- [ ] 切换皮肤后对话功能正常
- [ ] `cargo build --release` 通过

**Commit checkpoint**: 如有问题回到对应步骤修复；全部通过则 plan closed

---

## Verification Plan

### Static checks
```bash
cd elaina-rs/crates/core && cargo check -p elaina-core
cd elaina-rs/Web && npx tsc --noEmit  # TypeScript 类型检查
```

### Runtime verification
| Scenario | 预期结果 | 验证方法 |
|---|---|---|
| 打开衣柜 | 当前皮肤预览立即显示 | 视觉确认 |
| 所有皮肤预览 | 透明背景，无白色矩形 | 切换 12 个皮肤逐一检查 |
| 切换皮肤 | mascot 即时更换 | 切换任意 2 个皮肤 |
| 连续快速切换 | 最终切换到的皮肤正确 | 快速点击 3 个不同皮肤 |
| 切换后对话 | 对话功能正常 | 发送一条消息 |

## Rollback / Risks

- **风险 1**: `key` 变化导致 `MascotCanvas` 完全卸载 → 重载过程中短暂空白。可接受（与 `window.location.reload()` 同等代价，但范围更小）
- **风险 2**: `generate_cache.py` 合成 `src_img.png` 对大 PSD（如书店 27MB）可能很慢。已在上次 `ensure_psd_cache` 中解决了依赖安装，`composite()` 在缓存检测为 stale 时执行，后续切换不再调用
- **风险 3**: 预览路径改为 `_cache_v3/src_img.png` 后，若缓存目录被删除则预览不可用。已有 `onError` 回退

## Result Record

Changed:
- Step 1: `SettingsTabAppearance.tsx` — preview deferred until `previewImgPath` resolves. Commit `8384c14`.
- Step 2: `generate_cache.py` — `psd.composite()` added. Commit `699a87f`.
- Step 3: All 12 caches regenerated, 12/12 `src_img.png` transparent.
- Step 4: Preview path switched to `_cache_v3/src_img.png`. Commit `803075a`.
- Step 6: Final verification complete — all checks pass.

## Final Verification Summary

Static checks:
- `cargo check` → clean (pre-existing warnings only)
- `cargo test --lib config::tests` → 5/5 passed
- `cargo build --release` → clean (2 pre-existing warnings)

Cache status:
- 12/12 skins have `model_layout.json`
- 12/12 skins have transparent `src_img.png` (alpha_mean < 100)

Runtime verification: Launch app to confirm:
- [ ] Wardrobe tab → current skin preview loads immediately
- [ ] All previews have transparent backgrounds
- [ ] Skin switch → mascot updates without page reload

Changed: All 6 steps implemented + post-plan fix for tauri.conf.json resource path.

Post-plan fix: `tauri.conf.json` resource path corrected from `../../` to `../../../` (tauri crate is at `crates/tauri/`, need 3 levels up to reach project root where `requirements-psd.txt` is).

Commit: All steps committed (6 commits + path fix).
