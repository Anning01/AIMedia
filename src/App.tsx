import { useCallback, useEffect, useState } from "react";
import {
  Blocks,
  FileEdit,
  KeyRound,
  Moon,
  PanelLeftClose,
  PanelLeftOpen,
  Radio,
  Send,
  Sun,
  Workflow,
} from "lucide-react";
import { clsx } from "clsx";
import { Toaster, toast } from "sonner";
import {
  api,
  isTauriRuntime,
  unwrapError,
  type DocumentView,
  type FeedItemView,
  type ModelRouteView,
  type PlatformAccountView,
  type ProviderView,
  type RssSourceView,
  type SkillView,
} from "@/lib/api";
import { DynamicIsland, type IslandStatus } from "@/components/layout/DynamicIsland";
import { CommandPalette, type NavTab } from "@/components/layout/CommandPalette";
import { RadarView } from "@/features/radar/RadarView";
import { StudioView } from "@/features/studio/StudioView";
import { SkillCenterView } from "@/features/skills/SkillCenterView";
import {
  MatrixPublishView,
  type PendingPublishDraft,
} from "@/features/matrix/MatrixPublishView";
import { AutomationView } from "@/features/automation/AutomationView";
import { ModelsAuthView } from "@/features/models/ModelsAuthView";

export function App() {
  const [activeTab, setActiveTab] = useState<NavTab>("radar");
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const [isDark, setIsDark] = useState(() => {
    const saved = localStorage.getItem("aimedia:v2:theme");
    return saved ? saved === "dark" : false;
  });
  const [commandOpen, setCommandOpen] = useState(false);

  // Core State
  const [catBaseUrl, setCatBaseUrl] = useState("http://127.0.0.1:9000");
  const [detectedBrowser, setDetectedBrowser] = useState<string | null>(null);
  const [providers, setProviders] = useState<ProviderView[]>([]);
  const [routes, setRoutes] = useState<ModelRouteView[]>([]);
  const [sources, setSources] = useState<RssSourceView[]>([]);
  const [skills, setSkills] = useState<SkillView[]>([]);
  const [documents, setDocuments] = useState<DocumentView[]>([]);
  const [accounts, setAccounts] = useState<PlatformAccountView[]>([]);
  const [basketItems, setBasketItems] = useState<FeedItemView[]>([]);
  const [basketCount, setBasketCount] = useState(0);
  const [pendingPublish, setPendingPublish] = useState<PendingPublishDraft | null>(null);

  const [island, setIsland] = useState<IslandStatus>({
    mode: "idle",
    label: "万稿汇 AIMedia v2 就绪",
  });

  useEffect(() => {
    document.documentElement.classList.toggle("dark", isDark);
    localStorage.setItem("aimedia:v2:theme", isDark ? "dark" : "light");
  }, [isDark]);

  const reloadAll = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const boot = await api.bootstrap();
      setCatBaseUrl(boot.cat_api_base_url);
      setDetectedBrowser(boot.detected_browser);
      setProviders(boot.providers);
      setRoutes(boot.routes);
      setSources(boot.sources);
      setSkills(boot.skills);
      setDocuments(boot.documents);
      setAccounts(boot.accounts);

      const basket = await api.queryFeedItems({
        kindFilter: "all",
        sourceId: "all",
        searchQuery: "",
        onlyStarred: false,
        onlyBasket: true,
        limit: 30,
      });
      setBasketItems(basket);
      setBasketCount(basket.length);
    } catch (err) {
      toast.error(unwrapError(err));
    }
  }, []);

  useEffect(() => {
    reloadAll();
  }, [reloadAll]);

  // Global keyboard shortcuts (Cmd/Ctrl + K for Command Palette, Cmd/Ctrl + B for Sidebar)
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setCommandOpen((v) => !v);
      } else if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "b") {
        e.preventDefault();
        setSidebarCollapsed((v) => !v);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const navItems: { id: NavTab; label: string; sub: string; icon: React.ReactNode }[] = [
    {
      id: "radar",
      label: "资讯广播雷达",
      sub: "RSS · 快讯 · 热榜聚类",
      icon: <Radio className="h-4 w-4" />,
    },
    {
      id: "studio",
      label: "改写与微信排版",
      sub: "Diff · 24主题 · 套图",
      icon: <FileEdit className="h-4 w-4" />,
    },
    {
      id: "skills",
      label: "Skills 工坊",
      sub: "自定义 · GitHub下载",
      icon: <Blocks className="h-4 w-4" />,
    },
    {
      id: "matrix",
      label: "15平台发布矩阵",
      sub: "纯 CDP 独立目录隔离",
      icon: <Send className="h-4 w-4" />,
    },
    {
      id: "automation",
      label: "自动化托管",
      sub: "定时抓资讯改写投递",
      icon: <Workflow className="h-4 w-4" />,
    },
    {
      id: "models",
      label: "模型与安全授权",
      sub: "Cat API 配对 · BYOK",
      icon: <KeyRound className="h-4 w-4" />,
    },
  ];

  const catConnected = providers.some((p) => p.provider_kind === "cat_api" && p.is_active);

  return (
    <div className="flex h-screen w-screen flex-col overflow-hidden bg-canvas text-ink">
      {/* macOS Overlay Immersive Top Bar + Dynamic Island */}
      <header className="tauri-drag-region flex h-13 shrink-0 items-center justify-between border-b border-[var(--border-hairline)] bg-surface/75 px-4 backdrop-blur-xl">
        {/* Left: Traffic Lights Safe Area (78px on macOS Overlay) + Brand Title */}
        <div className="flex items-center gap-2.5 pl-[72px]">
          <button
            type="button"
            onClick={() => setSidebarCollapsed((v) => !v)}
            title="折叠/展开导航栏 (⌘B)"
            className="tauri-no-drag pressable rounded-lg p-1.5 text-ink-secondary hover:bg-black/5 dark:hover:bg-white/5"
          >
            {sidebarCollapsed ? (
              <PanelLeftOpen className="h-4 w-4" />
            ) : (
              <PanelLeftClose className="h-4 w-4" />
            )}
          </button>
          <div className="flex items-center gap-2">
            <span className="h-2.5 w-2.5 rounded-full bg-[var(--acc)] shadow-[0_0_10px_var(--acc)]" />
            <span className="text-[13.5px] font-bold tracking-tight text-ink">
              万稿汇 AIMedia
            </span>
            <span className="rounded-pill bg-[var(--bg-inset)] px-2 py-0.2 text-[10.5px] font-semibold text-ink-muted">
              v2.0 Tauri
            </span>
          </div>
        </div>

        {/* Center: Dynamic Island Global Status Capsule */}
        <DynamicIsland
          status={island}
          basketCount={basketCount}
          catApiConnected={catConnected}
          onOpenCommand={() => setCommandOpen(true)}
          onNavigateTab={(t) => setActiveTab(t)}
        />

        {/* Right: Theme Switch */}
        <div className="tauri-no-drag flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => setIsDark((v) => !v)}
            title={isDark ? "切换浅色稿纸主题" : "切换深色微光主题"}
            className="pressable rounded-pill border border-[var(--border-hairline)] bg-surface p-2 text-ink-secondary hover:text-ink"
          >
            {isDark ? <Sun className="h-3.5 w-3.5 text-amber-400" /> : <Moon className="h-3.5 w-3.5" />}
          </button>
        </div>
      </header>

      {/* Main Studio Body */}
      <div className="flex min-h-0 flex-1 overflow-hidden">
        {/* Collapsible Liquid Glass Left Rail */}
        {!sidebarCollapsed && (
          <nav className="flex w-[216px] shrink-0 flex-col justify-between border-r border-[var(--border-hairline)] bg-surface/65 p-3 backdrop-blur-xl">
            <div className="space-y-1">
              {navItems.map((item) => {
                const active = activeTab === item.id;
                return (
                  <button
                    key={item.id}
                    type="button"
                    onClick={() => setActiveTab(item.id)}
                    className={clsx(
                      "pressable flex w-full items-center gap-3 rounded-2xl px-3 py-2.5 text-left transition-colors",
                      active
                        ? "bg-[var(--acc-soft)] text-ink shadow-sm ring-1 ring-[var(--acc)]/25"
                        : "text-ink-secondary hover:bg-black/[0.035] dark:hover:bg-white/[0.04]",
                    )}
                  >
                    <span
                      className={clsx(
                        "flex h-8 w-8 shrink-0 items-center justify-center rounded-xl",
                        active
                          ? "bg-[var(--acc)] text-white shadow-sm"
                          : "bg-[var(--bg-inset)] text-ink-secondary",
                      )}
                    >
                      {item.icon}
                    </span>
                    <div className="min-w-0 flex-1">
                      <div className="truncate text-[13px] font-semibold">{item.label}</div>
                      <div className="truncate text-[10.5px] text-ink-muted">{item.sub}</div>
                    </div>
                  </button>
                );
              })}
            </div>

            <div className="rounded-2xl bg-[var(--bg-inset)] p-3 text-[11px] text-ink-muted space-y-1">
              <div className="font-semibold text-ink-secondary">本地优先 · 零明文保险箱</div>
              <div>账号会话、SQLite 库与加密密钥 100% 存储于本机。</div>
            </div>
          </nav>
        )}

        {/* Active Workspace Pane */}
        <div className="min-w-0 flex-1 overflow-hidden">
          {activeTab === "radar" && (
            <RadarView
              sources={sources}
              onSourcesChange={reloadAll}
              onBasketCountChange={setBasketCount}
              onIslandChange={setIsland}
              onSendBasketToStudio={(items) => {
                setBasketItems(items);
                setBasketCount(items.length);
                setActiveTab("studio");
              }}
            />
          )}

          {activeTab === "studio" && (
            <StudioView
              documents={documents}
              skills={skills}
              basketItems={basketItems}
              onClearBasket={async () => {
                await api.clearBasket();
                setBasketItems([]);
                setBasketCount(0);
              }}
              onDocumentsChange={reloadAll}
              onIslandChange={setIsland}
              onSendToMatrix={(doc, inlineHtml, plainText, mediaPaths) => {
                setPendingPublish({ doc, inlineHtml, plainText, mediaPaths });
                setActiveTab("matrix");
              }}
            />
          )}

          {activeTab === "skills" && (
            <SkillCenterView skills={skills} onSkillsChange={reloadAll} />
          )}

          {activeTab === "matrix" && (
            <MatrixPublishView
              accounts={accounts}
              documents={documents}
              detectedBrowser={detectedBrowser}
              pendingDraft={pendingPublish}
              onAccountsChange={reloadAll}
              onIslandChange={setIsland}
            />
          )}

          {activeTab === "automation" && (
            <AutomationView
              skills={skills}
              accounts={accounts}
              onDocumentsChange={reloadAll}
              onIslandChange={setIsland}
            />
          )}

          {activeTab === "models" && (
            <ModelsAuthView
              initialCatUrl={catBaseUrl}
              providers={providers}
              routes={routes}
              onRefreshState={reloadAll}
              onIslandChange={setIsland}
            />
          )}
        </div>
      </div>

      <CommandPalette
        open={commandOpen}
        onClose={() => setCommandOpen(false)}
        onSelectTab={setActiveTab}
        onRefreshFeeds={async () => {
          setIsland({ mode: "syncing", label: "正在并发刷新全网资讯源…" });
          try {
            const s = await api.refreshFeeds();
            await reloadAll();
            setIsland({
              mode: "done",
              label: `已更新 ${s.new_or_updated_items} 条资讯`,
            });
            toast.success("全网订阅源已刷新");
          } catch (err) {
            setIsland({ mode: "idle", label: "万稿汇工作台就绪" });
            toast.error(unwrapError(err));
          }
        }}
        onNewDocument={reloadAll}
        isDark={isDark}
        onToggleTheme={() => setIsDark((v) => !v)}
      />

      <Toaster
        position="top-center"
        richColors
        theme={isDark ? "dark" : "light"}
        toastOptions={{
          style: {
            borderRadius: "999px",
            padding: "10px 18px",
            fontSize: "12.5px",
          },
        }}
      />
    </div>
  );
}
