import { useCallback, useEffect, useMemo, useState } from "react";
import {
  CheckCircle2,
  Clock,
  FolderLock,
  Globe,
  Loader2,
  Plus,
  QrCode,
  RefreshCw,
  Send,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import { clsx } from "clsx";
import { toast } from "sonner";
import {
  api,
  isTauriRuntime,
  unwrapError,
  type DocumentView,
  type PlatformAccountView,
  type PublishJobView,
} from "@/lib/api";
import {
  PLATFORMS,
  PLATFORM_MAP,
  type PlatformId,
  type PlatformRegion,
} from "@/lib/platforms";
import { FlipSegmented } from "@/components/ui/FlipSegmented";
import { compilePlainMarkdown, compileWechatInlineHtml } from "@/lib/wechatInlineCompiler";
import { getWechatTheme } from "@/lib/wechatThemes";
import type { IslandStatus } from "@/components/layout/DynamicIsland";

export interface PendingPublishDraft {
  doc: DocumentView;
  inlineHtml: string;
  plainText: string;
  mediaPaths: string[];
}

interface MatrixPublishViewProps {
  accounts: PlatformAccountView[];
  documents: DocumentView[];
  detectedBrowser: string | null;
  pendingDraft: PendingPublishDraft | null;
  onAccountsChange: () => Promise<void>;
  onIslandChange: (s: IslandStatus) => void;
}

export function MatrixPublishView({
  accounts,
  documents,
  detectedBrowser,
  pendingDraft,
  onAccountsChange,
  onIslandChange,
}: MatrixPublishViewProps) {
  const [regionFilter, setRegionFilter] = useState<"all" | PlatformRegion>("all");
  const [jobs, setJobs] = useState<PublishJobView[]>([]);
  const [browserPathInput, setBrowserPathInput] = useState(detectedBrowser ?? "");
  const [loggingInId, setLoggingInId] = useState<string | null>(null);

  // Batch Publish Composer
  const [selectedDocId, setSelectedDocId] = useState<string>(
    pendingDraft?.doc.id ?? documents[0]?.id ?? "",
  );
  const [selectedAccountIds, setSelectedAccountIds] = useState<string[]>([]);
  const [publishAction, setPublishAction] = useState<"draft" | "publish">("draft");
  const [scheduledAt, setScheduledAt] = useState("");
  const [publishing, setPublishing] = useState(false);

  // Add Account Modal
  const [showAddModal, setShowAddModal] = useState(false);
  const [newPlatform, setNewPlatform] = useState<PlatformId>("wechat_mp");
  const [newName, setNewName] = useState("");
  const [newProxy, setNewProxy] = useState("");
  const [newChannel, setNewChannel] = useState<"cdp" | "wechat_official_api">("cdp");
  const [wxAppId, setWxAppId] = useState("");
  const [wxSecret, setWxSecret] = useState("");
  const [wxDraftOnly, setWxDraftOnly] = useState(true);

  const loadJobs = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const list = await api.listPublishJobs();
      setJobs(list);
    } catch {
      /* ignore */
    }
  }, []);

  useEffect(() => {
    loadJobs();
  }, [loadJobs]);

  useEffect(() => {
    if (pendingDraft) {
      setSelectedDocId(pendingDraft.doc.id);
    }
  }, [pendingDraft]);

  const filteredPlatforms = useMemo(
    () =>
      PLATFORMS.filter((p) => (regionFilter === "all" ? true : p.region === regionFilter)),
    [regionFilter],
  );

  const handleBindAccount = async () => {
    try {
      const spec = PLATFORM_MAP[newPlatform];
      const created = await api.upsertPlatformAccount({
        platform: newPlatform,
        display_name: newName.trim() || `${spec.shortName}主账号`,
        proxy_url: newProxy.trim(),
        publish_channel: newPlatform === "wechat_mp" ? newChannel : "cdp",
        wechat_app_id: wxAppId,
        wechat_app_secret: wxSecret,
        wechat_draft_only: wxDraftOnly,
        daily_limit: 10,
      });
      setShowAddModal(false);
      setNewName("");
      setWxAppId("");
      setWxSecret("");
      await onAccountsChange();
      toast.success(
        `已创建独立隔离账号「${created.display_name}」（专属 Profile 目录已分配）`,
      );
    } catch (err) {
      toast.error(unwrapError(err));
    }
  };

  const handleLaunchQrLogin = async (acc: PlatformAccountView) => {
    setLoggingInId(acc.id);
    onIslandChange({
      mode: "publishing",
      label: `正在独立 Chrome 窗口等待「${acc.display_name}」扫码…`,
    });
    try {
      const updated = await api.launchAccountLogin(acc.id);
      await onAccountsChange();
      if (updated.status === "ready") {
        onIslandChange({
          mode: "done",
          label: `「${updated.display_name}」独立登录态已就绪`,
        });
        toast.success(`扫码校验通过！「${updated.display_name}」Cookie 已持久化于独立隔离目录`);
      } else {
        onIslandChange({ mode: "idle", label: "万稿汇工作台就绪" });
        toast.info("未检测到完整登录 Cookie，如需继续可再次打开扫码窗口");
      }
    } catch (err) {
      onIslandChange({ mode: "idle", label: "万稿汇工作台就绪" });
      toast.error(unwrapError(err));
    } finally {
      setLoggingInId(null);
    }
  };

  const handleDispatchBatch = async () => {
    const doc =
      pendingDraft?.doc.id === selectedDocId
        ? pendingDraft.doc
        : documents.find((d) => d.id === selectedDocId);
    if (!doc) {
      toast.error("请先选择一篇待投递文稿");
      return;
    }
    if (selectedAccountIds.length === 0) {
      toast.error("请至少勾选 1 个已绑定的平台账号");
      return;
    }

    setPublishing(true);
    onIslandChange({
      mode: "publishing",
      label: `正在串行隔离投递至 ${selectedAccountIds.length} 个平台账号…`,
    });

    try {
      const theme = getWechatTheme(doc.theme_id);
      const inlineHtml =
        pendingDraft?.doc.id === doc.id
          ? pendingDraft.inlineHtml
          : compileWechatInlineHtml(
              doc.title,
              doc.subtitle,
              doc.blocks,
              theme,
              doc.theme_overrides,
              false,
            );
      const plainText =
        pendingDraft?.doc.id === doc.id
          ? pendingDraft.plainText
          : compilePlainMarkdown(doc.title, doc.blocks);
      const mediaPaths =
        pendingDraft?.doc.id === doc.id ? pendingDraft.mediaPaths : [];

      const createdJobs = await api.enqueueAndPublish({
        document_id: doc.id,
        account_ids: selectedAccountIds,
        action: publishAction,
        title: doc.title,
        inline_html: inlineHtml,
        plain_text: plainText,
        summary: doc.summary,
        author: doc.author,
        media_paths: mediaPaths,
        scheduled_at: scheduledAt ? new Date(scheduledAt).toISOString() : "",
        execute_immediately: !scheduledAt,
      });
      await loadJobs();
      const failed = createdJobs.filter((j) => j.status === "failed");
      if (failed.length > 0) {
        onIslandChange({ mode: "idle", label: "部分投递任务需检查登录态" });
        toast.warning(
          `已投递 ${createdJobs.length} 个任务，其中 ${failed.length} 个失败（可在下方发布队列查看原因并重试）`,
        );
      } else {
        onIslandChange({
          mode: "done",
          label: scheduledAt ? "已加入定时错峰发布队列" : "多平台隔离投递完成",
        });
        toast.success(
          scheduledAt
            ? `已加入定时队列（共 ${createdJobs.length} 个目标账号）`
            : `成功完成 ${createdJobs.length} 个目标账号投递！`,
        );
      }
    } catch (err) {
      onIslandChange({ mode: "idle", label: "万稿汇工作台就绪" });
      toast.error(unwrapError(err));
    } finally {
      setPublishing(false);
    }
  };

  return (
    <div className="h-full overflow-y-auto px-7 py-6">
      <div className="mx-auto max-w-6xl space-y-6">
        {/* Header & Pure Chrome CDP Engine Banner */}
        <div className="flex flex-wrap items-end justify-between gap-4">
          <div>
            <div className="inline-flex items-center gap-1.5 rounded-pill bg-[var(--acc-soft)] px-3 py-0.5 text-[11.5px] font-semibold text-[var(--acc)]">
              <FolderLock className="h-3.5 w-3.5" />
              <span>纯净系统浏览器 CDP 独立目录隔离引擎 · 国内外 15 大平台全覆盖</span>
            </div>
            <h1 className="mt-1.5 text-xl font-semibold tracking-tight text-ink">
              全平台账号隔离矩阵与多端投递中心
            </h1>
            <p className="mt-0.5 text-xs text-ink-secondary">
              每个账号拥有独立 `--user-data-dir` 会话沙箱与串行身份锁（无需安装第三方指纹浏览器），支持每账号独立代理与公众号草稿箱防误发保护。
            </p>
          </div>

          <div className="flex items-center gap-2">
            <div className="flex items-center gap-1.5 rounded-pill border border-[var(--border-hairline)] bg-surface px-3 py-1.5 text-xs">
              <Globe className="h-3.5 w-3.5 text-emerald-500" />
              <input
                value={browserPathInput}
                onChange={(e) => setBrowserPathInput(e.target.value)}
                onBlur={async () => {
                  if (!browserPathInput.trim()) return;
                  const detected = await api.setCustomBrowserPath(browserPathInput);
                  if (detected) toast.success(`已绑定本机浏览器：${detected}`);
                }}
                placeholder="自动探测本机 Chrome / Edge 路径"
                className="w-56 bg-transparent text-xs text-ink focus:outline-none"
              />
            </div>

            <button
              type="button"
              onClick={() => setShowAddModal(true)}
              className="pressable inline-flex items-center gap-1.5 rounded-pill bg-[var(--acc)] px-4 py-2 text-xs font-semibold text-white shadow-sm"
            >
              <Plus className="h-3.5 w-3.5" />
              <span>绑定新平台账号</span>
            </button>
          </div>
        </div>

        {/* Batch Matrix Dispatch Composer */}
        <div className="studio-card p-5 space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <h2 className="text-sm font-semibold text-ink">一稿多投 / 错峰定时分发台</h2>
            <div className="flex items-center gap-2">
              <FlipSegmented
                size="sm"
                value={publishAction}
                onChange={setPublishAction}
                options={[
                  { value: "draft", label: "安全推送平台草稿箱" },
                  { value: "publish", label: "直接正式发表" },
                ]}
              />
            </div>
          </div>

          <div className="grid gap-3 sm:grid-cols-12">
            <div className="sm:col-span-5">
              <label className="mb-1 block text-xs text-ink-secondary">选择待分发母稿</label>
              <select
                value={selectedDocId}
                onChange={(e) => setSelectedDocId(e.target.value)}
                className="w-full rounded-xl border border-[var(--border-hairline)] bg-[var(--bg-inset)] px-3 py-2 text-xs font-medium text-ink"
              >
                {documents.map((d) => (
                  <option key={d.id} value={d.id}>
                    《{d.title}》
                  </option>
                ))}
              </select>
            </div>

            <div className="sm:col-span-4">
              <label className="mb-1 block text-xs text-ink-secondary">
                定时排期（留空则立即串行投递）
              </label>
              <input
                type="datetime-local"
                value={scheduledAt}
                onChange={(e) => setScheduledAt(e.target.value)}
                className="w-full rounded-xl border border-[var(--border-hairline)] bg-[var(--bg-inset)] px-3 py-1.5 text-xs text-ink"
              />
            </div>

            <div className="flex items-end sm:col-span-3">
              <button
                type="button"
                disabled={publishing || accounts.length === 0}
                onClick={handleDispatchBatch}
                className="pressable flex w-full items-center justify-center gap-1.5 rounded-xl bg-[var(--acc)] py-2 text-xs font-semibold text-white shadow-sm disabled:opacity-50"
              >
                {publishing ? (
                  <Loader2 className="h-3.5 w-3.5 animate-spin" />
                ) : (
                  <Send className="h-3.5 w-3.5" />
                )}
                <span>
                  {scheduledAt
                    ? `排期投递 (${selectedAccountIds.length})`
                    : `立即投递 (${selectedAccountIds.length})`}
                </span>
              </button>
            </div>
          </div>

          {/* Account Selection Checkboxes */}
          {accounts.length === 0 ? (
            <div className="rounded-xl bg-[var(--bg-inset)] px-4 py-3 text-xs text-ink-muted">
              尚未绑定平台账号。点击右上角「绑定新平台账号」或下方任意平台卡片即可添加。
            </div>
          ) : (
            <div className="flex flex-wrap gap-2 pt-1">
              {accounts.map((acc) => {
                const spec = PLATFORM_MAP[acc.platform as PlatformId];
                const checked = selectedAccountIds.includes(acc.id);
                return (
                  <button
                    key={acc.id}
                    type="button"
                    onClick={() =>
                      setSelectedAccountIds((prev) =>
                        prev.includes(acc.id)
                          ? prev.filter((x) => x !== acc.id)
                          : [...prev, acc.id],
                      )
                    }
                    className={clsx(
                      "pressable inline-flex items-center gap-2 rounded-pill border px-3 py-1.5 text-xs font-medium",
                      checked
                        ? "border-[var(--acc)] bg-[var(--acc-soft)] text-ink"
                        : "border-[var(--border-hairline)] bg-surface text-ink-secondary",
                    )}
                  >
                    <span
                      className="h-2 w-2 rounded-full"
                      style={{ backgroundColor: spec?.accent ?? "#10b981" }}
                    />
                    <span>
                      {spec?.shortName ?? acc.platform} · {acc.display_name}
                    </span>
                    {acc.platform === "wechat_mp" && acc.wechat_draft_only && (
                      <span className="rounded bg-emerald-500/15 px-1.5 text-[10px] text-emerald-600 dark:text-emerald-400">
                        仅草稿保护
                      </span>
                    )}
                  </button>
                );
              })}
            </div>
          )}
        </div>

        {/* Bound Accounts List */}
        {accounts.length > 0 && (
          <div className="studio-card p-5 space-y-3">
            <h2 className="text-sm font-semibold text-ink">
              已绑定隔离账号矩阵 ({accounts.length})
            </h2>
            <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
              {accounts.map((acc) => {
                const spec = PLATFORM_MAP[acc.platform as PlatformId];
                const isLoggingIn = loggingInId === acc.id;
                return (
                  <div
                    key={acc.id}
                    className="flex flex-col justify-between rounded-2xl border border-[var(--border-hairline)] bg-[var(--bg-inset)] p-4"
                  >
                    <div>
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex items-center gap-2">
                          <span
                            className="h-2.5 w-2.5 rounded-full"
                            style={{ backgroundColor: spec?.accent ?? "#07c160" }}
                          />
                          <span className="font-semibold text-[13px] text-ink">
                            {acc.display_name}
                          </span>
                        </div>
                        <span
                          className={clsx(
                            "rounded-pill px-2 py-0.5 text-[10.5px] font-semibold",
                            acc.status === "ready"
                              ? "bg-emerald-500/15 text-emerald-600 dark:text-emerald-400"
                              : "bg-amber-500/15 text-amber-600 dark:text-amber-400",
                          )}
                        >
                          {acc.status === "ready" ? "会话已就绪" : "待扫码登录"}
                        </span>
                      </div>

                      <div className="mt-1.5 text-[11.5px] text-ink-secondary">
                        {spec?.name ?? acc.platform} ·{" "}
                        {acc.publish_channel === "wechat_official_api"
                          ? "官方 AppID API"
                          : "Chrome CDP 隔离目录"}
                      </div>
                      <div className="mt-1 truncate font-mono text-[10.5px] text-ink-muted">
                        隔离沙箱: {acc.profile_dir}
                      </div>
                      {acc.proxy_url && (
                        <div className="mt-0.5 truncate text-[10.5px] text-sky-500">
                          独立代理: {acc.proxy_url}
                        </div>
                      )}
                    </div>

                    <div className="mt-3 flex items-center justify-between border-t border-[var(--border-hairline)] pt-2.5">
                      {acc.publish_channel === "cdp" ? (
                        <button
                          type="button"
                          disabled={isLoggingIn}
                          onClick={() => handleLaunchQrLogin(acc)}
                          className="pressable inline-flex items-center gap-1 rounded-lg bg-surface px-2.5 py-1 text-[11.5px] font-medium text-ink border border-[var(--border-hairline)]"
                        >
                          {isLoggingIn ? (
                            <Loader2 className="h-3 w-3 animate-spin" />
                          ) : (
                            <QrCode className="h-3 w-3 text-[var(--acc)]" />
                          )}
                          <span>{isLoggingIn ? "等待扫码…" : "独立窗口扫码"}</span>
                        </button>
                      ) : (
                        <span className="inline-flex items-center gap-1 text-[11px] text-emerald-600">
                          <ShieldCheck className="h-3.5 w-3.5" /> AppSecret 已密封
                        </span>
                      )}

                      <button
                        type="button"
                        onClick={async () => {
                          await api.deletePlatformAccount(acc.id);
                          setSelectedAccountIds((prev) => prev.filter((x) => x !== acc.id));
                          await onAccountsChange();
                          toast.success("已解绑账号并清理其本地隔离 Profile 目录");
                        }}
                        className="pressable rounded-lg p-1 text-ink-muted hover:text-rose-500"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        )}

        {/* 15 Supported Platforms Catalog */}
        <div className="studio-card p-5 space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <h2 className="text-sm font-semibold text-ink">
              全量支持平台适配器目录（15 大国内外渠道）
            </h2>
            <FlipSegmented
              size="sm"
              value={regionFilter}
              onChange={setRegionFilter}
              options={[
                { value: "all", label: "全部 (15)" },
                { value: "cn_article", label: "国内深度图文 (5)" },
                { value: "cn_visual", label: "国内视觉/短视频 (4)" },
                { value: "global", label: "全球海外社媒 (6)" },
              ]}
            />
          </div>

          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
            {filteredPlatforms.map((p) => {
              const boundCount = accounts.filter((a) => a.platform === p.id).length;
              return (
                <div
                  key={p.id}
                  onClick={() => {
                    setNewPlatform(p.id);
                    setShowAddModal(true);
                  }}
                  className="studio-card studio-card-interactive p-4"
                >
                  <div className="flex items-center justify-between">
                    <div className="flex items-center gap-2">
                      <span
                        className="h-3 w-3 rounded-full"
                        style={{ backgroundColor: p.accent }}
                      />
                      <span className="font-semibold text-[13.5px] text-ink">{p.name}</span>
                    </div>
                    <span className="rounded-pill bg-[var(--bg-inset)] px-2 py-0.5 text-[10.5px] text-ink-secondary">
                      {boundCount > 0 ? `已绑 ${boundCount} 号` : "+ 点击绑定"}
                    </span>
                  </div>
                  <p className="mt-1.5 text-xs text-ink-secondary leading-relaxed">
                    {p.summary}
                  </p>
                  <div className="mt-2.5 flex items-center justify-between text-[10.5px] text-ink-muted">
                    <span>{p.regionLabel}</span>
                    <span>
                      {p.supportsDraft ? "支持草稿箱 · " : ""}支持自动投递
                    </span>
                  </div>
                </div>
              );
            })}
          </div>
        </div>

        {/* Publish Queue & History */}
        <div className="studio-card p-5 space-y-3">
          <div className="flex items-center justify-between">
            <h2 className="text-sm font-semibold text-ink">发布与定时投递记录 ({jobs.length})</h2>
            <button
              type="button"
              onClick={loadJobs}
              className="pressable inline-flex items-center gap-1 text-xs text-ink-secondary hover:text-ink"
            >
              <RefreshCw className="h-3 w-3" /> 刷新状态
            </button>
          </div>

          {jobs.length === 0 ? (
            <div className="py-6 text-center text-xs text-ink-muted">暂无投递记录</div>
          ) : (
            <div className="divide-y divide-[var(--border-hairline)] rounded-2xl border border-[var(--border-hairline)] bg-[var(--bg-inset)]">
              {jobs.map((j) => {
                const spec = PLATFORM_MAP[j.platform as PlatformId];
                return (
                  <div
                    key={j.id}
                    className="flex flex-wrap items-center justify-between gap-3 px-4 py-3 text-xs"
                  >
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2">
                        <span
                          className="h-2 w-2 rounded-full"
                          style={{ backgroundColor: spec?.accent ?? "#07c160" }}
                        />
                        <span className="font-semibold text-ink">
                          [{spec?.shortName ?? j.platform} · {j.account_name}]
                        </span>
                        <span className="truncate text-ink">{j.title}</span>
                      </div>
                      {j.error_message && (
                        <div className="mt-1 text-[11px] text-rose-500">{j.error_message}</div>
                      )}
                    </div>

                    <div className="flex items-center gap-2">
                      {j.scheduled_at && j.status === "queued" && (
                        <span className="inline-flex items-center gap-1 text-[11px] text-sky-500">
                          <Clock className="h-3 w-3" />
                          {j.scheduled_at.slice(5, 16).replace("T", " ")}
                        </span>
                      )}
                      <span
                        className={clsx(
                          "rounded-pill px-2.5 py-0.5 text-[11px] font-semibold",
                          j.status === "published" || j.status === "draft_saved"
                            ? "bg-emerald-500/15 text-emerald-600 dark:text-emerald-400"
                            : j.status === "failed"
                              ? "bg-rose-500/15 text-rose-500"
                              : "bg-sky-500/15 text-sky-500",
                        )}
                      >
                        {j.status === "draft_saved"
                          ? "已安全存入草稿箱"
                          : j.status === "published"
                            ? "已正式发表"
                            : j.status === "failed"
                              ? "投递失败"
                              : j.status === "running"
                                ? "执行中"
                                : "排队待发"}
                      </span>

                      {j.status === "failed" && (
                        <button
                          type="button"
                          onClick={async () => {
                            try {
                              await api.retryPublishJob(j.id);
                              await loadJobs();
                              toast.success("已重新执行投递");
                            } catch (err) {
                              toast.error(unwrapError(err));
                            }
                          }}
                          className="pressable rounded-lg bg-surface px-2.5 py-1 text-[11px] font-medium text-ink border border-[var(--border-hairline)]"
                        >
                          重试
                        </button>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </div>

      {/* Bind New Account Modal */}
      {showAddModal && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/35 p-4 backdrop-blur-[3px]"
          onClick={() => setShowAddModal(false)}
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="liquid-glass w-full max-w-lg rounded-modal p-6 space-y-4"
          >
            <h3 className="text-base font-semibold text-ink">绑定新平台隔离账号</h3>
            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="mb-1 block text-xs text-ink-secondary">目标平台（15选1）</label>
                <select
                  value={newPlatform}
                  onChange={(e) => setNewPlatform(e.target.value as PlatformId)}
                  className="w-full rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-2 text-xs text-ink"
                >
                  {PLATFORMS.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name} ({p.regionLabel})
                    </option>
                  ))}
                </select>
              </div>

              <div>
                <label className="mb-1 block text-xs text-ink-secondary">账号备注名</label>
                <input
                  value={newName}
                  onChange={(e) => setNewName(e.target.value)}
                  placeholder="例如 科技主号 / 出海矩阵01"
                  className="w-full rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-2 text-xs text-ink"
                />
              </div>
            </div>

            {newPlatform === "wechat_mp" && (
              <div className="space-y-3 rounded-2xl bg-[var(--bg-inset)] p-3.5">
                <div className="flex items-center justify-between">
                  <span className="text-xs font-semibold text-ink">微信公众号接入通道</span>
                  <select
                    value={newChannel}
                    onChange={(e) =>
                      setNewChannel(e.target.value as "cdp" | "wechat_official_api")
                    }
                    className="rounded-lg border border-[var(--border-hairline)] bg-surface px-2.5 py-1 text-xs text-ink"
                  >
                    <option value="cdp">Chrome CDP 独立目录扫码</option>
                    <option value="wechat_official_api">微信官方 AppID / AppSecret 接口</option>
                  </select>
                </div>

                {newChannel === "wechat_official_api" && (
                  <div className="grid grid-cols-2 gap-2.5">
                    <input
                      value={wxAppId}
                      onChange={(e) => setWxAppId(e.target.value)}
                      placeholder="公众号 AppID (wx...)"
                      className="rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-1.5 text-xs text-ink"
                    />
                    <input
                      type="password"
                      value={wxSecret}
                      onChange={(e) => setWxSecret(e.target.value)}
                      placeholder="AppSecret（加密存入钥匙串）"
                      className="rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-1.5 text-xs text-ink"
                    />
                  </div>
                )}

                <label className="flex items-center gap-2 text-xs text-ink">
                  <input
                    type="checkbox"
                    checked={wxDraftOnly}
                    onChange={(e) => setWxDraftOnly(e.target.checked)}
                    className="rounded"
                  />
                  <span>
                    开启<strong>「仅安全推送公众号草稿箱」</strong>保护（防止自动群发误操作，强烈推荐）
                  </span>
                </label>
              </div>
            )}

            <div>
              <label className="mb-1 block text-xs text-ink-secondary">
                单账号独立代理服务器（可选，适合多号 IP 隔离或海外 X / IG / TikTok / YouTube）
              </label>
              <input
                value={newProxy}
                onChange={(e) => setNewProxy(e.target.value)}
                placeholder="例如 http://127.0.0.1:7890 或 socks5://127.0.0.1:1080"
                className="w-full rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-2 text-xs text-ink"
              />
            </div>

            <div className="flex items-center justify-between pt-2">
              <span className="inline-flex items-center gap-1 text-[11px] text-emerald-600 dark:text-emerald-400">
                <CheckCircle2 className="h-3.5 w-3.5" /> 自动分配独立浏览器沙箱目录
              </span>
              <div className="flex gap-2">
                <button
                  type="button"
                  onClick={() => setShowAddModal(false)}
                  className="pressable rounded-pill px-4 py-1.5 text-xs text-ink-secondary"
                >
                  取消
                </button>
                <button
                  type="button"
                  onClick={handleBindAccount}
                  className="pressable rounded-pill bg-[var(--acc)] px-5 py-1.5 text-xs font-semibold text-white"
                >
                  创建隔离账号
                </button>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
