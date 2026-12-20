import type { WechatTheme } from "./wechatThemes";

export interface ArticleBlockItem {
  id: string;
  type:
    | "title"
    | "subtitle"
    | "h2"
    | "p"
    | "quote"
    | "card"
    | "list"
    | "infoGrid"
    | "badges"
    | "tip"
    | "image"
    | "follow"
    | "divider"
    | "cta";
  text?: string;
  items?: string[];
  src?: string;
}

export interface TypographyOverrides {
  accent?: string;
  fontSize?: number; // 14 - 17
  lineHeight?: number; // 1.65 - 2.05
  letterSpacing?: number; // 0.3 - 1.5
  paragraphGap?: number; // 14 - 26
  justify?: boolean;
}

function esc(raw: string | undefined): string {
  if (!raw) return "";
  return raw
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

/**
 * 编译生成 100% 兼容微信公众号后台（mp.weixin.qq.com）富文本粘贴与草稿 API 的纯净内联 CSS HTML。
 * 不依赖任何外部 `<style>` 或 CSS 变量，使用 `section` / `table` / `p` / `span` 内联属性渲染。
 */
export function compileWechatInlineHtml(
  title: string,
  subtitle: string,
  blocks: ArticleBlockItem[],
  theme: WechatTheme,
  overrides: TypographyOverrides = {},
  simulateWechatDarkMode = false,
): string {
  const accent = overrides.accent || theme.accent;
  const fontSize = overrides.fontSize ?? 15;
  const lineHeight = overrides.lineHeight ?? 1.82;
  const letterSpacing = overrides.letterSpacing ?? 0.6;
  const gap = overrides.paragraphGap ?? 18;
  const align = overrides.justify !== false ? "justify" : "left";

  const isNativeDarkTheme = theme.category === "深色";
  const bg = simulateWechatDarkMode && !isNativeDarkTheme ? "#191919" : theme.paperBg;
  const fg = simulateWechatDarkMode && !isNativeDarkTheme ? "#D5D5D5" : theme.textColor;
  const muted = simulateWechatDarkMode && !isNativeDarkTheme ? "#8E8E93" : theme.mutedColor;
  const cardBg = simulateWechatDarkMode && !isNativeDarkTheme ? "#242426" : theme.cardBg;
  const softBg =
    simulateWechatDarkMode && !isNativeDarkTheme ? "rgba(255,255,255,0.08)" : theme.accentSoft;

  const fontStack = theme.serif
    ? "'Songti SC', 'Noto Serif SC', 'STSong', Georgia, serif"
    : "-apple-system, BlinkMacSystemFont, 'PingFang SC', 'Hiragino Sans GB', 'Microsoft YaHei', sans-serif";

  const parts: string[] = [];

  parts.push(
    `<section style="max-width:677px;margin:0 auto;padding:24px 18px;background-color:${bg};color:${fg};font-family:${fontStack};font-size:${fontSize}px;line-height:${lineHeight};letter-spacing:${letterSpacing}px;word-break:break-word;">`,
  );

  if (subtitle && !blocks.some((b) => b.type === "subtitle")) {
    parts.push(
      `<section style="margin:0 0 ${gap}px 0;padding:10px 14px;background-color:${cardBg};border-radius:10px;color:${muted};font-size:${fontSize - 1.5}px;line-height:1.65;">${esc(subtitle)}</section>`,
    );
  }

  let h2Counter = 0;

  for (const b of blocks) {
    switch (b.type) {
      case "title": {
        const t = b.text || title;
        parts.push(
          `<h1 style="margin:0 0 16px 0;font-size:${fontSize + 6}px;font-weight:700;line-height:1.4;color:${fg};">${esc(t)}</h1>`,
        );
        break;
      }

      case "subtitle": {
        parts.push(
          `<section style="margin:0 0 ${gap}px 0;padding:12px 15px;background-color:${cardBg};border-left:3px solid ${accent};border-radius:4px 10px 10px 4px;color:${muted};font-size:${fontSize - 1}px;line-height:1.68;">${esc(b.text)}</section>`,
        );
        break;
      }

      case "badges": {
        const items = b.items ?? [];
        if (items.length > 0) {
          const pills = items
            .map(
              (item) =>
                `<span style="display:inline-block;margin:0 8px 8px 0;padding:3px 11px;border-radius:999px;background-color:${softBg};color:${accent};font-size:12px;font-weight:600;line-height:1.6;"># ${esc(item)}</span>`,
            )
            .join("");
          parts.push(`<section style="margin:0 0 ${gap - 4}px 0;">${pills}</section>`);
        }
        break;
      }

      case "h2": {
        h2Counter += 1;
        const numStr = h2Counter < 10 ? `0${h2Counter}` : `${h2Counter}`;
        if (theme.h2Style === "pill") {
          parts.push(
            `<section style="margin:${gap + 10}px 0 ${gap - 2}px 0;"><span style="display:inline-block;padding:6px 16px;border-radius:999px;background-color:${accent};color:#FFFFFF;font-size:${fontSize + 1}px;font-weight:700;line-height:1.45;">${esc(b.text)}</span></section>`,
          );
        } else if (theme.h2Style === "number-badge") {
          parts.push(
            `<section style="margin:${gap + 12}px 0 ${gap - 2}px 0;display:flex;align-items:center;"><span style="display:inline-block;margin-right:10px;padding:2px 9px;border-radius:6px;background-color:${accent};color:#FFFFFF;font-size:12px;font-weight:700;">${numStr}</span><span style="font-size:${fontSize + 2.5}px;font-weight:700;color:${fg};line-height:1.4;">${esc(b.text)}</span></section>`,
          );
        } else if (theme.h2Style === "center-ornament") {
          parts.push(
            `<section style="margin:${gap + 12}px 0 ${gap}px 0;text-align:center;"><span style="display:inline-block;padding:4px 16px;border-top:1px solid ${accent};border-bottom:1px solid ${accent};color:${accent};font-size:${fontSize + 2}px;font-weight:700;letter-spacing:1.2px;">✦ ${esc(b.text)} ✦</span></section>`,
          );
        } else if (theme.h2Style === "underline") {
          parts.push(
            `<section style="margin:${gap + 12}px 0 ${gap - 2}px 0;padding-bottom:7px;border-bottom:2px solid ${accent};"><span style="font-size:${fontSize + 2.5}px;font-weight:700;color:${fg};">${esc(b.text)}</span></section>`,
          );
        } else if (theme.h2Style === "terminal") {
          parts.push(
            `<section style="margin:${gap + 12}px 0 ${gap - 2}px 0;padding:8px 14px;border-radius:8px;background-color:${cardBg};border:1px solid ${accent};"><span style="color:${accent};font-weight:700;margin-right:8px;">▍</span><span style="font-size:${fontSize + 1.5}px;font-weight:700;color:${fg};">${esc(b.text)}</span></section>`,
          );
        } else {
          parts.push(
            `<section style="margin:${gap + 12}px 0 ${gap - 2}px 0;padding-left:12px;border-left:4px solid ${accent};"><span style="font-size:${fontSize + 2.5}px;font-weight:700;color:${fg};line-height:1.4;">${esc(b.text)}</span></section>`,
          );
        }
        break;
      }

      case "p": {
        parts.push(
          `<p style="margin:0 0 ${gap}px 0;text-align:${align};color:${fg};font-size:${fontSize}px;line-height:${lineHeight};">${esc(b.text)}</p>`,
        );
        break;
      }

      case "quote": {
        if (theme.quoteStyle === "editorial-mark") {
          parts.push(
            `<section style="margin:${gap + 2}px 0;padding:16px 18px;background-color:${cardBg};border-radius:12px;"><section style="font-size:26px;line-height:1;color:${accent};font-weight:700;margin-bottom:4px;">“</section><p style="margin:0;color:${fg};font-size:${fontSize}px;font-style:italic;line-height:1.75;">${esc(b.text)}</p></section>`,
          );
        } else if (theme.quoteStyle === "bracket") {
          parts.push(
            `<section style="margin:${gap + 2}px 0;padding:14px 18px;border:1px dashed ${accent};border-radius:8px;background-color:${cardBg};text-align:center;color:${fg};font-size:${fontSize}px;">「 ${esc(b.text)} 」</section>`,
          );
        } else if (theme.quoteStyle === "soft-card") {
          parts.push(
            `<section style="margin:${gap + 2}px 0;padding:14px 16px;background-color:${softBg};border-radius:12px;color:${fg};font-size:${fontSize - 0.5}px;line-height:1.75;">${esc(b.text)}</section>`,
          );
        } else {
          parts.push(
            `<section style="margin:${gap + 2}px 0;padding:12px 16px;border-left:4px solid ${accent};background-color:${cardBg};border-radius:0 10px 10px 0;color:${muted};font-size:${fontSize - 0.5}px;line-height:1.75;">${esc(b.text)}</section>`,
          );
        }
        break;
      }

      case "card": {
        parts.push(
          `<section style="margin:${gap + 2}px 0;padding:16px 18px;background-color:${cardBg};border:1px solid rgba(128,128,128,0.16);border-top:3px solid ${accent};border-radius:12px;color:${fg};font-size:${fontSize - 0.5}px;line-height:1.75;">${esc(b.text)}</section>`,
        );
        break;
      }

      case "list": {
        const items = b.items ?? [];
        if (items.length > 0) {
          const lis = items
            .map(
              (item, idx) =>
                `<section style="margin:0 0 10px 0;display:flex;align-items:flex-start;"><span style="display:inline-block;min-width:20px;height:20px;line-height:20px;text-align:center;margin-right:10px;margin-top:3px;border-radius:999px;background-color:${softBg};color:${accent};font-size:11.5px;font-weight:700;">${idx + 1}</span><span style="flex:1;color:${fg};">${esc(item)}</span></section>`,
            )
            .join("");
          parts.push(`<section style="margin:0 0 ${gap}px 0;">${lis}</section>`);
        }
        break;
      }

      case "infoGrid": {
        const items = b.items ?? [];
        if (items.length >= 2) {
          const rows: string[] = [];
          for (let i = 0; i < items.length; i += 4) {
            const c1Label = esc(items[i]);
            const c1Val = esc(items[i + 1] ?? "");
            const hasSecond = i + 2 < items.length;
            const c2Label = esc(items[i + 2] ?? "");
            const c2Val = esc(items[i + 3] ?? "");
            rows.push(
              `<tr>` +
                `<td style="width:50%;padding:12px 14px;background-color:${cardBg};border-radius:10px;vertical-align:top;">` +
                `<p style="margin:0 0 4px 0;font-size:12px;color:${muted};">${c1Label}</p>` +
                `<p style="margin:0;font-size:${fontSize}px;font-weight:700;color:${accent};">${c1Val}</p>` +
                `</td>` +
                (hasSecond
                  ? `<td style="width:50%;padding:12px 14px;background-color:${cardBg};border-radius:10px;vertical-align:top;">` +
                    `<p style="margin:0 0 4px 0;font-size:12px;color:${muted};">${c2Label}</p>` +
                    `<p style="margin:0;font-size:${fontSize}px;font-weight:700;color:${accent};">${c2Val}</p>` +
                    `</td>`
                  : `<td style="width:50%;"></td>`) +
                `</tr>`,
            );
          }
          parts.push(
            `<table style="width:100%;margin:0 0 ${gap}px 0;border-collapse:separate;border-spacing:8px;"><tbody>${rows.join("")}</tbody></table>`,
          );
        }
        break;
      }

      case "tip": {
        parts.push(
          `<section style="margin:${gap}px 0;padding:13px 15px;border-radius:10px;background-color:${softBg};font-size:${fontSize - 1}px;line-height:1.7;color:${fg};"><span style="display:inline-block;margin-right:8px;padding:1px 8px;border-radius:6px;background-color:${accent};color:#FFFFFF;font-size:11.5px;font-weight:700;">提示</span><span>${esc(b.text)}</span></section>`,
        );
        break;
      }

      case "image": {
        if (b.src) {
          parts.push(
            `<section style="margin:${gap + 2}px 0;text-align:center;"><img src="${esc(b.src)}" alt="${esc(b.text)}" style="max-width:100%;height:auto;border-radius:10px;display:block;margin:0 auto;" />${
              b.text
                ? `<p style="margin:8px 0 0 0;font-size:12px;color:${muted};text-align:center;">▲ ${esc(b.text)}</p>`
                : ""
            }</section>`,
          );
        }
        break;
      }

      case "divider": {
        parts.push(
          `<section style="margin:${gap + 6}px 0;text-align:center;color:${accent};letter-spacing:6px;font-size:13px;">• • •</section>`,
        );
        break;
      }

      case "cta":
      case "follow": {
        parts.push(
          `<section style="margin:${gap + 10}px 0 6px 0;padding:16px 18px;border-radius:14px;background-color:${cardBg};border:1px solid rgba(128,128,128,0.16);text-align:center;"><p style="margin:0 0 8px 0;font-size:${fontSize - 1}px;font-weight:600;color:${fg};">${esc(b.text || "觉得有启发，欢迎点亮右下角「赞」与「在看」")}</p><span style="display:inline-block;padding:4px 16px;border-radius:999px;background-color:${accent};color:#FFFFFF;font-size:12px;font-weight:600;">星标关注 · 不错过下期深度更新</span></section>`,
        );
        break;
      }
    }
  }

  parts.push(`</section>`);
  return parts.join("\n");
}

/**
 * 将结构化文稿转换为适合知乎/头条/B站/百家号粘贴或 CDP 注入的标准富文本/Markdown。
 */
export function compilePlainMarkdown(title: string, blocks: ArticleBlockItem[]): string {
  const out: string[] = [`# ${title}\n`];
  for (const b of blocks) {
    switch (b.type) {
      case "subtitle":
        out.push(`> ${b.text ?? ""}\n`);
        break;
      case "h2":
        out.push(`## ${b.text ?? ""}\n`);
        break;
      case "p":
      case "card":
      case "tip":
        out.push(`${b.text ?? ""}\n`);
        break;
      case "quote":
        out.push(`> ${b.text ?? ""}\n`);
        break;
      case "list":
        for (const item of b.items ?? []) {
          out.push(`- ${item}`);
        }
        out.push("");
        break;
      case "infoGrid": {
        const items = b.items ?? [];
        for (let i = 0; i < items.length; i += 2) {
          out.push(`- **${items[i]}**：${items[i + 1] ?? ""}`);
        }
        out.push("");
        break;
      }
      case "image":
        if (b.src) out.push(`![${b.text ?? ""}](${b.src})\n`);
        break;
      default:
        break;
    }
  }
  return out.join("\n");
}
