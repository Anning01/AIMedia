import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { toPng } from "html-to-image";
import {
  AlertTriangle,
  ArrowDown,
  ArrowUp,
  Check,
  Copy,
  Download,
  History,
  Image as ImageIcon,
  Loader2,
  Moon,
  Plus,
  RotateCcw,
  Save,
  Send,
  Share2,
  ShieldCheck,
  Smartphone,
  Sparkles,
  Sun,
  Trash2,
  Wand2,
  X,
} from "lucide-react";
import { clsx } from "clsx";
import { toast } from "sonner";
import {
  api,
  isTauriRuntime,
  unwrapError,
  type BlockDiffProposal,
  type ComplianceReport,
  type DocumentVersionView,
  type DocumentView,
  type FeedItemView,
  type SkillView,
} from "@/lib/api";
import {
  WECHAT_THEMES,
  WECHAT_THEME_CATEGORIES,
  getWechatTheme,
} from "@/lib/wechatThemes";
import {
  compilePlainMarkdown,
  compileWechatInlineHtml,
  type ArticleBlockItem,
} from "@/lib/wechatInlineCompiler";
import { FlipSegmented } from "@/components/ui/FlipSegmented";
import type { IslandStatus } from "@/components/layout/DynamicIsland";

interface StudioViewProps {
  documents: DocumentView[];
  skills: SkillView[];
  basketItems: FeedItemView[];
  onClearBasket: () => Promise<void>;
  onDocumentsChange: () => Promise<void>;
  onSendToMatrix: (
    doc: DocumentView,
    inlineHtml: string,
    plainText: string,
    renderedMediaPaths: string[],
  ) => void;
  onIslandChange: (s: IslandStatus) => void;
}

const POSTER_PRESETS = [
  {
    id: "magazine",
    name: "杂志巨字",
    bg: "linear-gradient(135deg, #0f172a 0%, #1e3a8a 100%)",
    fg: "#ffffff",
    accent: "#38bdf8",
  },
  {
    id: "paper",
    name: "温润特稿",
    bg: "linear-gradient(135deg, #faf8f5 0%, #efe9dd 100%)",
    fg: "#1c1917",
    accent: "#b45309",
  },
  {
    id: "emerald",
    name: "微信翠绿",
    bg: "linear-gradient(135deg, #064e3b 0%, #059669 100%)",
    fg: "#ecfdf5",
    accent: "#6ee7b7",
  },
  {
    id: "crimson",
    name: "东方朱砂",
    bg: "linear-gradient(135deg, #450a0a 0%, #991b1b 100%)",
    fg: "#fef2f2",
    accent: "#fca5a5",
  },
  {
    id: "sunset",
    name: "爆款暖橙",
    bg: "linear-gradient(135deg, #fff7ed 0%, #ffedd5 100%)",
    fg: "#431407",
    accent: "#ea580c",
  },
  {
    id: "noir",
    name: "黑金研报",
    bg: "linear-gradient(135deg, #18181b 0%, #27272a 100%)",
    fg: "#fafafa",
    accent: "#f59e0b",
  },
];

