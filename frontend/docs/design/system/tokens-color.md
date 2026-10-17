# Tokens: color (sections 2 and 2.1)

## 2. Tokens

Colors are shadcn CSS variables in OKLCH, in `app/globals.css`, with light (`:root`) and dark (inside `@media (prefers-color-scheme: dark)`). Dark mode follows the system and nothing else: no toggle, no stored choice, no `.dark` class, no `next-themes` (decided, see 14.1). Components use only the Tailwind names that map to them (`bg-primary`, `text-muted-foreground`, `border-input`...). Hard-coded colors, hex values, and arbitrary values (`bg-[#...]`, `w-[317px]`) are not allowed, except the sizes this file names.

### 2.1 Color

Hue 155 is the brand green, hue 85 the grain amber; neutrals carry a trace of the green (chroma 0.004 to 0.02), so the page feels cut from one material.

```css
@import "tailwindcss";
@import "tw-animate-css";
@import "shadcn/tailwind.css";

@custom-variant dark (@media (prefers-color-scheme: dark));

:root {
  color-scheme: light dark;
  --radius: 0.5rem;

  --background: oklch(0.985 0.004 150);
  --foreground: oklch(0.21 0.02 155);
  --card: oklch(1 0 0);
  --card-foreground: oklch(0.21 0.02 155);
  --popover: oklch(1 0 0);
  --popover-foreground: oklch(0.21 0.02 155);

  --primary: oklch(0.42 0.09 155);
  --primary-foreground: oklch(0.985 0.004 150);
  --secondary: oklch(0.95 0.008 150);
  --secondary-foreground: oklch(0.27 0.03 155);
  --muted: oklch(0.962 0.006 150);
  --muted-foreground: oklch(0.48 0.02 155);
  --accent: oklch(0.94 0.014 150);
  --accent-foreground: oklch(0.24 0.03 155);

  --destructive: oklch(0.50 0.19 27);
  --destructive-foreground: oklch(0.985 0.004 150);
  --destructive-soft: oklch(0.955 0.03 27);

  --success: oklch(0.45 0.11 155);
  --success-foreground: oklch(0.985 0.004 150);
  --success-soft: oklch(0.955 0.035 155);
  --warning: oklch(0.50 0.11 65);
  --warning-foreground: oklch(0.985 0.01 85);
  --warning-soft: oklch(0.965 0.05 90);
  --info: oklch(0.46 0.12 250);
  --info-foreground: oklch(0.985 0.004 150);
  --info-soft: oklch(0.955 0.03 250);

  --grain: oklch(0.80 0.16 85);
  --grain-foreground: oklch(0.27 0.06 80);

  --border: oklch(0.90 0.007 150);
  --input: oklch(0.62 0.012 155);
  --ring: oklch(0.50 0.11 155);

  --chart-1: oklch(0.52 0.11 155);
  --chart-2: oklch(0.63 0.13 85);
  --chart-3: oklch(0.52 0.11 250);
  --chart-4: oklch(0.52 0.13 40);
  --chart-5: oklch(0.55 0.09 305);

  --sidebar: oklch(0.968 0.007 150);
  --sidebar-foreground: oklch(0.27 0.025 155);
  --sidebar-primary: oklch(0.60 0.125 85);
  --sidebar-primary-foreground: oklch(0.18 0.03 80);
  --sidebar-accent: oklch(0.925 0.016 150);
  --sidebar-accent-foreground: oklch(0.21 0.03 155);
  --sidebar-border: oklch(0.89 0.008 150);
  --sidebar-ring: oklch(0.50 0.11 155);
}

@media (prefers-color-scheme: dark) {
  :root {
    --background: oklch(0.19 0.012 155);
    --foreground: oklch(0.95 0.006 150);
    --card: oklch(0.225 0.014 155);
    --card-foreground: oklch(0.95 0.006 150);
    --popover: oklch(0.25 0.015 155);
    --popover-foreground: oklch(0.95 0.006 150);

    --primary: oklch(0.78 0.13 155);
    --primary-foreground: oklch(0.20 0.03 155);
    --secondary: oklch(0.29 0.016 155);
    --secondary-foreground: oklch(0.95 0.006 150);
    --muted: oklch(0.27 0.013 155);
    --muted-foreground: oklch(0.73 0.014 155);
    --accent: oklch(0.31 0.02 155);
    --accent-foreground: oklch(0.95 0.006 150);

    --destructive: oklch(0.72 0.17 25);
    --destructive-foreground: oklch(0.17 0.03 25);
    --destructive-soft: oklch(0.30 0.06 25);

    --success: oklch(0.78 0.14 155);
    --success-foreground: oklch(0.18 0.03 155);
    --success-soft: oklch(0.30 0.05 155);
    --warning: oklch(0.82 0.14 80);
    --warning-foreground: oklch(0.22 0.05 80);
    --warning-soft: oklch(0.32 0.05 80);
    --info: oklch(0.78 0.10 250);
    --info-foreground: oklch(0.18 0.03 250);
    --info-soft: oklch(0.30 0.05 250);

    --grain: oklch(0.82 0.15 85);
    --grain-foreground: oklch(0.25 0.05 80);

    --border: oklch(0.33 0.013 155);
    --input: oklch(0.56 0.014 155);
    --ring: oklch(0.78 0.13 155);

    --chart-1: oklch(0.72 0.13 155);
    --chart-2: oklch(0.82 0.15 85);
    --chart-3: oklch(0.72 0.11 250);
    --chart-4: oklch(0.72 0.13 40);
    --chart-5: oklch(0.74 0.10 305);

    --sidebar: oklch(0.16 0.012 155);
    --sidebar-foreground: oklch(0.93 0.008 150);
    --sidebar-primary: oklch(0.82 0.15 85);
    --sidebar-primary-foreground: oklch(0.25 0.05 80);
    --sidebar-accent: oklch(0.27 0.02 155);
    --sidebar-accent-foreground: oklch(0.97 0.005 150);
    --sidebar-border: oklch(0.30 0.013 155);
    --sidebar-ring: oklch(0.78 0.13 155);
  }
}

@theme inline {
  --color-background: var(--background);
  --color-foreground: var(--foreground);
  --color-card: var(--card);
  --color-card-foreground: var(--card-foreground);
  --color-popover: var(--popover);
  --color-popover-foreground: var(--popover-foreground);
  --color-primary: var(--primary);
  --color-primary-foreground: var(--primary-foreground);
  --color-secondary: var(--secondary);
  --color-secondary-foreground: var(--secondary-foreground);
  --color-muted: var(--muted);
  --color-muted-foreground: var(--muted-foreground);
  --color-accent: var(--accent);
  --color-accent-foreground: var(--accent-foreground);
  --color-destructive: var(--destructive);
  --color-destructive-foreground: var(--destructive-foreground);
  --color-destructive-soft: var(--destructive-soft);
  --color-success: var(--success);
  --color-success-foreground: var(--success-foreground);
  --color-success-soft: var(--success-soft);
  --color-warning: var(--warning);
  --color-warning-foreground: var(--warning-foreground);
  --color-warning-soft: var(--warning-soft);
  --color-info: var(--info);
  --color-info-foreground: var(--info-foreground);
  --color-info-soft: var(--info-soft);
  --color-grain: var(--grain);
  --color-grain-foreground: var(--grain-foreground);
  --color-border: var(--border);
  --color-input: var(--input);
  --color-ring: var(--ring);
  --color-chart-1: var(--chart-1);
  --color-chart-2: var(--chart-2);
  --color-chart-3: var(--chart-3);
  --color-chart-4: var(--chart-4);
  --color-chart-5: var(--chart-5);
  --color-sidebar: var(--sidebar);
  --color-sidebar-foreground: var(--sidebar-foreground);
  --color-sidebar-primary: var(--sidebar-primary);
  --color-sidebar-primary-foreground: var(--sidebar-primary-foreground);
  --color-sidebar-accent: var(--sidebar-accent);
  --color-sidebar-accent-foreground: var(--sidebar-accent-foreground);
  --color-sidebar-border: var(--sidebar-border);
  --color-sidebar-ring: var(--sidebar-ring);
  --radius-sm: calc(var(--radius) * 0.6);
  --radius-md: calc(var(--radius) * 0.8);
  --radius-lg: var(--radius);
  --radius-xl: calc(var(--radius) * 1.4);
  --font-sans: var(--font-plex-sans);
  --font-heading: var(--font-plex-sans);
  --font-mono: var(--font-plex-mono);
}
```

