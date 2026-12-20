import React, { useEffect, useLayoutEffect, useRef, useState } from "react";
import { clsx } from "clsx";

export interface SegmentOption<T extends string> {
  value: T;
  label: string;
  badge?: number | string;
  icon?: React.ReactNode;
}

interface FlipSegmentedProps<T extends string> {
  options: SegmentOption<T>[];
  value: T;
  onChange: (value: T) => void;
  size?: "sm" | "md";
  className?: string;
}

/**
 * Apple HIG Segmented Control with pure-compositor FLIP sliding indicator (`transform: translate3d`).
 * Zero `left` / `width` layout reflow during spring animation.
 */
export function FlipSegmented<T extends string>({
  options,
  value,
  onChange,
  size = "md",
  className,
}: FlipSegmentedProps<T>) {
  const containerRef = useRef<HTMLDivElement>(null);
  const btnRefs = useRef<Record<string, HTMLButtonElement | null>>({});
  const [indicator, setIndicator] = useState<{ x: number; w: number; ready: boolean }>({
    x: 0,
    w: 0,
    ready: false,
  });

  const measure = () => {
    const container = containerRef.current;
    const activeBtn = btnRefs.current[value];
    if (!container || !activeBtn) return;
    const cRect = container.getBoundingClientRect();
    const bRect = activeBtn.getBoundingClientRect();
    setIndicator({
      x: bRect.left - cRect.left,
      w: bRect.width,
      ready: true,
    });
  };

  useLayoutEffect(() => {
    measure();
  }, [value, options.length]);

  useEffect(() => {
    const onResize = () => measure();
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, [value]);

  return (
    <div
      ref={containerRef}
      role="tablist"
      className={clsx(
        "relative inline-flex items-center rounded-pill p-1 select-none",
        "bg-[var(--bg-inset)] border border-[var(--border-hairline)]",
        className,
      )}
    >
      {indicator.ready && (
        <div
          aria-hidden="true"
          style={{
            width: `${indicator.w}px`,
            transform: `translate3d(${indicator.x - 4}px, 0, 0)`,
          }}
          className={clsx(
            "pointer-events-none absolute top-1 bottom-1 left-1 rounded-pill",
            "bg-surface shadow-sm border border-[var(--glass-border)]",
            "transition-transform duration-300 ease-spring-sheet will-change-transform",
          )}
        />
      )}
      {options.map((opt) => {
        const active = opt.value === value;
        return (
          <button
            key={opt.value}
            ref={(el) => {
              btnRefs.current[opt.value] = el;
            }}
            type="button"
            role="tab"
            aria-selected={active}
            onClick={() => onChange(opt.value)}
            className={clsx(
              "relative z-10 inline-flex items-center gap-1.5 rounded-pill font-medium pressable",
              size === "sm" ? "px-2.5 py-1 text-xs" : "px-3.5 py-1.5 text-[13px]",
              active ? "text-ink" : "text-ink-secondary hover:text-ink",
            )}
          >
            {opt.icon}
            <span>{opt.label}</span>
            {opt.badge !== undefined && (
              <span
                className={clsx(
                  "tabular-nums rounded-pill px-1.5 py-0.2 text-[11px] font-semibold",
                  active
                    ? "bg-[var(--acc-soft)] text-[var(--acc)]"
                    : "bg-black/5 dark:bg-white/10 text-ink-muted",
                )}
              >
                {opt.badge}
              </span>
            )}
          </button>
        );
      })}
    </div>
  );
}
