import type { Config } from "tailwindcss";
import tailwindcssAnimate from "tailwindcss-animate";

export default {
  darkMode: ["class"],
  content: ["./index.html", "./src/**/*.{ts,tsx}"],
  theme: {
    extend: {
      colors: {
        canvas: "var(--bg-canvas)",
        surface: "var(--bg-surface)",
        elevated: "var(--bg-elevated)",
        paper: "var(--bg-paper)",
        ink: {
          DEFAULT: "var(--ink-primary)",
          secondary: "var(--ink-secondary)",
          muted: "var(--ink-muted)",
        },
        accent: {
          DEFAULT: "var(--acc)",
          soft: "var(--acc-soft)",
          ring: "var(--acc-ring)",
        },
        line: "var(--border-hairline)",
      },
      borderRadius: {
        modal: "24px",
        bento: "20px",
        card: "16px",
        pill: "999px",
      },
      transitionTimingFunction: {
        "spring-sheet": "cubic-bezier(0.32, 0.72, 0, 1)",
        "spring-pop": "cubic-bezier(0.22, 1.14, 0.36, 1)",
        "spring-exit": "cubic-bezier(0.4, 0, 1, 1)",
      },
    },
  },
  plugins: [tailwindcssAnimate],
} satisfies Config;
