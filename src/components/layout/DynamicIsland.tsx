import { clsx } from "clsx";
import { Activity, CheckCircle2, Loader2, Radio, ShieldCheck, Sparkles } from "lucide-react";

export interface IslandStatus {
  mode: "idle" | "syncing" | "rewriting" | "pairing" | "publishing" | "done";
  label: string;
  detail?: string;
  progress?: string;
}

interface DynamicIslandProps {
  status: IslandStatus;
  basketCount: number;
  catApiConnected: boolean;
  onOpenCommand: () => void;
  onNavigateTab: (tab: "radar" | "studio" | "matrix" | "models") => void;
}

export function DynamicIsland({
  status,
  basketCount,
  catApiConnected,
  onOpenCommand,
  onNavigateTab,
}: DynamicIslandProps) {
  const isBusy =
    status.mode === "syncing" ||
    status.mode === "rewriting" ||
    status.mode === "pairing" ||
    status.mode === "publishing";

  return (
    <div className="tauri-no-drag flex items-center gap-2">
      <button
        type="button"
        onClick={onOpenCommand}
        className={clsx(
          "liquid-glass pressable flex items-center gap-2.5 rounded-pill px-3.5 py-1.5",
          "transition-transform duration-300 ease-spring-pop",
          isBusy ? "ring-2 ring-[var(--acc-ring)]" : "",
        )}
      >
        {isBusy ? (
          <Loader2 className="h-3.5 w-3.5 animate-spin text-[var(--acc)]" />
        ) : status.mode === "done" ? (
          <CheckCircle2 className="h-3.5 w-3.5 text-emerald-500" />
        ) : (
          <Radio className="h-3.5 w-3.5 text-[var(--acc)]" />
        )}

        <span className="text-xs font-medium text-ink">{status.label}</span>

        {status.detail && (
          <span className="max-w-[200px] truncate text-[11.5px] text-ink-secondary">
            · {status.detail}
          </span>
        )}

        {status.progress && (
          <span className="tabular-nums rounded-pill bg-[var(--acc-soft)] px-2 py-0.5 text-[11px] font-semibold text-[var(--acc)]">
            {status.progress}
          </span>
        )}

        <kbd className="ml-1 hidden rounded bg-black/5 px-1.5 py-0.5 text-[10.5px] font-medium text-ink-muted sm:inline-block dark:bg-white/10">
          ⌘K
        </kbd>
      </button>

      {basketCount > 0 && (
        <button
          type="button"
          onClick={() => onNavigateTab("studio")}
          className="liquid-glass pressable flex items-center gap-1.5 rounded-pill px-3 py-1.5 text-xs font-medium text-ink"
        >
          <Sparkles className="h-3.5 w-3.5 text-[var(--acc)]" />
          <span>选题篮</span>
          <span className="tabular-nums rounded-pill bg-[var(--acc)] px-1.5 py-0.2 text-[11px] font-semibold text-white">
            {basketCount}
          </span>
        </button>
      )}

      <button
        type="button"
        onClick={() => onNavigateTab("models")}
        className={clsx(
          "liquid-glass pressable flex items-center gap-1.5 rounded-pill px-2.5 py-1.5 text-[11.5px] font-medium",
          catApiConnected ? "text-emerald-600 dark:text-emerald-400" : "text-ink-secondary",
        )}
        title={catApiConnected ? "Cat API 零信任子密钥已连接" : "点击配置 Cat API 一键授权或 BYOK 模型"}
      >
        {catApiConnected ? (
          <ShieldCheck className="h-3.5 w-3.5" />
        ) : (
          <Activity className="h-3.5 w-3.5" />
        )}
        <span>{catApiConnected ? "Cat API 已受保护连接" : "配置模型网关"}</span>
      </button>
    </div>
  );
}
