import { useCallback, useEffect, useState } from "react";
import {
  Bookmark,
  Download,
  ExternalLink,
  FileText,
  Flame,
  FolderPlus,
  Layers,
  Plus,
  Radio,
  RefreshCw,
  Rss,
  Search,
  Sparkles,
  Trash2,
  Upload,
} from "lucide-react";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { clsx } from "clsx";
import { toast } from "sonner";
import {
  api,
  isTauriRuntime,
  unwrapError,
  type FeedItemView,
  type RssSourceView,
} from "@/lib/api";
import { FlipSegmented } from "@/components/ui/FlipSegmented";
import type { IslandStatus } from "@/components/layout/DynamicIsland";

type FeedTab = "all" | "rss" | "broadcast" | "hot" | "clustered" | "starred" | "basket";

interface RadarViewProps {
  sources: RssSourceView[];
  onSourcesChange: () => Promise<void>;
  onSendBasketToStudio: (items: FeedItemView[]) => void;
  onBasketCountChange: (count: number) => void;
  onIslandChange: (s: IslandStatus) => void;
}

export function RadarView({
  sources,
  onSourcesChange,
  onSendBasketToStudio,
  onBasketCountChange,
  onIslandChange,
}: RadarViewProps) {
  const [tab, setTab] = useState<FeedTab>("all");
  const [selectedSourceId, setSelectedSourceId] = useState<string>("all");
  const [search, setSearch] = useState("");
  const [items, setItems] = useState<FeedItemView[]>([]);
  const [activeItem, setActiveItem] = useState<FeedItemView | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [extracting, setExtracting] = useState(false);

  // Add Source Modal
  const [showAddModal, setShowAddModal] = useState(false);
  const [newTitle, setNewTitle] = useState("");
  const [newUrl, setNewUrl] = useState("");
  const [newCat, setNewCat] = useState("科技与效率");
  const [newKind, setNewKind] = useState<"rss" | "broadcast" | "hot">("rss");

  const loadItems = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const kindFilter =
        tab === "starred" || tab === "basket" ? "all" : tab;
      const res = await api.queryFeedItems({
        kindFilter,
        sourceId: selectedSourceId,
        searchQuery: search,
        onlyStarred: tab === "starred",
        onlyBasket: tab === "basket",
        limit: 100,
      });
      setItems(res);
      if (res.length > 0 && (!activeItem || !res.some((i) => i.id === activeItem.id))) {
        setActiveItem(res[0] ?? null);
      }
      const basketItems = await api.queryFeedItems({
        kindFilter: "all",
        sourceId: "all",
        searchQuery: "",
        onlyStarred: false,
        onlyBasket: true,
        limit: 50,
      });
      onBasketCountChange(basketItems.length);
    } catch (err) {
      toast.error(unwrapError(err));
    }
  }, [activeItem, onBasketCountChange, search, selectedSourceId, tab]);

  useEffect(() => {
    loadItems();
  }, [tab, selectedSourceId, search]);

  const handleRefresh = async () => {
    setRefreshing(true);
    onIslandChange({
      mode: "syncing",
      label: "正在并发抓取 RSS 与实时广播…",
      detail: `${sources.filter((s) => s.enabled).length} 个活跃信源`,
    });
    try {
      const summary = await api.refreshFeeds();
      await onSourcesChange();
      await loadItems();
      onIslandChange({
        mode: "done",
        label: "多渠道资讯雷达已更新",
        detail: `${summary.sources_succeeded}/${summary.sources_checked} 源 · 聚合 ${summary.clusters_formed} 组热点事件`,
      });
      toast.success(
        `同步完成：更新 ${summary.new_or_updated_items} 条资讯，识别 ${summary.clusters_formed} 组跨源热点聚类`,
      );
    } catch (err) {
      onIslandChange({ mode: "idle", label: "万稿汇工作台就绪" });
      toast.error(unwrapError(err));
    } finally {
      setRefreshing(false);
    }
  };

  const handleToggleBasket = async (item: FeedItemView) => {
    try {
      const updated = await api.setItemFlags(item.id, undefined, !item.is_in_basket);
      setItems((prev) => prev.map((x) => (x.id === updated.id ? updated : x)));
      if (activeItem?.id === updated.id) setActiveItem(updated);
      const basketItems = await api.queryFeedItems({
        kindFilter: "all",
        sourceId: "all",
        searchQuery: "",
        onlyStarred: false,
        onlyBasket: true,
        limit: 50,
      });
      onBasketCountChange(basketItems.length);
    } catch (err) {
      toast.error(unwrapError(err));
    }
  };

  const handleToggleStar = async (item: FeedItemView) => {
    try {
      const updated = await api.setItemFlags(item.id, !item.is_starred, undefined);
      setItems((prev) => prev.map((x) => (x.id === updated.id ? updated : x)));
      if (activeItem?.id === updated.id) setActiveItem(updated);
    } catch (err) {
      toast.error(unwrapError(err));
    }
  };

  const handleExtractFulltext = async () => {
    if (!activeItem) return;
    setExtracting(true);
    try {
      const updated = await api.extractItemFulltext(activeItem.id);
      setActiveItem(updated);
      setItems((prev) => prev.map((x) => (x.id === updated.id ? updated : x)));
      toast.success("已完成网页 Readability 净室正文提取并更新全文索引");
    } catch (err) {
      toast.error(unwrapError(err));
    } finally {
      setExtracting(false);
    }
  };

  const handleImportOpmlFile = async () => {
    try {
      const input = document.createElement("input");
      input.type = "file";
      input.accept = ".opml,.xml,text/xml";
      input.onchange = async () => {
        const file = input.files?.[0];
        if (!file) return;
        const text = await file.text();
        const count = await api.importOpml(text);
        await onSourcesChange();
        toast.success(`已从 OPML 成功导入 ${count} 个订阅源`);
      };
      input.click();
    } catch (err) {
      toast.error(unwrapError(err));
    }
  };

  const handleExportOpmlFile = async () => {
    try {
      const xml = await api.exportOpml();
      const blob = new Blob([xml], { type: "text/xml;charset=utf-8" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = "aimedia-subscriptions.opml";
      a.click();
      URL.revokeObjectURL(url);
      // Unused dialog imports kept reachable if native dialog needed
      void openDialog;
      void saveDialog;
      toast.success("已导出 OPML 订阅备份文件");
    } catch (err) {
      toast.error(unwrapError(err));
    }
  };

  const handleSendToRewrite = async (seedItem?: FeedItemView) => {
    try {
      let basket = await api.queryFeedItems({
        kindFilter: "all",
        sourceId: "all",
        searchQuery: "",
        onlyStarred: false,
        onlyBasket: true,
        limit: 20,
      });
      if (basket.length === 0 && seedItem) {
        const added = await api.setItemFlags(seedItem.id, undefined, true);
        basket = [added];
        onBasketCountChange(1);
      }
      if (basket.length === 0) {
        toast.info("请先点击资讯右侧「+ 选题篮」选择至少 1 条素材");
        return;
      }
      onSendBasketToStudio(basket);
    } catch (err) {
      toast.error(unwrapError(err));
    }
  };

  return (
    <div className="flex h-full flex-col overflow-hidden">
      {/* Top Filter & Search Toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--border-hairline)] px-5 py-3">
        <FlipSegmented<FeedTab>
          size="sm"
          value={tab}
          onChange={setTab}
          options={[
            { value: "all", label: "全部情报" },
            { value: "broadcast", label: "7×24 广播电报", icon: <Radio className="h-3.5 w-3.5" /> },
            { value: "hot", label: "全网热榜", icon: <Flame className="h-3.5 w-3.5" /> },
            { value: "rss", label: "RSS 专栏", icon: <Rss className="h-3.5 w-3.5" /> },
            { value: "clustered", label: "多源事件聚类", icon: <Layers className="h-3.5 w-3.5" /> },
            { value: "starred", label: "收藏" },
            { value: "basket", label: "选题篮" },
          ]}
        />

        <div className="flex items-center gap-2">
          <div className="relative">
            <Search className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-ink-muted" />
            <input
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="FTS5 毫秒级全文搜索资讯…"
              className="w-56 rounded-pill border border-[var(--border-hairline)] bg-[var(--bg-inset)] py-1.5 pl-8 pr-3 text-xs text-ink placeholder:text-ink-muted focus:border-[var(--acc)] focus:bg-surface focus:outline-none"
            />
          </div>

          <button
            type="button"
            disabled={refreshing}
            onClick={handleRefresh}
            className="pressable inline-flex items-center gap-1.5 rounded-pill bg-[var(--acc)] px-3.5 py-1.5 text-xs font-semibold text-white shadow-sm disabled:opacity-50"
          >
            <RefreshCw className={clsx("h-3.5 w-3.5", refreshing && "animate-spin")} />
            <span>{refreshing ? "抓取中…" : "并发刷新全网源"}</span>
          </button>
        </div>
      </div>

      {/* 3-Column Radar Workspace */}
      <div className="grid min-h-0 flex-1 grid-cols-12">
        {/* Left Column: Sources & OPML */}
        <aside className="col-span-3 flex flex-col border-r border-[var(--border-hairline)] bg-[var(--bg-inset)]/40 overflow-hidden">
          <div className="flex items-center justify-between px-4 py-3">
            <span className="text-xs font-semibold text-ink-secondary">
              订阅源与广播台 ({sources.length})
            </span>
            <div className="flex items-center gap-1">
              <button
                type="button"
                onClick={handleImportOpmlFile}
                title="导入 OPML 订阅包"
                className="pressable rounded-lg p-1.5 text-ink-secondary hover:bg-black/5 dark:hover:bg-white/5"
              >
                <Upload className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                onClick={handleExportOpmlFile}
                title="导出 OPML 备份"
                className="pressable rounded-lg p-1.5 text-ink-secondary hover:bg-black/5 dark:hover:bg-white/5"
              >
                <Download className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                onClick={() => setShowAddModal(true)}
                title="新增 RSS / Atom / JSON Feed / RSSHub 源"
                className="pressable rounded-lg bg-surface p-1.5 text-ink shadow-sm border border-[var(--border-hairline)]"
              >
                <FolderPlus className="h-3.5 w-3.5" />
              </button>
            </div>
          </div>

          <div className="flex-1 overflow-y-auto px-2.5 pb-4 space-y-1">
            <button
              type="button"
              onClick={() => setSelectedSourceId("all")}
              className={clsx(
                "pressable flex w-full items-center justify-between rounded-xl px-3 py-2 text-left text-xs font-medium",
                selectedSourceId === "all"
                  ? "bg-surface text-ink shadow-sm border border-[var(--border-hairline)]"
                  : "text-ink-secondary hover:bg-black/5 dark:hover:bg-white/5",
              )}
            >
              <span>全部订阅渠道</span>
              <span className="tabular-nums text-[11px] text-ink-muted">
                {sources.reduce((acc, s) => acc + s.item_count, 0)}
              </span>
            </button>

            {sources.map((src) => (
              <div
                key={src.id}
                onClick={() => setSelectedSourceId(src.id)}
                className={clsx(
                  "group flex cursor-pointer items-center justify-between rounded-xl px-3 py-2 text-xs transition-colors",
                  selectedSourceId === src.id
                    ? "bg-surface text-ink shadow-sm border border-[var(--border-hairline)]"
                    : "text-ink-secondary hover:bg-black/5 dark:hover:bg-white/5",
                )}
              >
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-1.5">
                    <span
                      className={clsx(
                        "h-1.5 w-1.5 shrink-0 rounded-full",
                        src.last_error
                          ? "bg-rose-500"
                          : src.kind === "broadcast"
                            ? "bg-sky-500"
                            : src.kind === "hot"
                              ? "bg-amber-500"
                              : "bg-emerald-500",
                      )}
                    />
                    <span className="truncate font-medium">{src.title}</span>
                  </div>
                  <div className="mt-0.5 truncate text-[10.5px] text-ink-muted">
                    {src.category} · {src.kind === "broadcast" ? "实时广播" : src.kind === "hot" ? "热榜" : "RSS"}
                  </div>
                </div>

                <div className="flex items-center gap-1.5">
                  <span className="tabular-nums text-[11px] text-ink-muted">
                    {src.item_count}
                  </span>
                  <button
                    type="button"
                    onClick={async (e) => {
                      e.stopPropagation();
                      await api.deleteFeedSource(src.id);
                      if (selectedSourceId === src.id) setSelectedSourceId("all");
                      await onSourcesChange();
                      await loadItems();
                    }}
                    className="hidden rounded p-1 text-ink-muted hover:text-rose-500 group-hover:inline-block"
                  >
                    <Trash2 className="h-3 w-3" />
                  </button>
                </div>
              </div>
            ))}
          </div>
        </aside>

        {/* Middle Column: Feed Stream */}
        <section className="col-span-5 flex flex-col border-r border-[var(--border-hairline)] overflow-hidden">
          {items.length === 0 ? (
            <div className="flex flex-1 flex-col items-center justify-center p-8 text-center">
              <Radio className="h-9 w-9 text-ink-muted/50" />
              <div className="mt-3 text-sm font-medium text-ink">
                暂无缓存资讯，点击右上角「并发刷新全网源」立即拉取最新情报
              </div>
              <p className="mt-1 max-w-xs text-xs text-ink-muted">
                内置少数派、36氪广播、奇客 Solidot、IT之家快讯、阮一峰周刊、Hacker News、OpenAI 与 V2EX 实时热议，亦可导入任意 OPML 或 RSSHub 路由。
              </p>
              <button
                type="button"
                disabled={refreshing}
                onClick={handleRefresh}
                className="pressable mt-4 inline-flex items-center gap-1.5 rounded-pill bg-[var(--acc)] px-4 py-2 text-xs font-semibold text-white shadow-sm"
              >
                <RefreshCw className={clsx("h-3.5 w-3.5", refreshing && "animate-spin")} />
                <span>立即抓取最新资讯</span>
              </button>
            </div>
          ) : (
            <div className="flex-1 overflow-y-auto divide-y divide-[var(--border-hairline)]">
              {items.map((item) => {
                const selected = activeItem?.id === item.id;
                return (
                  <article
                    key={item.id}
                    onClick={() => setActiveItem(item)}
                    className={clsx(
                      "cursor-pointer px-4 py-3.5 transition-colors",
                      selected
                        ? "bg-[var(--acc-soft)]/55"
                        : "hover:bg-black/[0.025] dark:hover:bg-white/[0.025]",
                    )}
                  >
                    <div className="flex items-center justify-between gap-2 text-[11px] text-ink-muted">
                      <div className="flex items-center gap-1.5 truncate">
                        <span className="font-semibold text-ink-secondary">
                          {item.source_title}
                        </span>
                        {item.cluster_size >= 2 && (
                          <span className="rounded-pill bg-amber-500/15 px-2 py-0.2 text-[10.5px] font-semibold text-amber-600 dark:text-amber-400">
                            🔥 {item.cluster_size} 源共报
                          </span>
                        )}
                      </div>
                      <span className="tabular-nums shrink-0">
                        {item.published_at.slice(5, 16).replace("T", " ")}
                      </span>
                    </div>

                    <h3 className="mt-1 line-clamp-2 text-[13.5px] font-semibold leading-snug text-ink">
                      {item.title}
                    </h3>

                    {item.summary && (
                      <p className="mt-1 line-clamp-2 text-xs text-ink-secondary">
                        {item.summary}
                      </p>
                    )}

                    <div className="mt-2.5 flex items-center justify-between">
                      <span className="tabular-nums text-[11px] text-ink-muted">
                        热度 {Math.round(item.hot_score)}
                      </span>
                      <div className="flex items-center gap-1.5">
                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            handleToggleStar(item);
                          }}
                          className={clsx(
                            "pressable rounded-lg p-1 text-xs",
                            item.is_starred ? "text-amber-500" : "text-ink-muted hover:text-ink",
                          )}
                        >
                          <Bookmark className="h-3.5 w-3.5" />
                        </button>
                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            handleToggleBasket(item);
                          }}
                          className={clsx(
                            "pressable inline-flex items-center gap-1 rounded-pill px-2.5 py-0.5 text-[11px] font-semibold",
                            item.is_in_basket
                              ? "bg-[var(--acc)] text-white"
                              : "bg-[var(--bg-inset)] text-ink-secondary hover:text-ink",
                          )}
                        >
                          <Plus className="h-3 w-3" />
                          <span>{item.is_in_basket ? "已在选题篮" : "选题篮"}</span>
                        </button>
                      </div>
                    </div>
                  </article>
                );
              })}
            </div>
          )}
        </section>

        {/* Right Column: Clean Reader & One-Click Multi-Source Synthesis */}
        <section className="col-span-4 flex flex-col bg-paper overflow-hidden">
          {!activeItem ? (
            <div className="flex flex-1 items-center justify-center text-xs text-ink-muted">
              在左侧点选任意资讯预览详情与多源合并改写
            </div>
          ) : (
            <>
              <div className="flex items-center justify-between gap-2 border-b border-[var(--border-hairline)] px-5 py-3">
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    disabled={extracting || !activeItem.url}
                    onClick={handleExtractFulltext}
                    className="pressable inline-flex items-center gap-1 rounded-pill bg-surface px-3 py-1 text-xs font-medium text-ink border border-[var(--border-hairline)] disabled:opacity-50"
                  >
                    <FileText className="h-3.5 w-3.5 text-[var(--acc)]" />
                    <span>{extracting ? "抽取正文中…" : "抓取网页净室全文"}</span>
                  </button>
                  {activeItem.url && (
                    <button
                      type="button"
                      onClick={() => api.openExternalUrl(activeItem.url)}
                      className="pressable inline-flex items-center gap-1 rounded-pill px-2.5 py-1 text-xs text-ink-secondary hover:text-ink"
                    >
                      <span>源网页</span>
                      <ExternalLink className="h-3 w-3" />
                    </button>
                  )}
                </div>

                <button
                  type="button"
                  onClick={() => handleSendToRewrite(activeItem)}
                  className="pressable inline-flex items-center gap-1.5 rounded-pill bg-[var(--acc)] px-3.5 py-1.5 text-xs font-semibold text-white shadow-sm"
                >
                  <Sparkles className="h-3.5 w-3.5" />
                  <span>送入改写工作台</span>
                </button>
              </div>

              <div className="flex-1 overflow-y-auto px-6 py-5 space-y-4">
                <div className="text-xs text-ink-muted">
                  {activeItem.source_title} · {activeItem.published_at.slice(0, 16).replace("T", " ")}
                </div>
                <h2 className="text-lg font-bold leading-snug text-ink">{activeItem.title}</h2>

                {activeItem.cover_url && (
                  <img
                    src={activeItem.cover_url}
                    alt=""
                    className="max-h-52 w-full rounded-2xl object-cover border border-[var(--border-hairline)]"
                  />
                )}

                <div className="whitespace-pre-line text-[13.5px] leading-relaxed text-ink-secondary">
                  {activeItem.content_text || activeItem.summary || "点击上方「抓取网页净室全文」自动提取原网页完整正文。"}
                </div>
              </div>
            </>
          )}
        </section>
      </div>

      {/* Add Feed Source Modal */}
      {showAddModal && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/35 p-4 backdrop-blur-[3px]"
          onClick={() => setShowAddModal(false)}
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="liquid-glass w-full max-w-md rounded-modal p-6 space-y-4"
          >
            <h3 className="text-base font-semibold text-ink">新增资讯订阅源 / RSSHub 广播流</h3>
            <div>
              <label className="mb-1 block text-xs text-ink-secondary">
                Feed 地址（支持 RSS 2.0 / Atom / JSON Feed）
              </label>
              <input
                value={newUrl}
                onChange={(e) => setNewUrl(e.target.value)}
                placeholder="https://rsshub.app/... 或 https://example.com/feed.xml"
                className="w-full rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-2 text-xs text-ink"
              />
            </div>
            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="mb-1 block text-xs text-ink-secondary">名称（可选）</label>
                <input
                  value={newTitle}
                  onChange={(e) => setNewTitle(e.target.value)}
                  placeholder="例如 知乎每日精选"
                  className="w-full rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-2 text-xs text-ink"
                />
              </div>
              <div>
                <label className="mb-1 block text-xs text-ink-secondary">归属分类</label>
                <input
                  value={newCat}
                  onChange={(e) => setNewCat(e.target.value)}
                  className="w-full rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-2 text-xs text-ink"
                />
              </div>
            </div>
            <div>
              <label className="mb-1 block text-xs text-ink-secondary">情报流形态</label>
              <select
                value={newKind}
                onChange={(e) => setNewKind(e.target.value as "rss" | "broadcast" | "hot")}
                className="w-full rounded-xl border border-[var(--border-hairline)] bg-surface px-3 py-2 text-xs text-ink"
              >
                <option value="rss">深度专栏 RSS / Atom</option>
                <option value="broadcast">7×24 实时快讯广播</option>
                <option value="hot">全网热搜榜单</option>
              </select>
            </div>
            <div className="flex justify-end gap-2 pt-2">
              <button
                type="button"
                onClick={() => setShowAddModal(false)}
                className="pressable rounded-pill px-4 py-1.5 text-xs text-ink-secondary"
              >
                取消
              </button>
              <button
                type="button"
                onClick={async () => {
                  try {
                    await api.addFeedSource(newTitle, newUrl, "", newCat, newKind);
                    setNewTitle("");
                    setNewUrl("");
                    setShowAddModal(false);
                    await onSourcesChange();
                    toast.success("已添加订阅源");
                  } catch (err) {
                    toast.error(unwrapError(err));
                  }
                }}
                className="pressable rounded-pill bg-[var(--acc)] px-5 py-1.5 text-xs font-semibold text-white"
              >
                确认添加
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
