import { useEffect, useState } from "react";
import {
  CheckCircle2,
  ExternalLink,
  KeyRound,
  Lock,
  Plus,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import { toast } from "sonner";
import {
  api,
  unwrapError,
  type CatGrantStartOut,
  type ModelDescriptor,
  type ModelRouteView,
  type ProviderView,
} from "@/lib/api";
import type { IslandStatus } from "@/components/layout/DynamicIsland";

interface ModelsAuthViewProps {
  initialCatUrl: string;
  providers: ProviderView[];
  routes: ModelRouteView[];
  onRefreshState: () => Promise<void>;
  onIslandChange: (s: IslandStatus) => void;
}

const TASK_ROLES = [
  {
    role: "rewrite",
    title: "深度改写与全平台裂变",
    desc: "负责多源资讯合成、局部红绿 Diff 润色、文风反推与 15 平台文案裂变",
  },
  {
    role: "summarize",
    title: "资讯摘要与快速提炼",
    desc: "负责高频快讯提要与标题生成，可配置高性价比极速模型",
  },
  {
    role: "image",
    title: "公众号封面与正文配图生成",
    desc: "负责调用 Cat API Seedream / 智谱 / OpenAI 生图模型渲染插画底图",
  },
  {
    role: "compliance",
    title: "发布前审校与事实核对",
    desc: "负责深度语义合规校验与风险提示",
  },
];

export function ModelsAuthView({
  initialCatUrl,
  providers,
  routes,
  onRefreshState,
  onIslandChange,
}: ModelsAuthViewProps) {
  const [catUrl, setCatUrl] = useState(initialCatUrl || "http://127.0.0.1:9000");
  const [deviceLabel, setDeviceLabel] = useState("Anning-Mac");
  const [grantSession, setGrantSession] = useState<CatGrantStartOut | null>(null);
  const [countdown, setCountdown] = useState(0);
  const [startingGrant, setStartingGrant] = useState(false);

  // BYOK Form
  const [showByokModal, setShowByokModal] = useState(false);
  const [byokKind, setByokKind] = useState("openai_compat");
  const [byokLabel, setByokLabel] = useState("DeepSeek 官方直连");
  const [byokUrl, setByokUrl] = useState("https://api.deepseek.com/v1");
  const [byokKey, setByokKey] = useState("");
  const [byokModelText, setByokModelText] = useState("deepseek-chat, deepseek-reasoner");
  const [savingByok, setSavingByok] = useState(false);

  useEffect(() => {
    if (initialCatUrl) setCatUrl(initialCatUrl);
  }, [initialCatUrl]);

  // Poll Cat API zero-trust grant while active
  useEffect(() => {
    if (!grantSession) return;
    setCountdown(grantSession.expires_in);
    onIslandChange({
      mode: "pairing",
      label: "等待浏览器核对 6 位配对码",
      progress: grantSession.pairing_code,
    });

    const timer = window.setInterval(() => {
      setCountdown((c) => (c > 0 ? c - 1 : 0));
    }, 1000);

    const poller = window.setInterval(async () => {
      try {
        const res = await api.pollCatGrant(grantSession.session_id);
        if (res.status === "connected") {
          window.clearInterval(poller);
          window.clearInterval(timer);
          setGrantSession(null);
          onIslandChange({
            mode: "done",
            label: "Cat API 受限子密钥已安全入库",
            detail: res.balance ? `余额 ¥${res.balance}` : undefined,
          });
          toast.success("Cat API 零信任授权成功！受限子密钥已加密存入系统钥匙串");
          await onRefreshState();
        } else if (res.status === "expired") {
          window.clearInterval(poller);
          window.clearInterval(timer);
          setGrantSession(null);
          onIslandChange({ mode: "idle", label: "万稿汇工作台就绪" });
          toast.error("配对会话已超时或失效，请重新发起");
        }
      } catch (err) {
        window.clearInterval(poller);
        window.clearInterval(timer);
        setGrantSession(null);
        onIslandChange({ mode: "idle", label: "万稿汇工作台就绪" });
        toast.error(unwrapError(err));
      }
    }, 2400);

    return () => {
      window.clearInterval(timer);
      window.clearInterval(poller);
    };
  }, [grantSession, onIslandChange, onRefreshState]);

  const handleStartCatGrant = async () => {
    setStartingGrant(true);
    try {
      const started = await api.startCatGrant(catUrl, deviceLabel);
      setGrantSession(started);
      toast.info("已在浏览器打开 Cat API 授权页，请输入下方显示的 6 位本机配对码");
    } catch (err) {
      toast.error(unwrapError(err));
    } finally {
      setStartingGrant(false);
    }
  };

  const handleSaveByok = async () => {
    setSavingByok(true);
    try {
      const models: ModelDescriptor[] = byokModelText
        .split(/[,;\n]+/)
        .map((s) => s.trim())
        .filter(Boolean)
        .map((id) => ({
          id,
          name: id,
          kind:
            id.toLowerCase().includes("image") ||
            id.toLowerCase().includes("seedream") ||
            id.toLowerCase().includes("cogview") ||
            id.toLowerCase().includes("flux")
              ? "image"
              : "text",
        }));
      if (models.length === 0) {
        toast.error("请至少填写一个模型 ID");
        setSavingByok(false);
        return;
      }
      await api.saveByokProvider({
        provider_kind: byokKind,
        label: byokLabel,
        base_url: byokUrl,
        api_key: byokKey,
        models,
        set_default: providers.length === 0,
      });
      setByokKey("");
      setShowByokModal(false);
      toast.success("供应商密钥已通过 AES-256-GCM 密封入库（前端零明文保留）");
      await onRefreshState();
    } catch (err) {
      toast.error(unwrapError(err));
    } finally {
      setSavingByok(false);
    }
  };

  const catProvider = providers.find((p) => p.provider_kind === "cat_api");
  const catMeta = (catProvider?.meta ?? {}) as Record<string, unknown>;
  const catAccount = (catMeta.account ?? {}) as Record<string, unknown>;

  return (
    <div className="h-full overflow-y-auto px-7 py-6">
      <div className="mx-auto max-w-5xl space-y-6">
        {/* Header */}
        <div className="flex flex-wrap items-end justify-between gap-4">
          <div>
            <h1 className="text-xl font-semibold tracking-tight text-ink">
              Cat API 零信任安全授权 & BYOK 模型网关
            </h1>
            <p className="mt-1 text-xs text-ink-secondary">
              所有密钥由 Tauri Rust 后端结合系统钥匙串（macOS Keychain + AES-256-GCM）独占保管，WebView 前端永不接触明文 API Key。
            </p>
          </div>
          <button
            type="button"
            onClick={() => setShowByokModal(true)}
            className="pressable inline-flex items-center gap-1.5 rounded-pill bg-ink px-4 py-2 text-xs font-semibold text-canvas shadow-sm"
          >
            <Plus className="h-3.5 w-3.5" />
            <span>添加 BYOK 自定义模型</span>
          </button>
        </div>

        {/* Cat API Zero-Trust One-Click Card */}
        <div className="studio-card relative overflow-hidden p-6">
          <div className="flex flex-wrap items-start justify-between gap-4">
            <div className="space-y-1.5">
              <div className="inline-flex items-center gap-1.5 rounded-pill bg-emerald-500/12 px-3 py-1 text-[11.5px] font-semibold text-emerald-600 dark:text-emerald-400">
                <ShieldCheck className="h-3.5 w-3.5" />
                <span>五重零信任防护 · 保护猫影与万稿汇账户资产安全</span>
              </div>
              <h2 className="text-base font-semibold text-ink">Cat API 官方平台一键安全配对</h2>
              <p className="max-w-2xl text-xs text-ink-secondary">
                采用 <strong>本机 6 位配对码人工双向核验 + PKCE (S256) 单次即焚传输</strong>。签发的专属子密钥强制隔离为「仅文本与封面生图模型（物理禁调高价视频接口）」，支持消费封顶熔断且绝不读取猫影已有密钥。
              </p>
            </div>

            {catProvider && (
              <div className="rounded-2xl bg-[var(--bg-inset)] px-4 py-3 text-right">
                <div className="text-[11px] text-ink-muted">已连接受限子密钥</div>
                <div className="tabular-nums mt-0.5 font-mono text-xs font-semibold text-ink">
                  {catProvider.key_preview}
                </div>
                <div className="mt-1 flex items-center justify-end gap-2 text-[11.5px] text-emerald-600 dark:text-emerald-400">
                  {catAccount.balance !== undefined && (
                    <span className="tabular-nums font-semibold">
                      账户余额: ¥{String(catAccount.balance)}
                    </span>
                  )}
                  {catMeta.budget_limit ? (
                    <span className="tabular-nums text-ink-muted">
                      · 子钥封顶 ¥{String(catMeta.budget_limit)}
                    </span>
                  ) : null}
                </div>
              </div>
            )}
          </div>

          <div className="mt-5 grid gap-3 sm:grid-cols-12">
            <div className="sm:col-span-6">
              <label className="mb-1 block text-[11.5px] font-medium text-ink-secondary">
                Cat API 服务地址（远程强制 HTTPS，本机调试支持 127.0.0.1）
              </label>
              <input
                value={catUrl}
                onChange={(e) => setCatUrl(e.target.value)}
                placeholder="https://api.your-cat-domain.com 或 http://127.0.0.1:9000"
                className="w-full rounded-xl border border-[var(--border-hairline)] bg-[var(--bg-inset)] px-3.5 py-2 text-xs text-ink focus:border-[var(--acc)] focus:outline-none"
              />
            </div>
            <div className="sm:col-span-3">
              <label className="mb-1 block text-[11.5px] font-medium text-ink-secondary">
                本机设备标识
              </label>
              <input
                value={deviceLabel}
                onChange={(e) => setDeviceLabel(e.target.value)}
                placeholder="例如 MacBook-Pro"
                className="w-full rounded-xl border border-[var(--border-hairline)] bg-[var(--bg-inset)] px-3.5 py-2 text-xs text-ink focus:border-[var(--acc)] focus:outline-none"
              />
            </div>
            <div className="flex items-end sm:col-span-3">
              <button
                type="button"
                disabled={startingGrant}
                onClick={handleStartCatGrant}
                className="pressable flex w-full items-center justify-center gap-1.5 rounded-xl bg-[var(--acc)] px-4 py-2 text-xs font-semibold text-white shadow-sm disabled:opacity-50"
              >
                <Lock className="h-3.5 w-3.5" />
                <span>{catProvider ? "重新配对轮换子密钥" : "发起零信任一键授权"}</span>
              </button>
            </div>
          </div>

          {/* Active 6-Digit Pairing Code Banner */}
          {grantSession && (
            <div className="mt-5 rounded-2xl border border-amber-500/30 bg-amber-500/10 p-5">
              <div className="flex flex-wrap items-center justify-between gap-4">
                <div className="space-y-1">
                  <div className="flex items-center gap-2 text-xs font-semibold text-amber-700 dark:text-amber-300">
                    <ShieldAlert className="h-4 w-4" />
                    <span>请在刚刚打开的官方浏览器授权页中输入以下 6 位本机配对码</span>
                  </div>
                  <p className="text-[11.5px] text-ink-secondary">
                    授权链接绝不自动附带此配对码。剩余有效期{" "}
                    <span className="tabular-nums font-semibold text-ink">{countdown}s</span>
                  </p>
                </div>

                <div className="flex items-center gap-3">
                  <div className="tabular-nums rounded-xl border border-amber-500/40 bg-surface px-5 py-2.5 font-mono text-2xl font-bold tracking-[0.22em] text-ink shadow-sm">
                    {grantSession.pairing_code}
                  </div>
                  <button
                    type="button"
                    onClick={() => api.openExternalUrl(grantSession.authorize_url)}
                    className="pressable inline-flex items-center gap-1 rounded-xl bg-surface px-3 py-2 text-xs font-medium text-ink border border-[var(--border-hairline)]"
                  >
                    <span>再次打开授权页</span>
                    <ExternalLink className="h-3.5 w-3.5" />
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setGrantSession(null);
                      onIslandChange({ mode: "idle", label: "万稿汇工作台就绪" });
                    }}
                    className="pressable rounded-xl px-2.5 py-2 text-xs text-ink-muted hover:text-ink"
                  >
                    取消
                  </button>
                </div>
              </div>
            </div>
          )}
        </div>

        {/* Task-Based Model Routing Matrix */}
        <div className="studio-card p-6">
          <h2 className="text-sm font-semibold text-ink">分任务模型智能路由</h2>
          <p className="mt-0.5 text-xs text-ink-muted">
            可让不同工作流环节分别调用 Cat API 或不同 BYOK 供应商（如本地 Ollama 跑摘要、旗舰模型跑深度改写、Cat API 跑封面生图）。
          </p>

          <div className="mt-4 divide-y divide-[var(--border-hairline)] rounded-2xl border border-[var(--border-hairline)] bg-[var(--bg-inset)]">
            {TASK_ROLES.map((item) => {
              const current = routes.find((r) => r.task_role === item.role);
              const selectedProvider =
                providers.find((p) => p.id === current?.provider_id) ?? providers[0];
              const availableModels = (selectedProvider?.models ?? []).filter((m) =>
                item.role === "image" ? m.kind === "image" || selectedProvider?.models.length === 1 : m.kind !== "image",
              );

              return (
                <div
                  key={item.role}
                  className="flex flex-wrap items-center justify-between gap-4 px-4 py-3.5"
                >
                  <div className="min-w-[220px] flex-1">
                    <div className="text-[13px] font-medium text-ink">{item.title}</div>
                    <div className="text-[11.5px] text-ink-muted">{item.desc}</div>
                  </div>

                  {providers.length === 0 ? (
                    <span className="text-xs text-ink-muted">请先在上方授权或添加模型供应商</span>
                  ) : (
                    <div className="flex flex-wrap items-center gap-2">
                      <select
                        value={current?.provider_id ?? selectedProvider?.id ?? ""}
                        onChange={async (e) => {
                          const pid = e.target.value;
                          const prov = providers.find((p) => p.id === pid);
                          const firstModel = prov?.models[0]?.id ?? "";
                          if (!firstModel) return;
                          try {
                            await api.upsertModelRoute(item.role, pid, firstModel, 0.7, 4096);
                            await onRefreshState();
                            toast.success(`已更新「${item.title}」供应商`);
                          } catch (err) {
                            toast.error(unwrapError(err));
                          }
                        }}
                        className="rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-1.5 text-xs text-ink"
                      >
                        {providers.map((p) => (
                          <option key={p.id} value={p.id}>
                            {p.label}
                          </option>
                        ))}
                      </select>

                      <select
                        value={current?.model_id ?? availableModels[0]?.id ?? ""}
                        onChange={async (e) => {
                          const mid = e.target.value;
                          const pid = current?.provider_id ?? selectedProvider?.id ?? "";
                          if (!pid || !mid) return;
                          try {
                            await api.upsertModelRoute(item.role, pid, mid, 0.7, 4096);
                            await onRefreshState();
                            toast.success(`已路由至模型 ${mid}`);
                          } catch (err) {
                            toast.error(unwrapError(err));
                          }
                        }}
                        className="min-w-[180px] rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-1.5 text-xs font-medium text-ink"
                      >
                        {(availableModels.length > 0
                          ? availableModels
                          : selectedProvider?.models ?? []
                        ).map((m) => (
                          <option key={m.id} value={m.id}>
                            {m.name} ({m.id})
                          </option>
                        ))}
                      </select>
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        </div>

        {/* Connected Vault Providers List */}
        <div className="studio-card p-6">
          <h2 className="text-sm font-semibold text-ink">本机加密保险箱已托管供应商</h2>
          {providers.length === 0 ? (
            <div className="py-8 text-center text-xs text-ink-muted">
              当前保险箱为空。完成上方 Cat API 一键配对或点击右上角「添加 BYOK 自定义模型」即可开箱创作。
            </div>
          ) : (
            <div className="mt-4 grid gap-3 sm:grid-cols-2">
              {providers.map((p) => (
                <div
                  key={p.id}
                  className="flex flex-col justify-between rounded-2xl border border-[var(--border-hairline)] bg-[var(--bg-inset)] p-4"
                >
                  <div>
                    <div className="flex items-center justify-between gap-2">
                      <div className="flex items-center gap-2">
                        <KeyRound className="h-4 w-4 text-[var(--acc)]" />
                        <span className="text-[13px] font-semibold text-ink">{p.label}</span>
                      </div>
                      <span className="rounded-pill bg-emerald-500/12 px-2 py-0.5 text-[10.5px] font-semibold text-emerald-600 dark:text-emerald-400">
                        {p.provider_kind}
                      </span>
                    </div>
                    <div className="mt-1.5 truncate text-[11.5px] text-ink-muted">{p.base_url}</div>
                    <div className="mt-2 flex items-center gap-2 text-xs">
                      <span className="text-ink-secondary">脱敏凭据:</span>
                      <code className="rounded bg-surface px-2 py-0.5 font-mono text-[11.5px] text-ink">
                        {p.key_preview}
                      </code>
                      <span className="tabular-nums text-[11px] text-ink-muted">
                        · {p.models.length} 个可用模型
                      </span>
                    </div>
                  </div>

                  <div className="mt-3 flex items-center justify-end gap-2 border-t border-[var(--border-hairline)] pt-2.5">
                    <button
                      type="button"
                      onClick={async () => {
                        try {
                          await api.syncProviderRemote(p.id);
                          await onRefreshState();
                          toast.success(`已同步「${p.label}」最新模型目录与账户状态`);
                        } catch (err) {
                          toast.error(unwrapError(err));
                        }
                      }}
                      className="pressable inline-flex items-center gap-1 rounded-lg bg-surface px-2.5 py-1 text-[11.5px] font-medium text-ink border border-[var(--border-hairline)]"
                    >
                      <RefreshCw className="h-3 w-3" />
                      <span>同步模型目录</span>
                    </button>
                    <button
                      type="button"
                      onClick={async () => {
                        try {
                          await api.deleteProvider(p.id);
                          await onRefreshState();
                          toast.success("已从本机保险箱彻底销毁该凭据");
                        } catch (err) {
                          toast.error(unwrapError(err));
                        }
                      }}
                      className="pressable inline-flex items-center gap-1 rounded-lg px-2.5 py-1 text-[11.5px] text-rose-500 hover:bg-rose-500/10"
                    >
                      <Trash2 className="h-3 w-3" />
                      <span>移除</span>
                    </button>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>

      {/* Add BYOK Provider Modal */}
      {showByokModal && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/35 p-4 backdrop-blur-[3px]"
          onClick={() => setShowByokModal(false)}
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="liquid-glass w-full max-w-lg rounded-modal p-6 space-y-4"
          >
            <div className="flex items-center justify-between">
              <h3 className="text-base font-semibold text-ink">添加 BYOK 自定义模型供应商</h3>
              <span className="inline-flex items-center gap-1 text-[11px] text-emerald-600 dark:text-emerald-400">
                <CheckCircle2 className="h-3.5 w-3.5" /> AES-256-GCM 本机加密
              </span>
            </div>

            <div className="grid gap-3 sm:grid-cols-2">
              <div>
                <label className="mb-1 block text-xs text-ink-secondary">接口协议类型</label>
                <select
                  value={byokKind}
                  onChange={(e) => {
                    const k = e.target.value;
                    setByokKind(k);
                    if (k === "ollama") {
                      setByokLabel("本地 Ollama 模型");
                      setByokUrl("http://127.0.0.1:11434/v1");
                      setByokModelText("qwen2.5:14b, llama3.3");
                    } else if (k === "anthropic") {
                      setByokLabel("Anthropic Claude");
                      setByokUrl("https://api.anthropic.com/v1");
                      setByokModelText("claude-sonnet-4-20250514");
                    } else if (k === "gemini") {
                      setByokLabel("Google Gemini");
                      setByokUrl("https://generativelanguage.googleapis.com/v1beta");
                      setByokModelText("gemini-2.5-pro, gemini-2.5-flash");
                    } else if (k === "cat_api") {
                      setByokLabel("Cat API 手动子密钥");
                      setByokUrl(catUrl);
                      setByokModelText("deepseek-v3, seedream-5.5");
                    } else {
                      setByokLabel("OpenAI / DeepSeek 兼容");
                      setByokUrl("https://api.deepseek.com/v1");
                      setByokModelText("deepseek-chat, deepseek-reasoner");
                    }
                  }}
                  className="w-full rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-2 text-xs text-ink"
                >
                  <option value="openai_compat">OpenAI Compatible (DeepSeek / 硅基流动 / 通义 / OpenAI)</option>
                  <option value="cat_api">Cat API (手动粘贴受限 nv_ 密钥)</option>
                  <option value="anthropic">Anthropic Claude Messages API</option>
                  <option value="gemini">Google Gemini API</option>
                  <option value="ollama">Ollama / LM Studio 本地免密直连</option>
                </select>
              </div>

              <div>
                <label className="mb-1 block text-xs text-ink-secondary">显示名称</label>
                <input
                  value={byokLabel}
                  onChange={(e) => setByokLabel(e.target.value)}
                  className="w-full rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-2 text-xs text-ink"
                />
              </div>
            </div>

            <div>
              <label className="mb-1 block text-xs text-ink-secondary">API Base URL</label>
              <input
                value={byokUrl}
                onChange={(e) => setByokUrl(e.target.value)}
                className="w-full rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-2 text-xs text-ink"
              />
            </div>

            {byokKind !== "ollama" && (
              <div>
                <label className="mb-1 block text-xs text-ink-secondary">
                  API Key（写入后立即加密销毁明文输入）
                </label>
                <input
                  type="password"
                  value={byokKey}
                  onChange={(e) => setByokKey(e.target.value)}
                  placeholder="sk-... 或 nv_..."
                  className="w-full rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-2 text-xs text-ink"
                />
              </div>
            )}

            <div>
              <label className="mb-1 block text-xs text-ink-secondary">
                启用模型 ID 列表（多个用英文逗号分隔；含 image/seedream/cogview 自动归为生图模型）
              </label>
              <input
                value={byokModelText}
                onChange={(e) => setByokModelText(e.target.value)}
                className="w-full rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-2 text-xs text-ink"
              />
            </div>

            <div className="flex justify-end gap-2 pt-2">
              <button
                type="button"
                onClick={() => setShowByokModal(false)}
                className="pressable rounded-pill px-4 py-2 text-xs text-ink-secondary hover:bg-black/5 dark:hover:bg-white/5"
              >
                取消
              </button>
              <button
                type="button"
                disabled={savingByok}
                onClick={handleSaveByok}
                className="pressable rounded-pill bg-[var(--acc)] px-5 py-2 text-xs font-semibold text-white shadow-sm disabled:opacity-50"
              >
                {savingByok ? "加密保存中…" : "加密存入本机保险箱"}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
