import { useEffect, useState } from "react";
import {
  Copy,
  DownloadCloud,
  GitBranch,
  History,
  Plus,
  RotateCcw,
  Save,
  ShieldCheck,
  Sparkles,
  Trash2,
} from "lucide-react";
import { clsx } from "clsx";
import { toast } from "sonner";
import {
  api,
  unwrapError,
  type SkillRevisionView,
  type SkillView,
} from "@/lib/api";
import { FlipSegmented } from "@/components/ui/FlipSegmented";

interface SkillCenterViewProps {
  skills: SkillView[];
  onSkillsChange: () => Promise<void>;
}

const STARTER_SKILL_MD = `---
name: 我的专属评论员文风
slug: my-signature-column
category: rewrite
version: 1.0.0
theme_id: t1
variables: stance=客观犀利|评论立场; length=1500字|目标字数
description: 自定义文风改写 Skill，严格保持短句快节奏与真实案例拆解。
---
你是一位坚持独立调查与一线体验的专栏作者。请遵循以下原则改写输入素材：
1. 开篇第一段直接抛出最具反差的具体事实或账单数字，不写铺垫废话。
2. 全文禁用“赋能、抓手、值得注意的是、总而言之”等套话。
3. 每个核心论点配套一组双列对比卡片（infoGrid）或一句话金句（quote）。

## Examples
真正杀死旧模式的从来不是发布会上漂亮的 PPT，而是普通用户算完账后默默关掉的续费开关。
`;

