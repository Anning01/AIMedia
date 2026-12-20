import React, { useEffect, useMemo, useState } from "react";
import {
  Blocks,
  Command,
  FileEdit,
  KeyRound,
  Moon,
  Radio,
  RefreshCw,
  Send,
  Sun,
  Workflow,
} from "lucide-react";
import { clsx } from "clsx";

export type NavTab = "radar" | "studio" | "skills" | "matrix" | "automation" | "models";

interface CommandItem {
  id: string;
  title: string;
  subtitle: string;
  icon: React.ReactNode;
  action: () => void;
}

interface CommandPaletteProps {
  open: boolean;
  onClose: () => void;
  onSelectTab: (tab: NavTab) => void;
  onRefreshFeeds: () => void;
  onNewDocument: () => void;
  isDark: boolean;
  onToggleTheme: () => void;
}

export function CommandPalette({
  open,
  onClose,
  onSelectTab,
  onRefreshFeeds,
  onNewDocument,
  isDark,
  onToggleTheme,
}: CommandPaletteProps) {
  const [query, setQuery] = useState("");
  const [selectedIdx, setSelectedIdx] = useState(0);

  const items: CommandItem[] = useMemo(
    () => [
      {
        id: "nav-radar",
        title: "前往：多渠道资讯与广播雷达",
        subtitle: "浏览 RSS 订阅、7×24 实时广播、全网热榜与同事件聚类",
        icon: <Radio className="h-4 w-4 text-emerald-500" />,
        action: () => onSelectTab("radar"),
      },
      {
        id: "act-refresh-rss",
        title: "立即并发刷新全部 RSS 与热榜广播源",
        subtitle: "调用 Rust 异步抓取引擎提取正文并更新热点聚类",
        icon: <RefreshCw className="h-4 w-4 text-sky-500" />,
        action: () => onRefreshFeeds(),
      },
      {
        id: "nav-studio",
        title: "前往：自由改写与微信专业排版工作台",
        subtitle: "多源融合改写、段落红绿 Diff 审批、24+ 微信主题与套图工坊",
        icon: <FileEdit className="h-4 w-4 text-violet-500" />,
        action: () => onSelectTab("studio"),
      },
      {
        id: "act-new-doc",
        title: "新建空白创作文稿",
        subtitle: "开启一篇全新的公众号长文或多平台裂变母稿",
        icon: <FileEdit className="h-4 w-4 text-amber-500" />,
        action: () => {
          onNewDocument();
          onSelectTab("studio");
        },
      },
      {
        id: "nav-skills",
        title: "前往：Skills 工坊与 GitHub 下载器",
        subtitle: "管理声明式 SKILL.md、样文反推个人文风或从 GitHub 一键安装 Skill",
        icon: <Blocks className="h-4 w-4 text-pink-500" />,
        action: () => onSelectTab("skills"),
      },
      {
        id: "nav-matrix",
        title: "前往：15 平台账号隔离矩阵与发布队列",
        subtitle: "独立 Chrome CDP 会话管理、公众号草稿箱与国内外 15 平台分发",
        icon: <Send className="h-4 w-4 text-indigo-500" />,
        action: () => onSelectTab("matrix"),
      },
      {
        id: "nav-automation",
        title: "前往：无人值守自动化流水线",
        subtitle: "配置 RSS/关键词监控 → Skill 改写 → 微信排版 → 定时错峰投递",
        icon: <Workflow className="h-4 w-4 text-cyan-500" />,
        action: () => onSelectTab("automation"),
      },
      {
        id: "nav-models",
        title: "前往：Cat API 零信任授权与 BYOK 模型网关",
        subtitle: "6 位本机配对码安全授权、子 Key 限额与自定义 OpenAI/Claude/Ollama 路由",
        icon: <KeyRound className="h-4 w-4 text-orange-500" />,
        action: () => onSelectTab("models"),
      },
      {
        id: "act-theme",
        title: isDark ? "切换至温润稿纸浅色模式" : "切换至微光石板深色模式",
        subtitle: "Apple HIG 双主题即时平滑过渡",
        icon: isDark ? (
          <Sun className="h-4 w-4 text-amber-400" />
        ) : (
          <Moon className="h-4 w-4 text-slate-500" />
        ),
        action: () => onToggleTheme(),
      },
    ],
    [isDark, onNewDocument, onRefreshFeeds, onSelectTab, onToggleTheme],
  );

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return items;
    return items.filter(
      (i) => i.title.toLowerCase().includes(q) || i.subtitle.toLowerCase().includes(q),
    );
  }, [items, query]);

  useEffect(() => {
    setSelectedIdx(0);
  }, [query, open]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        if (open) onClose();
      }
      if (!open) return;
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      } else if (e.key === "ArrowDown") {
        e.preventDefault();
        setSelectedIdx((i) => (filtered.length ? (i + 1) % filtered.length : 0));
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setSelectedIdx((i) =>
          filtered.length ? (i - 1 + filtered.length) % filtered.length : 0,
        );
      } else if (e.key === "Enter" && filtered[selectedIdx]) {
        e.preventDefault();
        filtered[selectedIdx].action();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, filtered, selectedIdx, onClose]);

  if (!open) return null;

  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center bg-black/30 pt-[13vh] backdrop-blur-[3px] animate-in fade-in duration-150"
      onClick={onClose}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="liquid-glass w-full max-w-[560px] overflow-hidden rounded-modal animate-in zoom-in-95 duration-200"
      >
        <div className="flex items-center gap-2.5 border-b border-[var(--border-hairline)] px-4 py-3">
          <Command className="h-4 w-4 text-ink-muted" />
          <input
            autoFocus
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="输入命令、跳转工作台或执行快捷操作…"
            className="w-full bg-transparent text-sm text-ink placeholder:text-ink-muted focus:outline-none"
          />
          <kbd className="rounded bg-black/5 px-1.5 py-0.5 text-[11px] text-ink-muted dark:bg-white/10">
            ESC
          </kbd>
        </div>

        <div className="max-h-[360px] overflow-y-auto p-2">
          {filtered.length === 0 ? (
            <div className="py-8 text-center text-xs text-ink-muted">没有匹配的快捷指令</div>
          ) : (
            filtered.map((item, idx) => (
              <button
                key={item.id}
                type="button"
                onMouseEnter={() => setSelectedIdx(idx)}
                onClick={() => {
                  item.action();
                  onClose();
                }}
                className={clsx(
                  "flex w-full items-center gap-3 rounded-xl px-3 py-2.5 text-left pressable",
                  idx === selectedIdx
                    ? "bg-[var(--acc-soft)] text-ink"
                    : "text-ink-secondary hover:bg-black/5 dark:hover:bg-white/5",
                )}
              >
                <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-surface shadow-sm border border-[var(--border-hairline)]">
                  {item.icon}
                </div>
                <div className="min-w-0 flex-1">
                  <div className="truncate text-[13px] font-medium text-ink">{item.title}</div>
                  <div className="truncate text-[11.5px] text-ink-muted">{item.subtitle}</div>
                </div>
              </button>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
