// Palettes de couleurs. Chaque palette définit les mêmes variables CSS ;
// les couleurs officielles des thèmes sont reprises puis ajustées pour garder un contraste lisible.

const base = (p) => ({
  "accent-soft": `color-mix(in srgb, ${p.accent} 16%, ${p.bg})`,
  "accent-hover": `color-mix(in srgb, ${p.accent} 82%, white)`,
  "danger-soft": `color-mix(in srgb, ${p.danger} 14%, ${p.bg})`,
  "warn-soft": `color-mix(in srgb, ${p.changed} 13%, ${p.bg})`,
  "warn-text": `color-mix(in srgb, ${p.changed} 55%, ${p.text})`,
  overlay: p.overlay ?? `color-mix(in srgb, ${p.raised} 70%, ${p["line-strong"]})`,
  shadow: p.light ? "rgba(40, 40, 70, 0.18)" : "rgba(0, 0, 0, 0.5)",
  ...p,
});

export const THEMES = [
  {
    id: "chronologie",
    name: "Chronologie",
    colors: base({
      bg: "#0e1114", raised: "#141a1f", hover: "#182128", active: "#1b2a2e", line: "#1f262c", "line-strong": "#2a343c",
      text: "#e8ecef", "text-2": "#c2cbd1", muted: "#8f9ba5", faint: "#6c7883",
      accent: "#7dd3c0", "accent-ink": "#08201b", changed: "#e6b566", "changed-ink": "#1e1608", new: "#8ec5ff", "new-ink": "#0b1a2a", danger: "#ff8a80",
    }),
  },
  {
    id: "catppuccin-mocha",
    name: "Catppuccin Mocha",
    colors: base({
      bg: "#1e1e2e", raised: "#24243a", hover: "#2a2b3f", active: "#313244", line: "#2d2e42", "line-strong": "#45475a",
      text: "#cdd6f4", "text-2": "#bac2de", muted: "#a6adc8", faint: "#8a8fa8",
      accent: "#cba6f7", "accent-ink": "#1e1e2e", changed: "#fab387", "changed-ink": "#1e1e2e", new: "#89b4fa", "new-ink": "#11111b", danger: "#f38ba8",
    }),
  },
  {
    id: "catppuccin-latte",
    name: "Catppuccin Latte",
    light: true,
    colors: base({
      light: true,
      bg: "#eff1f5", raised: "#e6e9ef", hover: "#dce0e8", active: "#d4d8e3", line: "#dce0e8", "line-strong": "#bcc0cc",
      text: "#4c4f69", "text-2": "#5c5f77", muted: "#6c6f85", faint: "#7c7f93",
      accent: "#8839ef", "accent-ink": "#ffffff", changed: "#df6c0b", "changed-ink": "#ffffff", new: "#1e66f5", "new-ink": "#ffffff", danger: "#d20f39",
      overlay: "#ffffff",
    }),
  },
  {
    id: "tokyo-night",
    name: "Tokyo Night",
    colors: base({
      bg: "#1a1b26", raised: "#1f2335", hover: "#24283b", active: "#292e42", line: "#24283b", "line-strong": "#3b4261",
      text: "#c0caf5", "text-2": "#a9b1d6", muted: "#9099c0", faint: "#737aa2",
      accent: "#7aa2f7", "accent-ink": "#1a1b26", changed: "#e0af68", "changed-ink": "#1a1b26", new: "#7dcfff", "new-ink": "#1a1b26", danger: "#f7768e",
    }),
  },
  {
    id: "nord",
    name: "Nord",
    colors: base({
      bg: "#2e3440", raised: "#343b49", hover: "#3b4252", active: "#434c5e", line: "#3b4252", "line-strong": "#4c566a",
      text: "#eceff4", "text-2": "#e5e9f0", muted: "#b8c0cf", faint: "#959fb2",
      accent: "#88c0d0", "accent-ink": "#2e3440", changed: "#ebcb8b", "changed-ink": "#2e3440", new: "#81a1c1", "new-ink": "#2e3440", danger: "#d08770",
    }),
  },
  {
    id: "dracula",
    name: "Dracula",
    colors: base({
      bg: "#282a36", raised: "#2e303e", hover: "#343746", active: "#44475a", line: "#343746", "line-strong": "#4d5066",
      text: "#f8f8f2", "text-2": "#e2e2dc", muted: "#b0b4c8", faint: "#8a90ad",
      accent: "#bd93f9", "accent-ink": "#282a36", changed: "#ffb86c", "changed-ink": "#282a36", new: "#8be9fd", "new-ink": "#282a36", danger: "#ff5555",
    }),
  },
  {
    id: "gruvbox",
    name: "Gruvbox",
    colors: base({
      bg: "#282828", raised: "#302e2d", hover: "#3c3836", active: "#45403d", line: "#3c3836", "line-strong": "#504945",
      text: "#ebdbb2", "text-2": "#d5c4a1", muted: "#bdae93", faint: "#a08f7c",
      accent: "#8ec07c", "accent-ink": "#1d2021", changed: "#fe8019", "changed-ink": "#1d2021", new: "#83a598", "new-ink": "#1d2021", danger: "#fb4934",
    }),
  },
  {
    id: "rose-pine",
    name: "Rosé Pine",
    colors: base({
      bg: "#191724", raised: "#1f1d2e", hover: "#26233a", active: "#2a2740", line: "#26233a", "line-strong": "#403d52",
      text: "#e0def4", "text-2": "#c9c6e0", muted: "#a6a2c0", faint: "#857f9f",
      accent: "#ebbcba", "accent-ink": "#191724", changed: "#f6c177", "changed-ink": "#191724", new: "#9ccfd8", "new-ink": "#191724", danger: "#eb6f92",
    }),
  },
];

export function applyTheme(id) {
  const theme = THEMES.find((t) => t.id === id) ?? THEMES[0];
  const root = document.documentElement;
  for (const [k, v] of Object.entries(theme.colors)) {
    if (k !== "light") root.style.setProperty(`--${k}`, v);
  }
  root.style.colorScheme = theme.light ? "light" : "dark";
  root.dataset.theme = theme.id;
  try {
    localStorage.setItem("ludusavi-ui-theme", theme.id);
  } catch {}
  return theme;
}

export function initialTheme() {
  try {
    return localStorage.getItem("ludusavi-ui-theme") ?? "chronologie";
  } catch {
    return "chronologie";
  }
}