**How dark mode is wired** (decided: it follows the system and has no toggle):

- The `dark:` variant and the dark tokens both answer to `prefers-color-scheme`, in CSS only: no script, no cookie, no `localStorage`, no flash on load, nothing to hydrate. `color-scheme: light dark` makes native controls and scrollbars follow.
- Token names did not change. A `globals.css` already generated with a `.dark { ... }` block only needs its selector replaced by `@media (prefers-color-scheme: dark) { :root { ... } }` and the `@custom-variant dark` line replaced as above.
- shadcn's generated `components/ui/sonner.tsx` imports `useTheme` from `next-themes`. Without that package, remove the import and the hook and pass `theme="system"` to `Sonner`. Nothing else in the stack reads a theme.
- Recharts colors come from the `--chart-*` tokens, so charts follow the system too.

Color roles:

| Token | Role |
|---|---|
| `background` / `foreground` | the page and its text |
| `card` | surfaces that sit on the page: auth card, table container, dialogs (`popover` for floating layers) |
| `primary` | the one main action of a screen; links; selected state of checkboxes, radios, switches |
| `secondary` | quiet buttons and neutral badges |
| `muted` / `muted-foreground` | table header background, skeletons, helper text, secondary lines |
| `accent` | hover and keyboard-highlight background of menu items, rows, and options |
| `destructive` / `destructive-soft` | removal and revoke actions, error text, error alerts (soft = background). As a solid fill with `destructive-foreground`: only the stop sign of 6.25 |
| `success`, `warning`, `info` (+ `-soft`) | status badges and alerts; the strong color is for text, icon, and border on the soft background, or as a fill with its `-foreground` |
| `grain` | brand only: the brand mark. Never a button, link, or status. The sidebar's active marker uses `sidebar-primary`, which in light mode is a darker amber than `grain` so that it reaches 3:1 on the sidebar |
| `border` | dividers and card edges |
| `input` | the border of every form control (3:1 against the page) |
| `ring` | the focus ring |
| `chart-1..5` | charts (Recharts through shadcn charts): field green, grain, sky, soil, grape; never as the only way to tell series apart |