export function SkillCenterView({ skills, onSkillsChange }: SkillCenterViewProps) {
  const [filter, setFilter] = useState<"all" | "builtin" | "custom" | "github">("all");
  const [selected, setSelected] = useState<SkillView | null>(skills[0] ?? null);
  const [editorMd, setEditorMd] = useState(skills[0]?.raw_markdown ?? STARTER_SKILL_MD);
  const [revisions, setRevisions] = useState<SkillRevisionView[]>([]);
  const [saving, setSaving] = useState(false);

  // GitHub Downloader Modal
  const [showGithubModal, setShowGithubModal] = useState(false);
  const [githubUrl, setGithubUrl] = useState("");
  const [installingGh, setInstallingGh] = useState(false);

  // AI Sample-to-Style Cloner Modal
  const [showCloneModal, setShowCloneModal] = useState(false);
  const [cloneName, setCloneName] = useState("我的个人代表作文风");
  const [sample1, setSample1] = useState("");
  const [sample2, setSample2] = useState("");
  const [extractingStyle, setExtractingStyle] = useState(false);

  useEffect(() => {
    if (!selected && skills.length > 0) {
      setSelected(skills[0] ?? null);
      setEditorMd(skills[0]?.raw_markdown ?? STARTER_SKILL_MD);
    }
  }, [skills, selected]);

  useEffect(() => {
    if (!selected) return;
    api
      .listSkillRevisions(selected.id)
      .then(setRevisions)
      .catch(() => setRevisions([]));
  }, [selected]);

  const filteredSkills = skills.filter((s) =>
    filter === "all" ? true : s.source_kind === filter,
  );

  const handleSelectSkill = (s: SkillView) => {
    setSelected(s);
    setEditorMd(s.raw_markdown);
  };

  const handleSaveSkill = async (asClone = false) => {
    setSaving(true);
    try {
      const mdToSave = asClone
        ? editorMd.replace(/slug:\s*([^\n]+)/, `slug: $1-custom-${Date.now().toString().slice(-4)}`)
        : editorMd;
      const saved = await api.saveCustomSkill(
        asClone ? null : selected?.source_kind === "custom" ? selected.id : null,
        mdToSave,
        asClone ? "从现有 Skill 克隆自定义版本" : "在 Skill Studio 更新保存",
      );
      await onSkillsChange();
      setSelected(saved);
      setEditorMd(saved.raw_markdown);
      const revs = await api.listSkillRevisions(saved.id);
      setRevisions(revs);
      toast.success(asClone ? "已克隆为你的专属可编辑 Skill" : "自定义 Skill 已保存并生成版本快照");
    } catch (err) {
      toast.error(unwrapError(err));
    } finally {
      setSaving(false);
    }
  };

  const handleInstallGithub = async () => {
    setInstallingGh(true);
    try {
      const installed = await api.installGithubSkill(githubUrl);
      await onSkillsChange();
      if (installed[0]) {
        setSelected(installed[0]);
        setEditorMd(installed[0].raw_markdown);
      }
      setShowGithubModal(false);
      setGithubUrl("");
      toast.success(`已从 GitHub 安全沙箱校验并安装 ${installed.length} 个 Skill`);
    } catch (err) {
      toast.error(unwrapError(err));
    } finally {
      setInstallingGh(false);
    }
  };

  const handleExtractStyle = async () => {
    setExtractingStyle(true);
    try {
      const created = await api.extractStyleSkill(
        cloneName,
        [sample1, sample2].filter((s) => s.trim().length > 0),
      );
      await onSkillsChange();
      setSelected(created);
      setEditorMd(created.raw_markdown);
      setShowCloneModal(false);
      toast.success(`已从你的代表作提炼生成专属「${created.name}」Skill！`);
    } catch (err) {
      toast.error(unwrapError(err));
    } finally {
      setExtractingStyle(false);
    }
  };

  return (
    <div className="flex h-full flex-col overflow-hidden">
      {/* Top Toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--border-hairline)] px-6 py-3">
        <div className="flex items-center gap-3">
          <FlipSegmented
            size="sm"
            value={filter}
            onChange={setFilter}
            options={[
              { value: "all", label: "全部 Skills", badge: skills.length },
              { value: "builtin", label: "官方内置" },
              { value: "custom", label: "我的自定义" },
              { value: "github", label: "GitHub 安装" },
            ]}
          />
          <span className="hidden items-center gap-1 text-[11.5px] text-emerald-600 lg:inline-flex dark:text-emerald-400">
            <ShieldCheck className="h-3.5 w-3.5" />
            纯声明式 SKILL.md 沙箱（零任意脚本执行）
          </span>
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setShowCloneModal(true)}
            className="pressable inline-flex items-center gap-1.5 rounded-pill bg-surface px-3.5 py-1.5 text-xs font-medium text-ink border border-[var(--border-hairline)]"
          >
            <Sparkles className="h-3.5 w-3.5 text-[var(--acc)]" />
            <span>样文反推我的文风</span>
          </button>

          <button
            type="button"
            onClick={() => setShowGithubModal(true)}
            className="pressable inline-flex items-center gap-1.5 rounded-pill bg-surface px-3.5 py-1.5 text-xs font-medium text-ink border border-[var(--border-hairline)]"
          >
            <DownloadCloud className="h-3.5 w-3.5 text-sky-500" />
            <span>从 GitHub 下载 Skill</span>
          </button>

          <button
            type="button"
            onClick={() => {
              setSelected(null);
              setEditorMd(STARTER_SKILL_MD);
              setRevisions([]);
            }}
            className="pressable inline-flex items-center gap-1.5 rounded-pill bg-[var(--acc)] px-3.5 py-1.5 text-xs font-semibold text-white shadow-sm"
          >
            <Plus className="h-3.5 w-3.5" />
            <span>新建自定义 Skill</span>
          </button>
        </div>
      </div>

      {/* Main Studio Grid */}
      <div className="grid min-h-0 flex-1 grid-cols-12">
        {/* Left List */}
        <aside className="col-span-4 overflow-y-auto border-r border-[var(--border-hairline)] p-4 space-y-2.5">
          {filteredSkills.map((sk) => {
            const active = selected?.id === sk.id;
            return (
              <div
                key={sk.id}
                onClick={() => handleSelectSkill(sk)}
                className={clsx(
                  "studio-card studio-card-interactive p-4",
                  active && "ring-2 ring-[var(--acc)] border-[var(--acc)]",
                )}
              >
                <div className="flex items-start justify-between gap-2">
                  <div className="font-semibold text-[13.5px] text-ink">{sk.name}</div>
                  <span className="shrink-0 rounded-pill bg-[var(--bg-inset)] px-2 py-0.5 text-[10.5px] font-semibold text-ink-secondary">
                    {sk.source_kind === "builtin"
                      ? "官方内置"
                      : sk.source_kind === "github"
                        ? "GitHub"
                        : "自定义"}
                  </span>
                </div>
                <p className="mt-1 line-clamp-2 text-xs text-ink-secondary">
                  {sk.description}
                </p>
                <div className="mt-2.5 flex items-center justify-between text-[11px] text-ink-muted">
                  <span>
                    {sk.category} · v{sk.version}
                  </span>
                  {sk.commit_sha && (
                    <span className="inline-flex items-center gap-1 font-mono">
                      <GitBranch className="h-3 w-3" /> {sk.commit_sha.slice(0, 7)}
                    </span>
                  )}
                </div>
              </div>
            );
          })}
        </aside>

        {/* Right Editor & Revision Rollback */}
        <section className="col-span-8 flex flex-col overflow-hidden bg-paper">
          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-hairline)] px-6 py-3">
            <div>
              <div className="text-sm font-semibold text-ink">
                {selected ? selected.name : "新建自定义 SKILL.md"}
              </div>
              <div className="text-[11px] text-ink-muted">
                {selected?.sha256
                  ? `SHA-256 完整性指纹: ${selected.sha256.slice(0, 20)}…`
                  : "编辑 YAML 元数据、自定义变量与核心改写指令"}
              </div>
            </div>

            <div className="flex items-center gap-2">
              {selected?.source_kind === "github" && selected.repo_url && (
                <button
                  type="button"
                  onClick={async () => {
                    try {
                      const target = selected.repo_subpath
                        ? `${selected.repo_url}/tree/${selected.branch}/${selected.repo_subpath}`
                        : selected.repo_url;
                      await api.installGithubSkill(target);
                      await onSkillsChange();
                      toast.success("已从上游 GitHub 仓库拉取并检查最新版本");
                    } catch (err) {
                      toast.error(unwrapError(err));
                    }
                  }}
                  className="pressable inline-flex items-center gap-1 rounded-pill bg-surface px-3 py-1.5 text-xs font-medium text-ink border border-[var(--border-hairline)]"
                >
                  <DownloadCloud className="h-3.5 w-3.5 text-sky-500" />
                  <span>检查 GitHub 更新</span>
                </button>
              )}

              {selected?.source_kind === "builtin" ? (
                <button
                  type="button"
                  disabled={saving}
                  onClick={() => handleSaveSkill(true)}
                  className="pressable inline-flex items-center gap-1.5 rounded-pill bg-[var(--acc)] px-4 py-1.5 text-xs font-semibold text-white shadow-sm"
                >
                  <Copy className="h-3.5 w-3.5" />
                  <span>克隆为自定义可编辑副本</span>
                </button>
              ) : (
                <>
                  {selected && (
                    <button
                      type="button"
                      onClick={async () => {
                        try {
                          await api.deleteSkill(selected.id);
                          setSelected(null);
                          await onSkillsChange();
                          toast.success("已删除该 Skill");
                        } catch (err) {
                          toast.error(unwrapError(err));
                        }
                      }}
                      className="pressable inline-flex items-center gap-1 rounded-pill px-3 py-1.5 text-xs text-rose-500 hover:bg-rose-500/10"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                      <span>删除</span>
                    </button>
                  )}
                  <button
                    type="button"
                    disabled={saving}
                    onClick={() => handleSaveSkill(false)}
                    className="pressable inline-flex items-center gap-1.5 rounded-pill bg-[var(--acc)] px-4 py-1.5 text-xs font-semibold text-white shadow-sm"
                  >
                    <Save className="h-3.5 w-3.5" />
                    <span>{saving ? "保存中…" : "保存 SKILL.md"}</span>
                  </button>
                </>
              )}
            </div>
          </div>

          <div className="grid min-h-0 flex-1 grid-cols-12">
            <div className="col-span-8 flex flex-col border-r border-[var(--border-hairline)]">
              <textarea
                value={editorMd}
                onChange={(e) => setEditorMd(e.target.value)}
                spellCheck={false}
                className="h-full w-full resize-none bg-transparent p-5 font-mono text-xs leading-relaxed text-ink focus:outline-none"
              />
            </div>

            {/* Variables Preview & Immutable Revision Time Machine */}
            <div className="col-span-4 overflow-y-auto p-4 space-y-5">
              {selected && selected.variables.length > 0 && (
                <div>
                  <h4 className="text-xs font-semibold text-ink">已识别动态表单变量</h4>
                  <div className="mt-2 space-y-1.5">
                    {selected.variables.map((v) => (
                      <div
                        key={v.key}
                        className="rounded-xl bg-[var(--bg-inset)] px-3 py-2 text-xs"
                      >
                        <div className="font-medium text-ink">{v.label}</div>
                        <div className="text-[11px] text-ink-muted">
                          键名 `{v.key}` · 默认值：{v.default_value}
                        </div>
                      </div>
                    ))}
                  </div>
                </div>
              )}

              <div>
                <div className="flex items-center gap-1.5 text-xs font-semibold text-ink">
                  <History className="h-3.5 w-3.5 text-[var(--acc)]" />
                  <span>Skill 版本快照与回滚 ({revisions.length})</span>
                </div>
                <div className="mt-2 space-y-2">
                  {revisions.map((rev) => (
                    <div
                      key={rev.id}
                      className="rounded-xl border border-[var(--border-hairline)] bg-surface p-2.5 text-xs"
                    >
                      <div className="flex items-center justify-between">
                        <span className="font-semibold text-ink">v{rev.version}</span>
                        <button
                          type="button"
                          onClick={async () => {
                            if (!selected) return;
                            try {
                              const rolled = await api.rollbackSkillRevision(
                                selected.id,
                                rev.id,
                              );
                              await onSkillsChange();
                              setSelected(rolled);
                              setEditorMd(rolled.raw_markdown);
                              toast.success(`已回滚至版本 v${rev.version}`);
                            } catch (err) {
                              toast.error(unwrapError(err));
                            }
                          }}
                          className="pressable inline-flex items-center gap-1 text-[11px] font-medium text-[var(--acc)]"
                        >
                          <RotateCcw className="h-3 w-3" />
                          <span>回滚</span>
                        </button>
                      </div>
                      <div className="mt-1 text-[11px] text-ink-secondary">{rev.note}</div>
                      <div className="mt-0.5 text-[10px] text-ink-muted">
                        {rev.created_at.slice(0, 16).replace("T", " ")}
                      </div>
                    </div>
                  ))}
                </div>
              </div>
            </div>
          </div>
        </section>
      </div>

      {/* GitHub Skill Downloader Modal */}
      {showGithubModal && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/35 p-4 backdrop-blur-[3px]"
          onClick={() => setShowGithubModal(false)}
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="liquid-glass w-full max-w-lg rounded-modal p-6 space-y-4"
          >
            <h3 className="text-base font-semibold text-ink">从 GitHub 仓库一键安装 Skills</h3>
            <p className="text-xs text-ink-secondary">
              支持直接输入 `owner/repo`、GitHub 子目录链接（`https://github.com/owner/repo/tree/main/skills/...`）或单个 `SKILL.md` 链接。Rust 沙箱会自动做 Zip-Slip 路径防护与 SHA-256 指纹锁定。
            </p>
            <input
              value={githubUrl}
              onChange={(e) => setGithubUrl(e.target.value)}
              placeholder="例如 anthropics/skills 或 https://github.com/owner/repo/tree/main/my-skill"
              className="w-full rounded-xl border border-[var(--border-hairline)] bg-surface px-3.5 py-2.5 text-xs text-ink"
            />
            <div className="flex flex-wrap gap-1.5 text-[11px]">
              <span className="text-ink-muted">快捷填入示例：</span>
              <button
                type="button"
                onClick={() => setGithubUrl("anthropics/skills/skills/doc-coauthoring")}
                className="rounded-pill bg-[var(--bg-inset)] px-2.5 py-0.5 text-ink-secondary hover:text-ink"
              >
                anthropics/skills (doc-coauthoring)
              </button>
            </div>
            <div className="flex justify-end gap-2 pt-2">
              <button
                type="button"
                onClick={() => setShowGithubModal(false)}
                className="pressable rounded-pill px-4 py-1.5 text-xs text-ink-secondary"
              >
                取消
              </button>
              <button
                type="button"
                disabled={installingGh || !githubUrl.trim()}
                onClick={handleInstallGithub}
                className="pressable rounded-pill bg-[var(--acc)] px-5 py-1.5 text-xs font-semibold text-white disabled:opacity-50"
              >
                {installingGh ? "正在沙箱拉取校验…" : "安全拉取并安装"}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Sample-to-Style AI Cloner Modal */}
      {showCloneModal && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/35 p-4 backdrop-blur-[3px]"
          onClick={() => setShowCloneModal(false)}
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="liquid-glass w-full max-w-xl rounded-modal p-6 space-y-4"
          >
            <h3 className="text-base font-semibold text-ink">
              AI 个人文风克隆器（从你的历史爆文反推 SKILL.md）
            </h3>
            <p className="text-xs text-ink-secondary">
              粘贴 1–2 篇你自己满意的历史文章，AI 将自动解构你的句式长短节奏、开篇钩子特征与惯用过渡语，生成专属改写 Skill。
            </p>
            <div>
              <label className="mb-1 block text-xs text-ink-secondary">新文风 Skill 名称</label>
              <input
                value={cloneName}
                onChange={(e) => setCloneName(e.target.value)}
                className="w-full rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-2 text-xs text-ink"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs text-ink-secondary">代表作样文 1（必填，50字以上）</label>
              <textarea
                rows={4}
                value={sample1}
                onChange={(e) => setSample1(e.target.value)}
                placeholder="粘贴你之前写过的真实公众号文章段落…"
                className="w-full rounded-xl border border-[var(--border-hairline)] bg-surface p-3 text-xs text-ink"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs text-ink-secondary">代表作样文 2（可选，多篇对比更精准）</label>
              <textarea
                rows={3}
                value={sample2}
                onChange={(e) => setSample2(e.target.value)}
                placeholder="可选：粘贴第二篇代表作段落…"
                className="w-full rounded-xl border border-[var(--border-hairline)] bg-surface p-3 text-xs text-ink"
              />
            </div>
            <div className="flex justify-end gap-2 pt-1">
              <button
                type="button"
                onClick={() => setShowCloneModal(false)}
                className="pressable rounded-pill px-4 py-1.5 text-xs text-ink-secondary"
              >
                取消
              </button>
              <button
                type="button"
                disabled={extractingStyle}
                onClick={handleExtractStyle}
                className="pressable rounded-pill bg-[var(--acc)] px-5 py-1.5 text-xs font-semibold text-white disabled:opacity-50"
              >
                {extractingStyle ? "正在解构文风并生成 SKILL.md…" : "一键提炼生成"}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
