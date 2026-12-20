import { useCallback, useEffect, useState } from "react";
import { Loader2, Play, Plus, Trash2, Workflow } from "lucide-react";
import { clsx } from "clsx";
import { toast } from "sonner";
import {
  api,
  isTauriRuntime,
  unwrapError,
  type AutomationPipelineView,
  type PlatformAccountView,
  type SkillView,
} from "@/lib/api";
import { WECHAT_THEMES } from "@/lib/wechatThemes";
import { PLATFORM_MAP, type PlatformId } from "@/lib/platforms";
import type { IslandStatus } from "@/components/layout/DynamicIsland";

interface AutomationViewProps {
  skills: SkillView[];
  accounts: PlatformAccountView[];
  onDocumentsChange: () => Promise<void>;
  onIslandChange: (s: IslandStatus) => void;
}

export function AutomationView({
  skills,
  accounts,
  onDocumentsChange,
  onIslandChange,
}: AutomationViewProps) {
  const [pipelines, setPipelines] = useState<AutomationPipelineView[]>([]);
  const [runningId, setRunningId] = useState<string | null>(null);

  const [showModal, setShowModal] = useState(false);
  const [name, setName] = useState("早间科技热点自动合成推草稿箱");
  const [keywordsText, setKeywordsText] = useState("AI, 大模型, 开源");
  const [skillId, setSkillId] = useState(skills[0]?.id ?? "");
  const [themeId, setThemeId] = useState("t1");
  const [targetAccs, setTargetAccs] = useState<string[]>([]);
  const [action, setAction] = useState<"draft" | "publish">("draft");
  const [intervalMins, setIntervalMins] = useState(120);
  const [dailyCap, setDailyCap] = useState(3);

  const loadPipelines = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const list = await api.listAutomationPipelines();
      setPipelines(list);
    } catch {
      /* ignore */
    }
  }, []);

  useEffect(() => {
    loadPipelines();
  }, [loadPipelines]);

  const handleSave = async () => {
    try {
      const keywords = keywordsText
        .split(/[,，;\n]+/)
        .map((s) => s.trim())
        .filter(Boolean);
      const list = await api.upsertAutomationPipeline({
        name,
        enabled: true,
        source_category: "全部",
        keywords,
        rewrite_skill_id: skillId || skills[0]?.id || "sk-wechat-deep-synthesis",
        theme_id: themeId,
        target_account_ids: targetAccs,
        publish_action: action,
        interval_minutes: intervalMins,
        daily_cap: dailyCap,
      });
      setPipelines(list);
      setShowModal(false);
      toast.success("自动化托管流水线已创建");
    } catch (err) {
      toast.error(unwrapError(err));
    }
  };

  const handleRunNow = async (p: AutomationPipelineView) => {
    setRunningId(p.id);
    onIslandChange({
      mode: "rewriting",
      label: `正在执行流水线「${p.name}」…`,
    });
    try {
      const resultMsg = await api.triggerPipelineNow(p.id);
      await loadPipelines();
      await onDocumentsChange();
      onIslandChange({ mode: "done", label: resultMsg });
      toast.success(resultMsg);
    } catch (err) {
      onIslandChange({ mode: "idle", label: "万稿汇工作台就绪" });
      toast.error(unwrapError(err));
    } finally {
      setRunningId(null);
    }
  };

  return (
    <div className="h-full overflow-y-auto px-7 py-6">
      <div className="mx-auto max-w-5xl space-y-6">
        <div className="flex flex-wrap items-end justify-between gap-4">
          <div>
            <h1 className="text-xl font-semibold tracking-tight text-ink">
              无人值守自动化内容托管流水线
            </h1>
            <p className="mt-1 text-xs text-ink-secondary">
              串联「RSS / 实时广播关键词雷达 → 指定自定义 Skill 融合改写 → 万稿汇微信主题排版 → 隔离账号矩阵草稿箱/定时发布」，内置每日频次熔断保护。
            </p>
          </div>

          <button
            type="button"
            onClick={() => setShowModal(true)}
            className="pressable inline-flex items-center gap-1.5 rounded-pill bg-[var(--acc)] px-4 py-2 text-xs font-semibold text-white shadow-sm"
          >
            <Plus className="h-3.5 w-3.5" />
            <span>新建自动化流水线</span>
          </button>
        </div>

        {pipelines.length === 0 ? (
          <div className="studio-card flex flex-col items-center justify-center py-16 text-center">
            <Workflow className="h-10 w-10 text-ink-muted/50" />
            <div className="mt-3 text-sm font-semibold text-ink">
              尚未创建自动化托管任务
            </div>
            <p className="mt-1 max-w-md text-xs text-ink-muted">
              创建后可按设定间隔自动巡检资讯雷达中的匹配热点，调用你的专属文风 Skill 合成新稿并自动推送到公众号草稿箱或多平台矩阵。
            </p>
            <button
              type="button"
              onClick={() => setShowModal(true)}
              className="pressable mt-4 rounded-pill bg-[var(--acc)] px-4 py-2 text-xs font-semibold text-white"
            >
              创建第一条流水线
            </button>
          </div>
        ) : (
          <div className="grid gap-4">
            {pipelines.map((p) => {
              const sk = skills.find((s) => s.id === p.rewrite_skill_id);
              const th = WECHAT_THEMES.find((t) => t.id === p.theme_id);
              const isRunning = runningId === p.id;

              return (
                <div key={p.id} className="studio-card p-5">
                  <div className="flex flex-wrap items-start justify-between gap-4">
                    <div>
                      <div className="flex items-center gap-2">
                        <span className="text-base font-semibold text-ink">{p.name}</span>
                        <span
                          className={clsx(
                            "rounded-pill px-2.5 py-0.5 text-[11px] font-semibold",
                            p.enabled
                              ? "bg-emerald-500/15 text-emerald-600 dark:text-emerald-400"
                              : "bg-[var(--bg-inset)] text-ink-muted",
                          )}
                        >
                          {p.enabled ? "托管已启用" : "已暂停"}
                        </span>
                      </div>

                      <div className="mt-2 flex flex-wrap items-center gap-2 text-xs text-ink-secondary">
                        <span className="rounded-lg bg-[var(--bg-inset)] px-2.5 py-1">
                          盯盘关键词：{p.keywords.length ? p.keywords.join(" / ") : "全量最新资讯"}
                        </span>
                        <span>→</span>
                        <span className="rounded-lg bg-[var(--bg-inset)] px-2.5 py-1">
                          Skill：{sk?.name ?? p.rewrite_skill_id}
                        </span>
                        <span>→</span>
                        <span className="rounded-lg bg-[var(--bg-inset)] px-2.5 py-1">
                          微信排版：{th?.name ?? p.theme_id}
                        </span>
                        <span>→</span>
                        <span className="rounded-lg bg-[var(--bg-inset)] px-2.5 py-1">
                          动作：{p.publish_action === "draft" ? "仅推草稿箱" : "直接发表"}（
                          {p.target_account_ids.length} 个账号）
                        </span>
                      </div>

                      <div className="mt-2 text-[11.5px] text-ink-muted tabular-nums">
                        每 {p.interval_minutes} 分钟巡检 · 今日已运行 {p.runs_today}/{p.daily_cap} 次 · 最近状态：{p.last_status}
                      </div>
                    </div>

                    <div className="flex items-center gap-2">
                      <button
                        type="button"
                        disabled={isRunning}
                        onClick={() => handleRunNow(p)}
                        className="pressable inline-flex items-center gap-1.5 rounded-pill bg-[var(--acc)] px-3.5 py-1.5 text-xs font-semibold text-white shadow-sm disabled:opacity-50"
                      >
                        {isRunning ? (
                          <Loader2 className="h-3.5 w-3.5 animate-spin" />
                        ) : (
                          <Play className="h-3.5 w-3.5" />
                        )}
                        <span>{isRunning ? "流水线执行中…" : "立即试跑一次"}</span>
                      </button>

                      <button
                        type="button"
                        onClick={async () => {
                          await api.deleteAutomationPipeline(p.id);
                          await loadPipelines();
                          toast.success("流水线已移除");
                        }}
                        className="pressable rounded-lg p-1.5 text-ink-muted hover:text-rose-500"
                      >
                        <Trash2 className="h-4 w-4" />
                      </button>
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>

      {showModal && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/35 p-4 backdrop-blur-[3px]"
          onClick={() => setShowModal(false)}
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="liquid-glass w-full max-w-lg rounded-modal p-6 space-y-4"
          >
            <h3 className="text-base font-semibold text-ink">配置无人值守创作与分发流水线</h3>
            <div>
              <label className="mb-1 block text-xs text-ink-secondary">流水线名称</label>
              <input
                value={name}
                onChange={(e) => setName(e.target.value)}
                className="w-full rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-2 text-xs text-ink"
              />
            </div>

            <div>
              <label className="mb-1 block text-xs text-ink-secondary">
                监控关键词（逗号分隔，匹配 FTS5 资讯库；留空则取最新高热资讯）
              </label>
              <input
                value={keywordsText}
                onChange={(e) => setKeywordsText(e.target.value)}
                className="w-full rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-2 text-xs text-ink"
              />
            </div>

            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="mb-1 block text-xs text-ink-secondary">使用改写 Skill</label>
                <select
                  value={skillId}
                  onChange={(e) => setSkillId(e.target.value)}
                  className="w-full rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-2 text-xs text-ink"
                >
                  {skills.map((s) => (
                    <option key={s.id} value={s.id}>
                      {s.name}
                    </option>
                  ))}
                </select>
              </div>
              <div>
                <label className="mb-1 block text-xs text-ink-secondary">套用微信排版主题</label>
                <select
                  value={themeId}
                  onChange={(e) => setThemeId(e.target.value)}
                  className="w-full rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-2 text-xs text-ink"
                >
                  {WECHAT_THEMES.map((t) => (
                    <option key={t.id} value={t.id}>
                      {t.name} ({t.category})
                    </option>
                  ))}
                </select>
              </div>
            </div>

            <div className="grid grid-cols-3 gap-3">
              <div>
                <label className="mb-1 block text-xs text-ink-secondary">投递策略</label>
                <select
                  value={action}
                  onChange={(e) => setAction(e.target.value as "draft" | "publish")}
                  className="w-full rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-2 text-xs text-ink"
                >
                  <option value="draft">推送草稿箱</option>
                  <option value="publish">直接发布</option>
                </select>
              </div>
              <div>
                <label className="mb-1 block text-xs text-ink-secondary">巡检间隔(分钟)</label>
                <input
                  type="number"
                  min={15}
                  value={intervalMins}
                  onChange={(e) => setIntervalMins(Number(e.target.value))}
                  className="w-full rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-2 text-xs text-ink"
                />
              </div>
              <div>
                <label className="mb-1 block text-xs text-ink-secondary">单日上限篇数</label>
                <input
                  type="number"
                  min={1}
                  max={30}
                  value={dailyCap}
                  onChange={(e) => setDailyCap(Number(e.target.value))}
                  className="w-full rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-2 text-xs text-ink"
                />
              </div>
            </div>

            {accounts.length > 0 && (
              <div>
                <label className="mb-1 block text-xs text-ink-secondary">
                  自动投递目标账号（可多选，不选则仅自动生成文稿存入工作台）
                </label>
                <div className="flex flex-wrap gap-1.5">
                  {accounts.map((a) => {
                    const spec = PLATFORM_MAP[a.platform as PlatformId];
                    const on = targetAccs.includes(a.id);
                    return (
                      <button
                        key={a.id}
                        type="button"
                        onClick={() =>
                          setTargetAccs((prev) =>
                            prev.includes(a.id)
                              ? prev.filter((x) => x !== a.id)
                              : [...prev, a.id],
                          )
                        }
                        className={clsx(
                          "rounded-pill border px-2.5 py-1 text-[11px]",
                          on
                            ? "border-[var(--acc)] bg-[var(--acc-soft)] font-semibold text-ink"
                            : "border-[var(--border-hairline)] bg-surface text-ink-secondary",
                        )}
                      >
                        {spec?.shortName ?? a.platform} · {a.display_name}
                      </button>
                    );
                  })}
                </div>
              </div>
            )}

            <div className="flex justify-end gap-2 pt-2">
              <button
                type="button"
                onClick={() => setShowModal(false)}
                className="pressable rounded-pill px-4 py-1.5 text-xs text-ink-secondary"
              >
                取消
              </button>
              <button
                type="button"
                onClick={handleSave}
                className="pressable rounded-pill bg-[var(--acc)] px-5 py-1.5 text-xs font-semibold text-white"
              >
                保存流水线
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