**Contrast targets** (WCAG 2.2 AA): text 4.5:1 (large text 3:1), icons, control borders, focus ring, and chart marks 3:1. The pairs below were estimated from OKLCH lightness; `frontend-dev` verifies them with the axe tests and a contrast checker, and if a pair fails, changes its lightness by at most 0.03 and updates this file.

| Pair | Light | Dark |
|---|---|---|
| `foreground` on `background` | about 15:1 | about 14:1 |
| `muted-foreground` on `background` and `muted` | about 6:1 | about 7:1 |
| `primary-foreground` on `primary` | about 8:1 | about 8:1 |
| `destructive-foreground` on `destructive` | about 6:1 | about 7:1 |
| status color on its `-soft` | 5:1 or more | 5:1 or more |
| `input` border on `background` | about 3.6:1 | about 3.6:1 |
| `ring` on `background` | about 6:1 | about 9:1 |
| `chart-2` (amber) on `background` and on `card` | about 3.4:1 and 3.5:1 | about 10:1 |
| `sidebar-primary` (the active marker) on `sidebar` and on `sidebar-accent` | about 3.6:1 and 3.2:1 | about 10:1 |
| `sidebar-primary-foreground` on `sidebar-primary` (if ever used as a fill) | about 4.7:1 | about 9:1 |

The light amber of `chart-2` and `sidebar-primary` had to go well below the brand `grain` (lightness 0.80) to pass 3:1: amber at 0.80 is only about 1.7:1 to 1.9:1 on the page and the sidebar. They are darker golds on purpose; `grain` keeps its value because it is only the brand mark, which carries no information. This is the one case where the "at most 0.03" rule above does not apply.

**Status is never color alone.** Every status badge and alert carries an icon and a word (see 6.9).