export function StudioView({
  documents,
  skills,
  basketItems,
  onClearBasket,
  onDocumentsChange,
  onSendToMatrix,
  onIslandChange,
}: StudioViewProps) {
  const [activeDoc, setActiveDoc] = useState<DocumentView | null>(documents[0] ?? null);
  const [title, setTitle] = useState(documents[0]?.title ?? "");
  const [subtitle, setSubtitle] = useState(documents[0]?.subtitle ?? "");
  const [author, setAuthor] = useState(documents[0]?.author ?? "万稿汇创作者");
  const [summary, setSummary] = useState(documents[0]?.summary ?? "");
  const [blocks, setBlocks] = useState<ArticleBlockItem[]>(documents[0]?.blocks ?? []);
  const [themeId, setThemeId] = useState(documents[0]?.theme_id ?? "t1");
  const [fontSize, setFontSize] = useState<number>(
    documents[0]?.theme_overrides?.fontSize ?? 15,
  );
  const [lineHeight, setLineHeight] = useState<number>(
    documents[0]?.theme_overrides?.lineHeight ?? 1.82,
  );
  const [customAccent, setCustomAccent] = useState<string>(
    documents[0]?.theme_overrides?.accent ?? "",
  );

  // Left Rewrite Controls
  const [selectedSkillId, setSelectedSkillId] = useState<string>(
    skills[0]?.id ?? "sk-wechat-deep-synthesis",
  );
  const [varValues, setVarValues] = useState<Record<string, string>>({});
  const [rawRefText, setRawRefText] = useState("");
  const [extraInstruction, setExtraInstruction] = useState("");
  const [rewriting, setRewriting] = useState(false);
  const [streamPreview, setStreamPreview] = useState("");
  const [reasoningPreview, setReasoningPreview] = useState("");
  const [titleCandidates, setTitleCandidates] = useState<string[]>([]);

  // Diff & Compliance & Versions
  const [diffProposal, setDiffProposal] = useState<BlockDiffProposal | null>(null);
  const [busyBlockId, setBusyBlockId] = useState<string | null>(null);
  const [compliance, setCompliance] = useState<ComplianceReport | null>(null);
  const [showVersions, setShowVersions] = useState(false);
  const [versions, setVersions] = useState<DocumentVersionView[]>([]);
  const [showComplianceDetails, setShowComplianceDetails] = useState(false);

  // Right Pane Tabs
  const [rightTab, setRightTab] = useState<"wechat" | "cover" | "fission">("wechat");
  const [themeCat, setThemeCat] = useState<string>("全部");
  const [wechatDarkSim, setWechatDarkSim] = useState(false);
  const [posterStyleId, setPosterStyleId] = useState("magazine");
  const [coverAspect, setCoverAspect] = useState<"wechat" | "xhs">("wechat");
  const [coverBgImage, setCoverBgImage] = useState("");
  const [generatingImg, setGeneratingImg] = useState(false);
  const [exportedMediaPaths, setExportedMediaPaths] = useState<string[]>([]);
  const [fissioning, setFissioning] = useState(false);

  const posterRef = useRef<HTMLDivElement>(null);

  const selectDoc = useCallback((doc: DocumentView) => {
    setActiveDoc(doc);
    setTitle(doc.title);
    setSubtitle(doc.subtitle);
    setAuthor(doc.author || "万稿汇创作者");
    setSummary(doc.summary);
    setBlocks(doc.blocks);
    setThemeId(doc.theme_id || "t1");
    setFontSize(doc.theme_overrides?.fontSize ?? 15);
    setLineHeight(doc.theme_overrides?.lineHeight ?? 1.82);
    setCustomAccent(doc.theme_overrides?.accent ?? "");
    setDiffProposal(null);
  }, []);

  useEffect(() => {
    if (!activeDoc && documents[0]) {
      selectDoc(documents[0]);
    }
  }, [documents, activeDoc, selectDoc]);

  // Populate default variable values when skill changes
  const activeSkill = useMemo(
    () => skills.find((s) => s.id === selectedSkillId) ?? skills[0],
    [skills, selectedSkillId],
  );

  useEffect(() => {
    if (!activeSkill) return;
    const next: Record<string, string> = {};
    for (const v of activeSkill.variables) {
      next[v.key] = v.default_value;
    }
    setVarValues(next);
  }, [activeSkill]);

  // Subscribe to Rust SSE streaming events
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    api
      .listenLlmStream((ev) => {
        if (ev.done) return;
        if (ev.delta) setStreamPreview((prev) => prev + ev.delta);
        if (ev.reasoning_delta) setReasoningPreview((prev) => prev + ev.reasoning_delta);
      })
      .then((fn) => {
        unlisten = fn;
      });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  // Real-time local compliance & human-feel audit
  useEffect(() => {
    if (!isTauriRuntime()) return;
    const timer = window.setTimeout(() => {
      api
        .auditCompliance(title, blocks)
        .then(setCompliance)
        .catch(() => {});
    }, 260);
    return () => window.clearTimeout(timer);
  }, [title, blocks]);

  const theme = useMemo(() => getWechatTheme(themeId), [themeId]);

  const compiledInlineHtml = useMemo(
    () =>
      compileWechatInlineHtml(
        title,
        subtitle,
        blocks,
        theme,
        {
          accent: customAccent || undefined,
          fontSize,
          lineHeight,
        },
        wechatDarkSim,
      ),
    [blocks, customAccent, fontSize, lineHeight, subtitle, theme, title, wechatDarkSim],
  );

  const exportWechatHtml = useMemo(
    () =>
      compileWechatInlineHtml(
        title,
        subtitle,
        blocks,
        theme,
        {
          accent: customAccent || undefined,
          fontSize,
          lineHeight,
        },
        false,
      ),
    [blocks, customAccent, fontSize, lineHeight, subtitle, theme, title],
  );

  const plainMarkdown = useMemo(
    () => compilePlainMarkdown(title, blocks),
    [title, blocks],
  );

  const handleSaveDoc = async (snapshotLabel?: string) => {
    try {
      const saved = await api.saveDocument({
        id: activeDoc?.id,
        title,
        subtitle,
        author,
        summary,
        blocks,
        theme_id: themeId,
        theme_overrides: {
          fontSize,
          lineHeight,
          accent: customAccent || undefined,
        },
        cover_config: { posterStyleId, coverBgImage },
        source_item_ids: basketItems.map((i) => i.id),
        active_skill_id: selectedSkillId,
        platform_variants: activeDoc?.platform_variants ?? {},
        snapshot_label: snapshotLabel,
      });
      setActiveDoc(saved);
      await onDocumentsChange();
      if (snapshotLabel) {
        toast.success(`已保存文稿并生成版本快照「${snapshotLabel}」`);
      } else {
        toast.success("文稿已保存");
      }
      return saved;
    } catch (err) {
      toast.error(unwrapError(err));
      return null;
    }
  };

  const handleRunMultiSourceRewrite = async () => {
    if (!activeSkill) {
      toast.error("请先选择一个改写 Skill");
      return;
    }
    setRewriting(true);
    setStreamPreview("");
    setReasoningPreview("");
    onIslandChange({
      mode: "rewriting",
      label: `正在使用「${activeSkill.name}」融合改写…`,
      detail: basketItems.length > 0 ? `${basketItems.length} 条信源交叉印证` : "自由主题生成",
    });

    try {
      const res = await api.runMultiSourceRewrite({
        stream_id: `st-${Date.now()}`,
        document_id: activeDoc?.id,
        source_item_ids: basketItems.map((i) => i.id),
        raw_reference_text: rawRefText,
        skill_id: activeSkill.id,
        variable_values: varValues,
        custom_instruction: extraInstruction,
        theme_id: activeSkill.layout_preset?.recommended_theme_id || themeId,
      });
      selectDoc(res.document);
      setTitleCandidates(res.title_candidates);
      await onDocumentsChange();
      onIslandChange({
        mode: "done",
        label: "多源融合改写已完成",
        detail: `共生成 ${res.document.blocks.length} 个微信排版积木块`,
      });
      toast.success("多源改写完成！已自动生成版本时光机快照");
    } catch (err) {
      onIslandChange({ mode: "idle", label: "万稿汇工作台就绪" });
      toast.error(unwrapError(err));
    } finally {
      setRewriting(false);
    }
  };

  const handleProposeBlockDiff = async (block: ArticleBlockItem, mode: string) => {
    const text = block.text || (block.items ?? []).join("\n");
    if (!text.trim()) return;
    setBusyBlockId(block.id);
    try {
      const proposal = await api.proposeBlockRewrite(block.id, text, mode);
      setDiffProposal(proposal);
    } catch (err) {
      toast.error(unwrapError(err));
    } finally {
      setBusyBlockId(null);
    }
  };

  const handleAcceptDiff = async () => {
    if (!diffProposal) return;
    const nextBlocks = blocks.map((b) =>
      b.id === diffProposal.block_id ? { ...b, text: diffProposal.proposed_text } : b,
    );
    setBlocks(nextBlocks);
    setDiffProposal(null);
    await api.saveDocument({
      id: activeDoc?.id,
      title,
      subtitle,
      author,
      summary,
      blocks: nextBlocks,
      theme_id: themeId,
      theme_overrides: { fontSize, lineHeight, accent: customAccent || undefined },
      cover_config: { posterStyleId, coverBgImage },
      source_item_ids: activeDoc?.source_item_ids ?? [],
      active_skill_id: selectedSkillId,
      platform_variants: activeDoc?.platform_variants ?? {},
      snapshot_label: "采纳段落 Diff 改稿",
    });
    await onDocumentsChange();
    toast.success("已采纳改稿并写入版本时光机快照");
  };

  const handleCopyWechatRichText = async () => {
    try {
      if (typeof ClipboardItem !== "undefined" && navigator.clipboard?.write) {
        const htmlBlob = new Blob([exportWechatHtml], { type: "text/html" });
        const textBlob = new Blob([plainMarkdown], { type: "text/plain" });
        await navigator.clipboard.write([
          new ClipboardItem({
            "text/html": htmlBlob,
            "text/plain": textBlob,
          }),
        ]);
      } else {
        await navigator.clipboard.writeText(exportWechatHtml);
      }
      toast.success("已复制微信原生富文本！可直接到公众号后台 Cmd/Ctrl+V 无损粘贴");
    } catch (err) {
      toast.error(`复制失败: ${unwrapError(err)}`);
    }
  };

  const handleExportPosterPng = async () => {
    if (!posterRef.current) return;
    try {
      const dataUrl = await toPng(posterRef.current, { pixelRatio: 2 });
      if (isTauriRuntime()) {
        const savedPath = await api.saveRenderedPng(
          coverAspect === "wechat" ? "wechat-cover" : "xhs-card",
          dataUrl,
        );
        setExportedMediaPaths((prev) => [savedPath, ...prev]);
        toast.success(`高清 PNG 已渲染落盘并挂载至发布附件：${savedPath}`);
      }
      const a = document.createElement("a");
      a.href = dataUrl;
      a.download = `${coverAspect === "wechat" ? "公众号封面" : "小红书3x4卡片"}.png`;
      a.click();
    } catch (err) {
      toast.error(unwrapError(err));
    }
  };

  const handleFissionAllPlatforms = async () => {
    const saved = await handleSaveDoc();
    if (!saved) return;
    setFissioning(true);
    onIslandChange({
      mode: "rewriting",
      label: "正在裂变 15 平台差异化文案与小红书套图…",
    });
    try {
      const variants = await api.fissionPlatformVariants(saved.id);
      setActiveDoc({ ...saved, platform_variants: variants });
      await onDocumentsChange();
      onIslandChange({ mode: "done", label: "全平台一稿多态裂变完成" });
      toast.success("已生成小红书、头条、知乎、抖音与海外 X 差异化版本");
    } catch (err) {
      onIslandChange({ mode: "idle", label: "万稿汇工作台就绪" });
      toast.error(unwrapError(err));
    } finally {
      setFissioning(false);
    }
  };

  const posterPreset =
    POSTER_PRESETS.find((p) => p.id === posterStyleId) ?? POSTER_PRESETS[0]!;

  const filteredThemes = WECHAT_THEMES.filter((t) =>
    themeCat === "全部" ? true : t.category === themeCat,
  );

  return (
    <div className="grid h-full grid-cols-12 overflow-hidden">
      {/* ==================== LEFT COLUMN: SOURCES & SKILL REWRITE CO-PILOT ==================== */}
      <aside className="col-span-3 flex flex-col border-r border-[var(--border-hairline)] bg-[var(--bg-inset)]/35 overflow-hidden">
        {/* Document Switcher */}
        <div className="flex items-center justify-between border-b border-[var(--border-hairline)] px-4 py-2.5">
          <select
            value={activeDoc?.id ?? ""}
            onChange={(e) => {
              const found = documents.find((d) => d.id === e.target.value);
              if (found) selectDoc(found);
            }}
            className="max-w-[190px] truncate rounded-xl border border-[var(--border-hairline)] bg-surface px-2.5 py-1.5 text-xs font-medium text-ink"
          >
            {documents.map((d) => (
              <option key={d.id} value={d.id}>
                {d.title}
              </option>
            ))}
          </select>

          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={async () => {
                const created = await api.saveDocument({
                  title: "新建深度创作稿",
                  subtitle: "",
                  author: "万稿汇创作者",
                  summary: "",
                  blocks: [
                    {
                      id: `blk-${Date.now()}`,
                      type: "p",
                      text: "在此输入正文，或在左侧选定资讯与改写 Skill 一键生成…",
                    },
                  ],
                  theme_id: themeId,
                  theme_overrides: { fontSize: 15, lineHeight: 1.82 },
                  cover_config: {},
                  source_item_ids: [],
                  active_skill_id: selectedSkillId,
                  platform_variants: {},
                  snapshot_label: "新建空白稿",
                });
                await onDocumentsChange();
                selectDoc(created);
              }}
              title="新建文稿"
              className="pressable rounded-lg bg-surface p-1.5 text-ink border border-[var(--border-hairline)]"
            >
              <Plus className="h-3.5 w-3.5" />
            </button>
            {activeDoc && documents.length > 1 && (
              <button
                type="button"
                onClick={async () => {
                  await api.deleteDocument(activeDoc.id);
                  setActiveDoc(null);
                  await onDocumentsChange();
                  toast.success("文稿已删除");
                }}
                title="删除当前文稿"
                className="pressable rounded-lg p-1.5 text-ink-muted hover:text-rose-500"
              >
                <Trash2 className="h-3.5 w-3.5" />
              </button>
            )}
          </div>
        </div>

        <div className="flex-1 overflow-y-auto p-4 space-y-4">
          {/* Selected Multi-Source Basket */}
          <div className="rounded-2xl border border-[var(--border-hairline)] bg-surface p-3.5">
            <div className="flex items-center justify-between">
              <span className="text-xs font-semibold text-ink">
                多源选题篮 ({basketItems.length})
              </span>
              {basketItems.length > 0 && (
                <button
                  type="button"
                  onClick={onClearBasket}
                  className="text-[11px] text-ink-muted hover:text-rose-500"
                >
                  清空
                </button>
              )}
            </div>
            {basketItems.length === 0 ? (
              <p className="mt-1.5 text-[11.5px] text-ink-muted">
                可在「资讯雷达」勾选 1–5 条跨渠道报道放入选题篮做交叉合成，或在下方直接输入主题/粘贴原文。
              </p>
            ) : (
              <div className="mt-2 space-y-1.5">
                {basketItems.map((item) => (
                  <div
                    key={item.id}
                    className="rounded-xl bg-[var(--bg-inset)] px-2.5 py-1.5 text-[11.5px]"
                  >
                    <div className="font-medium text-ink line-clamp-1">{item.title}</div>
                    <div className="text-[10.5px] text-ink-muted">{item.source_title}</div>
                  </div>
                ))}
              </div>
            )}

            <textarea
              rows={3}
              value={rawRefText}
              onChange={(e) => setRawRefText(e.target.value)}
              placeholder="可选：手动输入选题脑洞，或粘贴待改写的参考原文…"
              className="mt-2.5 w-full rounded-xl border border-[var(--border-hairline)] bg-[var(--bg-inset)] p-2.5 text-xs text-ink placeholder:text-ink-muted focus:border-[var(--acc)] focus:outline-none"
            />
          </div>

          {/* Skill & Dynamic Variables */}
          <div className="rounded-2xl border border-[var(--border-hairline)] bg-surface p-3.5 space-y-3">
            <div>
              <label className="mb-1 block text-xs font-semibold text-ink">
                调用改写 / 写作 Skill
              </label>
              <select
                value={selectedSkillId}
                onChange={(e) => setSelectedSkillId(e.target.value)}
                className="w-full rounded-xl border border-[var(--border-hairline)] bg-[var(--bg-inset)] px-3 py-2 text-xs font-medium text-ink"
              >
                {skills.map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.name} ({s.source_kind === "github" ? "GitHub" : s.source_kind === "custom" ? "自定义" : "官方"})
                  </option>
                ))}
              </select>
            </div>

            {activeSkill && activeSkill.variables.length > 0 && (
              <div className="space-y-2">
                {activeSkill.variables.map((v) => (
                  <div key={v.key}>
                    <label className="mb-0.5 block text-[11px] text-ink-secondary">
                      {v.label}
                    </label>
                    <input
                      value={varValues[v.key] ?? ""}
                      onChange={(e) =>
                        setVarValues((prev) => ({ ...prev, [v.key]: e.target.value }))
                      }
                      placeholder={v.placeholder}
                      className="w-full rounded-lg border border-[var(--border-hairline)] bg-[var(--bg-inset)] px-2.5 py-1.5 text-xs text-ink"
                    />
                  </div>
                ))}
              </div>
            )}

            <div>
              <label className="mb-0.5 block text-[11px] text-ink-secondary">
                补充创作立场 / 细节要求（可选）
              </label>
              <input
                value={extraInstruction}
                onChange={(e) => setExtraInstruction(e.target.value)}
                placeholder="例如：站在独立开发者视角，结尾引导留言讨论"
                className="w-full rounded-lg border border-[var(--border-hairline)] bg-[var(--bg-inset)] px-2.5 py-1.5 text-xs text-ink"
              />
            </div>

            <button
              type="button"
              disabled={rewriting}
              onClick={handleRunMultiSourceRewrite}
              className="pressable flex w-full items-center justify-center gap-1.5 rounded-pill bg-[var(--acc)] py-2.5 text-xs font-semibold text-white shadow-sm disabled:opacity-50"
            >
              {rewriting ? (
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
              ) : (
                <Sparkles className="h-3.5 w-3.5" />
              )}
              <span>{rewriting ? "正在流式合成新稿…" : "执行 Skill 多源融合改写"}</span>
            </button>
          </div>

          {/* Live AI Streaming Trace */}
          {(rewriting || reasoningPreview || streamPreview) && (
            <div className="rounded-2xl border border-[var(--border-hairline)] bg-surface p-3.5 text-xs space-y-2">
              <div className="flex items-center justify-between">
                <span className="font-semibold text-ink">AI 实时推演流</span>
                {!rewriting && (
                  <button
                    type="button"
                    onClick={() => {
                      setStreamPreview("");
                      setReasoningPreview("");
                    }}
                    className="text-[11px] text-ink-muted"
                  >
                    收起
                  </button>
                )}
              </div>
              {reasoningPreview && (
                <div className="max-h-24 overflow-y-auto rounded-lg bg-[var(--bg-inset)] p-2 text-[11px] text-ink-muted">
                  {reasoningPreview}
                </div>
              )}
              {streamPreview && (
                <div className="max-h-36 overflow-y-auto font-mono text-[11px] text-ink-secondary">
                  {streamPreview.slice(-500)}
                </div>
              )}
            </div>
          )}
        </div>
      </aside>

      {/* ==================== CENTER COLUMN: SCRIPT PAPER LIVING CANVAS ==================== */}
      <main className="col-span-5 flex flex-col border-r border-[var(--border-hairline)] bg-paper overflow-hidden">
        {/* Editor Top Bar: Compliance & Version Time Machine */}
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-hairline)] px-5 py-2.5">
          <div className="flex items-center gap-2">
            {compliance && (
              <button
                type="button"
                onClick={() => setShowComplianceDetails((v) => !v)}
                className={clsx(
                  "pressable inline-flex items-center gap-1.5 rounded-pill px-2.5 py-1 text-[11.5px] font-medium border border-[var(--border-hairline)] bg-surface",
                  compliance.issues.length > 0
                    ? "text-amber-600 dark:text-amber-400"
                    : "text-emerald-600 dark:text-emerald-400",
                )}
              >
                {compliance.issues.length > 0 ? (
                  <AlertTriangle className="h-3.5 w-3.5" />
                ) : (
                  <ShieldCheck className="h-3.5 w-3.5" />
                )}
                <span className="tabular-nums">
                  人感 {compliance.human_feel_score} · {compliance.word_count} 字
                </span>
                {compliance.issues.length > 0 && (
                  <span className="rounded-pill bg-amber-500/15 px-1.5 text-[10.5px]">
                    {compliance.issues.length} 项提醒
                  </span>
                )}
              </button>
            )}
          </div>

          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={async () => {
                if (!activeDoc) return;
                const vers = await api.listDocumentVersions(activeDoc.id);
                setVersions(vers);
                setShowVersions((v) => !v);
              }}
              className="pressable inline-flex items-center gap-1 rounded-pill bg-surface px-3 py-1 text-xs font-medium text-ink border border-[var(--border-hairline)]"
            >
              <History className="h-3.5 w-3.5 text-[var(--acc)]" />
              <span>版本时光机</span>
            </button>

            <button
              type="button"
              onClick={() => handleSaveDoc("手动里程碑快照")}
              className="pressable inline-flex items-center gap-1 rounded-pill bg-ink px-3 py-1 text-xs font-semibold text-canvas"
            >
              <Save className="h-3.5 w-3.5" />
              <span>保存快照</span>
            </button>
          </div>
        </div>

        {/* Collapsible Compliance Issues Drawer */}
        {showComplianceDetails && compliance && compliance.issues.length > 0 && (
          <div className="border-b border-[var(--border-hairline)] bg-amber-500/8 px-5 py-3 space-y-1.5">
            <div className="text-xs font-semibold text-amber-700 dark:text-amber-300">
              发布前合规与去 AI 腔体检建议：
            </div>
            {compliance.issues.slice(0, 6).map((iss, idx) => (
              <div key={idx} className="text-[11.5px] text-ink-secondary">
                <span className="font-semibold text-ink">「{iss.term}」</span>（{iss.category}）：
                {iss.suggestion}
              </div>
            ))}
          </div>
        )}

        {/* Collapsible Version Time Machine Drawer */}
        {showVersions && (
          <div className="max-h-48 overflow-y-auto border-b border-[var(--border-hairline)] bg-surface px-5 py-3 space-y-2">
            <div className="flex items-center justify-between">
              <span className="text-xs font-semibold text-ink">
                历史不可变快照 ({versions.length})
              </span>
              <button
                type="button"
                onClick={() => setShowVersions(false)}
                className="text-xs text-ink-muted"
              >
                关闭
              </button>
            </div>
            {versions.map((v) => (
              <div
                key={v.id}
                className="flex items-center justify-between rounded-xl bg-[var(--bg-inset)] px-3 py-2 text-xs"
              >
                <div>
                  <span className="font-semibold text-ink">
                    v{v.version_num} · {v.label}
                  </span>
                  <span className="ml-2 text-[11px] text-ink-muted">{v.diff_summary}</span>
                </div>
                <button
                  type="button"
                  onClick={async () => {
                    if (!activeDoc) return;
                    const restored = await api.restoreDocumentVersion(activeDoc.id, v.id);
                    selectDoc(restored);
                    setShowVersions(false);
                    await onDocumentsChange();
                    toast.success(`已通过版本时光机回滚至 v${v.version_num}`);
                  }}
                  className="pressable inline-flex items-center gap-1 text-xs font-semibold text-[var(--acc)]"
                >
                  <RotateCcw className="h-3 w-3" />
                  <span>回滚此版</span>
                </button>
              </div>
            ))}
          </div>
        )}

        {/* Red-Green Visual Diff Approval Card */}
        {diffProposal && (
          <div className="mx-5 mt-3 rounded-2xl border border-[var(--acc)]/40 bg-surface p-4 shadow-md space-y-2.5">
            <div className="flex items-center justify-between">
              <span className="text-xs font-semibold text-ink">
                ✨ AI 局部改稿审批卡 · {diffProposal.rationale}
              </span>
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => setDiffProposal(null)}
                  className="pressable inline-flex items-center gap-1 rounded-pill px-2.5 py-1 text-xs text-ink-secondary hover:bg-black/5"
                >
                  <X className="h-3.5 w-3.5" /> 驳回
                </button>
                <button
                  type="button"
                  onClick={handleAcceptDiff}
                  className="pressable inline-flex items-center gap-1 rounded-pill bg-[var(--acc)] px-3 py-1 text-xs font-semibold text-white"
                >
                  <Check className="h-3.5 w-3.5" /> 采纳改稿
                </button>
              </div>
            </div>
            <div className="grid gap-2 text-xs">
              <div className="rounded-xl bg-rose-500/10 p-2.5 text-rose-700 line-through dark:text-rose-300">
                {diffProposal.original_text}
              </div>
              <div className="rounded-xl bg-emerald-500/12 p-2.5 text-emerald-800 dark:text-emerald-200">
                {diffProposal.proposed_text}
              </div>
            </div>
          </div>
        )}

        {/* Main Reading & Structured Block Canvas */}
        <div className="flex-1 overflow-y-auto px-6 py-5">
          <div className="mx-auto max-w-[680px] space-y-4">
            {/* Title Input */}
            <input
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              placeholder="输入极具吸引力的文章主标题…"
              className="w-full bg-transparent text-xl font-bold tracking-tight text-ink placeholder:text-ink-muted focus:outline-none"
            />

            {/* AI Title Candidates */}
            {titleCandidates.length > 0 && (
              <div className="flex flex-wrap items-center gap-1.5">
                <span className="text-[11px] text-ink-muted">备选爆款标题：</span>
                {titleCandidates.map((cand, i) => (
                  <button
                    key={i}
                    type="button"
                    onClick={() => setTitle(cand)}
                    className="pressable rounded-pill bg-[var(--acc-soft)] px-2.5 py-0.5 text-[11px] font-medium text-[var(--acc)]"
                  >
                    {cand}
                  </button>
                ))}
              </div>
            )}

            <input
              value={subtitle}
              onChange={(e) => setSubtitle(e.target.value)}
              placeholder="一句话导语 / 副标题（可选）"
              className="w-full bg-transparent text-xs text-ink-secondary placeholder:text-ink-muted focus:outline-none"
            />

            {/* Structured WeChat Blocks */}
            <div className="space-y-3 pt-2">
              {blocks.map((blk, idx) => {
                const isListLike =
                  blk.type === "list" || blk.type === "badges" || blk.type === "infoGrid";
                const isBusy = busyBlockId === blk.id;

                return (
                  <div
                    key={blk.id}
                    className="group rounded-2xl border border-[var(--border-hairline)] bg-surface/90 p-3.5 transition-shadow hover:shadow-sm"
                  >
                    <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
                      <select
                        value={blk.type}
                        onChange={(e) => {
                          const newType = e.target.value as ArticleBlockItem["type"];
                          setBlocks((prev) =>
                            prev.map((x, i) => (i === idx ? { ...x, type: newType } : x)),
                          );
                        }}
                        className="rounded-lg bg-[var(--bg-inset)] px-2 py-0.5 text-[11px] font-semibold text-ink-secondary"
                      >
                        <option value="p">正文段落 (p)</option>
                        <option value="h2">二级章节头 (h2)</option>
                        <option value="quote">金句引用框 (quote)</option>
                        <option value="card">重点知识卡 (card)</option>
                        <option value="infoGrid">双列指标网格 (infoGrid)</option>
                        <option value="list">编号要点列表 (list)</option>
                        <option value="badges">导读胶囊徽章 (badges)</option>
                        <option value="tip">贴士提醒框 (tip)</option>
                        <option value="image">配图与图注 (image)</option>
                        <option value="follow">文末关注引导卡 (follow)</option>
                        <option value="divider">视觉分割线 (divider)</option>
                      </select>

                      <div className="flex items-center gap-1 opacity-80 group-hover:opacity-100">
                        {!isListLike && blk.type !== "divider" && (
                          <>
                            <button
                              type="button"
                              disabled={isBusy}
                              onClick={() => handleProposeBlockDiff(blk, "humanize")}
                              className="pressable rounded-pill bg-[var(--acc-soft)] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--acc)]"
                            >
                              {isBusy ? "改写中…" : "去 AI 味"}
                            </button>
                            <button
                              type="button"
                              disabled={isBusy}
                              onClick={() => handleProposeBlockDiff(blk, "hook")}
                              className="pressable rounded-pill bg-[var(--bg-inset)] px-2 py-0.5 text-[10.5px] text-ink-secondary hover:text-ink"
                            >
                              强钩子
                            </button>
                            <button
                              type="button"
                              disabled={isBusy}
                              onClick={() => handleProposeBlockDiff(blk, "concise")}
                              className="pressable rounded-pill bg-[var(--bg-inset)] px-2 py-0.5 text-[10.5px] text-ink-secondary hover:text-ink"
                            >
                              精简
                            </button>
                          </>
                        )}

                        <button
                          type="button"
                          disabled={idx === 0}
                          onClick={() => {
                            if (idx === 0) return;
                            const copy = [...blocks];
                            const tmp = copy[idx - 1]!;
                            copy[idx - 1] = copy[idx]!;
                            copy[idx] = tmp;
                            setBlocks(copy);
                          }}
                          className="rounded p-1 text-ink-muted hover:text-ink disabled:opacity-30"
                        >
                          <ArrowUp className="h-3 w-3" />
                        </button>
                        <button
                          type="button"
                          disabled={idx === blocks.length - 1}
                          onClick={() => {
                            if (idx >= blocks.length - 1) return;
                            const copy = [...blocks];
                            const tmp = copy[idx + 1]!;
                            copy[idx + 1] = copy[idx]!;
                            copy[idx] = tmp;
                            setBlocks(copy);
                          }}
                          className="rounded p-1 text-ink-muted hover:text-ink disabled:opacity-30"
                        >
                          <ArrowDown className="h-3 w-3" />
                        </button>
                        <button
                          type="button"
                          onClick={() =>
                            setBlocks((prev) => prev.filter((_, i) => i !== idx))
                          }
                          className="rounded p-1 text-ink-muted hover:text-rose-500"
                        >
                          <Trash2 className="h-3 w-3" />
                        </button>
                      </div>
                    </div>

                    {blk.type === "divider" ? (
                      <div className="py-1 text-center text-xs tracking-widest text-ink-muted">
                        • • • 分割线 • • •
                      </div>
                    ) : blk.type === "image" ? (
                      <div className="space-y-2">
                        <input
                          value={blk.src ?? ""}
                          onChange={(e) =>
                            setBlocks((prev) =>
                              prev.map((x, i) =>
                                i === idx ? { ...x, src: e.target.value } : x,
                              ),
                            )
                          }
                          placeholder="图片 HTTPS URL 或点击右侧配图工坊 AI 生成插入…"
                          className="w-full rounded-lg border border-[var(--border-hairline)] bg-[var(--bg-inset)] px-2.5 py-1.5 text-xs text-ink"
                        />
                        <input
                          value={blk.text ?? ""}
                          onChange={(e) =>
                            setBlocks((prev) =>
                              prev.map((x, i) =>
                                i === idx ? { ...x, text: e.target.value } : x,
                              ),
                            )
                          }
                          placeholder="图片下方图注说明（可选）"
                          className="w-full rounded-lg border border-[var(--border-hairline)] bg-[var(--bg-inset)] px-2.5 py-1 text-xs text-ink-secondary"
                        />
                      </div>
                    ) : isListLike ? (
                      <textarea
                        rows={3}
                        value={(blk.items ?? []).join("\n")}
                        onChange={(e) => {
                          const lines = e.target.value.split("\n");
                          setBlocks((prev) =>
                            prev.map((x, i) => (i === idx ? { ...x, items: lines } : x)),
                          );
                        }}
                        placeholder={
                          blk.type === "infoGrid"
                            ? "每行一项，偶数配对（第1行标签，第2行数值，第3行标签，第4行数值…）"
                            : "每行一条列表项或标签…"
                        }
                        className="w-full resize-y bg-transparent text-[13.5px] leading-relaxed text-ink focus:outline-none"
                      />
                    ) : (
                      <textarea
                        rows={blk.type === "h2" ? 1 : 3}
                        value={blk.text ?? ""}
                        onChange={(e) =>
                          setBlocks((prev) =>
                            prev.map((x, i) =>
                              i === idx ? { ...x, text: e.target.value } : x,
                            ),
                          )
                        }
                        className={clsx(
                          "w-full resize-y bg-transparent leading-relaxed text-ink focus:outline-none",
                          blk.type === "h2"
                            ? "text-base font-bold"
                            : "text-[14px]",
                        )}
                      />
                    )}
                  </div>
                );
              })}
            </div>

            {/* Add Block Bar */}
            <div className="flex flex-wrap items-center gap-1.5 pt-2">
              <span className="text-xs text-ink-muted">+ 插入微信排版积木：</span>
              {(
                [
                  ["p", "正文段"],
                  ["h2", "章节头"],
                  ["quote", "金句框"],
                  ["card", "知识卡"],
                  ["infoGrid", "双列网格"],
                  ["list", "列表"],
                  ["tip", "提示卡"],
                  ["image", "图片"],
                  ["follow", "关注引导"],
                ] as const
              ).map(([bType, label]) => (
                <button
                  key={bType}
                  type="button"
                  onClick={() =>
                    setBlocks((prev) => [
                      ...prev,
                      {
                        id: `blk-${Date.now()}-${Math.random().toString(36).slice(2, 5)}`,
                        type: bType,
                        text: bType === "follow" ? "觉得有启发，欢迎点亮在看与星标关注" : "",
                        items:
                          bType === "infoGrid"
                            ? ["核心维度", "实测表现", "对比基准", "提升幅度"]
                            : bType === "list"
                              ? ["核心要点一", "核心要点二"]
                              : [],
                      },
                    ])
                  }
                  className="pressable rounded-pill border border-[var(--border-hairline)] bg-surface px-2.5 py-1 text-[11.5px] font-medium text-ink-secondary hover:text-ink"
                >
                  + {label}
                </button>
              ))}
            </div>
          </div>
        </div>
      </main>

      {/* ==================== RIGHT COLUMN: WECHAT 24-THEME PREVIEW, POSTER & FISSION ==================== */}
      <section className="col-span-4 flex flex-col overflow-hidden bg-canvas">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-hairline)] px-4 py-2.5">
          <FlipSegmented
            size="sm"
            value={rightTab}
            onChange={setRightTab}
            options={[
              {
                value: "wechat",
                label: "微信排版预览",
                icon: <Smartphone className="h-3.5 w-3.5" />,
              },
              {
                value: "cover",
                label: "封面与3:4套图",
                icon: <ImageIcon className="h-3.5 w-3.5" />,
              },
              {
                value: "fission",
                label: "15平台裂变",
                icon: <Share2 className="h-3.5 w-3.5" />,
              },
            ]}
          />

          <button
            type="button"
            onClick={async () => {
              const saved = await handleSaveDoc();
              if (saved) {
                onSendToMatrix(saved, exportWechatHtml, plainMarkdown, exportedMediaPaths);
              }
            }}
            className="pressable inline-flex items-center gap-1 rounded-pill bg-[var(--acc)] px-3 py-1.5 text-xs font-semibold text-white shadow-sm"
          >
            <Send className="h-3 w-3" />
            <span>去多平台发布</span>
          </button>
        </div>

        {/* TAB 1: WECHAT 24-THEME & IPHONE PREVIEW */}
        {rightTab === "wechat" && (
          <div className="flex-1 overflow-y-auto p-4 space-y-4">
            {/* Quick Controls */}
            <div className="studio-card p-3.5 space-y-3">
              <div className="flex items-center justify-between gap-2">
                <button
                  type="button"
                  onClick={handleCopyWechatRichText}
                  className="pressable inline-flex flex-1 items-center justify-center gap-1.5 rounded-pill bg-[#07C160] py-2 text-xs font-semibold text-white shadow-sm"
                >
                  <Copy className="h-3.5 w-3.5" />
                  <span>一键复制微信公众号原生排版</span>
                </button>

                <button
                  type="button"
                  onClick={() => setWechatDarkSim((v) => !v)}
                  title="测试微信夜间深色模式反色可读性"
                  className={clsx(
                    "pressable inline-flex items-center gap-1 rounded-pill px-3 py-2 text-xs font-medium border border-[var(--border-hairline)]",
                    wechatDarkSim ? "bg-zinc-900 text-amber-300" : "bg-surface text-ink",
                  )}
                >
                  {wechatDarkSim ? <Moon className="h-3.5 w-3.5" /> : <Sun className="h-3.5 w-3.5" />}
                  <span>{wechatDarkSim ? "微信夜间" : "微信日间"}</span>
                </button>
              </div>

              {/* Category Filter */}
              <div className="flex gap-1 overflow-x-auto pb-1">
                {WECHAT_THEME_CATEGORIES.map((cat) => (
                  <button
                    key={cat}
                    type="button"
                    onClick={() => setThemeCat(cat)}
                    className={clsx(
                      "shrink-0 rounded-pill px-2.5 py-0.5 text-[11px] font-medium",
                      themeCat === cat
                        ? "bg-ink text-canvas"
                        : "bg-[var(--bg-inset)] text-ink-secondary",
                    )}
                  >
                    {cat}
                  </button>
                ))}
              </div>

              {/* 24 Theme Chips */}
              <div className="grid max-h-28 grid-cols-3 gap-1.5 overflow-y-auto pr-1">
                {filteredThemes.map((t) => (
                  <button
                    key={t.id}
                    type="button"
                    onClick={() => {
                      setThemeId(t.id);
                      setCustomAccent("");
                    }}
                    className={clsx(
                      "pressable flex items-center gap-1.5 rounded-xl border px-2.5 py-1.5 text-left text-[11.5px]",
                      themeId === t.id
                        ? "border-[var(--acc)] bg-[var(--acc-soft)] font-semibold text-ink"
                        : "border-[var(--border-hairline)] bg-surface text-ink-secondary",
                    )}
                  >
                    <span
                      className="h-2.5 w-2.5 shrink-0 rounded-full"
                      style={{ backgroundColor: t.accent }}
                    />
                    <span className="truncate">{t.name}</span>
                  </button>
                ))}
              </div>

              {/* Typography Fine-tuning */}
              <div className="grid grid-cols-3 gap-2 pt-1 text-[11px]">
                <label className="flex items-center justify-between rounded-lg bg-[var(--bg-inset)] px-2 py-1">
                  <span className="text-ink-muted">字号</span>
                  <select
                    value={fontSize}
                    onChange={(e) => setFontSize(Number(e.target.value))}
                    className="bg-transparent font-semibold text-ink"
                  >
                    <option value={14}>14px</option>
                    <option value={15}>15px</option>
                    <option value={16}>16px</option>
                    <option value={17}>17px</option>
                  </select>
                </label>

                <label className="flex items-center justify-between rounded-lg bg-[var(--bg-inset)] px-2 py-1">
                  <span className="text-ink-muted">行距</span>
                  <select
                    value={lineHeight}
                    onChange={(e) => setLineHeight(Number(e.target.value))}
                    className="bg-transparent font-semibold text-ink"
                  >
                    <option value={1.7}>1.70</option>
                    <option value={1.82}>1.82</option>
                    <option value={1.95}>1.95</option>
                  </select>
                </label>

                <label className="flex items-center justify-between rounded-lg bg-[var(--bg-inset)] px-2 py-1">
                  <span className="text-ink-muted">主题色</span>
                  <input
                    type="color"
                    value={customAccent || theme.accent}
                    onChange={(e) => setCustomAccent(e.target.value)}
                    className="h-4 w-6 cursor-pointer border-0 bg-transparent p-0"
                  />
                </label>
              </div>
            </div>

            {/* Simulated iPhone WeChat Frame */}
            <div className="mx-auto w-full max-w-[375px] overflow-hidden rounded-[34px] border-[6px] border-zinc-900 bg-white shadow-xl dark:border-zinc-800">
              <div
                className={clsx(
                  "flex items-center justify-between px-5 py-2.5 text-[11px] font-semibold",
                  wechatDarkSim ? "bg-[#191919] text-zinc-300" : "bg-white text-zinc-800",
                )}
              >
                <span>9:41</span>
                <div className="h-4 w-20 rounded-pill bg-black" />
                <span>5G · 100%</span>
              </div>
              <div
                className={clsx(
                  "border-b px-4 py-2",
                  wechatDarkSim
                    ? "border-zinc-800 bg-[#191919] text-zinc-100"
                    : "border-zinc-100 bg-white text-zinc-900",
                )}
              >
                <div className="text-base font-bold leading-snug">{title || "未命名标题"}</div>
                <div className="mt-1 text-[11px] text-zinc-400">
                  {author} · 刚刚
                </div>
              </div>
              <div
                className="max-h-[520px] overflow-y-auto"
                dangerouslySetInnerHTML={{ __html: compiledInlineHtml }}
              />
            </div>
          </div>
        )}

        {/* TAB 2: 2.35:1 WECHAT COVER & XHS 3:4 CAROUSEL STUDIO */}
        {rightTab === "cover" && (
          <div className="flex-1 overflow-y-auto p-4 space-y-4">
            <div className="studio-card p-4 space-y-3">
              <div className="flex items-center justify-between">
                <FlipSegmented
                  size="sm"
                  value={coverAspect}
                  onChange={setCoverAspect}
                  options={[
                    { value: "wechat", label: "公众号首图 2.35:1" },
                    { value: "xhs", label: "小红书/抖音 3:4 卡片" },
                  ]}
                />
                <button
                  type="button"
                  onClick={handleExportPosterPng}
                  className="pressable inline-flex items-center gap-1 rounded-pill bg-[var(--acc)] px-3 py-1.5 text-xs font-semibold text-white"
                >
                  <Download className="h-3.5 w-3.5" />
                  <span>导出 PNG 并挂载</span>
                </button>
              </div>

              <div className="grid grid-cols-3 gap-1.5">
                {POSTER_PRESETS.map((p) => (
                  <button
                    key={p.id}
                    type="button"
                    onClick={() => setPosterStyleId(p.id)}
                    className={clsx(
                      "pressable rounded-xl border px-2.5 py-1.5 text-xs font-medium",
                      posterStyleId === p.id
                        ? "border-[var(--acc)] bg-[var(--acc-soft)] text-ink"
                        : "border-[var(--border-hairline)] bg-surface text-ink-secondary",
                    )}
                  >
                    {p.name}
                  </button>
                ))}
              </div>

              <button
                type="button"
                disabled={generatingImg}
                onClick={async () => {
                  setGeneratingImg(true);
                  try {
                    const url = await api.generateImage(
                      `Editorial minimalist illustration for article titled "${title}", clean aesthetic, no text`,
                      "1024x1024",
                    );
                    setCoverBgImage(url);
                    setBlocks((prev) => [
                      {
                        id: `img-${Date.now()}`,
                        type: "image",
                        src: url,
                        text: title,
                      },
                      ...prev,
                    ]);
                    toast.success("AI 配图生成成功，已同步设为封面背景并插入正文首图");
                  } catch (err) {
                    toast.error(unwrapError(err));
                  } finally {
                    setGeneratingImg(false);
                  }
                }}
                className="pressable flex w-full items-center justify-center gap-1.5 rounded-xl border border-[var(--border-hairline)] bg-surface py-2 text-xs font-medium text-ink"
              >
                <Wand2 className="h-3.5 w-3.5 text-[var(--acc)]" />
                <span>{generatingImg ? "正在调用生图模型…" : "调用 Cat API / BYOK AI 生成配图"}</span>
              </button>
            </div>

            {/* Live Poster Render Node */}
            <div className="flex justify-center">
              <div
                ref={posterRef}
                style={{
                  background: coverBgImage
                    ? `linear-gradient(rgba(12,15,24,0.62), rgba(12,15,24,0.78)), url(${coverBgImage}) center/cover`
                    : posterPreset.bg,
                  color: coverBgImage ? "#ffffff" : posterPreset.fg,
                }}
                className={clsx(
                  "relative flex w-full flex-col justify-between overflow-hidden rounded-2xl p-6 shadow-lg",
                  coverAspect === "wechat"
                    ? "aspect-[2.35/1] max-w-[380px]"
                    : "aspect-[3/4] max-w-[310px]",
                )}
              >
                <div className="flex items-center justify-between text-[11px] font-semibold opacity-90">
                  <span
                    style={{ backgroundColor: posterPreset.accent }}
                    className="rounded-pill px-2.5 py-0.5 text-zinc-950 font-bold"
                  >
                    万稿汇精选
                  </span>
                  <span>{author}</span>
                </div>

                <div className="my-auto py-3">
                  <div
                    className={clsx(
                      "font-extrabold leading-tight tracking-tight",
                      coverAspect === "wechat" ? "text-xl line-clamp-2" : "text-2xl line-clamp-4",
                    )}
                  >
                    {title || "输入标题实时渲染高颜值封面"}
                  </div>
                  {subtitle && coverAspect === "xhs" && (
                    <p className="mt-3 line-clamp-3 text-xs opacity-85 leading-relaxed">
                      {subtitle}
                    </p>
                  )}
                </div>

                <div className="flex items-center justify-between border-t border-white/15 pt-2.5 text-[10.5px] opacity-75">
                  <span>AIMedia Studio</span>
                  <span>深度原创 · 严选解读</span>
                </div>
              </div>
            </div>

            {exportedMediaPaths.length > 0 && (
              <div className="studio-card p-3 text-xs">
                <div className="font-semibold text-ink">
                  已就绪本地图集附件 ({exportedMediaPaths.length} 张，发布小红书/抖音自动上传)：
                </div>
                <div className="mt-1 space-y-1 text-[11px] text-ink-muted">
                  {exportedMediaPaths.map((p, i) => (
                    <div key={i} className="truncate font-mono">
                      {p}
                    </div>
                  ))}
                </div>
              </div>
            )}
          </div>
        )}

        {/* TAB 3: 15-PLATFORM ONE-CLICK FISSION */}
        {rightTab === "fission" && (
          <div className="flex-1 overflow-y-auto p-4 space-y-3">
            <button
              type="button"
              disabled={fissioning}
              onClick={handleFissionAllPlatforms}
              className="pressable flex w-full items-center justify-center gap-1.5 rounded-pill bg-[var(--acc)] py-2.5 text-xs font-semibold text-white shadow-sm disabled:opacity-50"
            >
              {fissioning ? (
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
              ) : (
                <Sparkles className="h-3.5 w-3.5" />
              )}
              <span>
                {fissioning ? "正在裂变全平台专属版本…" : "一键裂变国内外 15 平台专属文案"}
              </span>
            </button>

            {activeDoc?.platform_variants?.xhs && (
              <div className="studio-card p-4 space-y-2">
                <div className="text-xs font-bold text-[#FF2442]">
                  小红书 / RedNote 种草笔记版本
                </div>
                <div className="text-[13px] font-semibold text-ink">
                  {activeDoc.platform_variants.xhs.title}
                </div>
                <p className="whitespace-pre-line text-xs text-ink-secondary">
                  {activeDoc.platform_variants.xhs.caption}
                </p>
              </div>
            )}

            {activeDoc?.platform_variants?.toutiao && (
              <div className="studio-card p-4 space-y-1.5">
                <div className="text-xs font-bold text-[#F85959]">今日头条 / 百家号版本</div>
                <div className="text-[13px] font-semibold text-ink">
                  {activeDoc.platform_variants.toutiao.title}
                </div>
                <p className="whitespace-pre-line text-xs text-ink-secondary">
                  {activeDoc.platform_variants.toutiao.body}
                </p>
              </div>
            )}

            {activeDoc?.platform_variants?.zhihu && (
              <div className="studio-card p-4 space-y-1.5">
                <div className="text-xs font-bold text-[#056DE8]">知乎专栏 / B站专栏版本</div>
                <div className="text-[13px] font-semibold text-ink">
                  {activeDoc.platform_variants.zhihu.title}
                </div>
                <p className="whitespace-pre-line text-xs text-ink-secondary">
                  {activeDoc.platform_variants.zhihu.body}
                </p>
              </div>
            )}

            {activeDoc?.platform_variants?.twitter && (
              <div className="studio-card p-4 space-y-1.5">
                <div className="text-xs font-bold text-sky-500">
                  X (Twitter) / Instagram / Facebook 出海矩阵版本
                </div>
                <div className="text-[13px] font-semibold text-ink">
                  {activeDoc.platform_variants.twitter.title}
                </div>
                <p className="whitespace-pre-line text-xs text-ink-secondary">
                  {activeDoc.platform_variants.twitter.body}
                </p>
              </div>
            )}
          </div>
        )}
      </section>
    </div>
  );
}
