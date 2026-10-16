# Design system

The base of every screen in the web app. Stack: Next.js (App Router), Tailwind CSS v4, shadcn/ui (Radix), lucide-react. Rules for code live in `frontend/CLAUDE.md`; this file says how things look, behave, and read.

Language: this file is in English; every text the user reads is in pt-BR and is written exactly as shown here.

- [1. Direction](#1-direction)
- [2. Tokens](#2-tokens)
- [3. App shell](#3-app-shell)
- [4. Navigation by company kind](#4-navigation-by-company-kind)
- [5. Components: what to use for what](#5-components-what-to-use-for-what)
- [6. Patterns](#6-patterns)
- [7. Inputs and formats](#7-inputs-and-formats)
- [8. Permissions in the interface](#8-permissions-in-the-interface)
- [9. Errors from the API](#9-errors-from-the-api)
- [10. Accessibility](#10-accessibility)
- [11. Voice and tone](#11-voice-and-tone)
- [12. Screen index](#12-screen-index)
- [13. How to write a screen spec](#13-how-to-write-a-screen-spec)
- [14. Decisions](#14-decisions)

---

## 1. Direction

The product is an instrument, not a showcase: the clerk reads tables for hours, the scale operator reads a ticket in the sun, the farm manager types with one thumb. The look follows the work.

- **Field green and grain amber.** The primary color is a deep silo-and-lavoura green. The only second color of the brand is a grain amber, used in one place: the marker of the active item in the sidebar, and the brand mark. Everything else is green-tinted gray, white, and the status colors.
- **Firm edges.** Inputs have visible borders (3:1 against the page, on purpose): a field must be findable in sunlight. Dividers are light; controls are not.
- **Numbers first.** Plex Sans has clean tabular figures. Money, weights, and dates are always right-aligned and tabular; units always follow the number.
- **Quiet chrome.** No gradients, no decorative shadows, no cards inside cards. Borders do the structuring; shadows exist only on layers that float (menus, dialogs, sheets, toasts).
- **One memorable thing:** the amber marker. Nothing else competes with the data.

---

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
| `destructive` / `destructive-soft` | removal and revoke actions, error text, error alerts (soft = background) |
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

### 2.2 Typography

IBM Plex Sans for everything; IBM Plex Mono only for secrets that are copied (the integration key), for identifiers that are copied into another system (a scale's identifier, `screens/weighing/scale-form.md`; the access key of a nota fiscal, `screens/fiscal/invoice.md`), and for the raw JSON block of the audit detail (`screens/audit/change-record.md`). Loaded with `next/font/google` (`IBM_Plex_Sans` weights 400, 500, 600, 700; `IBM_Plex_Mono` weight 400), `subsets: ['latin']`, `display: 'swap'`, exposed as `--font-plex-sans` and `--font-plex-mono`. `<html lang="pt-BR">`.

| Use | Class | Size / line | Weight |
|---|---|---|---|
| Page title (h1) | `text-2xl`, `text-xl` below 640 px | 24/32, 20/28 | 600 |
| Section title (h2), dialog title | `text-lg` | 18/28 | 600 |
| Subsection (h3), card title | `text-base` | 16/24 | 600 |
| Body, inputs on phones | `text-base` | 16/24 | 400 |
| Table cell, button, menu, label, helper | `text-sm` | 14/20 | 400 (labels and buttons 500) |
| Caption, badge, count | `text-xs` | 12/16 | 500 |

- Inputs are `text-base` below 768 px (anything smaller makes iOS zoom the page on focus) and `text-sm` from 768 px (shadcn's default).
- Headings have `tracking-tight`. Body text is never below 14 px; 12 px is only for badges and captions that repeat information shown elsewhere.
- Numbers in tables, totals, money, quantities, dates, documents, and codes use `tabular-nums`. Table number columns are `text-right`.
- `--font-heading` (token in `@theme inline`, 2.1) is the same family as the body (`var(--font-plex-sans)`), so there is one typeface. shadcn's generated components use the `font-heading` class and keep working; a different heading face would be a change to this token only.
- Prose (descriptions, help, empty states) has `max-w-prose` (about 65 characters). Never center body text; headings and the auth page's brand are the only centered things. **One exception:** shadcn's `Empty` keeps its centered layout (icon, title, and sentence centered in the table's container), as generated.
- Sentence case everywhere: no ALL CAPS labels, no Title Case Buttons.

### 2.3 Spacing

Tailwind's 4 px scale. Only these steps are used for layout: 1 (4), 2 (8), 3 (12), 4 (16), 6 (24), 8 (32), 12 (48).

| Where | Value |
|---|---|
| Page padding | 16 px below 768 px, 24 px from 768 px |
| Between fields in a form | 16 px (`gap-4`) |
| Between sections of a page or form | 32 px (`gap-8`) |
| Card padding | 16 px below 768 px, 24 px from 768 px |
| Table cell | `px-3 py-2`; row height 40 px (`h-10`) from 768 px; list rows below 768 px grow with their content and are at least 56 px |
| Header | 56 px (`h-14`) |
| Sidebar | 16 rem expanded, 3 rem rail (shadcn defaults) |
| Touch targets below 768 px | 44 px minimum (buttons `h-11`, inputs `h-11`, menu items `min-h-11`) |
| Touch targets from 768 px | buttons and inputs `h-10`; icon buttons `size-9` at least; never below 24 px |

Content widths: lists fill the width; settings and simple forms `max-w-2xl`; forms with a permissions matrix or an address `max-w-3xl`; the auth card `max-w-sm`; dialogs `sm:max-w-md`, and `sm:max-w-lg` for dialogs with forms.

### 2.4 Radius, elevation, motion, icons

- **Radius:** `--radius: 0.5rem`. Buttons, inputs, badges, and menu items `rounded-md` (about 6 px); cards, dialogs, sheets, and popovers `rounded-lg` (8 px); avatars `rounded-full`. One radius per component class; nothing is rounder than `rounded-xl`.
- **Elevation:** none on the page. `shadow-md` on popovers, dropdowns, and toasts; `shadow-lg` on dialogs and sheets. Separation of regions uses `border`.
- **Motion:** 150 ms ease-out for opening and closing layers (shadcn defaults via `tw-animate-css`). No entrance animations on page load, no hover lift. Skeletons pulse slowly (`animate-pulse`). Everything respects `prefers-reduced-motion`: pulse and slide are turned off, the content just appears.
- **Icons:** `lucide-react`, 16 px (`size-4`) inside buttons, inputs, badges, and table cells; 20 px (`size-5`) in the sidebar and alerts; 24 px in the `Empty` media. Stroke 2 (default). An icon never replaces a word on a button, except the row "more actions" button (`MoreHorizontal`) and the close buttons, which have `aria-label`.

### 2.5 Brand

Working name `Management`, kept in one constant (`lib/brand.ts`, `APP_NAME`). The mark is a 32 px rounded square in `primary` with the app's initial in `primary-foreground` and a 3 px `grain` bar on its left edge. The final logo replaces it without changing sizes (see Q8 in section 14).

---

## 3. App shell

Three layouts exist. Nothing else is allowed.

| Layout | Used by | Contains |
|---|---|---|
| **Public** | `/entrar`, `/cadastro`, `/confirmar` | brand mark, one centered card |
| **Bare** | `/companhias`, `/companhias/nova`, and `/perfil*` while there is no active company; `/companhias/removidas`, `/companhias/removidas/{id}/apagar`, and `/companhias/exportacoes` always (3.7) | header with brand mark and user menu; no sidebar, no company switcher; the connection banner (3.4) |
| **App** | everything else, with an active company | sidebar, header with company switcher and user menu, banner slot, content |

The shell decides which one to render from `GET /me` and the active company: no session is a redirect to `/entrar?retorno={path}`; a session without an active company in a company page opens the picker (`/companhias`).

### 3.1 App layout

```
+-----------------------------------------------------------------------------+
| [=] [ Cerealista Boa Safra  Cerealista v ]                     (LD) Luan v   |  header, h-14
+------------------+----------------------------------------------------------+
| [M] Management   | (banner slot: company-wide notices; empty when none)     |
|                  |                                                          |
| Balança          | Parceiros                         [ + Novo parceiro ]    |
|   (grain only)   | 134 parceiros                                            |
| Estoque          |                                                          |
| Financeiro       | [ Buscar por nome ou documento ] [ Tipo: Todos v ]       |
| Fiscal           | +------------------------------------------------------+ |
| Cadastros        | | table / form / settings                               | |
| |Parceiros       | +------------------------------------------------------+ |
| Companhia        |                                                          |
|   Dados          |                                                          |
|   Membros        |                                                          |
|   Chaves         |                                                          |
| Auditoria        |                                                          |
+------------------+----------------------------------------------------------+
   sidebar            content, p-6
```

(`|Parceiros` is the active item: `bg-sidebar-accent`, semibold (600) against 400 for the others, a 4 px `sidebar-primary` bar on its left edge for the full height of the item (3:1 against both the sidebar and the tinted item, so the active state does not depend on the faint tint), `aria-current="page"`. Groups of modules that do not exist yet or do not serve the company are simply absent. The sidebar shows only the groups of modules that exist; the wireframe lists them all to show the order.)

Below 768 px:

```
+--------------------------------+
| [=] [Cerealista Boa Safra v] (LD)|  header, h-14
+--------------------------------+
| Parceiros        [ + Novo ]    |  PageHeader (primary full width if it does not fit)
| 134 parceiros                  |
| [ Buscar...                  ] |
| [ Tipo: Todos              v ] |
| +----------------------------+ |
| | João da Silva         [..] | |  list rows instead of table
| | 123.456.789-09             | |
| | (14) 99999-9999  [Cliente] | |
| +----------------------------+ |
+--------------------------------+
```

The `[=]` opens the sidebar as a `Sheet` from the left (shadcn `Sidebar` does this by itself below 768 px). Tapping a link closes it. The sheet's accessible title is "Menu" and its description "Menu de navegação da companhia." (visually hidden, for assistive technology).

### 3.2 Sidebar

`Sidebar` (collapsible `icon`) from shadcn, composed in `AppSidebar` (`components/shared`). `ui/sidebar.tsx` is not edited; the amber marker is applied in `AppSidebar` with a `before:` pseudo-element class on the active `SidebarMenuButton`: `before:absolute before:inset-y-0 before:left-0 before:w-1 before:bg-sidebar-primary`, with `data-[active=true]:font-semibold` on the label. In the icon rail (no label) the same bar and the `aria-current` carry the state, and the tooltip names the item.

- **Initial state:** expanded from 1024 px; icon rail between 768 and 1023 px; sheet below 768 px. The user's choice is kept in the `sidebar_state` cookie (shadcn's own). `Ctrl/Cmd+B` toggles it (shadcn's own shortcut).
- **Header:** the brand mark and `APP_NAME`. In the rail, only the mark.
- **Groups:** `SidebarGroup` with a `SidebarGroupLabel` (sentence case, `text-xs`, `text-muted-foreground`), one per module area. Items are `SidebarMenuButton` with a 20 px icon and a label; in the rail, the label becomes a tooltip.
- **Active item:** the route starts with the item's `href`.
- **No footer.** The user menu is in the header.
- **Navigation is data**, a registry in `lib/navigation.ts`; each module's specs add rows. A row:

| Field | Meaning |
|---|---|
| `group` | one of the groups below |
| `label` | pt-BR text |
| `href` | pt-BR path |
| `icon` | lucide icon |
| `kinds` | company kinds that see it (`farm`, `grain_merchant`), copied from the module's `COMPANY_KINDS` |
| `requires` | the permission that makes it visible (`partner:read`), or none when every member sees it; a list means any one of them is enough; the word `owner` means only an owner sees it (the fiscal profile) |

An item shows only when the active company's `kind` is in `kinds` **and** the member is an owner or holds `requires` (any of them, when it is a list); with `requires: owner`, only an owner. A group with no visible item is not rendered.

### 3.3 Header

`h-14`, `border-b`, `bg-background`, sticky. From left to right:

1. `SidebarTrigger` (icon button, `aria-label` "Abrir ou fechar o menu").
2. `CompanySwitcher`.
3. Space.
4. `UserMenu`.

**CompanySwitcher** (`Popover` + `Command`). The trigger is an outline `Button` showing the company name (truncated at 240 px, full name in `title`) and a `ChevronsUpDown` icon; from 768 px a small neutral `Badge` with the kind ("Fazenda" or "Cerealista") sits between. The popover lists the user's companies (`GET /companies`): name, kind, and the document masked in `text-muted-foreground`; the active one has a `Check`. With more than 5 companies, a search field appears at the top ("Buscar companhia"). At the bottom, after a `Separator`, the item "Criar companhia" (`Plus`) goes to `/companhias/nova`. Under it, "Companhias removidas" (`Archive`) goes to `/companhias/removidas`; it is shown only when the user owns at least one removed company (3.7).

Choosing another company: store its id in `localStorage` (`active_company_id`), clear the query cache, go to `/`, and announce "Companhia ativa: {nome}" in a polite live region. No confirmation, no toast. Choosing the active one only closes the popover. With a single company the switcher still opens (to offer "Criar companhia").

The same list is used by the `CompanyPickerDialog` that opens on `400 company_required` (see `screens/party/company-picker.md`).

**UserMenu** (`DropdownMenu`). The trigger is a ghost button with an `Avatar` (the name's initials, `bg-secondary`) and, from 768 px, the first name and a `ChevronDown`. The content:

| Item | Does |
|---|---|
| (label block) | full name, and the e-mail below in `text-muted-foreground`, truncated |
| Meu perfil | `/perfil` |
| Minhas sessões | `/perfil/sessoes` |
| Dados exportados | `/companhias/exportacoes`; shown only when the user has an export being built or ready (3.7) |
| Sair | ends the current session (`DELETE /auth/sessions/current`), clears the cache and `active_company_id`, goes to `/entrar`. A 401 or a 404 `not_found` ("the session is no longer active") means it was already over, so it is handled as done |

There is no theme item: the colors follow the system (see 2.1).

### 3.4 Banner slot

A region right under the header, above the page, for notices that concern the whole company and every screen (for example, a company scheduled to be erased). Empty in the foundation: nothing renders and it takes no space. A banner is an `Alert` (`role="status"`), full width, with an icon, one sentence, and at most one action. Later specs add banners to this slot; a screen never draws its own company-wide banner.

The only banner the shell owns is the connection one: when the browser goes offline, `Alert` (`warning`) "Sem conexão com a internet. Você pode ver o que já carregou, mas não pode salvar." It disappears when the connection returns. It shows in the Bare layout too (the company picker, creating a company, the profile with no active company), right under its header, not only in the App layout.

**Catalog and order.** Several banners can show at once. They stack with 8 px between them, in this order, and none of them can be dismissed: each goes away when its cause does. A banner's action is an `outline` `sm` `Button` inside the `Alert` (to the right of the sentence on desktop; under it, full width at 44 px, on phones).

| Order | Banner | Who sees it | Variant | Spec |
|---|---|---|---|---|
| 1 | Connection | everyone, in both layouts | `warning` | this section |
| 2 | Company to be erased | every member of the company (App layout); the owners also get the button | `warning` | `screens/party/purge-banner.md` |
| 3 | Digital certificate expiring or expired | the owners of the company (App layout) | `info`, `warning`, or `destructive` | `screens/fiscal/certificate-expiry-notice.md` |

### 3.5 Page templates

All pages inside the App and Bare layouts start with `PageHeader`. Pages are one of these:

| Template | Anatomy | Width |
|---|---|---|
| **List** | `PageHeader` (title, count, primary action) > `FilterBar` > `DataTable` > pagination | full |
| **Form** | `PageHeader` with breadcrumb > form sections > sticky `FormActions` | `max-w-2xl` or `max-w-3xl` |
| **Settings** | `PageHeader` > stacked sections, each with its own heading and its own save button | `max-w-2xl` |
| **Choose** | `PageHeader` > list of options as large rows | `max-w-2xl` |
| **Detail** | `PageHeader` with breadcrumb (title, status badges, actions) > sections of `LabeledValue`s (`h2`, a `dl` each) > related tables; the actions are what the record allows (estornar, ver histórico), never a form | `max-w-3xl`; a related table may use the full width |
| **Auth** | brand mark > `Card` with title, one form, links | `max-w-sm` |

`PageHeader`: title (h1), optional description (`text-muted-foreground`, `max-w-prose`), optional count under the title ("134 parceiros"), and actions on the right. The primary action is a `Button` with a leading icon (`Plus` for creating). Below 640 px the actions go under the title and the primary one is full width. There is at most one primary button per screen.

`SectionNav` (when a page belongs to a group of sibling routes, such as Perfil and Sessões) sits right under the `PageHeader`, before the content. Each page keeps its own h1 and `<title>`.

Breadcrumb (`Breadcrumb`) only on pages that sit below a list (`Parceiros / Novo parceiro`); below 640 px it becomes a single `ghost` link with `ChevronLeft` and the parent's name ("Parceiros"). Its `nav` is named "Trilha de navegação" (`aria-label`), not shadcn's English default.

The `<title>` of each page is "{Page} · {APP_NAME}". Each page has exactly one h1, and it is the same text as the `<title>` before the dot.

### 3.6 Public layout

```
+--------------------------------+
|                                |
|          [M] Management        |  brand mark, centered
|                                |
|  +--------------------------+  |
|  | Entrar                   |  |  Card, max-w-sm
|  | Informe seu e-mail ou... |  |
|  |                          |  |
|  | [ field                ] |  |
|  | [ Receber código       ] |  |
|  +--------------------------+  |
|   Ainda não tem conta? Criar   |
+--------------------------------+
```

Background `bg-background`. The card has `border` and no shadow from 640 px; below 640 px the card has no border and no background (the form sits on the page) with 16 px padding, and the content starts at the top, not vertically centered, so the on-screen keyboard never hides the field. From 1024 px the card is centered both ways.

### 3.7 Pages about companies that are not in use

Three pages concern companies the person does not work in now, so they always use the **Bare** layout, even when there is an active company: `/companhias/removidas` and `/companhias/removidas/{id}/apagar` (the removed companies the user owns, and the request to erase one's data; `screens/party/removed-companies.md`, `company-purge.md`) and `/companhias/exportacoes` (the .zip of a company that was erased; `screens/data_export/company-exports.md`). Their `Breadcrumb` follows 3.5, the path to the page's parent: the list of removed companies is `Companhias / Removidas` and the data export is `Companhias / Dados exportados` (their parent is the picker, `/companhias`); the page that asks to erase a removed company's data sits below its list, so it is `Companhias removidas / Apagar os dados`, with the list (`/companhias/removidas`) as the first item. Below 640 px it is the single link of the parent, as 3.5 says. When there is an active company, the Bare header also shows the `ghost` link "Voltar para {nome da companhia}" (`/`), so the person is never stranded without a sidebar.

The shell offers the way into them only when they have something to show, so most people never see them:

- **"Companhias removidas"** (in the company switcher and as a link on the company picker) when `GET /companies?removed=true&per_page=1` has a total above 0. The `removed` parameter is the API as built (the removed companies the user owns, newest removal first) and is in `openapi.json`; the entry stays hidden on any error.
- **"Dados exportados"** (in the user menu and as a link on the company picker) when `GET /company-exports` has at least one export `building` or `ready`.

Both reads happen once after the first paint, with `staleTime` 5 minutes, refreshed after the person removes a company, asks for a purge, or opens either page. An error or a slow answer hides the entry and shows nothing: the pages are also reachable by their address.

---

## 4. Navigation by company kind

`CompanyKind`: `farm` (Fazenda) and `grain_merchant` (Cerealista). The kind decides the menu (see Company kinds in `backend/CLAUDE.md`); modules that do not serve the kind are absent from the sidebar, and a direct link to them shows the "not available" state (6.7). The permissions matrix (6.10) hides the resources of those modules the same way (Q66).

Group order in the sidebar, top to bottom. A group is added by the spec of the module that owns it.

| Group (label) | Module | `farm` | `grain_merchant` | Entries |
|---|---|---|---|---|
| Balança | `weighing` | no | yes | defined by the weighing specs |
| Estoque | `inventory` | yes | yes | defined by the inventory specs |
| Comercial | `finance` | yes | yes | defined by the finance specs: the grain trade (contracts, lousa, purchases, sales, withdrawals) |
| Financeiro | `finance` | yes | yes | defined by the finance specs: the money (contas a pagar e a receber, accounts, lançamentos, supplies, freight, categories) |
| Fiscal | `fiscal` | yes | yes | defined by the fiscal specs |
| Cadastros | `party` | yes | yes | Parceiros |
| Companhia | `party`, `auth` | yes | yes | Dados da companhia, Membros, Chaves de integração |
| Auditoria | `audit` | yes | yes | defined by the audit specs |

Entries defined by the foundation:

| Group | Label | Route | Icon | Visible when |
|---|---|---|---|---|
| Cadastros | Parceiros | `/parceiros` | `Handshake` | `partner:read` |
| Companhia | Dados da companhia | `/companhia` | `Building2` | every member |
| Companhia | Membros | `/membros` | `Users` | `member:read` |
| Companhia | Chaves de integração | `/chaves-de-integracao` | `KeyRound` | `integration_key:read` |

Entries defined by the stock and audit specs (backlog #4 and #5); both groups serve both company kinds:

| Group | Label | Route | Icon | Visible when |
|---|---|---|---|---|
| Estoque | Saldos | `/estoque/saldos` | `Boxes` | `stock_balance:read` |
| Estoque | Movimentos | `/estoque/movimentos` | `ArrowLeftRight` | `movement:read` |
| Estoque | Produtos | `/estoque/produtos` | `Package` | `product:read` |
| Estoque | Safras | `/estoque/safras` | `Sprout` | `harvest:read` |
| Auditoria | Alterações | `/auditoria/alteracoes` | `History` | `change_record:read` |
| Auditoria | Requisições | `/auditoria/requisicoes` | `Activity` | `request_record:read` |

Entries defined by the weighing specs (backlog #6 to #8); the group serves grain merchants only, so a farm never sees it and a direct link shows the "not available" state:

| Group | Label | Route | Icon | Visible when |
|---|---|---|---|---|
| Balança | Tickets | `/balanca/tickets` | `ReceiptText` | `ticket:read` |
| Balança | Códigos da balança | `/balanca/codigos` (opens the first of Participantes, Produtos, Descontos the member may read) | `Link2` | any of `participant_alias:read`, `product_alias:read`, `discount_alias:read` |
| Balança | Balanças | `/balanca/balancas` | `Scale` | `scale:read` |

Entries defined by the finance and contract specs (backlog #9 and #10). `finance` has two groups so that the grain buyer and the financial clerk each find their work together; both serve both company kinds. The order inside each group is the order below:

| Group | Label | Route | Icon | Visible when |
|---|---|---|---|---|
| Comercial | Contratos | `/comercial/contratos` | `FileSignature` | `contract:read` |
| Comercial | Lousa | `/comercial/lousa` | `TrendingUp` | `board_price:read` |
| Comercial | Compras de grão | `/comercial/compras` | `ShoppingCart` | `purchase:read` |
| Comercial | Vendas | `/comercial/vendas` | `BadgeDollarSign` | `sale:read` |
| Comercial | Retiradas | `/comercial/retiradas` | `PackageOpen` | `withdrawal:read` |
| Financeiro | Contas a pagar | `/financeiro/contas-a-pagar` | `HandCoins` | `title:read` |
| Financeiro | Contas a receber | `/financeiro/contas-a-receber` | `Coins` | `title:read` |
| Financeiro | Contas e caixa | `/financeiro/contas` | `Landmark` | `account:read` |
| Financeiro | Lançamentos | `/financeiro/lancamentos` | `BookText` | `transaction:read` |
| Financeiro | Compras de insumos | `/financeiro/compras-de-insumos` | `PackagePlus` | `input_purchase:read` |
| Financeiro | Fretes | `/financeiro/fretes` | `Truck` | `freight:read` |
| Financeiro | Categorias | `/financeiro/categorias` | `Tags` | `category:read` |
| Financeiro | Resumo por categoria | `/financeiro/resumo-por-categoria` | `ChartColumn` (or its alias in the installed `lucide-react`) | `finance_report:read` |
| Financeiro | Configurações | `/financeiro/configuracoes` | `SlidersHorizontal` | any of `sale:read`, `withdrawal:read` |

The settings page has no permission of its own in the module (any member may read it, only an owner changes it); the entry shows to the members who work with sales and withdrawals, so a member with no finance permission does not see a menu item that leads nowhere.

Entries defined by the fiscal specs (backlog #11 to #13); the group serves both company kinds. The order is the one below: the daily work first, the set-up after it. "Perfil fiscal" is owner only (`requires: owner`, 3.2). The icons may be aliases in the installed `lucide-react`.

| Group | Label | Route | Icon | Visible when |
|---|---|---|---|---|
| Fiscal | Notas | `/fiscal/notas` | `FileText` | `invoice:read` |
| Fiscal | Regras fiscais | `/fiscal/regras` | `Grid3x3` | `tax_rule:read` |
| Fiscal | Perfis de cliente | `/fiscal/perfis` (opens the first of Perfis and Parceiros the member may read, as Códigos da balança does) | `UserRoundCog` | any of `tax_profile:read`, `partner_tax_profile:read` |
| Fiscal | NCM dos produtos | `/fiscal/produtos` | `ScanBarcode` | `product_tax:read` |
| Fiscal | Perfil fiscal | `/fiscal/perfil` | `Stamp` | owner only |

The two pages about a company that is gone (`/companhias/removidas`, `/companhias/exportacoes`) are not in the sidebar: they are in the Bare layout and are reached as 3.7 says.

Icon suggestions for the other groups, so later specs stay consistent: Balança `Scale`, Estoque `Warehouse` (the group's own icon, when the rail needs one), Comercial `Wheat`, Financeiro `Wallet`, Fiscal `FileText`, Auditoria `ScrollText`.

**The home (`/`)** has no screen: it redirects to the first visible item of the sidebar, in the order of the groups above (Tickets for a cerealista member who may read tickets; Saldos for a member who may read balances and not tickets, and on a farm; before the stock screens, Parceiros; or Dados da companhia when the member can see nothing else). When a module adds a real home, it replaces this redirect (see Q9 in section 14).

---

## 5. Components: what to use for what

shadcn components are used as generated (`components/ui/`), changed only for theming. Anything composed from them and used by more than one module lives in `components/shared/`.

### 5.1 shadcn components

| Need | Component | Notes |
|---|---|---|
| Any button | `Button` | `default` (primary, one per screen), `secondary`, `outline` (cancel, filters, row-level actions), `ghost` (icon buttons, toolbar), `destructive` (only inside the confirmation of a removal, and the "Remover" of a settings danger zone), `link` (inline). Sizes: `sm` (table toolbars), `default`, `lg` (auth pages and mobile sticky bars), `icon`. A pending button shows `Spinner` before the pending label and is `disabled` |
| Text, e-mail, number-like text | `Input` | always inside `Field` |
| Several lines | `Textarea` | reasons, notes |
| Field structure | `Field`, `FieldGroup`, `FieldLabel`, `FieldDescription`, `FieldError`, `FieldSet`, `FieldLegend` | with React Hook Form's `Controller`; `data-invalid` on `Field` and `aria-invalid` on the control |
| A prefix or suffix inside an input (R$, kg, search icon, clear button) | `InputGroup` | |
| Pick one of up to 7 options | `Select`; for 2 to 4 options that matter at a glance, `RadioGroup` | |
| Pick one of many, searchable | `Popover` + `Command` (a combobox) | municipalities, companies when there are many |
| Pick several of a few | group of `Checkbox` inside a `FieldSet` | partner types |
| On or off that applies at once | `Switch` | never inside a form that has a Save button; use `Checkbox` there |
| One option shown as a large card | `RadioGroup` with each item wrapped in a bordered label | company kind, role |
| The 6-digit access code | `InputOTP` | see 7.9 |
| A date | `Input` with mask + `Popover` + `Calendar` (react-day-picker, pt-BR) | see 7.5 |
| A table | `Table` + TanStack Table | see 6.1 |
| Pagination | `Pagination` + `Select` for the page size | |
| A label that states a status | `Badge` | see 6.9 |
| A grouped surface | `Card` | auth card, settings sections that need to be told apart. Never a card inside a card |
| A message inside the page | `Alert` | see 6.8 |
| A short message that goes away | `sonner` (`Toaster`, `theme="system"`) | see 6.8 |
| A loading placeholder | `Skeleton` | shaped like the final content |
| A bar that shows how much of a total was reached (a contract's delivery) | `Progress` | decoration only (`aria-hidden`): the same numbers are always written beside it ("300,00 de 500,00 sc") |
| A spinner in a button | `Spinner` | only inside buttons and inline "salvando"; never alone on a page |
| An empty list or result | `Empty` | see 6.6 |
| A confirmation of a destructive or irreversible step | `AlertDialog` | see 6.5 |
| A dialog with a short form or a result | `Dialog` | one task, at most 4 fields |
| A side panel on desktop, a bottom panel on phones | `Sheet` | filters on phones; never for long forms |
| A menu of actions | `DropdownMenu` | row actions, user menu |
| Help that is not essential | `Tooltip` | desktop only, never the only place for information; it also labels icon-only buttons together with `aria-label` |
| Collapsible optional block | `Collapsible` | the address in the partner form |
| Navigation structure | `Sidebar`, `Breadcrumb`, `Separator`, `Avatar` | |

Not used: `Tabs` for navigating between routes (its semantics are for panels in one page; see `SectionNav` below), `Drawer` (vaul; `Sheet` does the job), hover cards, carousels.

### 5.2 Shared components

Names are the contracts the specs use. Each one is described by behavior, not by code.

| Component | Does |
|---|---|
| `AppShell`, `AppSidebar`, `AppHeader`, `CompanySwitcher`, `CompanyPickerDialog`, `UserMenu`, `AppBanner` | the shell (section 3) |
| `PageHeader` | title, description, count, actions, breadcrumb (3.5) |
| `SectionNav` | links styled as underlined tabs for sibling routes (Perfil, Sessões). A `nav` with `aria-label`, the current link has `aria-current="page"`. Created because `Tabs` is not for routes |
| `DataTable` | TanStack Table in manual mode with `meta.total`, the loading, empty, and error states, the mobile list renderer, and the pagination footer (6.1) |
| `FilterBar`, `SearchInput`, `PeriodFilter` | search box with debounce, filters synced to the URL, and the period filter with presets (6.2). `PeriodFilter` takes `value`, `onChange`, `kind` (`past`, the default, or `due`), `allowAll`, and, optional, `label` and `description` (6.2) |
| `CodeConfirmation` | the step where the person types the 6-digit code they received: `/confirmar`, the contact-change dialog, later the company purge (6.11) |
| `ProductCombobox`, `PartnerCombobox`, `HarvestSelect` | pickers of a product, a partner, and a harvest, for forms and filters (6.12) |
| `EmptyState`, `ErrorState`, `ForbiddenState`, `NotAvailableState` | page-level and table-level states (6.6, 6.7) |
| `FormActions` | the Save and Cancel bar, sticky on phones (6.3) |
| `ConfirmDialog` | `AlertDialog` with the `simple` and `strong` variants (6.5) |
| `ReverseMovementDialog` | the estorno of a stock movement (6.5): a `simple` `ConfirmDialog` with the title, the consequence by kind of movement, and the result; the API takes no reason (Q20). Defined in `screens/inventory/movement.md`; used by that page and by the pages of a purchase, a sale, and a purchase of supplies (finance), so it lives in `components/shared` |
| `MoneyInput`, `QuantityInput`, `DateInput`, `DocumentInput`, `PhoneInput`, `CepInput`, `ContactInput`, `CodeInput` | masked inputs (section 7) |
| `PermissionsField` | the matrix of permissions (6.10) |
| `LabeledValue` | a read-only label and value pair; an empty value shows "—" with the hidden text "não informado" |
| `StatusBadge` | the badge variants of 6.9 |
| `RequirePermission`, `useCan(permission)` | show or hide by the member's permission (section 8) |
| `Money`, `Quantity`, `DateTime`, `Document`, `Phone` | display components for formatted values (7.10) |
| `Ncm`, `AccessKey`, `FileSize` | display components for the fiscal and file formats (7.11); `AccessKey` has the "Copiar" button |
| `NcmInput`, `AccessKeyInput` | masked inputs for the NCM and the 44-digit access key (7.11) |
| `FileInput` | choosing a file to send: the certificate, the XML and the PDF of a note (6.17) |
| `AddressFields` | the address group (CEP, rua, número, complemento, bairro, UF, município with its IBGE code): the group of the partner form, moved here because the fiscal profile needs it too. Props: all required but the complemento, or all-or-nothing (the partner form wraps it in its `Collapsible` and "Limpar endereço"). The behavior and messages are those of `screens/party/partner-form.md` |
| `OperationInvoices`, `IssueInvoiceDialog` | the block "Notas fiscais" of a sale, a purchase, a purchase of supplies, and a freight, and the dialog that issues the note of a sale (`screens/fiscal/issue-invoice-dialog.md`); shared because finance pages and the fiscal module meet there, as `ReverseMovementDialog` does |
| `CancelPurgeDialog` | the `simple` `ConfirmDialog` that cancels a company's purge, used by the banner, `/companhia`, `/companhia/apagar`, and the list of removed companies. Props: the target (the active company, or a removed one by id) and its name. The texts of the active company are in `screens/party/purge-banner.md`; those of a removed one, in `screens/party/removed-companies.md` |

---

## 6. Patterns

### 6.1 Lists (the home of each area)

A list is a dense table with search, filters, and a pager. Defaults are chosen so that the clerk opens the screen and already sees what matters (the active company, the latest harvest, today, when the module has them).

```
+------------------------------------------------------------------------------+
| Parceiros                                               [ + Novo parceiro ]  |
| 134 parceiros                                                                |
|                                                                              |
| [ (lupa) Buscar por nome ou documento    (x) ]  [ Tipo: Todos v ]  Limpar    |
| +--------------------------------------------------------------------------+ |
| | Nome           Documento        Telefone         Tipos            [..]   | |
| |--------------------------------------------------------------------------| |
| | João da Silva  123.456.789-09   (14) 99999-9999  [Cliente]        [..]   | |
| | ...                                                                      | |
| +--------------------------------------------------------------------------+ |
| 21–40 de 134      Linhas por página [20 v]     < Anterior  1 2 [3] 4  Próxima > |
+------------------------------------------------------------------------------+
```

- **Table:** `Table` with a visually hidden `caption` ("Lista de parceiros"). Header row in `bg-muted`, `text-sm`, `font-medium`, sticky under the page header when the table scrolls. Rows `h-10`, hover `bg-accent`, a 1 px `border-b`. No zebra stripes.
- **Columns:** text left; money, quantities, counts, and dates right-aligned with `tabular-nums`; badges and status left. The first column is the row's main identifier and is a link (the whole row is not clickable; the link is, so keyboard and screen readers work). The last column is the actions menu.
- **Row actions:** `DropdownMenu` on a `ghost` icon button (`MoreHorizontal`, `aria-label` "Ações de {nome}"). Items: the edit (or "Ver"), then other ways into the record ("Ver movimentos", "Ver histórico"), then a `Separator`, then the destructive one in `text-destructive`. The menu only has what the member may do (section 8). **"Ver histórico"** opens the audit list filtered to that record (`/auditoria/alteracoes?entidade={entity}&registro={id}`, see `screens/audit/change-records.md`) and is shown only to an owner or a holder of `change_record:read`; the lists of the stock specs have it, and the foundation lists (partners, members, keys) can add it with no other change.
- **No sorting** unless the list's API offers it. The order is the API's.
- **Mobile (< 768 px):** the table becomes a list of rows (`DataTable`'s `mobileRow`): the name as a link on the first line, the other main values below in `text-sm text-muted-foreground`, badges at the end, and the actions button at the top right. No horizontal scrolling for the main information. A table with more columns than the phone can show (reports) is the exception and scrolls inside its container with a visible scrollbar and sticky first column.
- **Pagination footer:** "{início}–{fim} de {total}" on the left; "Linhas por página" `Select` (20, 50, 100; default 20) and `Pagination` (Anterior, up to 5 page numbers with ellipsis, Próxima) on the right. Below 768 px: "Anterior", "Página 3 de 7", "Próxima", full width. The footer is hidden when the total fits in the smallest page size (20) and only the count stays under the title.
- **Small lists** (sessions, integration keys): the screen requests `per_page=100` and shows the pager only past 100 rows.
- **Fetching:** while a page or a filter reloads, the old rows stay at `opacity-60` with `aria-busy="true"` on the table; no flash of skeleton. The skeleton appears only on the first load.
- **State in the URL** (nuqs): `busca` (search), `tipo` and other filters named in pt-BR, `pagina`, `por_pagina`. The values of enum filters are the API's values (`tipo=customer`). Changing a filter or the search resets `pagina` to 1.

### 6.2 Filters and search

- `FilterBar`: the search box first (full width on phones), then selects. A `Limpar filtros` ghost button appears only when a filter or the search is active.
- **Search:** `SearchInput` is an `InputGroup` with a `Search` icon on the left and a clear button (`X`, `aria-label` "Limpar busca") on the right when it has text. Debounced 300 ms; Enter searches at once. The API parameter is `search`. The label is hidden visually but present (`aria-label` or an `sr-only` `FieldLabel`) and the placeholder is the hint ("Buscar por nome ou documento"). The search value is never put in a toast or a log.
- **Selects:** the first option is "Todos" (all); `Select` shows the filter name in the trigger ("Tipo: Todos") so the closed control still says what it filters.
- **On phones:** the search is always visible; with up to 2 more filters they stay inline, stacked; with 3 or more, they go into a `Sheet` (side `bottom`) opened by a "Filtros" outline button that shows the count of active filters ("Filtros (2)"), with "Aplicar" and "Limpar" in the sheet's footer.
- **Period** (`PeriodFilter`): an outline button that shows the period in words ("Últimos 7 dias") or in dates ("01/10/2026 a 14/10/2026") and opens a `Popover` with the presets (Hoje, Ontem, Últimos 7 dias, Últimos 30 dias, Este mês, Personalizado). "Personalizado" shows two `DateInput`s ("De", "Até") and an "Aplicar" button; the end can not be before the start ("A data final não pode ser antes da inicial."). The screen's spec names the default. The presets are a list of radio options (arrow keys move, Enter chooses, the chosen one shows `Check`); choosing a preset applies it and closes the popover, Esc closes without changing, and focus returns to the button. Below 768 px the popover opens as a bottom `Sheet`.
  - **URL:** `periodo` (`hoje`, `ontem`, `7d`, `30d`, `mes`, `personalizado`, and `todos` where a screen enables it) and, for `personalizado`, `de` and `ate` (`yyyy-MM-dd`). A preset is resolved to dates when the page loads, so a saved link of "hoje" opens on the day it is used.
  - **Optional preset "Todo o período"** (`periodo=todos`): sends no `from` and no `to`. It is listed last, before "Personalizado", and only on the screens whose spec enables it (the tickets list does). Links that must show a record's whole history, or every ticket in one situation, use it. The trigger then reads "Período: Todo o período".
  - **API:** `from` and `to`, ISO 8601 times with an offset, both included and both optional (`openapi.json`, audit and movement lists, and the lousa's history). **The finance lists (contas, lançamentos, baixas, purchases, sales, withdrawals, purchases of supplies, freights, the category report) and the fiscal list of notes take `from` and `to` as dates, `yyyy-MM-dd`**, both included: the screen sends the first and the last day of the period as chosen in Brasília time, with no time and no offset, and it never sends a time to them. The spec of each screen says which of the two it uses. The category report is the one that requires both dates; every other list takes them as optional. The screen sends the start of the first day and the end of the last day in Brasília time: `2026-10-01T00:00:00-03:00` and `2026-10-31T23:59:59.999-03:00` (the fraction keeps a record from the last second of the day from being left out; the `openapi.json` example stops at `:59`, so `frontend-dev` confirms the API accepts the fraction). A time without its offset is a 400 `bad_request`, so the value is always built with `@date-fns/tz`, never by hand, and the generated client encodes the `+` of an offset as `%2B`. `to` before `from` is a 422 `invalid` on `to`; the popover's own message ("A data final não pode ser antes da inicial.") shows first.
  - A list that is opened from a record (a deep link with `registro` or `requisicao`) opens with no period, so the record's whole history shows (see Q22 in section 14).
  - **Due-date presets** (lists of what falls due: `screens/finance/titles.md`): the same button and popover with these presets instead, because a due date looks forward: Hoje, Amanhã, Próximos 7 dias (today and the six days after), Próximos 30 dias, Este mês, Todo o período, Personalizado. The URL values are `hoje`, `amanha`, `proximos-7d`, `proximos-30d`, `mes`, `todos`, `personalizado` (with `de` and `ate`). The screen's spec says when it uses this set.
  - **What the closed button says.** The visible text is the period alone ("Últimos 7 dias", "Este mês", "01/10/2026 a 14/10/2026"); the word "Período:" is hidden text at the start of its accessible name, and the title of the sheet on phones. Only "Todo o período" shows the word ("Período: Todo o período"), because alone it would read as a heading. The `Label` columns and wireframes of the list specs that write "Período: Últimos 30 dias" give the accessible name of the control, not what is drawn.
  - **`label` and `description`.** A list may rename the control: `label` takes the place of "Período" in the accessible name, in the "Todo o período" text, and in the sheet's title; `description` is a one-line helper inside the popover (and under the sheet's title) for a period that needs explaining. The due-date lists pass `label="Vencimento"` and `description="Mostra as contas com alguma parcela que vence no período."` (`screens/finance/titles.md`), so their closed control reads "Vencimento: Todo o período" and, with another preset, "Próximos 7 dias" with the hidden prefix "Vencimento:". Until the props exist in `PeriodFilter`, the build shows "Período: Todo o período" and the helper as a line under the filters while a period is applied.
- **Filter chips.** A filter that arrives from a link and has no control of its own (the ticket of a freight, the operation of a note, one code of the scale) is shown as a chip: a `secondary` `sm` `Button` with its text and an `X` (`aria-hidden`). Its accessible name always says that it removes a filter, and the visible text is part of it (WCAG 2.5.3): a chip that is one button is named "{texto} (remover filtro)" ("Só desta venda (remover filtro)"); a chip whose `X` is a separate icon button beside the text names that button "Remover o filtro: {texto em minúsculas}" ("Remover o filtro: só este participante"). Removing a chip sends focus to the page heading.

### 6.3 Forms

Rules (the same everywhere):

- React Hook Form + Zod, `mode: 'onTouched'` (validates when a field loses focus, then on every change once it was touched). One column. The label is above the control (`FieldLabel`), never inside it; placeholders are examples, not labels.
- **Required is the default, optional is marked:** an optional field ends its label with " (opcional)" in `text-muted-foreground`. No asterisks.
- **Helper text** under the control (`FieldDescription`, `text-sm text-muted-foreground`) when a rule or an example prevents an error. Not for the obvious.
- **Error text** under the control (`FieldError`) replaces the helper: `AlertCircle` icon + the message in `text-destructive`, the control gets `aria-invalid="true"` and a destructive border. The message says what to do ("Informe o nome.", "Confira o e-mail. Exemplo: nome@empresa.com.br."). Never "Campo inválido".
- **Masks and paste:** every masked input accepts pasting both formatted and unformatted text, and strips what it does not need.
- **Autocomplete:** identity fields carry the right `autocomplete` (`name`, `email`, `tel-national`, `one-time-code`, `street-address`, `postal-code`, `username`); fields that must not be remembered use `autocomplete="off"`.
- **Autofocus:** the first field of a form that opens on its own (not inside a long page) takes focus.
- **Enter** submits (not inside a `Textarea`). The primary action is the form's `type="submit"` button.
- **Submitting:** the form is wrapped in a `fieldset` that becomes `disabled`; the submit button shows `Spinner` + the pending label ("Salvando…") and is disabled. The form never submits twice.
- **On submit with errors:** focus goes to the first invalid control and it scrolls into view. A form with more than 8 fields also shows an `Alert` (destructive) at the top: "Corrija os campos marcados para continuar."
- **API errors:** a 422 `invalid` goes to its field (`setError(field, { message })`) and the field takes focus; other errors follow section 9.
- **Leaving a dirty form:** `Cancelar` on a form with unsaved changes opens a `ConfirmDialog` ("Descartar as alterações?", "O que você digitou será perdido.", "Descartar" / "Continuar editando"). Closing the tab shows the browser's own warning.
- **Sections:** a long form is divided by `h2` headings and a `Separator`, not by cards. Optional groups the user rarely needs go in a `Collapsible` that starts closed (and opens by itself when it has a value or an error).
- **Field widths:** a field is as wide as its content needs, up to the form's width. Short codes (UF, CEP, number) are narrow (`max-w-32`). Pairs that belong together (cidade and UF, número and complemento) share a row from 768 px (`grid-cols-2` or `sm:grid-cols-[1fr_8rem]`); on phones every field is full width.

**`FormActions`** (the bar with Save and Cancel):

- From 768 px: at the end of the form, right-aligned: `Cancelar` (`outline`) then the primary button. A form that is also used to enter many records (a clerk's registry) adds a third, `secondary` button "Salvar e cadastrar outro" before the primary; it saves, clears the form, moves focus to the first field, and shows the success toast.
- Below 768 px: a sticky bar at the bottom (`sticky bottom-0`, `bg-background`, `border-t`, padding `p-4` plus the safe-area inset), two buttons side by side (`Cancelar` outline, primary), each `flex-1` and `h-11`. "Salvar e cadastrar outro" moves into the top-right of the page as an `outline` button only if the spec asks for it.
- The primary button's label is the verb + the object ("Salvar parceiro" only when needed; "Salvar" is enough on a page whose title names the object). Creating screens use the creating verb: "Cadastrar parceiro", "Adicionar membro", "Criar chave", "Criar companhia".

Two more rules for forms and detail pages:

- **Fields that appear or go away** (a type that changes the form) are announced politely, in a hidden `aria-live="polite"` paragraph: "Campos de {assunto} mostrados" and "Campos de {assunto} ocultos" ("Campos da conta bancária ocultos", "Campos da nota ocultos"). The word is "ocultos", never "escondidos", the same as the button "Ocultar senha".
- **A copy button** reads "Copiar" with the `Copy` icon and, for 3 seconds after the click, "Copiado" with the `Check` icon, so the state does not depend on the word alone. Its accessible name keeps the visible word first and names what it copies ("Copiar chave de acesso", "Copiar o identificador da balança"; while copied, "Copiado chave de acesso", "Copiado o identificador da balança") and a hidden polite status says what was copied ("Chave de acesso copiada.", "Identificador copiado.").

Read-only mode: when the member may see but not change a record, the same page shows the fields as `LabeledValue`s (no disabled inputs), an `Alert` (`info`) "Você pode ver estes dados, mas não pode alterá-los.", and no `FormActions`, only one `outline` button "Voltar" to the list or the record (full width at 44 px on a phone).

### 6.4 Dialogs and sheets

| Use | Component |
|---|---|
| Confirm a destructive or irreversible step | `AlertDialog` (6.5) |
| One short task or a result the user must read (a new key) | `Dialog` |
| Filters and pickers on phones | `Sheet` side `bottom` |
| Everything else (long forms, anything with a permissions matrix or an address) | its own page |

- Every dialog has a title, a one-line description (`DialogDescription`), content, and a footer. Footer buttons: the dismiss on the left or top (`outline`), the confirm on the right or bottom (`default`, or `destructive`). Below 640 px the footer stacks and the confirm is on top.
- Esc and the close button close a `Dialog`; an `AlertDialog` closes only by its buttons and Esc. A dialog whose closing loses something that cannot be recovered (the new integration key) closes only by its explicit button.
- Focus goes to the first control (or to `Cancelar` in an `AlertDialog`, which is Radix's default), stays inside, and returns to the button that opened it.
- A dialog never opens another dialog.
- **Two steps in one dialog** are allowed when the second step needs the first one's answer and both are short (type a contact, then the code that arrived). The title names the step ("Alterar e-mail", then "Confirme o novo e-mail"); the footer changes with the step; focus moves to the first control of the new step; a visually hidden `aria-live="polite"` text announces "Passo 2 de 2". A link inside the second step ("Corrigir o e-mail") goes back to the first. Never more than two steps: a longer flow is a page. Closing the dialog (Esc, the close button, "Cancelar") is allowed in any step and asks nothing, as long as what was typed can be typed again.

### 6.5 Confirmations

Two variants of `ConfirmDialog`:

**simple**: for removals the system can live with.

```
+------------------------------------------+
| Remover o parceiro João da Silva?        |
| Ele sai da lista de parceiros. Esta ação |
| não pode ser desfeita.                   |
|                                          |
|              [ Cancelar ] [ Remover ]    |
+------------------------------------------+
```

- Title: the verb as a question + the object's name. Body: the consequence, in one or two sentences, and "Esta ação não pode ser desfeita." only when it is true. Buttons are named by the action (`Cancelar` and `Remover`), never "Sim" and "Não" or "OK".
- While the request runs: the confirm button shows `Spinner` + "Removendo…", both buttons disabled. On success the dialog closes and a toast says "{Objeto} removido." On error the dialog stays open (section 9): the business-rule codes its spec names (`category_in_use`, `last_owner`...) show as an `Alert` inside it with the API's message; any other error is a toast.

**strong**: for the steps that end a company's access or an account. The same, plus a field: "Para confirmar, digite {texto}" with an `Input`; the confirm button stays disabled until the text matches exactly (case-insensitive, trimmed). The text is the company's name or the word shown in the spec.

**Estorno** (reversing a posted record; used by later modules): a `simple` `ConfirmDialog` titled "Estornar {registro}?", explaining that the original stays in the history and a reversing record is created, with the consequence written in the body and the confirm button "Estornar" (`destructive`). It has no field: the API's estorno of a movement takes no body and so no reason (`POST /movements/{id}/reverse`, decided in Q20), and the baixa's takes none either (`screens/finance/settlement-dialog.md`); the audit record still holds who did it and when. The result is shown by a toast "{Registro} estornado." and the original row gains the `Estornado` badge.

If a module's API ever takes a reason, the estorno becomes a `Dialog` (not an `AlertDialog`, because it has a field) with a `Textarea` "Motivo" whose rules come from that module's spec. No module does today.

Where a confirmation has a button that is also called "Cancelar" in the business (cancel a sale, cancel a withdrawal), the dismiss button is "Voltar", so the two words never sit side by side.

### 6.6 Empty, loading, and error states

Every view has all of them. Texts are in each screen's spec; the forms are fixed here.

| State | Look | Rule |
|---|---|---|
| **Loading, first load** | `Skeleton` shaped like the final content: 8 table rows (or 5 list rows below 768 px), the form's field blocks, the settings sections. The page header shows its real title at once | no spinners on pages; no layout shift when data arrives |
| **Loading, again** | old content at `opacity-60`, `aria-busy="true"` | |
| **Empty, nothing yet** | `Empty` inside the table's container: a 24 px icon in `EmptyMedia`, a title ("Nenhum parceiro cadastrado"), one sentence that says what the list is for, and the primary action ("Cadastrar parceiro") if the member may create | the member without permission to create sees the sentence and no button |
| **Empty, filtered** | `Empty` with title "Nada encontrado", the sentence names the search or filters, and a `Limpar filtros` button | |
| **Error loading** | `Alert` (destructive) in the content area with the API's message (or the network text), and a `Tentar de novo` button; for a whole page `error.tsx` renders `ErrorState` with the same elements | a retry never reloads the whole page |
| **Success** | a toast (6.8), plus the new state in the page | |

### 6.7 Page-level states

| State | Where | Text |
|---|---|---|
| **No permission** (`ForbiddenState`) | a page the member may not open (a 403 on its first query, or a deep link to it) | icon `Lock`, title "Sem permissão para ver esta página", text "Peça a um dono da companhia para liberar o acesso.", button "Voltar ao início" |
| **Not found** | an id that does not exist in the company (404) | icon `SearchX`, title "Registro não encontrado", text "Ele pode ter sido removido. Volte para a lista e tente de novo.", button "Voltar para {lista}" |
| **Not available** (`NotAvailableState`) | a module's route that the company's kind does not serve (404 on a module route) | icon `Ban`, title "Esta área não existe para a sua companhia", text "Ela não faz parte do tipo de companhia que você usa.", button "Voltar ao início" |
| **Unknown route** | `not-found.tsx` | icon `SearchX`, title "Página não encontrada", text "Confira o endereço ou volte ao início.", button "Ir para o início" |
| **Server error** | `error.tsx` | icon `TriangleAlert`, title "Não foi possível carregar", text "Tente de novo. Se continuar, avise quem cuida do sistema.", button "Tentar de novo" |

### 6.8 Messages: toasts and alerts

- **Toast** (`sonner`): the result of an action that left the user on the same page or took them elsewhere. Position bottom right; below 768 px full width at the bottom, lifted above the sticky bar (`mobileOffset` 80 px). Success toasts last 5 seconds. **Error toasts stay until dismissed** and have a close button, so a field worker who looked away does not miss them. Only one toast per action. The toast region is labelled "Notificações" and a toast's close button "Fechar" for screen readers. A toast never carries an essential instruction (use an `Alert` for that), and never carries personal data beyond a record's name.
- **Info toast** (`sonner` `info`, icon `Info`): a neutral notice that nothing failed and nothing was lost, because what the person asked for already holds ("Essa sessão já tinha terminado." when the session they ended was over). Same place and 5 seconds as a success toast; it is not used for errors or for instructions.
- **Success text:** the object and the participle of the verb the button used: "Parceiro cadastrado.", "Membro adicionado.", "Companhia criada.", "Chave criada.", "Parceiro removido.", "Chave revogada.", "Alterações salvas." (the neutral one, for every edit). Short, a period at the end, no exclamation mark.
- **Alert** (`Alert`) is for a message tied to the page or to a form that must stay visible: a form-level error, an explanation, a notice. It has an icon, an optional title (`AlertTitle`), and a description. Variants: `destructive` (error), `warning`, `info`, `success`. `role="alert"` for errors that appear after a submit; `role="status"` for the others.
- Error messages from the API (`message`) are already in pt-BR and are shown as they come.

### 6.9 Badges

`Badge` with an icon (16 px) and a word. Never color alone.

| Variant | Look | Used for |
|---|---|---|
| `outline` neutral | `border`, `text-foreground` | partner types, the company kind, counts |
| `secondary` | `bg-secondary` | the role "Restringido" |
| `default` (primary) | `bg-primary` | the role "Dono" (icon `ShieldCheck`) |
| `success` | `bg-success-soft text-success` | done, active, confirmed (icon `CheckCircle2`) |
| `warning` | `bg-warning-soft text-warning` | needs attention, pending (icon `Clock` or `TriangleAlert`) |
| `destructive` | `bg-destructive-soft text-destructive` | error, revoked, rejected (icon `XCircle`) |
| `info` | `bg-info-soft text-info` | neutral notices, "Este dispositivo" (icon `Info`) |

`StatusBadge` takes the variant, the label, and the icon; the label is the status in the business's words.

**Movement kinds** (stock ledger, used by the movements list and detail and by the reports that follow):

| Kind | Variant | Icon | API value |
|---|---|---|---|
| Entrada | `outline` neutral | `ArrowDownToLine` | `entry` |
| Saída | `outline` neutral | `ArrowUpFromLine` | `exit` |
| Transferência | `info` | `ArrowLeftRight` | `transfer` |
| Ajuste | `warning` | `SlidersHorizontal` | `adjustment` |
| Perda | `destructive` | `PackageX` | `loss` |
| Estorno | `secondary` | `Undo2` | `reversal` |

A record that was reversed carries the extra badge `Estornado` (`secondary`, `Undo2`), as 6.5 says. Entrada and Saída are neutral on purpose: neither is good or bad news, and green or red would suggest a verdict.

**Scale tickets** (weighing; used by the tickets list and detail). A ticket's direction uses the same two badges as the movement kinds (Entrada `ArrowDownToLine`, Saída `ArrowUpFromLine`, `outline` neutral; API values `inbound` and `outbound`). The situation in the stock:

| Situation | Variant | Icon | API value (`stock_status`) | Meaning |
|---|---|---|---|---|
| Fora do estoque | `outline` neutral | `CircleSlash` | `skipped` | never goes to the stock: pesagem avulsa, no product, or a net weight of 0 |
| Aguardando vínculo | `warning` | `Link2Off` | `awaiting_links` | the product or the producer is not linked to the system yet; needs a person |
| Aguardando o estoque | `info` | `Hourglass` | `requested` | sent to the stock, waiting for its answer (transitional) |
| No estoque | `success` | `CheckCircle2` | `posted` | the stock recorded the entry or exit |
| Recusado pelo estoque | `destructive` | `XCircle` | `rejected` | the stock refused it; needs a person |
| Desfazendo no estoque | `info` | `Hourglass` | `reversal_requested` | the reversal was asked, waiting for the stock (transitional) |
| Lançamento desfeito | `secondary` | `Undo2` | `reverted` | the stock reversed it; the ticket no longer counts |

The two marks of a ticket are `outline` neutral badges that sit beside the situation and never replace it: **Corrigido** (`PencilLine`; the ticket has at least one correction) and **Avulsa** (`Truck`; pesagem avulsa). The icons of the transitional statuses are static (no spin), so nothing moves under reduced motion.

**Finance** (contas, operations, contracts). The words are the business's; every badge has an icon.

*Situation of a conta a pagar or a conta a receber* (computed from its parcelas; the API's filter values are `open`, `overdue`, `settled`). A parcela uses the same three situations.

| Situation | Variant | Icon | Meaning |
|---|---|---|---|
| Em aberto | `outline` neutral | `CircleDashed` | nothing settled yet |
| Parcial | `info` | `CircleDotDashed` | part of it settled |
| Paga (a pagar) or Recebida (a receber) | `success` | `CheckCircle2` | every parcela settled |

The mark **Vencida** (`destructive`, `CalendarX2`) sits beside the situation when a parcela that is not settled has a due date before today (Brasília time). It never replaces the situation, the same way "Corrigido" never replaces a ticket's. The API gives it as `overdue` (on the conta and on each parcela). A conta whose operation was undone but which kept a baixa (`origin_status` is `reverted`) carries the badge **Desfeita** (`secondary`, `Undo2`) beside its situation in the lists of contas, as the operations do.

*Situation of a purchase, a sale, or a withdrawal* (`CommercialStatus`). The word of "pending" and "priced" follows the record, because what is missing is different in each:

| API value | Compra | Venda | Retirada | Variant | Icon |
|---|---|---|---|---|---|
| `pending` | Sem preço | Pendente | Sem taxa | `warning` | `Clock` |
| `priced` | Precificada | Precificada | Taxa definida | `success` | `CheckCircle2` |
| `canceled` | Cancelada | Cancelada | Não cobrada | `outline` neutral | `Ban` |
| `reverted` | Desfeita | Desfeita | Desfeita | `secondary` | `Undo2` |

**Desfeita** means the stock undid the movement but the conta already had a baixa, so finance kept both for a person to settle by hand (`docs/stock-and-pricing.md`, step 5). A purchase of supplies (`InputPurchaseStatus`) is Registrada (`success`, `CheckCircle2`), Cancelada, or Desfeita, with the same variants.

*Contracts.* The kind is an `outline` neutral badge: **Compra** (`ShoppingCart`) or **Venda** (`BadgeDollarSign`); API values `purchase` and `sale`. The situation: **Aberto** (`success`, `CircleDot`) or **Encerrado** (`secondary`, `Lock`). The pricing: a fixed price is written as the price ("R$ 65,00 / sc"); **A fixar** is an `info` badge (`CircleHelp`). The margin has two marks: **Parcial** (`warning`, `TriangleAlert`) while a side is not fully priced, and **Preço a fixar** (`info`, `CircleHelp`) when a side has nothing priced and there is no margin to show.

*Freight.* **CIF** and **FOB** are `outline` neutral badges (`Truck`), with the meaning in `title`/`abbr`: "CIF: o vendedor paga o frete" and "FOB: o comprador paga o frete".

*Accounts and categories.* **Banco** (`Landmark`) and **Caixa** (`Wallet`) are `outline` neutral. **Despesa** (`ArrowUpFromLine`, money leaves) and **Receita** (`ArrowDownToLine`, money comes in) are `outline` neutral; they use the same two icons as Saída and Entrada because the direction of the money is the same. **Do sistema** (`secondary`, `Lock`) marks a category the system uses for its own contas.

The origin of a conta (Manual, Compra, Venda, Fixação, Retirada, Frete, Compra de insumos) is written as plain text, and as a link to the origin when the member may read it; it is not a badge.

**Fiscal** (notes, certificate, tax profiles, products). Every badge has an icon and a word.

*Situation of an issued note* (`IssueStatus`; the API's values in the filters are `processing`, `authorized`, `rejected`, `denied`, `canceled`):

| Situation | Variant | Icon | Meaning |
|---|---|---|---|
| Processando | `info` | `Hourglass` | sent; SEFAZ has not answered (transitional, static icon) |
| Autorizada | `success` | `CheckCircle2` | SEFAZ authorized it |
| Rejeitada | `destructive` | `XCircle` | SEFAZ refused it; it can be corrected and sent again with the same number |
| Denegada | `destructive` | `OctagonX` | SEFAZ denied its use; it cannot be sent again |
| Cancelada | `outline` neutral | `Ban` | canceled after being authorized |

Marks and kinds, all `outline` neutral unless said: **Homologação** (`warning`, `FlaskConical`; title "Nota de teste, sem valor fiscal") sits beside the situation of a note sent to the test environment and never replaces it; **Emitida** (`FileUp`) and **Recebida** (`FileDown`) are the direction; **NF-e** (`FileText`), **CT-e** (`Truck`), and **Outra** (`File`) are the species. The environment of the company is **Homologação** (`warning`, `FlaskConical`) or **Produção** (`success`, `BadgeCheck`).

*The A1 certificate:* **Válido** (`success`, `CheckCircle2`) with more than 30 days left; **Vence em {n} dias**, **Vence amanhã**, and **Vence hoje** (`warning`, `CalendarClock`); **Vencido** (`destructive`, `CalendarX2`).

*Tax profiles and products:* **Do sistema** is the badge of 6.9 (finance, `secondary`, `Lock`); **Automático** (`outline` neutral, `Wand2`) and **Definido** (`outline` neutral, `PencilLine`) tell whether a partner's profile was derived or chosen; **Sem NCM** (`warning`, `TriangleAlert`) marks a product with no fiscal data; **Sem regra** is text with `AlertCircle` in `text-warning`, not a badge (it sits in a grid cell).

*Purging a company and its export:* **Será apagada em {dd/mm/aaaa HH:mm}** (`warning`, `CalendarClock`) and **Preparando o arquivo** (`info`, `Hourglass`) for a removed company's request; an export is **Preparando** (`info`, `Hourglass`), **Pronto** (`success`, `CheckCircle2`), or **Expirado** (`secondary`, `FileX`).

### 6.10 The permissions matrix (`PermissionsField`)

Used to choose the permissions of a restricted member and of an integration key. The same component, the same look.

```
+---------------------------------------------------------------+
| Permissões                              [Marcar tudo] [Limpar] |
|                                                               |
|                       Ver   Criar   Editar   Remover          |
| Dados da companhia     —      —     [x]        —              |
| Membros               [x]    [ ]    [ ]       [ ]             |
| Parceiros             [x]    [x]    [x]       [ ]             |
| Chaves de integração  [ ]    [ ]    [ ]       [ ]             |
+---------------------------------------------------------------+
```

- A table-like grid in a `FieldSet` with a `FieldLegend` "Permissões". Rows are resources, columns are actions in this order: Ver (`read`), Criar (`create`), Editar (`update`), Remover (`delete`; "Revogar" for `integration_key`). Cells that do not exist for a resource are empty with a "—" and the hidden text "não existe".
- Each row has a row-level checkbox ("Marcar linha"); the header has "Marcar tudo" and "Limpar" (`ghost`, `sm`). Each action column header is a text; a click on it marks the column (button).
- Every checkbox has an accessible name: "{Ação} {recurso}" ("Ver Parceiros").
- **Disabled cells:** a permission the person editing does not hold (when they are not an owner) is disabled and shown unchecked with a `Tooltip` and the helper under the matrix: "Você só pode liberar permissões que você mesmo tem." A permission a key or member already has but the editor lacks stays checked and disabled.
- **Excluded resources** are not shown (`integration_key` in a key's matrix).
- **Resources of modules the company's kind does not serve are not shown** (decided in Q66, option B). `GET /permissions` is one catalog for every company, so `lib/permissions.ts` also holds a map from each resource to its module and, for each module, the company kinds it serves (copied from the module's `COMPANY_KINDS`, the same copy the navigation's `kinds` make, 3.2). A row is drawn only when the active company's `kind` is among the kinds of the resource's module. Today only `weighing` is not for both kinds: a farm's matrix has no `scale`, `ticket`, `participant_alias`, `product_alias`, or `discount_alias` row, and a cerealista's has every row. A resource that is not in the map is shown, so a new module's rows are never hidden by a missing line. "Marcar tudo", "Marcar linha", and "Marcar coluna" touch only the rows that are shown. A permission the member or key already holds in a hidden resource is not shown, stays in the form's value, and is sent back unchanged: the matrix hides, it never removes. The screens never create such a permission; whether the API refuses one anyway is not documented.
- **Below 768 px** each resource is a block: the resource name as a `FieldLabel` and its actions as a wrap of four checkboxes with labels ("Ver", "Criar", "Editar", "Remover"), 44 px high.
- **Source of the list and the labels:** the permissions come from the catalog, `GET /permissions` (`app_permission_list`, decided in Q2): `{ "data": ["partner:read", "integration_key:create", ...] }`, a flat list of `resource:action` codes of every module. The matrix groups the codes by resource, and a cell exists only when its code is in the list; the sentences about which actions a resource has, below, describe today's list and never override it. The catalog is the same for every company and the API does not filter it by the company's kind; the matrix does (the bullet above, Q66). The pt-BR names live in `lib/permissions.ts`:

| Resource | Label |
|---|---|
| `company` | Dados da companhia |
| `member` | Membros |
| `partner` | Parceiros |
| `integration_key` | Chaves de integração |
| `product` | Produtos |
| `harvest` | Safras |
| `movement` | Movimentos |
| `stock_balance` | Saldos de estoque |
| `request_record` | Registros de requisições |
| `change_record` | Registros de alterações |
| `scale` | Balanças |
| `ticket` | Tickets |
| `participant_alias` | Participantes da balança |
| `product_alias` | Produtos da balança |
| `discount_alias` | Descontos da balança |
| `account` | Contas e caixa |
| `transaction` | Lançamentos |
| `title` | Contas a pagar e a receber |
| `settlement` | Baixas |
| `contract` | Contratos |
| `fixation` | Fixações |
| `contract_link` | Ligações entre contratos |
| `purchase` | Compras de grão |
| `sale` | Vendas |
| `board_price` | Lousa |
| `freight` | Fretes |
| `withdrawal` | Retiradas |
| `input_purchase` | Compras de insumos |
| `category` | Categorias |
| `finance_report` | Relatórios financeiros |
| `invoice` | Notas fiscais |
| `tax_rule` | Regras fiscais |
| `tax_profile` | Perfis fiscais de cliente |
| `partner_tax_profile` | Perfis fiscais dos parceiros |
| `product_tax` | Dados fiscais dos produtos |

  `ticket:update` ("Editar" in the matrix) covers correcting a ticket, relaunching it into the stock, and undoing its launch. A key for the scale automation needs "Criar" in Tickets. Each module's spec adds its resources to this table. A resource not in the table is shown with its code (`finance_report`), so a missing label is visible and never breaks the screen. A resource that has only some actions (`company` has only Editar; `movement` has only Ver and Criar; `stock_balance`, `request_record`, `change_record`, and `discount_alias` only Ver; `participant_alias` and `product_alias` only Ver and Editar) shows "—" in the others.

  **Finance resources** and the actions each one has (the others show "—"): `account`, `title`, `contract`, `contract_link`, `freight`, and `category` have the four; `transaction`, `settlement`, `fixation`, and `board_price` have Ver, Criar, and Remover; `purchase` has Ver, Criar, and Editar; `sale` and `withdrawal` have Ver and Editar; `input_purchase` has Ver and Criar; `finance_report` has only Ver. In this module "Editar" has a wider meaning in four places, and the screens say so in their spec: `contract:update` also closes a contract; `sale:update` also cancels a sale; `withdrawal:update` also cancels a withdrawal; `purchase:update` and `sale:update` set the price. Sales and withdrawals have no "Criar": they follow the stock and are never typed.

  **Fiscal resources:** `invoice`, `tax_rule`, and `tax_profile` have the four actions; `partner_tax_profile` and `product_tax` have only Ver and Editar (the others show "—"). In `invoice`, "Criar" also issues a note for a sale, sends a rejected one again, and attaches a received one; "Editar" also cancels an issued note and edits a received one; "Remover" removes a received note only. The fiscal profile and the certificate have no permission: they are owner only (`screens/fiscal/profile.md`), so no row exists for them. The company's data export (`data_export`) has none either: only the owner who asked reaches it.

### 6.11 Code confirmation (`CodeConfirmation`)

The step where the person types the 6-digit code they received. One component for `/confirmar` (sign-up and login), the contact-change dialog (`screens/party/contact-change.md`), and later the company-purge confirmation (#14), so all of them behave the same. The host (a page or a dialog) owns the title, the description, the submit button, and what happens on success.

```
Código de 6 dígitos
[ ][ ][ ][ ][ ][ ]
Ao digitar o último número, confirmamos sozinhos.      (error text replaces it)

Pedir novo código em 0:45
Corrigir o e-mail                                      (only when the host gives one)
```

- **Field:** `CodeInput` (7.9), label "Código de 6 dígitos", autofocus when the step opens, unless the host puts a field of its own above the code (the contact field of "Já tenho um código", `screens/party/contact-change.md`): then that field is the first control of the step and takes the focus, as 6.4 says ("focus moves to the first control of the new step"). The helper is "Ao digitar o último número, {verbo} sozinhos." with the host's verb ("entramos" on `/confirmar`, "confirmamos" in a contact change). The code submits by itself on the 6th digit and the host also has a visible submit button.
- **Incomplete submit:** "Digite os 6 números do código."
- **Wrong, expired, or unknown (one answer for all, `invalid_code`):** the slots clear, focus returns to the first slot, and `FieldError` shows the API's message, with the fallback "Código incorreto ou vencido. Confira os números ou peça um novo código." After the third wrong attempt in a row, a line is added: "Depois de 5 erros o código deixa de valer. Peça um novo código."
- **Resend:** a plain-text line "Pedir novo código em 0:45" during the 60 seconds after a code was asked, then the `link` button "Pedir novo código". The countdown is visual (`aria-hidden`) and updates its text every 10 seconds for assistive technology; when it ends a hidden status says "Você já pode pedir um novo código." After a resend: toast "Pedimos um novo código. Ele pode levar alguns instantes para chegar." and, under the field from then on, "Por segurança, enviamos no máximo 5 códigos por hora para o mesmo contato." The component never says a code was "enviado": the API answers 202 even when it sent nothing because a limit was reached (1 per minute and 5 per hour per destination).
- **Back link (optional):** a `link` button the host names ("Corrigir o e-mail"), which leaves the step without asking.
- **429:** `Alert` (destructive) in the step: "Muitas tentativas. Aguarde um minuto." **Network failure:** `Alert` (destructive) "Sem conexão com o servidor. Confira a internet e tente de novo."; the typed code stays.
- **Targets:** the `link` buttons of the step ("Pedir novo código", the host's back link) are `min-h-11` on phones and at least 24 px high elsewhere, with space around them (WCAG 2.5.8).
- **While verifying:** the slots are disabled and the host's button shows `Spinner` and its pending label.
- A paste is never blocked and the browser's or phone's code suggestion works (WCAG 3.3.8).

### 6.12 Pickers of records (`ProductCombobox`, `PartnerCombobox`, `HarvestSelect`)

Used by the filters and the forms of the stock screens, and by finance and weighing later, so every module chooses a product, a partner, or a harvest the same way. Each is a combobox (`Popover` + `Command`) except `HarvestSelect`, a `Select`, because a company has few harvests per crop.

| Component | Chooses | Source | Each option shows |
|---|---|---|---|
| `ProductCombobox` | a product | `GET /products?search=` (needs `product:read`) | the name; below, in `text-muted-foreground`, "Categoria · Tipo · unidade" ("Combustíveis · Diesel S10 · L") |
| `PartnerCombobox` | a partner | `GET /partners?search=` and `type=` (needs `partner:read`) | the name; below, the masked document |
| `HarvestSelect` | a harvest | `GET /harvests?crop=` (needs `harvest:read`) | the name; below, the period ("01/09/2025 a 30/04/2026"); when the form passes a balance (exits and transfers), also the quantity available in it |

- **Search:** the API does it (`search`), debounced 300 ms; at most 20 options are listed, with "Digite para encontrar outros." under them when there are more. While loading, 3 skeleton options; on error, the option "Não foi possível carregar. Tentar de novo."; nothing found: "Nenhum produto encontrado." / "Nenhum parceiro encontrado." with, for a member who may create it, the link "Cadastrar produto" / "Cadastrar parceiro" (opens in the same tab). `HarvestSelect` has no search; when its list is empty it shows "Nenhuma safra encontrada." and, for a member with `harvest:create`, the link "Cadastrar safra".
- **Special first option:** `PartnerCombobox` can show "Estoque da companhia" (no partner) first, for a field that names the stock's owner; `HarvestSelect` can show "Sem safra" last, for grain, or "Deixar o estoque escolher" first (it sends `harvest_id: null`, which the API reads as "let the stock pick it"; the relaunch of a ticket, `screens/weighing/ticket.md`). The screen's spec says when.
- **Trigger:** an outline button with the chosen name (truncated, full name in `title`) and `ChevronsUpDown`; empty, it shows the placeholder "Escolha o produto" (and so on). An optional field has a clear button (`X`, `aria-label` "Limpar {campo}"). The chosen name is kept from the option that was clicked and, after a reload, from `GET /products/{id}` (and the same for the others), so the trigger never shows an id. A record that was preselected (from the URL, from a default, or from the record being edited) and answers 404, because it was removed or is not in this company, shows the placeholder, as if the field were empty; a required field then asks for a new choice.
- **Without permission to read the list** the field is replaced by the text "Você não tem permissão para ver {produtos/parceiros/safras}." (confirmed words: "Você não tem permissão para ver os produtos.", "…os parceiros.", "…as safras."). If the field is required, the form shows the same text in an `Alert` (info) and the submit button stays disabled.
- **Keyboard and screen readers:** a `combobox` role with a listbox, arrow keys, Enter to choose, Esc to close; the result count is announced politely ("5 produtos").
- **Phones:** `h-11`; the popover opens as a full-width `Sheet` (side `bottom`) with the search at the top, so the on-screen keyboard never hides the options.

The pickers for the stock's categories and sub-items (`CategoryCombobox`, `SubcategoryCombobox`) and the crop (`CropCombobox`) are local to the stock screens (`features/inventory`) and follow the same trigger and option rules; they search a list bundled with the app (Q16), not the API. That list is the table in `src/lib/product-categories.ts` (the 14 categories, their sub-items, the allowed units, and the 42 crops of the backend's `product-categories.md`). It is shared, not part of `features/inventory`, because `ProductCombobox` also needs it for the option line "Categoria · Tipo · unidade"; an unknown code is shown as the code.

**Local pickers: the small texts.** The category, sub-item, and crop pickers above, and the option comboboxes of the audit filters (`screens/audit/change-records.md`), are one pattern: a combobox over a list the app already holds, searched on the screen (without accents or capitals, so "soja" finds "Soja"), with no loading or error state. They follow the trigger, keyboard, and phone rules above, and these words:

| Picker | Placeholder (in a form) | Search label | Nothing found | Count announced |
|---|---|---|---|---|
| Categoria | "Escolha a categoria" | "Buscar categoria" | "Nenhuma categoria encontrada." | "1 categoria" · "14 categorias" |
| Tipo | "Escolha o tipo" | "Buscar tipo" | "Nenhum tipo encontrado." | "1 tipo" · "{n} tipos" |
| Cultura (the crop of a harvest, and the type of Grãos and Sementes) | "Escolha a cultura" | "Buscar cultura" | "Nenhuma cultura encontrada." | "1 cultura" · "42 culturas" |
| Combustível (the type of Combustíveis) | "Escolha o combustível" | "Buscar combustível" | "Nenhum combustível encontrado." | "1 combustível" · "{n} combustíveis" |

- **As a filter** the trigger reads "{Rótulo}: {escolha}" and, with nothing chosen, "Categoria: Todas", "Tipo: Todos", "Cultura: Todas" (the placeholder of a form does not apply). The first option is "Todas as categorias", "Todos os tipos", or "Todas as culturas", and it is not listed while the person types a search.
- **The type before its category.** The "Tipo" filter, disabled until a category is chosen, has the line "Escolha uma categoria." beside it; the "Tipo" field of a form has "Escolha a categoria primeiro." under it. A category with no sub-items ("Outros") leaves the field absent in the form and the filter disabled.
- **The count** is singular for 1 and plural otherwise (with the thousands separator), and a polite status announces it when the list changes. The audit's comboboxes use "Buscar {filtro}", "Nada encontrado.", and "1 opção" / "{n} opções" instead, because their labels ("Quem fez", "Ação") are not nouns that can take "Nenhum … encontrado."
- **One component.** Inventory and audit both need it, so it belongs in `components/shared` (the rule of `frontend/CLAUDE.md`), taking these texts as props; the two modules do not each keep a copy.

**`AliasCombobox`** (local to `features/weighing`) chooses one code of one scale's registry: a participant (`GET /participant-aliases?scale_id=&partner_type=&search=`, needs `participant_alias:read`), a product (`/product-aliases`, `product_alias:read`), or a discount (`/discount-aliases`, `discount_alias:read`). It follows the same trigger, search, loading, error, keyboard, and phone rules as the pickers above, with these differences:

- It always receives the scale; it never lists the codes of another one.
- Each option shows the name as the scale sent it (`name`); below, in `text-muted-foreground`, "Código 15" (`external_id`) and, for participants and products, the link: "· Vinculado a João da Silva" (`partner_name`, or `product_name` for a product), "· Estoque da companhia" (`own_stock`), or "· Sem vínculo" (with the `Link2Off` icon, so the word and the icon carry it, not the color). A code linked to a partner or product that `partner_name` or `product_name` no longer finds (`null` with the id set) reads "· Vinculado a um parceiro removido" or "· Vinculado a um produto removido". A discount has only "Código 3". A code the scale sent without a name (`name` is `null`) follows 7.10: the first line is "Código 15" and the second keeps only the link.
- A code the form already uses is shown disabled with "Já usado neste ticket" (discounts).
- The API's `search` matches part of the name or part of the scale's code (`external_id`), without accents, capitals, or punctuation (Q70), so a code the scale sent without a name is found by typing its code.
- Nothing found: "Nenhum código encontrado nesta balança." Without permission: "Você não tem permissão para ver os códigos da balança."
- An optional field has the clear button (`X`, `aria-label` "Limpar {campo em minúsculas}", for example "Limpar produtor"); clearing means "none". The discount picker is not clearable: a row is taken out with its "Remover desconto".
- The code a product picker hands back says whether its product is grain (`product_category` is `grain`; the code's `product_subcategory` is the crop), so a form shows the sacas and the crop's harvests for a code just chosen without reading the product (Q69).
- **Small texts.** The trigger of a chosen code reads "{nome} · código 15 · {vínculo}" ("Transp. Alfa · código 7 · Sem vínculo"), or "Código 15 · {vínculo}" for a code without a name. The placeholders are "Escolha o produto", "Escolha o produtor", "Escolha o cliente", "Escolha a transportadora", "Escolha o motorista", "Escolha a cerealista", and "Escolha o desconto"; the search label is "Buscar {campo em minúsculas}" ("Buscar produtor"); the count announced is "1 código" or "{n} códigos"; on phones the sheet's title is the field's label.

**Finance pickers** (local to `features/finance`; same trigger, loading, error, and keyboard rules as above). On phones the combobox (`ContractSelect`) opens as a bottom sheet like the pickers above, but the `Select`s (`AccountSelect`, `CategorySelect`, `BoardPriceSelect`, and the parcela field of a baixa) keep a 44-px trigger and open their list under the field: they hold a few options and need no search, so a sheet would only hide the form (Q101). A picker that reads a list the member may not read is replaced by "Você não tem permissão para ver {as contas / as categorias / os contratos / a lousa}.", and a required one keeps the submit button disabled with an `Alert` (info), as in the rule above.

| Component | Chooses | Source | Each option shows |
|---|---|---|---|
| `AccountSelect` | a conta bancária or caixa | `GET /accounts?per_page=100` (needs `account:read`); a `Select`, because a company has few | the name; below, "Banco 748 · Ag. 0101 · 12345-6" or "Caixa", and the balance. With a single account it is preselected. Placeholder "Escolha a conta"; nothing found "Nenhuma conta encontrada."; as a filter the first option is "Todas as contas". With no account in the company and `account:create`, the last option is "Cadastrar conta", which goes to `/financeiro/contas/nova` (an account has too many fields for a dialog); once there is an account it is not offered |
| `CategorySelect` | a category of one kind | `GET /categories?kind=` (needs `category:read`); a `Select`, because a company has few. The kind is given by the form (despesa for what is paid, receita for what is received) | the name; "Do sistema" beside the system ones. The last option is the link "Cadastrar categoria" for a member with `category:create` (opens the category dialog on the same page). Placeholder "Escolha a categoria"; nothing found "Nenhuma categoria encontrada."; as a filter the first option is "Todas as categorias", and without a kind the options are grouped as "Despesas" and "Receitas" |
| `ContractSelect` | an open contract | `GET /contracts?kind=&partner_id=&product_id=&harvest_id=&status=open` (needs `contract:read`); a combobox | "Contrato de compra · Ana", below "Soja 2025/26 · 500,00 sc · R$ 60,00 / sc ou A fixar" and "Falta entregar 300,00 sc". The API has no search for contracts, but the list is short once the kind, partner, product, and harvest are given, so the combobox filters it on the screen by the partner's name. Nothing found: "Nenhum contrato aberto para esta safra." with, for a member who may create it, the link "Cadastrar contrato" |
| `BoardPriceSelect` | the lousa an operation uses | `GET /board-prices?product_id=&in_effect_on={date}` (needs `board_price:read`; the entries in effect at some moment of that day, which are the ones a purchase of that date may name); a `Select` of at most the day's entries | "R$ 120,00 · das 08:00 às 14:00"; the last of the day is marked "(em vigor agora)" for today or "(a última do dia)" for a past date, and the one carried from the day before "(vinda do dia anterior)"; placeholder "Escolha a lousa". Details in `purchase-form.md` |

Money, quantity, and date fields of finance forms use `MoneyInput`, `QuantityInput` (default unit `sc`, see 7.2), and `DateInput`.

**Fiscal pickers** (local to `features/fiscal`; same trigger, loading, error, keyboard, and phone rules as above; the reads go through the API, never through another feature's folder).

| Component | Chooses | Source | Each option shows |
|---|---|---|---|
| `TaxProfileSelect` | a customer tax profile | `GET /tax-profiles?per_page=100` (needs `tax_profile:read`); a `Select`, because a company has few. It can offer "Automático" first (the partner's profile dialog) | the name; "Do sistema" beside the three the system derives |
| `OperationPicker` | the record a received note belongs to | a `Select` of the kind ("Sem vínculo", "Compra de grão", "Compra de insumos", "Frete", "Venda") and, after it, a combobox over the 50 newest records of that kind (`GET /purchases`, `/input-purchases`, `/freights`, or `/sales`); the lists have no search, so it filters them on the screen | the operation and its partner ("Compra de Soja · Ana"); below, "12/10/2026 · R$ 21.960,00". Nothing found: "Nenhum registro encontrado nas 50 mais recentes. Abra a compra e anexe a nota por lá." The legend is "A que a nota se refere (opcional)"; the placeholders are "Escolha a compra", "Escolha a compra de insumos", "Escolha o frete", and "Escolha a venda"; the search label is "Buscar registro"; the count announced is "1 registro" or "{n} registros"; under the combobox, "Mostrando as 50 mais recentes. Digite para filtrar."; a record preset from the URL is text with the link "Trocar" |

A picker that reads a list the member may not read is replaced by "Você não tem permissão para ver {os perfis de cliente / as compras / os fretes / as vendas}.", as the finance pickers are.

### 6.13 A record waiting for another module

Some records change their situation a moment after the person acts, because another module answers by event (a ticket sent to the stock, a reversal asked of the stock) or because a job moves them (a ticket whose links were just made). The screen never leaves the person guessing whether something happened.

- **While it waits,** the record shows its transitional badge (6.9) and the page asks for it again every 3 seconds, up to 40 times (2 minutes), paused while the tab is hidden. After a change that a scheduled job picks up (linking a code, which the job takes within about a minute), the window is every 5 seconds for up to 90 seconds. Lists do not poll: they refetch when the window regains focus, as everywhere.
- **When it settles,** a visually hidden polite status says it ("Situação do ticket: No estoque."). No second toast: the person already got one for the action. A refusal is not a toast either: it appears as an `Alert` on the page, with what to do (see the ticket detail).
- **When the time runs out,** the badge stays and a line says "{Módulo} ainda não respondeu. Isso pode levar alguns minutos." with an `outline` `sm` button "Atualizar".
- The wait never blocks the page: the person can read, correct what is free to change, or leave.
- **A purchase of grain just registered** is Precificada at once, but the grain moves a moment later: `inventory` carries it out and can refuse, which cancels the purchase. While the purchase has no movement yet, its status block adds the line "Aguardando o estoque" (not a badge: the purchase's situation is its own) and the page follows the same window as above. When the movement exists the line becomes the link "Ver o movimento"; when the stock refuses, the badge becomes Cancelada and an `Alert` says why (`screens/finance/purchase.md`).
- **A note sent to SEFAZ** is Processando until SEFAZ answers, and follows the same window as above (every 3 seconds, up to 40 times), with the same closing line ("A SEFAZ ainda não respondeu. Isso pode levar alguns minutos.") and button (`screens/fiscal/invoice.md`).
- **A job that takes minutes** (the building of a company's data export) is asked for every 15 seconds, up to 10 minutes, paused while the tab is hidden; a polite status says when it settles (`screens/data_export/company-exports.md`).

### 6.14 Parcelas (`InstallmentsField`)

How a conta is split into parcelas. Used by the conta typed by hand (`screens/finance/title-form.md`), the purchase of grain (`purchase-form.md`), and the purchase of supplies (`input-purchase-form.md`); local to `features/finance`.

```
Parcelas
Dividir em [ 3 ] parcelas, a cada [ 30 ] dias, a partir de [ 10/11/2026 ]   [ Dividir ]
+--------------------------------------------------------------------+
| Nº    Vencimento          Valor                                    |
| 1     [ 10/11/2026 ]      [ R$ 7.320,00 ]                          |
| 2     [ 10/12/2026 ]      [ R$ 7.320,00 ]                          |
| 3     [ 09/01/2027 ]      [ R$ 7.320,00 ]             [ Remover ]  |
+--------------------------------------------------------------------+
[ + Adicionar parcela ]
(v) Soma das parcelas: R$ 21.960,00 de R$ 21.960,00
```

- **It always has an expected total** given by the host (the typed "Valor total", or the value of the purchase). The sum of the parcelas must equal it; the API checks too (`installments_total_mismatch`).
- **Starts with one parcela**, with the host's default due date and the whole total. While nobody touched a row it is in automatic mode: it follows the total and the default date. A change in any row, or "Dividir", takes it out of automatic mode.
- **Dividir** (the generator) takes the number of parcelas (1 to 60, a limit of the screen), the interval in days (default 30), and the first due date, and replaces the rows with equal parcelas; the cents left over go to the first parcela. It asks nothing before replacing: the rows are quick to redo. Focus goes to the first row. The three fields are labelled "Dividir em" (suffix "parcelas"), "A cada" (suffix "dias"), and "A partir de" (a `DateInput`), side by side from 768 px and stacked below it, followed by the button "Dividir" (full width at 44 px on phones). The errors sit under their field: "Use de 1 a 60 parcelas." · "Informe o intervalo em dias." (a whole number of 1 or more) · the date messages of 7.5.
- **Rows:** "Nº" is text; "Vencimento" is a `DateInput`; "Valor" is a `MoneyInput`. When a due date loses focus the rows are put in due-date order and the numbers follow (the API numbers them the same way). "Remover" (a `ghost` `sm` button, "Remover a parcela 3") exists while there is more than one row. "Adicionar parcela" adds a row with what is still missing from the total (if above zero) and 30 days after the last due date.
- **The sum line** is text, not a color. While the host has no total yet (its "Valor total" is empty) it is only "Soma das parcelas: R$ 1.840,00", with no icon and no color. With a total it has the icon `CheckCircle2` and the words "Soma das parcelas: R$ 21.960,00 de R$ 21.960,00" when it matches; `AlertCircle` and "Faltam R$ 120,00 para fechar o valor." or "Passam R$ 50,00 do valor." when it does not (`text-destructive`). It updates politely, at most once per second. The form's submit button stays enabled; submitting with a wrong sum focuses the sum line and shows "A soma das parcelas deve ser igual a R$ 21.960,00."
- **Messages:** "Informe o vencimento da parcela {n}." · "Data inválida. Use dd/mm/aaaa." · "Informe o valor da parcela {n}." · "O valor da parcela deve ser maior que zero." Two parcelas on the same date are allowed. A past due date is allowed (a bill registered late).
- **Read-only** (the conta's page): a plain table, no inputs.
- **Phones:** each parcela is a block headed "Parcela {n}" with its two fields stacked and "Remover" at 44 px; the generator's fields stack; "Dividir" is full width. The items of a purchase of supplies (`input-purchase-form.md`) follow the same rule with the heading "Item {n}".
- **Accessibility:** a real table on desktop; every input has a hidden label that names the row ("Vencimento da parcela 2", "Valor da parcela 2"); the sum line is `role="status"`.

### 6.15 Operations that follow the stock

Purchases of grain, sales, withdrawals, and purchases of supplies are born from, or send, a movement of the stock, and each one makes a conta. Their pages share one anatomy, so the clerk reads each of them the same way, and so the person is never left asking "was this charged?".

```mermaid
flowchart LR
    T["Ticket ou movimento do estoque"] --> S["Venda ou retirada"]
    S --> R["Conta a receber"]
    C["Compra de grão"] -->|"move o grão"| M["Estoque"]
    C --> A["Conta a pagar"]
    I["Compra de insumos"] -->|"entradas"| M
    I --> A
    F["Frete"] --> A
    A --> B["Baixa"]
    R --> B
    B --> L["Lançamento na conta"]
```

Anatomy of the detail page (`screens/finance/purchase.md`, `sale.md`, `withdrawal.md`, `input-purchase.md`):

1. **Header:** breadcrumb to the list; title "{Operação} de {produto}" ("Compra de Soja"); the situation badge (6.9). The action the situation asks for is the one `default` button, and it lives in the status block (2), next to the words that explain it; the header repeats it only below 768 px (`md:hidden`), so a desktop page never has two primary buttons (Q102). The rest are in "Mais ações" (`MoreHorizontal`).
2. **The status block, always first:** an `Alert` whose title (`h2`) is the situation in words, with the hidden prefix "Situação: ". Variant by situation: Sem preço, Pendente, and Sem taxa are `warning` and list "O que falta:" with the button that fixes each; Precificada and Taxa definida are `success` and say the value and whose conta it made; Cancelada is neutral and says why when the response has the cause; Desfeita is `warning` and says what to do by hand.
3. **The record** (`dl`), then **Valores** (a table of items or of installments), then **No financeiro** (the conta, as a link with its situation) and **No estoque** (the movement and, when there is one, the ticket), each link shown only to a member who may read the target.
4. **Como corrigir:** plain text by case, with the action when there is one. The records are never edited after they are priced and never removed: a mistake is undone in the stock (`ReverseMovementDialog`, for a purchase, a sale made by a transfer, and a purchase of supplies; "Desfazer lançamento" on the ticket, for a sale or a withdrawal that came from a ticket). The text says which, so nobody has to guess.
5. **Waiting:** 6.13.

### 6.16 Attention strip

An `Alert` (`warning`, `role="status"`) between the page header and the filters, with the title "{Algo} que precisa de você" and one line per kind of case: the count in words and, at the end of the line, a button that sets the list's filters to those cases (and `periodo=todos` where the list has a period, so the whole history of that situation shows). Created for the tickets list (`screens/weighing/tickets.md`) and reused by the finance lists.

- The counts are of the whole company, whatever the filters say, read from `meta.total` of a call with `per_page=1` and no period.
- A line shows only when its count is above 0 and the list is not already filtered to that situation. With every count at 0 the strip is not drawn. The table waits for the counts before leaving its skeleton, so the page does not move under the finger.
- A failed count draws no strip; the list works.
- The strip never says a message was delivered, and never decides anything: it only says where to look.

### 6.17 Choosing a file to send (`FileInput`)

Used by the certificate (`screens/fiscal/certificate-dialog.md`) and by the XML and PDF of a received note (`screens/fiscal/invoice-attach-form.md`). The file stays in the browser until the form is submitted; nothing uploads on choosing.

```
XML da nota (opcional)
[ Escolher arquivo ]  Nenhum arquivo escolhido
Arquivo (after choosing):  [ Trocar arquivo ]  nf-4821.xml  (310 KB)  [x]
```

- **Control:** a real `<input type="file">` (kept in the tab order, visually hidden) with an `outline` `Button` as its visible face, "Escolher arquivo" and, once there is a file, "Trocar arquivo"; to its right the name (truncated, full name in `title`), the size (`FileSize`, 7.11), and a `ghost` icon button `X` named "Remover o arquivo". Always inside a `Field` with its label, helper, and error. There is no drop zone: the button is the one way, so the keyboard, the phone, and the screen reader have the same path.
- **Props:** `accept` (extensions and types), `maxBytes`, and whether it is required. The screen's spec gives the three.
- **Checks before sending** (the API stays the authority): the extension and type, then the size, then an empty file. Messages, with the spec's own wording for the kind of file: "Use o arquivo {XML/PDF/do certificado}, com final {.xml/.pdf/.pfx}." · "O arquivo passa de {1 MB}. Escolha um menor." · "O arquivo está vazio." A refused file is not kept. Choosing a new file replaces the old one.
- **Phones:** the button is full width at 44 px and opens the system picker; no camera is requested.
- **Accessibility:** the visible button is the native input's label and takes the focus ring; the choice is announced politely ("Arquivo escolhido: nf-4821.xml, 310 KB"); the error is tied with `aria-describedby`.
- **Sending:** a form with files is submitted as `multipart/form-data`, with the submit button's pending label; a file is never read into the page's memory beyond what the browser needs.

### 6.18 Downloading a file

Two cases, both a button (or a link styled as one) that says what it downloads and, when it is large, its size: "Baixar XML", "Baixar DANFE (PDF)", "Baixar PDF", "Baixar .zip".

- **A company file** (a note's XML or PDF, `GET /invoices/{id}/xml`): the route needs the session and `X-Company-Id`, which a plain link cannot send. The button calls the API client, shows `Spinner` and "Baixando…", saves the blob with the name from `Content-Disposition` (fallback "nota-{chave de acesso}.xml"), and says "Arquivo baixado." in a polite status. An error is a toast with the API's message. These files are small (an XML up to 1 MB, a PDF up to 5 MB).
- **A user's file with no company** (the company export, `GET /company-exports/{id}/download`): large, and it needs only the session cookie. It is a plain `<a href>` to the API styled as a `Button` with `Download`: the browser downloads it without loading it into memory, and `Content-Disposition: attachment` keeps the page where it is. The page cannot show the API's message if it answers 404; it refreshes its list on focus and draws the link only for a file that still exists.
- The button is drawn only for a file that exists and that the member may read; the size is shown from the response when known.

### 6.19 Waiting for the effect of a confirmed code

A code confirmed in `auth` is accepted at once (200), but the change itself happens a moment later, when another module handles the event: the new contact (`screens/party/contact-change.md`), the scheduled purge (`screens/party/company-purge.md`). The page never shows the change as done before it is.

1. The host closes or replaces the code step and shows an `Alert` (`info`, `role="status"`, with `Spinner`): "Código confirmado. Estamos {atualizando seu e-mail / registrando o pedido}." The old state stays visible.
2. It reads the record again every 1.5 seconds, up to 10 times (about 15 seconds).
3. When the record shows the change, the alert goes away, the page shows the new state, and a toast says it (it fires when the page really shows it, never before).
4. If it does not change, the alert becomes `warning` with the title "{O pedido / Seu e-mail} ainda não {apareceu / mudou}", the sentence "Confirmamos o código, mas ... Pode ser só uma demora.", and two buttons: "Atualizar" (one more read) and the action that starts over. The host's sentence names the causes the API documents. For a contact change (`POST /auth/contact-changes` answers 200 and the profile changes "a moment later"), there are two: another account took the new contact in the meantime, or a newer request replaced this one before it was applied.

---

## 7. Inputs and formats

Money, quantities, dates, and documents are formatted by helpers in `lib/` (`formatters`, `units`, `masks`) and shown by the display components. The API's formats are in `frontend/CLAUDE.md`; here is how they look and behave.

**Validation mirrors the backend and is never stricter.** The backend is the authority (`frontend/CLAUDE.md`, Forms): a form's Zod schema repeats the rules the backend applies, so the person finds the error before sending, and nothing more. A field never refuses a value the API accepts, because then a legitimate value could not be saved and the two rules would drift apart. When a check is useful and the backend lacks it (an area code that exists, the ninth digit of a mobile number), it is asked of the backend as a change in the shared value object (Q61); only when the backend validates it does the frontend add the same check, in the same release. The masks and the messages below follow this rule.

### 7.1 Money

- **Display:** `Intl.NumberFormat('pt-BR', { style: 'currency', currency: 'BRL' })` → "R$ 1.234,56". Right-aligned, `tabular-nums`. Negative values use the minus sign "−" (U+2212) before the symbol ("−R$ 1.234,56") and `text-destructive`; the sign carries the meaning, the color only helps. Zero is "R$ 0,00". Null is "—". A value too large for the browser to keep exact is "Valor muito grande" (7.12).
- **Input (`MoneyInput`):** `InputGroup` with the prefix "R$" and a right-aligned value. Typing digits fills from the right (typing 1, 2, 3, 4, 5 gives "123,45"); Backspace removes the last digit; `inputMode="numeric"`. Pasting "1.234,56" or "1234,56" is read as pt-BR; a pasted "1234.56" (one dot followed by one or two digits) is read as decimal. The form value is an integer of cents, computed with integer math. Messages: "Informe um valor." (empty), "Informe um valor maior que zero." (when the screen requires it).
- **Price per saca and other rates:** a price of grain is per saca of 60 kg and always written with it: "R$ 121,00 / sc" (the `Money` display takes `per="sc"`; the same for "R$ 8,50 / km", "R$ 95,00 / t", "R$ 120,00 / h"). `MoneyInput` takes a right addon with the same words ("por saca", "por km"). The API's price is in cents per saca.
- **Value of a quantity:** the screens that show a value before the API answers (a purchase being typed, a fixation) compute it as the backend does: `quantity in grams × price per saca in cents ÷ 60.000`, in integer math, rounded half up to the cent (`lib/units.ts`, `valueOf`). It is a preview; the API's number is the one saved and shown afterwards.
- **A balance that can be negative** (the opening balance of an account): `MoneyInput` stays non-negative, because phone number pads have no minus key. A `Checkbox` "Saldo negativo" beside the field makes the value negative; the saved balance is then shown with the minus sign and `text-destructive` as above.

### 7.2 Quantities

- **Units:** the API sends the smallest unit (grams, milliliters, units). The screen says the unit it shows; the number is always followed by it: "12.500 kg", "208,33 sc", "1.200 L", "40 un". `sc` is a saca of 60 kg and only for grain, where the spec says so; `un` (unidade) is for products measured in units.
- **Display:** `kg` and `L` show up to 3 decimals without trailing zeros ("12.500 kg", "12.500,5 kg"); `sc` always shows 2 decimals; `un` is a whole number. Right-aligned, `tabular-nums`. A conversion to `sc` is for display only and rounds there; the stored value never changes. A signed quantity (a movement) takes "+" or "−" (U+2212) before the number.
- **Input (`QuantityInput`):** `InputGroup` with a right suffix that is the unit (or a `Select` of units when the screen allows more than one, default `kg` for grain). Decimal comma; accepts a dot as decimal when pasted. Up to 3 decimals for `kg` and `L`, 2 for `sc`, none for `un`. The form value is an integer in the smallest unit, computed with integer math (`kg` × 1.000 = g; `sc` × 60.000 = g, which stays whole with 2 decimals; `L` × 1.000 = ml). Messages: "Informe a quantidade.", "Use até 3 casas decimais." (2 for sc), "Use um número inteiro." (un), "A quantidade deve ser maior que zero.", and "Quantidade grande demais. Confira o número." for a value whose integer in the smallest unit the browser cannot keep exact (above 2^53 − 1, `Number.MAX_SAFE_INTEGER`; the API's integers are 64-bit, and a larger number would be rounded on its way in or out). The check runs after the unit conversion, so the same number can pass in `kg` and fail in `sc`; the form value is never set to a rounded number.
- **Grain in two units:** where a screen shows grain stock, it shows the kilos and, under them in `text-muted-foreground`, the sacas ("12.500 kg" over "208,33 sc"); in a single-line cell the sacas go in parentheses. Products outside grain show their own unit only.
- **Weights of a scale ticket** are whole kilograms (`i32`), not grams. `Quantity` and `QuantityInput` take `base="kg"` when the API's integer is in kilograms: the input accepts only whole numbers ("Use um número inteiro de quilos."), has the suffix "kg", and no unit `Select`; the form value is the integer as typed. Sacas beside a ticket weight are display only (kg ÷ 60, 2 decimals) and only when the ticket's product is grain.
- **Unit of a product:** the unit comes with the product (`kilogram` is shown as "kg", `liter` as "L", `unit` as "un"); a screen that shows a quantity of a product always has the product's unit at hand (see Q15 in section 14).
- **Finance trades in sacas.** On the finance screens (contracts, purchases, sales, withdrawals, fixations) a grain quantity is written with the saca first and the kilos under it ("200,00 sc" over "12.000 kg"; in a single-line cell "200,00 sc (12.000 kg)"), the opposite of the stock screens, and `QuantityInput` starts on `sc` (the unit `Select` still offers `kg`). The spec of each screen says so; the stored value is the same integer of grams. Quantities of supplies keep their own unit (kg, L, un).

### 7.3 Percent, counts, and plain numbers

Percent: "12,5%". Counts: "1.234". Never abbreviated (no "1,2 mil").

### 7.4 Dates and times

- **Display:** dates `dd/MM/yyyy`; time `HH:mm` (24 h); together in running text "14/10/2026 às 14:30", in tables "14/10/2026 14:30". Always in `America/Sao_Paulo`, through `date-fns` with `@date-fns/tz`. No relative times ("há 3 dias") in data.
- **Dates without time** come as `yyyy-MM-dd` and are parsed as calendar dates, never through `new Date('2026-10-14')` (which shifts the day in Brasília).
- **Hint format** in helpers: "dd/mm/aaaa".
- **Audit screens** (many records happen within the same minute) show seconds: "14/10/2026 14:30:07".

### 7.5 Date input (`DateInput`)

`InputGroup`: a text `Input` with the mask `dd/mm/aaaa` (`inputMode="numeric"`) and a `CalendarDays` icon button that opens a `Popover` with `Calendar` (pt-BR, week starts on Sunday, "hoje" highlighted). Typing is the fast path; the calendar is the alternative. Messages: "Informe uma data." and "Data inválida. Use dd/mm/aaaa." Time (`HH:mm`) is a second `Input` with the mask `00:00`, "Hora inválida. Use hh:mm.".

### 7.6 Documents (`DocumentInput`)

One field for CPF or CNPJ.

- **Mask:** up to 11 digits it shows the CPF mask `000.000.000-00`; as soon as a 12th character is typed, or any letter, it switches to the CNPJ mask `AA.AAA.AAA/AAAA-00`: the first 12 positions accept letters and digits, the last 2 only digits (alphanumeric CNPJ). Letters are shown in uppercase. Input is `inputMode="text"` with `autocapitalize="characters"` and `autocomplete="off"`.
- **Value:** without punctuation, uppercase (`12ABC34501DE35`). The form keeps it so, and the API receives it so.
- **Validation** (mirrors the backend): 11 characters → CPF check digits; 14 → CNPJ check digits (character value = ASCII − 48, weights and rules in `shared_kernel`); a sequence of one repeated character is invalid. Messages: "Informe um CPF ou CNPJ." (empty), "CPF inválido. Confira os números." (11 characters), "CNPJ inválido. Confira os caracteres." (14), "Documento incompleto. Um CPF tem 11 caracteres e um CNPJ tem 14." (other lengths, shown on blur).
- **Display:** always masked (`Document` component): "123.456.789-09", "12.ABC.345/01DE-35".

### 7.7 Phone (`PhoneInput`)

- **Mask:** Brazilian, `(00) 00000-0000` for 11 digits and `(00) 0000-0000` for 10, switching at the 11th digit. `inputMode="tel"`, `autocomplete="tel-national"`.
- **Value:** the digits with `+55` in front (`+5514999999999`); the field never asks for the country code, and pasting a number that starts with `+55` or `55` removes it.
- **Validation (the backend's `Phone`, nothing stricter):** the national number has 10 or 11 digits, does not start with 0, and its second digit (the second of the DDD) is not 0. The frontend does **not** check that the DDD exists, nor that an 11-digit number has a 9 as its third digit: the backend only normalizes and does not check them, so a field that did would refuse numbers the API accepts, and a list of area codes would go stale. If the product owner wants either check, it goes into the backend first (Q61).
- **Messages:** "Informe o telefone com DDD." (empty or short), "Confira o telefone. Exemplo: (14) 99999-9999." (a length other than 10 or 11 digits, or a DDD that breaks the rule above). For a phone the API refuses anyway, the field shows the API's message ("Telefone inválido.") under it.
- Sign-up uses the label "Celular" because the access code may go by WhatsApp; other forms use "Telefone".

### 7.8 E-mail, CEP, contact

- **E-mail:** `type="email"`, `inputMode="email"`, `autocomplete="email"`, trimmed, shown as typed and sent in lowercase. Message: "Confira o e-mail. Exemplo: nome@empresa.com.br.".
- **CEP (`CepInput`):** mask `00000-000`, `inputMode="numeric"`, `autocomplete="postal-code"`; sent as 8 digits. Messages: "Informe o CEP." (empty, when the form needs it) and "CEP inválido. Use 8 números." (incomplete). There is no lookup from the CEP: the frontend only talks to the Rust API.
- **Contact (`ContactInput`):** one field that takes an e-mail or a phone, with the backend's rule (`Contact` in `auth` and in `party`, decided in Q62): **a value with "@" is an e-mail; anything else is a phone.** The field classifies the text on every change and never by its first character.
  - **Keyboard:** the field is `type="text"` with `inputMode="email"`, `autocomplete="username"` (sign-in) or `off`, `autocapitalize="none"`, `spellcheck="false"`. It always opens the e-mail keyboard on a phone and **cannot switch to the phone keypad** once the person starts typing a phone: the rule that tells the two apart is "has an @", which is not known until the person has typed it, so the keyboard cannot be chosen from the first characters. Digits are one tap away on that keyboard. A screen that wants the keypad uses `PhoneInput` (7.7) and asks for the phone alone.
  - **With "@":** plain text, trimmed, shown as typed, sent in lowercase; validated as in "E-mail" above.
  - **Without "@":** a phone. While the text has only digits and phone punctuation (digits, spaces, `(`, `)`, `-`, `+`), the phone mask applies as in 7.7 (`+55` or `55` pasted in front is dropped; the value is sent as `+55…`). Once a letter appears with no "@" yet, the mask stops and the text stays as typed (the person is on the way to an e-mail); if it is still without "@" on blur or submit, it is a phone that fails.
  - **Helper** (only on screens that send a code), by classification: empty, the screen's neutral line, and only then; with "@", "O código será enviado por e-mail."; without "@" and with phone characters only, "O código será enviado por WhatsApp."; without "@" and with a letter, **no helper at all**: not the neutral line either, because the field neither says e-mail nor WhatsApp until the "@" arrives. A screen's own neutral line never shows beside typed text.
  - **Messages:** four, by what the text is:
    - empty: "Informe seu e-mail ou celular." (the screen may name the person, as member-form does);
    - with "@" and not an e-mail: "Confira o e-mail. Exemplo: nome@empresa.com.br.";
    - without "@", with **no digits or too few of them** (fewer than the 10 a national number has, after a leading `+55` or `55` is dropped as in 7.7; a "+" alone has none): "Informe o celular com DDD. Exemplo: (14) 99999-9999.";
    - without "@", with enough digits and **anything else that is not a phone** by the rule of 7.7 (more than 11 digits, a leading 0, a DDD that starts with 0, or letters mixed among the digits): "Confira o celular. Exemplo: (14) 99999-9999.".

    So the first asks the person to fill in what is missing and the second asks them to check what they typed. A text with letters and no digits at all (someone halfway through an e-mail) gets the first. For a contact the API refuses anyway, the field shows the API's message ("Informe um e-mail ou telefone válido.", `invalid` on `contact`) under it. `PhoneInput` (7.7), which asks for a phone alone, keeps its own two messages.

### 7.9 Access code (`CodeInput`)

`InputOTP` with 6 slots in a single group (`pattern` digits only), `inputMode="numeric"`, `autocomplete="one-time-code"`. Slots are 44 px wide and tall, `text-xl`, `tabular-nums`, and **joined**: shadcn's own `InputOTPGroup` look, one shared border with a divider between slots and the rounded corners only at the two ends, so the row is 6 × 44 = 264 px (decided in Q63). There are no gaps between slots: the row fits 320 px without scrolling, and being one connected control it reads as one field. The slot in focus has the focus ring (2 px `ring`, `ring-offset-2`) and a caret; an invalid code puts `border-destructive` on the whole group. It accepts paste of the whole code (with spaces or a dash, which are ignored) and the browser's or phone's code suggestion. It submits by itself when the 6th digit is typed, and says so in its helper text ("Ao digitar o último número, entramos sozinhos."), so the change is announced beforehand (WCAG 3.2.2); the form also has a visible submit button. On a wrong code the slots clear, an error appears under them, and focus returns to the first slot. Label: "Código de 6 dígitos". A paste is never blocked (WCAG 3.3.8).

### 7.10 Display components

`Money`, `Quantity`, `DateTime`, `Document`, `Phone` take the raw API value (cents, grams, ISO string, normalized text) and render it per this section, with `tabular-nums` and, in tables, `text-right` for money and quantities. An absent value renders "—" with the hidden text "não informado". They never show ids.

**A name the scale left blank.** The scale may send a product, a participant, or a discount with a code and no name (`name` is `null` in the ticket's `product`, `participants[]`, and `discounts[]`, and in the code lists). Every screen that shows such a name shows "Código {código}" in its place, in `text-muted-foreground`, and leaves out the separate "código {código}" line that would only repeat it. The name is never invented. The name on a ticket stays the one it came with; the name of a code (`name` in the lists) is the latest one the scale sent, and a ticket without a name never erases it.

### 7.11 Fiscal and file formats

| Value | Display | Input | Messages |
|---|---|---|---|
| NCM | 8 digits as `0000.00.00` ("1201.90.00"), `tabular-nums` (`Ncm`) | `NcmInput`: mask `0000.00.00`, `inputMode="numeric"`, accepts a paste with or without dots, sends 8 digits | "Informe o NCM." · "NCM inválido. Use 8 números." |
| CFOP | 4 digits as typed ("5101") | a text field, `inputMode="numeric"`, `max-w-32`, no mask | "Informe o CFOP com 4 números." |
| Chave de acesso | 44 digits in 11 groups of four, separated by spaces, `font-mono`, selectable, with a "Copiar" button (`AccessKey`; accessible name "Copiar chave de acesso", then "Copiado chave de acesso" for 3 seconds as the audit's copy buttons do, and the polite status "Chave de acesso copiada.") | `AccessKeyInput`: digits only, grouped by four as typed, accepts a paste with spaces, dots, or dashes, sends 44 digits | "Informe a chave de acesso." · "A chave de acesso tem 44 números." · "Chave de acesso inválida. Confira os números." (the last digit is a check digit: modulo 11 of the first 43, weights 2 to 9 from the right, repeating; remainder 0 or 1 gives 0, otherwise 11 minus the remainder) |
| Inscrição estadual | as stored; "Isento" for `ISENTO`; "Sem inscrição" when none | digits only (and the word ISENTO where the form allows it) | "Informe a inscrição estadual. Use só números." |
| Número and série of a note | whole numbers without separators, `tabular-nums` | digits | "Informe o número da nota." |
| Size of a file | `FileSize`: base 1.024, with "KB" and "MB", no decimal under 1 MB and one from 1 MB ("310 KB", "1,2 MB", "48,3 MB"); a file with content but smaller than 1 KB reads "1 KB", and only an empty one reads "0 KB" | — | — |
| A contact, partly hidden | the e-mail keeps its first letter and the domain ("l•••@fazenda.com.br"); the celular keeps the area code and the last four digits ("(14) •••••-1111") | — | — |

Dates of a note's answers use the seconds format of the audit screens ("14/10/2026 14:31:07", 7.4).

### 7.12 A value too large to show

The API's integers are 64-bit; the browser keeps an integer exact only up to `Number.MAX_SAFE_INTEGER` (9.007.199.254.740.991, which is about R$ 90 trillion in cents). The finance module also leaves a figure out on purpose when it does not fit in 64 bits: a contract's `margin_total` is `null`, with `margin_per_sack` still given, for absurd quantities (around 10^17 grams). The screen never shows a rounded number in either case.

- **The text is "Valor muito grande"**, in `text-muted-foreground`, in the place of the number, with the unit left out. `Money`, `Quantity`, and any other display component take this form by themselves when the integer they receive is above `Number.MAX_SAFE_INTEGER` (or below its negative), so no screen decides it.
- **The raw value is in a tooltip,** with the words "O valor passa do que a tela mostra com exatidão. Valor exato: {dígitos} {centavos | gramas | mililitros | unidades}." The digits are the integer as the API sent it, with no separator and no rounding. The element is focusable (`tabIndex=0`), the tooltip opens on hover and on focus from 768 px (it is a `Tooltip`, 5.1), and below 768 px a tap opens a `Popover` with the same text, so the value is never only a tooltip (the rule of 5.1). The same sentence is visually hidden text after the label, so a screen reader reads it with no hover.
- **When the API gave no number** (`margin_total` is `null` and `margin_per_sack` has a value), the label is the same and the tooltip says "O total passa do que o sistema consegue calcular. A margem por saca está certa." with no raw value, because none exists. The screen says it for the figure it knows is missing (`contracts.md`, `contract.md`).
- **The exact digits above 2^53 need the client to read the response's integers as text,** because a plain `JSON.parse` rounds them before any component sees them. That is a decision for `frontend-dev` (Q79 in 14.2): until it is taken, the tooltip shows the digits the browser holds and the sentence "(valor aproximado)" after them.
- **Inputs are the other half:** a typed value the browser cannot keep exact is refused with "Quantidade grande demais. Confira o número." (7.2, Q65); `MoneyInput` follows the same rule with "Valor grande demais. Confira o número.".

---

## 8. Permissions in the interface

The member's role and permissions in the active company (see Q1 in section 14 about their source) decide what the interface offers. The API stays the authority: the interface only avoids offering what would fail.

- `useCan('partner:create')` is true for an owner and for a member holding the permission.
- **Hide, don't disable,** what the member can never do in this company: the "Novo parceiro" button without `partner:create`, the row's "Remover" without `partner:delete`, a menu item without its `:read`.
- **Disable with a reason** what depends on a state: a checkbox of the matrix the editor does not hold (tooltip + helper text), the confirm button until the typed text matches.
- **Owner-only actions** (removing the company, making someone an owner, asking for the company to be erased and cancelling that request, the fiscal profile and its certificate) are hidden from everyone who is not an owner.
- A page the member may not open shows `ForbiddenState`. A 403 from the API on a page's first query does the same; a 403 on an action shows the API's message in a toast ("Você não tem permissão para esta ação.") and the interface refreshes the member's permissions.
- Members without `:read` of a list never see its menu item, even though the API would answer 403.

---

## 9. Errors from the API

The client turns `{ error: { code, message, field } }` into an `ApiError` (`status`, `code`, `message`, `field`). The `message` is already in pt-BR.

**The rule** is the one in `frontend/CLAUDE.md` (Forms), and it wins over any row below that seems to say otherwise:

1. A **422 `invalid`** goes to its field: `setError(field, { message })`, and the field takes focus. If the form has no such field, the message goes to the form's `Alert` (or the dialog's).
2. **Any other error shows the API's `message` in a toast.** That is the default for every code a screen spec does not name.
3. A **screen spec may route a specific `code`** to a field, to the form's or dialog's `Alert`, or to a state of the page, as the party specs do with `email_in_use` or `last_owner`. When it does, it names the code. The spec never leaves a business-rule code to an unnamed "Alert by default"; a code the spec does not name is a toast, and a dialog that was open stays open.
4. A confirmation dialog (6.5) stays open on an error. The codes its spec names show as an `Alert` inside it; any other error is a toast over it.

| Status / code | What the interface does |
|---|---|
| network failure (no response) | toast, or inline `Alert` on screens that must keep the message: "Sem conexão com o servidor. Confira a internet e tente de novo." |
| 400 `company_required` | opens `CompanyPickerDialog`; after choosing, the failed requests run again |
| 400 `bad_request` | toast with the API's message; it is a defect, not a user error |
| 401 `unauthenticated` | clear the cache; go to `/entrar?retorno={relative path}&motivo=sessao`. Never on `/entrar`, `/cadastro`, `/confirmar` |
| 403 `forbidden` | `ForbiddenState` for a page; toast for an action |
| 404 `not_found` | `Not found` state (6.7); on a module route that the company's kind does not serve, `NotAvailableState` |
| 409 with a specific `code` | a toast with the API's message, unless the screen's spec names the code and places it (a field, an `Alert`) |
| 409 `conflict` (generic) | a toast with the API's message, unless the spec names it. The party specs and the ones that follow them name it: it means "changed at the same time", and they show an `Alert` of the form with the API's message and an "Atualizar" button that loads the record again. In a module whose API is not built yet, the spec may give a fallback text under the field it most likely concerns (for example, the name of a product), and says so |
| 409 with a duplicate code and no `field` (party: `email_in_use`, `phone_in_use`, `document_in_use`, `company_document_in_use`, `partner_document_in_use`, `member_already_exists`; auth: `integration_key_name_in_use`; inventory: `product_name_in_use`, `harvest_name_in_use`; weighing: `scale_name_in_use`) | the API's message goes under the field the code names, which the screen's spec maps (`email_in_use` to E-mail, `phone_in_use` to Celular, and the three documents to CPF ou CNPJ; `member_already_exists` to the contact of the person; the four names to Nome), with the focus on it |
| 404 `not_found` on a register or an update that names other records (the movement form: a product, harvest, partner, or destination company; the ticket correction: a product, participant, or discount code; the finance forms: a partner, product, harvest, account, category, contract, lousa entry, or ticket; the fiscal forms: a profile, a product, a sale, or the operation of a note) | the API answers with no `field`, so the screen cannot say which one. It does not guess: the spec shows the API's message in an `Alert` of the form (or a toast, where the spec says) and refreshes the pickers. The one exception is a form that names a single other record (the tax rule form names only the profile), where the message goes under that field. Do not confuse it with a 404 on a page's own id (the "Not found" state above) |
| 502 `gateway_error` on a finance or fiscal route | the module could not read another one (`party`, `inventory`, `finance`, `weighing`) or an external service (SEFAZ): a toast with the API's message on an action, the page's error state on a first load. After a 502 on issuing a note, the note may exist as Processando (`screens/fiscal/issue-invoice-dialog.md`) |
| 422 `insufficient_stock` (inventory, no `field`) | the specs of the movement form and of the estorno place it: under the quantity, or in the estorno's `Alert` |
| 422 `last_owner` (party) | the specs of the removal, the leaving, the demotion, and the removal of the account name it: the API's message, "A companhia precisa ter pelo menos um dono.", in an `Alert` inside the dialog or form that tried it |
| 422 `invalid` | the message goes to the field named in `field`; if that field is not in the form, the message goes to the form's `Alert` |
| 422 with another `code` (a business rule: `user_not_found`, `invalid_code`, `contact_unchanged`, `contact_in_use`, `harvest_overlap`, `harvest_has_stock`, `product_has_stock`, `movement_not_reversible`, `cancel_rejected`...) | a toast with the API's message, unless the spec names the code and says where it appears (a field, the form's or dialog's `Alert`, a state of the page) |
| 429 `too_many_requests` | inline `Alert` on auth screens, toast elsewhere, with the API's message ("Muitas tentativas. Aguarde um minuto.") |
| 500 `internal` | toast "Erro interno. Tente novamente."; for a page's first query, `ErrorState` |
| 502 `gateway_error` | toast with the API's message |

When a message names something the user can fix, the screen shows it next to what they can fix.

---

## 10. Accessibility

WCAG 2.2 AA is the floor of every screen. Playwright runs `@axe-core/playwright` on each one.

- **Structure:** `<html lang="pt-BR">`; landmarks `header`, `nav` (sidebar, `aria-label` "Menu principal"), `main` (`id="conteudo"`); a skip link "Ir para o conteúdo" as the first focusable element, visible on focus; one `h1` per page and no skipped heading levels; a unique `<title>`.
- **Labels:** every control has a visible label tied to it (`FieldLabel htmlFor`); icon-only buttons have `aria-label` and a tooltip; placeholders never replace labels.
- **Keyboard:** everything works with the keyboard; the tab order follows the reading order; there are no keyboard traps; `Esc` closes layers and returns focus to the opener; menus use arrow keys (Radix). No single-character shortcuts (WCAG 2.1.4); the only shortcut is `Ctrl/Cmd+B` for the sidebar.
- **Focus:** always visible: a 2 px `ring` with a 2 px offset (`focus-visible:ring-2 ring-ring ring-offset-2 ring-offset-background`); never `outline-none` without a replacement. Focus is not hidden under sticky bars (`scroll-margin` on controls equal to the bar's height).
- **Targets:** 44 px on phones; 24 px at least everywhere; space between adjacent targets.
- **Color:** contrast per 2.1; status, required, errors, selected, and active states always have a second signal (icon, text, weight, shape). Charts have labels or patterns in addition to color.
- **Text:** works at 200% zoom and at 320 px wide without horizontal scrolling (except wide tables in their own scroll container); line height and spacing survive the user's overrides; no text in images; line length at most about 65 characters in prose.
- **Errors and status:** a field error is announced with the field (`aria-describedby` to the error, `aria-invalid`); a form-level error `Alert` has `role="alert"`; success toasts are polite live regions; loading regions have `aria-busy`; a counter that changes (resend countdown) updates its text every 10 seconds, not every second.
- **Tables:** real `table`, `caption` (visually hidden), `th scope="col"`; actions columns have a visually hidden header ("Ações").
- **Dialogs:** `role="dialog"` or `alertdialog` with a title and description; focus trapped and returned.
- **Authentication:** no cognitive test; pasting and autofill work in the code field (WCAG 3.3.8); the code field is labeled and its error is not color alone.
- **Motion:** reduced motion turns off pulse, slide, and fade; nothing blinks; nothing moves on its own.
- **Names and abbreviations:** "sc" in tables has `title`/`abbr` "saca de 60 kg" the first time it appears on a page.
- **Redundant entry and help:** a value the user already gave in the same flow is not asked again (the contact between sign-up and the code step); help (support, explanations) sits in the same place on every screen.

---

## 11. Voice and tone

The reader is a clerk, a scale operator, an owner, or a farm manager. They know their business and not the system's insides.

- **pt-BR, "você," sentence case.** Short sentences. One idea per sentence. Plain verbs: "Salvar", "Remover", "Adicionar".
- **Use the business's words.** Never IT words ("token", "sessão expirada por timeout", "payload", "erro 500", "registro" for a partner).
- **Buttons are verb + object** in the infinitive: "Cadastrar parceiro", "Adicionar membro", "Criar chave", "Receber código", "Entrar". An action keeps its name through the whole flow: the button "Remover", the dialog "Remover o parceiro…?", the toast "Parceiro removido.".
- **Errors say what to do,** not who erred: "Informe o nome." not "Nome obrigatório" or "Você esqueceu o nome". No apologies, no "Ops", no "Erro!", no exclamation marks, no emojis. An error with a cause and a fix says both: "Sem conexão com o servidor. Confira a internet e tente de novo."
- **Empty states are invitations:** what this is, why it is empty, the first step.
- **Confirmations state the consequence** and name the button after the action.
- **Success is brief:** "Alterações salvas." Not "Operação realizada com sucesso!".
- **Numbers with units, dates in the Brazilian form,** always.
- **Never reveal who has an account** on the public screens (the API answers the same either way; so does the text). One exception is the API's own contract (Q5): sign-up says which of the e-mail, the celular, or the document is already taken (`screens/party/sign-up.md`).
- **Placeholders** are examples ("nome@empresa.com.br", "(14) 99999-9999"), never instructions.
- **Time words:** "agora há pouco" is not used; show dates.

### Glossary

| Use | Do not use | Notes |
|---|---|---|
| Companhia | empresa, conta (as in company) | in sentences about the person's own account, "conta" is right |
| Conta | usuário, login (as a noun) | "sua conta", "uma conta confirmada" |
| Pessoa, membro | usuário | "membro" when it is about the company |
| Dono | administrador, admin | |
| Restringido | limitado, comum | the role with chosen permissions |
| Permissão | acesso, privilégio | |
| Parceiro | contato, cliente/fornecedor (as a generic word) | types: Cliente, Produtor, Transportadora, Cerealista, Motorista |
| Fazenda, Cerealista | tipo de empresa, perfil | the company kind |
| Código de acesso, código | senha, token, OTP | there is no password |
| Sessão, sessões | login ativo | "Minhas sessões" |
| Sair | deslogar, logout | "Sair" ends this session; "Sair de todos os dispositivos" ends all |
| Deixar a companhia | sair da companhia | leaving a company; "Sair" is only for the account |
| Chave de integração | API key, token de API | "revogar" a key |
| Remover | excluir, deletar | partner, member, company, and the person's own account ("Remover minha conta"). "Apagar" is kept for a permanent erase (purge), which had no screen in the foundation and now has one for the company (see "Apagar a companhia" below) |
| Saca, sc | saco | 60 kg |
| Safra, lousa, ticket, baixa, estorno | | as in the modules' glossaries |
| Vincular, vínculo, código da balança | associar, mapear, de-para, alias | linking what the scale registered (a producer, a product) to the system's registry |
| Lançar, relançar, desfazer o lançamento | postar, reprocessar, estornar (for a ticket) | what a ticket does in the stock; "estorno" stays for the stock's own reversal movement |
| Pesagem avulsa | pesagem de terceiros | a third party's truck weighed by the company; never in the stock, never charged |
| Corrigir, Corrigido | editar o ticket, alterar o ticket | a ticket is corrected with a reason, and keeps the "Corrigido" mark |
| Tara, peso bruto, peso líquido, peso final | | final = net minus the discounts; the stock uses the net |
| Conta a pagar, conta a receber | título, duplicata | `Title`; "Contas a pagar e a receber" when both |
| Parcela | prestação | one due date and one value of a conta |
| Baixa, dar baixa, estornar a baixa | pagamento (as a record), liquidar | the settlement of a parcela; "estornar a baixa" undoes it |
| Conta bancária, caixa; "Contas e caixa" | | where the money is; a "conta" with no more words is a conta a pagar or a receber, so the screens say "conta bancária" or "caixa" when they mean these |
| Lançamento | movimentação | money in or out of an account |
| Lousa, lançar a lousa | cotação, tabela de preço | the price per saca the company posts for a grain, from a moment on |
| Adicional | ágio, prêmio | what is added over the lousa in a purchase, per saca |
| Contrato de compra, contrato de venda | pedido | each is for one safra |
| Preço fixo, a fixar | | a contract's pricing |
| A prazo, por fixação, sobre rodas | | a contract's payment modality |
| Fixação, fixar | | the producer (purchase) or the buyer (sale) closing a price |
| Coberto, descoberto, sem destino | | how much of a contract is linked to the other side; "sem destino" is the purchase contract's word |
| Margem | lucro | gross: no freight, drying, taxes, or cost of the terms |
| Retirada | saída do produtor | the producer taking his own grain out of the warehouse |
| Taxa de secagem e limpeza; acréscimo da retirada | | the fee per saca of a withdrawal; what a producer pays over the lousa for grain he buys to withdraw |
| Compra de insumos; nota | compra de material | supplies bought from a supplier, from its nota |
| Frete, CIF, FOB | | the freight of a trip; who pays it |
| Categoria, despesa, receita | setor, centro de custo | what a conta or a lançamento is for |
| Nota fiscal, nota; NF-e, CT-e | fatura, documento fiscal (as a generic word) | "nota" in sentences, "nota fiscal" in titles; "emitida" is the one the company issues, "recebida" the one it keeps |
| Emitir nota fiscal | gerar nota, faturar | issuing the note of a sale; the button of a sale |
| Reenviar nota | reprocessar, retransmitir | sending a rejected note again, with the same number |
| Cancelar nota | anular | canceling an authorized note, with a reason; the dismiss button is "Voltar" |
| Rejeitada, Denegada, Autorizada, Processando | recusada (for a SEFAZ answer), em análise | the situations of an issued note; "a SEFAZ recusou" is allowed in a sentence |
| SEFAZ | receita, governo | the tax authority that authorizes the note |
| DANFE, XML, chave de acesso, protocolo | espelho, arquivo da nota (for the XML), código da nota | the files and identifiers of a note |
| Homologação, Produção | teste, ambiente de teste (as the name) | the environment of the notes; "nota de teste, sem valor fiscal" explains homologação |
| Certificado digital, certificado A1 | token, assinatura | the file (`.pfx`) that signs the notes; "certificado" alone in short sentences |
| Perfil fiscal (of the company), Perfil fiscal de cliente | tipo de cliente (as the name of the record) | the company as the issuer; and a kind of customer for taxes. The grid says "Tipo de cliente" as a column title |
| Regra fiscal, natureza da operação, CFOP, NCM | regra de imposto, tabela de impostos | the accountant's data for a note; the screens never suggest values |
| Dentro do estado, fora do estado | interna, interestadual | the destination of a sale for a tax rule |
| Apagar a companhia; apagar os dados | excluir, deletar | the permanent end of a company, after the .zip; "Remover a companhia" is the earlier step that keeps the data |
| Pedido para apagar | solicitação de exclusão | the request an owner makes and confirms with a code |
| Dados exportados, arquivo .zip | backup | the file with a company's data that the owner downloads for 30 days |

### Standard strings

| Context | Text |
|---|---|
| Save | "Salvar" · pending "Salvando…" · toast "Alterações salvas." |
| Cancel | "Cancelar" |
| Retry | "Tentar de novo" |
| Clear filters | "Limpar filtros" |
| Loading (hidden text) | "Carregando…" |
| Required field empty | "Informe {o/a} {campo}." |
| Not informed | "—" (hidden text "não informado") |
| A value too large to show | "Valor muito grande" (7.12) |
| Yes/no values | "Sim" / "Não" |
| Count | "1 parceiro" / "134 parceiros" |
| Page size | "Linhas por página" |
| Pager | "{início}–{fim} de {total}" · "Anterior" · "Próxima" · "Página {n} de {total}" |
| Menu | "Abrir ou fechar o menu" |
| Skip link | "Ir para o conteúdo" |
| Dismiss button of a confirmation whose action is named "Cancelar…" | "Voltar" |

### Accessible names and small texts of the shared controls

Texts the shared components carry that are not on any screen's layout: accessible names, hidden descriptions, and short messages. They are confirmed here, so the components do not invent them. A visible word is always part of the accessible name (WCAG 2.5.3), compared without case.

| Control | Text | Rule |
|---|---|---|
| `DateInput`, the icon button of the calendar | "Abrir calendário" | `aria-label`, and the `Tooltip` on desktop |
| `QuantityInput`, the unit `Select` | "Unidade" | `aria-label` of the trigger, which shows the unit ("sc", "kg", "L", "un"); the visible suffix and the field's label give the rest of the context |
| The pager of a list (6.1) | "Paginação" | `aria-label` of its `nav` |
| A page number of the pager | "Página {n}" | `aria-label` of the link; the current one has `aria-current="page"` |
| Previous and next of the pager | visible "Anterior" and "Próxima"; names "Ir para a página anterior" and "Ir para a próxima página" | `aria-label`, which contains the visible word; on phones the visible text is "Anterior" and "Próxima" too |
| The ellipsis of the pager | "Mais páginas" | hidden text (`sr-only`) |
| The row checkbox of the permissions matrix (6.10) | "Marcar linha {recurso}" (for example, "Marcar linha Parceiros") | `aria-label`; the column button is "Marcar coluna {ação}" ("Marcar coluna Ver") |
| A required CEP, empty | "Informe o CEP." | the other CEP message stays "CEP inválido. Use 8 números." (incomplete; 7.8) |
| The sheet of the filters on phones (6.2) | title "Filtros"; hidden description "Escolha os filtros da lista." | the buttons are "Aplicar" and "Limpar" |
| The sheet of the period on phones (6.2) | title "Período"; hidden description "Escolha o período da lista." | the presets are the radio options of 6.2 |
| The sheet of a picker on phones (6.12) | title = the field's label ("Produto", "Parceiro", "Safra", "Município"), not the search label; hidden description "Digite para buscar e escolha uma opção." | the search field inside keeps its own label ("Buscar produto") |
| `Spinner` alone (an inline "salvando", or inside a region that loads) | "Carregando" | `role="status"` with that `aria-label`; the hidden text of a region that loads stays "Carregando…" |
| `Spinner` inside a button | no name | decorative (`aria-hidden`): the button's pending label ("Salvando…") is what is announced |
| The `nav` of a `Breadcrumb` (3.5) | "Trilha de navegação" | `aria-label` |
| An empty `HarvestSelect` (6.12) | "Nenhuma safra encontrada." | with the link "Cadastrar safra" for a member with `harvest:create` |
| A picker whose list the member may not read (6.12) | "Você não tem permissão para ver os produtos." · "…os parceiros." · "…as safras." | the finance and fiscal pickers name their own lists |
| The address block without the municipality list (`AddressFields`, `screens/party/partner-form.md`) | "Informe o município." · "Informe o código IBGE do município." | the messages of the fallback fields "Município" and "Código IBGE do município", when empty and the address is in use |
| Ending a session that was already over (`screens/auth/sessions.md`) | "Essa sessão já tinha terminado." | an info toast (6.8) |
| A name the scale left blank (7.10) | "Código {código}" | in place of the name, in `text-muted-foreground` |
| The comboboxes of the filters of the audit lists (`screens/audit/change-records.md`) | search "Buscar quem fez" · "Buscar registro" · "Buscar ação" · "Buscar resultado"; nothing found "Nada encontrado."; count "1 opção" · "{n} opções" | "Buscar" plus the filter's name in lowercase; the other local pickers use the table in 6.12 |
| The filter "Quem fez" when `quem` names someone the screen does not find | "Quem fez: Pessoa não encontrada" | never shown while the lists still load |
| The filters "Produtor", "Comprador", "Parceiro", and "Produto" of the finance lists (`screens/finance/contracts.md`, `purchases.md`, `sales.md`, `withdrawals.md`) when the URL names a record the screen does not find | "Produtor: Parceiro não encontrado" · "Comprador: Parceiro não encontrado" · "Parceiro: Parceiro não encontrado" · "Produto: Produto não encontrado" | shown only after the registry answers that the record does not exist, and only to a member who may read it; the list stays filtered by that id and "Limpar filtros" removes it; an unknown "Safra" is dropped from the URL with no message (Q106) |
| The copy button of the complete data (`screens/audit/change-record.md`) | visible "Copiar", then "Copiado" for 3 seconds; accessible name "Copiar {rótulo}" and "Copiado {rótulo}" ("Copiar Requisição") | the visible word is the start of the name (WCAG 2.5.3); the label tells which of the four identifiers it copies |
| The block "Notas fiscais" of an operation (`OperationInvoices`, `screens/fiscal/issue-invoice-dialog.md`) | menu button "Ações da nota {número}"; hidden caption "Notas fiscais desta venda" · "Notas fiscais desta compra" (grain or supplies) · "Notas fiscais deste frete"; empty line "Nenhuma nota anexada a esta compra." · "Nenhuma nota anexada a este frete."; polite status when a note settles "Situação da nota {número}: {situação}." | the words follow the kind of operation; {situação} is the word of 6.9 |
| The warning of a conta with a baixa in the estorno dialog (`SettledTitleNotice`, `screens/inventory/movement.md`) | "A conta a pagar desta compra tem baixa de R$ 10.980,00. Estorne a baixa antes, para a conta sair junto." and the link "Ver a conta a pagar" (a sale: "A conta a receber desta venda tem baixa…", "Ver a conta a receber") | without the amount the sentence ends at "tem baixa." |
| A 409 `conflict` when issuing a note | the API's message and, under it, "Tente de novo." | a sentence, not a button; the confirm button stays enabled |
| A filter chip (6.2) | "{texto} (remover filtro)" or "Remover o filtro: {texto em minúsculas}" | the visible text is part of the name |
| The period button (6.2) | hidden prefix "Período:" (or the list's `label`) | the visible text is the period alone |

---

## 12. Screen index

Foundation (backlog #0). Specs in `screens/<module>/`.

| Screen | Route | Spec |
|---|---|---|
| Entrar | `/entrar` | `screens/auth/sign-in.md` |
| Confirmar o código | `/confirmar` | `screens/auth/confirm.md` |
| Criar conta | `/cadastro` | `screens/party/sign-up.md` |
| Escolher a companhia | `/companhias` | `screens/party/company-picker.md` |
| Criar companhia | `/companhias/nova` | `screens/party/company-create.md` |
| Dados da companhia | `/companhia` | `screens/party/company-settings.md` |
| Membros | `/membros` | `screens/party/members.md` |
| Adicionar ou editar membro | `/membros/novo`, `/membros/{id}` | `screens/party/member-form.md` |
| Parceiros | `/parceiros` | `screens/party/partners.md` |
| Cadastrar ou editar parceiro | `/parceiros/novo`, `/parceiros/{id}` | `screens/party/partner-form.md` |
| Meu perfil | `/perfil` | `screens/party/profile.md` |
| Minhas sessões | `/perfil/sessoes` | `screens/auth/sessions.md` |
| Chaves de integração | `/chaves-de-integracao` | `screens/auth/integration-keys.md` |
| Criar ou editar chave | `/chaves-de-integracao/nova`, `/chaves-de-integracao/{id}` | `screens/auth/integration-key-form.md` |

Contact change, audit, and stock (backlog #2, #4, #5):

| Screen | Route | Spec |
|---|---|---|
| Alterar e-mail ou celular (a dialog opened from Meu perfil) | none (`/perfil`) | `screens/party/contact-change.md` |
| Registro de alterações | `/auditoria/alteracoes` | `screens/audit/change-records.md` |
| Uma alteração | `/auditoria/alteracoes/{id}` | `screens/audit/change-record.md` |
| Registro de requisições | `/auditoria/requisicoes` | `screens/audit/request-records.md` |
| Uma requisição | `/auditoria/requisicoes/{id}` | `screens/audit/request-record.md` |
| Saldos | `/estoque/saldos` | `screens/inventory/stock-balances.md` |
| Movimentos | `/estoque/movimentos` | `screens/inventory/movements.md` |
| Registrar movimento | `/estoque/movimentos/novo` | `screens/inventory/movement-form.md` |
| Um movimento (com o estorno) | `/estoque/movimentos/{id}` | `screens/inventory/movement.md` |
| Produtos | `/estoque/produtos` | `screens/inventory/products.md` |
| Cadastrar ou editar produto | `/estoque/produtos/novo`, `/estoque/produtos/{id}` | `screens/inventory/product-form.md` |
| Safras | `/estoque/safras` | `screens/inventory/harvests.md` |
| Cadastrar ou editar safra | `/estoque/safras/nova`, `/estoque/safras/{id}` | `screens/inventory/harvest-form.md` |
| Custos da safra | `/estoque/safras/{id}/custos` | `screens/inventory/harvest-costs.md` |

The scale (backlog #6, #7, #8), grain merchants only:

| Screen | Route | Spec |
|---|---|---|
| Tickets | `/balanca/tickets` | `screens/weighing/tickets.md` |
| Um ticket (com o relançamento, o desfazer e a remoção) | `/balanca/tickets/{id}` | `screens/weighing/ticket.md` |
| Corrigir ticket | `/balanca/tickets/{id}/corrigir` | `screens/weighing/ticket-correction.md` |
| Marcar ou desmarcar pesagem avulsa (a dialog opened from the list and the detail) | none | `screens/weighing/third-party-dialog.md` |
| Vincular código (a dialog opened from the code lists and the ticket) | none | `screens/weighing/link-alias-dialog.md` |
| Participantes da balança | `/balanca/codigos/participantes` | `screens/weighing/participant-aliases.md` |
| Produtos da balança | `/balanca/codigos/produtos` | `screens/weighing/product-aliases.md` |
| Descontos da balança | `/balanca/codigos/descontos` | `screens/weighing/discount-aliases.md` |
| Balanças | `/balanca/balancas` | `screens/weighing/scales.md` |
| Cadastrar ou editar balança | `/balanca/balancas/nova`, `/balanca/balancas/{id}` | `screens/weighing/scale-form.md` |

The weighing specs use the module's real routes, parameters, bodies, and error codes, read from its `utoipa` annotations and DTOs (`backend/crates/weighing/src/infra/http/`) and from `backend/crates/weighing/CLAUDE.md` (Routes, Errors), with the operation ids `weighing_<entity>_<usecase>`. The module is in `backend/openapi.json` now, and `src/lib/api/schema.ts` is generated from it. The responses carry names as flat fields (`scale_name`, `product_name`, `partner_name`, `user_name`), not nested objects (Q24).

Finance and contracts (backlog #9 and #10), both company kinds. The finance specs use the module's real routes, parameters, bodies, and error codes, read from its `utoipa` annotations and DTOs (`backend/crates/finance/src/infra/http/`) and from `backend/crates/finance/CLAUDE.md` (Routes, Errors), with the operation ids `finance_<entity>_<usecase>`. The module is in `backend/openapi.json` now, and `src/lib/api/schema.ts` is generated from it. The responses carry names as flat fields (`partner_name`, `product_name`, `title_id`, ...), not nested objects (Q34). Grain trade (group Comercial):

| Screen | Route | Spec |
|---|---|---|
| Contratos | `/comercial/contratos` | `screens/finance/contracts.md` |
| Um contrato (entregas, fixações, ligações e margem) | `/comercial/contratos/{id}` | `screens/finance/contract.md` |
| Cadastrar ou editar contrato | `/comercial/contratos/novo`, `/comercial/contratos/{id}/editar` | `screens/finance/contract-form.md` |
| Registrar fixação (a dialog opened from a sale contract) | none | `screens/finance/fixation-dialog.md` |
| Ligar contratos (a dialog opened from a contract) | none | `screens/finance/contract-link-dialog.md` |
| Lousa (with the dialog to post a price) | `/comercial/lousa` | `screens/finance/board-prices.md` |
| Compras de grão | `/comercial/compras` | `screens/finance/purchases.md` |
| Registrar compra (also a fixação of a purchase contract) | `/comercial/compras/nova` | `screens/finance/purchase-form.md` |
| Uma compra (with "Definir preço") | `/comercial/compras/{id}` | `screens/finance/purchase.md` |
| Vendas | `/comercial/vendas` | `screens/finance/sales.md` |
| Uma venda (with "Definir comprador e preço" and "Cancelar venda") | `/comercial/vendas/{id}` | `screens/finance/sale.md` |
| Retiradas | `/comercial/retiradas` | `screens/finance/withdrawals.md` |
| Uma retirada (with "Definir taxa" and "Não cobrar") | `/comercial/retiradas/{id}` | `screens/finance/withdrawal.md` |

Money (group Financeiro). `{tipo}` is `contas-a-pagar` or `contas-a-receber`:

| Screen | Route | Spec |
|---|---|---|
| Contas a pagar, Contas a receber | `/financeiro/{tipo}` | `screens/finance/titles.md` |
| Uma conta (parcelas e baixas) | `/financeiro/{tipo}/{id}` | `screens/finance/title.md` |
| Registrar ou editar conta | `/financeiro/{tipo}/nova`, `/financeiro/{tipo}/{id}/editar` | `screens/finance/title-form.md` |
| Dar baixa e estornar a baixa (dialogs opened from the lists and the conta) | none | `screens/finance/settlement-dialog.md` |
| Contas e caixa | `/financeiro/contas` | `screens/finance/accounts.md` |
| Cadastrar ou editar conta bancária ou caixa | `/financeiro/contas/nova`, `/financeiro/contas/{id}` | `screens/finance/account-form.md` |
| Lançamentos | `/financeiro/lancamentos` | `screens/finance/transactions.md` |
| Novo lançamento (entrada, saída, transferência) | `/financeiro/lancamentos/novo` | `screens/finance/transaction-form.md` |
| Compras de insumos | `/financeiro/compras-de-insumos` | `screens/finance/input-purchases.md` |
| Registrar compra de insumos | `/financeiro/compras-de-insumos/nova` | `screens/finance/input-purchase-form.md` |
| Uma compra de insumos | `/financeiro/compras-de-insumos/{id}` | `screens/finance/input-purchase.md` |
| Fretes | `/financeiro/fretes` | `screens/finance/freights.md` |
| Registrar ou editar frete | `/financeiro/fretes/novo`, `/financeiro/fretes/{id}` | `screens/finance/freight-form.md` |
| Categorias (with the dialog to create and rename) | `/financeiro/categorias` | `screens/finance/categories.md` |
| Resumo por categoria | `/financeiro/resumo-por-categoria` | `screens/finance/category-report.md` |
| Configurações do financeiro | `/financeiro/configuracoes` | `screens/finance/settings.md` |

There is no list of baixas of its own: a baixa is read in its conta (`title.md`) and in the account's extrato (`transactions.md`), which are the two places people look for it.

Modules with no screen: `notification` (#3) has no route, no permission, and nothing a person sees or sets in the app; the messages it sends (e-mail and WhatsApp) are read outside the app, and the screens that start them (sign-in, sign-up, contact change, adding a member) never promise delivery.

Fiscal (backlog #11 to #13), both company kinds. The group is Fiscal, and the profile of the issuer is owner only. The fiscal specs use the module's real routes, parameters, bodies, and error codes, read from `backend/crates/fiscal/src/infra/http/` and `backend/crates/fiscal/CLAUDE.md` (Routes, Errors), with the operation ids `fiscal_<entity>_<usecase>`; the module is in `backend/openapi.json` now:

| Screen | Route | Spec |
|---|---|---|
| Notas | `/fiscal/notas` | `screens/fiscal/invoices.md` |
| Uma nota (com o reenvio e o cancelamento) | `/fiscal/notas/{id}` | `screens/fiscal/invoice.md` |
| Anexar ou editar nota recebida | `/fiscal/notas/anexar`, `/fiscal/notas/{id}/editar` | `screens/fiscal/invoice-attach-form.md` |
| Notas fiscais de uma operação e Emitir nota fiscal (a block and a dialog opened from a sale, a purchase, a purchase of supplies, and a freight) | none | `screens/fiscal/issue-invoice-dialog.md` |
| Regras fiscais (a grade) | `/fiscal/regras` | `screens/fiscal/tax-rules.md` |
| Cadastrar ou editar regra fiscal | `/fiscal/regras/nova`, `/fiscal/regras/{id}` | `screens/fiscal/tax-rule-form.md` |
| Perfis fiscais de cliente (with the dialog to create and rename) | `/fiscal/perfis` | `screens/fiscal/tax-profiles.md` |
| Perfil fiscal dos parceiros (the partners with a profile chosen, a picker for any partner, and the dialog to change it) | `/fiscal/perfis/parceiros` | `screens/fiscal/partner-tax-profiles.md` |
| Dados fiscais dos produtos (the products joined with their fiscal data, and the dialog to edit) | `/fiscal/produtos` | `screens/fiscal/product-taxes.md` |
| Perfil fiscal (dados do emitente, certificado e ambiente) | `/fiscal/perfil` | `screens/fiscal/profile.md` |
| Enviar certificado digital (a dialog opened from the profile and by `?certificado=enviar`) | none | `screens/fiscal/certificate-dialog.md` |
| Aviso de certificado a vencer (a banner in the shell) | none | `screens/fiscal/certificate-expiry-notice.md` |

The company purge and the data export (backlog #14 and #22). The pages about companies that are gone use the Bare layout (3.7); the banner is in the shell (3.4). Their routes are the API as built (`party_company_request_purge`, `party_company_cancel_purge`, `party_company_request_purge_removed`, `party_company_cancel_purge_removed`, `auth_login_code_confirm_company_purge`, `data_export_company_export_list`, `data_export_company_export_download`); they are in `openapi.json` now:

| Screen | Route | Spec |
|---|---|---|
| Apagar a companhia (the request, the code, and the scheduled view) | `/companhia/apagar` | `screens/party/company-purge.md` |
| Apagar os dados de uma companhia removida | `/companhias/removidas/{id}/apagar` | `screens/party/company-purge.md` |
| Aviso de companhia a ser apagada (a banner in the shell, with the cancel) | none | `screens/party/purge-banner.md` |
| Companhias removidas | `/companhias/removidas` | `screens/party/removed-companies.md` |
| Dados exportados (the .zip of a company that was erased) | `/companhias/exportacoes` | `screens/data_export/company-exports.md` |

Not specified yet: the platform admin (#23), account recovery, and the document dispute. Fiscal Pending items (the exact fields of a rule's taxes, the note of a sale a fixar, CC-e, inutilização, contingency) are not designed.

**URLs:** paths and query parameter names are in pt-BR; values that come from the API are kept as the API sends them. Parameters used so far: `busca`, `tipo`, `pagina`, `por_pagina` (lists; `tipo` means the filter named "Tipo" on that screen), `periodo`, `de`, `ate` (6.2), `retorno` (the relative path to return to after signing in; any value that is not a relative path starting with a single `/` is ignored), `motivo` (`sessao` after a 401, `conta-removida` after the person removed their account). The stock, audit, and weighing parameters (`produto`, `dono`, `safra`, `categoria`, `cultura`, `entidade`, `registro`, `requisicao`, `quem`, `balanca`, `sentido`, `situacao`, `avulsa`, `corrigido`, `parceiro`, `papel`, `participante`, `produto_balanca`, `vinculado`, and so on) are in each list's spec; a yes-or-no filter keeps the API's `true` or `false`. In the stock lists one control can mean three things, so the URL keeps the screen's words and the call sends the API's booleans: `dono=companhia` is `company_stock=true`, `safra=sem-safra` is `without_harvest=true`, and `zerados=true` is `include_zero=true` (balances only). The finance parameters (each list's spec has its own table; the finance lists send `from` and `to` as dates, 6.2): `conta` (an account's id), `contrato`, `produtor`, `comprador`, `fornecedor`, `transportadora`, `parceiro`, `categoria` (in finance, a category's id), `produto`, `safra`, `situacao`, `tipo` (a contract's kind, `purchase` or `sale`; a category's, `expense` or `income`), `pagamento` (a modality: `term`, `on_fixation`, `on_delivery`), `sentido` (`in` or `out`), `origem` and `origem_id` (where a conta came from), `ticket` (a ticket's id), and `periodo`, `de`, `ate` with the due-date presets of 6.2.

The fiscal parameters (each list's spec has its own table): `sentido` (`issued` or `received`), `especie` (`nfe`, `cte`, `other`), `situacao` (`processing`, `authorized`, `rejected`, `denied`, `canceled`), `documento` (a CPF or CNPJ without punctuation), `operacao` and `operacao_id` (the operation a note belongs to; in the tax rules, `operacao` is the operation of the rule), `perfil` (a tax profile's id) and `destino` (`in_state` or `out_of_state`) in the rules, `origem` (`derived` or `set`) and `perfil` in the partners' profiles, `fiscal` (`true` or `false`) in the products' fiscal data, `retorno` also in the attach form, and `certificado=enviar` on `/fiscal/perfil` (opens the certificate dialog). The purge pages use `pedido` (the id of the purge request awaiting its code) on `/companhia/apagar`.

---

## 13. How to write a screen spec

Each spec in `screens/<module>/<screen>.md` has, in this order:

1. Purpose, users, route, and the permission that opens it.
2. Layout: the regions, an ASCII wireframe (desktop and phone), and a Mermaid diagram for flows of more than one step.
3. Components, by shadcn name (and the shared ones from 5.2).
4. Fields: label, type, mask, required, default, validation message, and the API field.
5. Actions: what each one does and the call it makes (the usecase's name when the route is not defined yet).
6. States and their texts: loading, empty, error, no permission, success.
7. Responsive behavior and accessibility notes.
8. The acceptance criteria it covers, when there is a feature spec.
9. Open points that depend on the backend or on a decision.

A new pattern is added to this file first; a screen spec never defines one on its own.

---

## 14. Decisions

Points the docs did not settle. 14.1 lists the ones that are decided, by the user or by the API as built; 14.2 the ones still open.

### 14.1 Decided

The user decided Q1 to Q13 on 2026-10-14, and the specs are written to them. The API items (Q1 to Q6) were agreed as the API's contract and are now all in `backend/openapi.json`, so the specs of party, auth, audit, and inventory use them without "assumed": Q1 (`membership` on `GET /company` and each `GET /companies` item), Q2 (`GET /permissions`, `{ data: string[] }`), Q3 (`name`, `email`, `phone` flat in `GET /members` and `GET /members/{id}`), Q4 (`GET /auth/sessions` with `current`, `DELETE /auth/sessions/{id}`, `DELETE /auth/sessions/current`, `DELETE /auth/sessions` for "sair de todos", keys at `/integration-keys`), Q5 (specific 409 codes with no `field`, and `last_owner` as a 422), and Q6 (`address: null` and `state_registration: null` clear in `PATCH /partners/{id}`).

On 2026-10-15, with the backend of party, auth, audit, inventory, and the contact change built, the open points that the API now answers moved here (Q15 to Q22), with the answer, and four decisions of the interface were recorded (Q62 to Q65). The routes of the company purge (`/company/purge`, `/companies/{id}/purge`, `removed=true`, `/auth/company-purge-confirmations`) are in the party and auth module docs but not yet in `openapi.json`; their specs kept "assumed" for what was not documented until the code was built (Q55, answered below).

Later the same day, with the weighing backend built (uncommitted, in QA fixes), its routes and fields, read from `backend/crates/weighing/CLAUDE.md` and the module's `utoipa` annotations (the module is not in `openapi.json` yet), answered Q24, Q25, Q33, and the field of Q32, which moved here; the weighing specs lost their "assumed" lines, and four new points are open (Q69 to Q72). In the same pass the user's decisions Q66 (option B) and Q16 (the shared path and the 42 crops) were recorded, the helper and the phone messages of the contact field were settled (Q62), and the small texts the frontend wrote were confirmed (Q68). Once the party, inventory, and audit screens were built and tested, the texts and small decisions that came up were written into their specs and listed in Q73.

With the finance, fiscal, data export, and company purge backends built, the finance, fiscal, purge, and export specs were aligned with the code (the routes, parameters, bodies, fields, and error codes were read from the handlers and the module docs; `openapi.json` does not carry them yet). The open points the API answered moved here (Q34 to Q37, Q39, Q42, Q46, Q47, Q49, Q54, Q55), the decisions of the interface that fit the API were recorded (Q83 to Q88), and what the API still lacks became new open points (Q76 to Q82).

With the weighing, finance, fiscal, company purge, data export, and shared screens built (in QA, not committed), the specs were aligned with the code: the weighing API answered Q69 and Q70 (both moved here), `backend/openapi.json` now carries weighing, finance, fiscal, the purge, and the export, the texts the developers had to invent were written into the specs (Q93), and the contradictions the developers found were settled (Q89 to Q92). The open points the pass raised are Q94 to Q96.

With finance batches 3 and 4 built (the lousa, contracts, fixations, and links; purchases, sales, and withdrawals; in QA, not committed), their specs, the transaction form, and the baixa dialog were aligned with the code: the texts the developers had to invent were written into the specs (Q97, Q98), the QA fixes for ids that no longer exist were recorded (Q99), and the user's decisions of the pass were recorded (Q100 to Q105). Three statements of the first specs were wrong and the code was right, so the specs changed: the sign of the lousa's difference (Q100), the words of a sale's due line (Q98), and the marks of the lousa options in 6.12. One text must change in the code (Q98). The open points of the pass are Q106 and Q107.

| # | Decision | What was decided |
|---|---|---|
| Q1 | Where the app learns the person's role, permissions, and member id | `GET /company` and each item of `GET /companies` carry `membership: { member_id, role, permissions }` |
| Q2 | The catalog of permissions for the matrix | `GET /permissions` returns the codes (`{ data: ["partner:read", ...] }`, every module, the same for every company); the pt-BR labels stay in the frontend (`lib/permissions.ts`), and a code with no label shows as the code. The catalog does not follow the company's kind; the matrix hides the resources of modules the kind does not serve (Q66) |
| Q3 | Name, e-mail, and celular in the members list | the list embeds them, only for members with `member:read` |
| Q4 | Session routes and the current session | `GET /auth/sessions` with `current: boolean` on each item, `DELETE /auth/sessions/{id}`, `DELETE /auth/sessions/current`, and `DELETE /auth/sessions` for "remove all" (it ends the current one too and clears the cookie); keys at `/integration-keys`. All in `openapi.json` |
| Q5 | A duplicate says which value | specific error codes, or a 422 with `field`, for duplicates |
| Q6 | The IBGE code and clearing an address | the frontend bundles the IBGE municipality list; `address: null` in the `PATCH` clears the address |
| Q7 | Dark mode | follows the system only; no toggle, no stored choice, no `next-themes` (2.1, 3.3) |
| Q8 | Product name and logo | `APP_NAME` in `lib/brand.ts` until the owner supplies them |
| Q9 | The home (`/`) | redirects to the first visible menu item |
| Q11 | What "remover" promises | the screens offer only "remover" and never say "apagar"; purges come with their features |
| Q13 | Default channel of the sign-up code | WhatsApp, one tap to change |
| Q15 | Names and units in the stock responses | Answered as A, in a flat shape. Each movement line and each balance carries `product_name`, `category`, `subcategory`, `unit`, `owner_name`, and `harvest_name`; a movement also carries `counterparty_name` and `used_in_harvest_name`. Names come only for the lines of the active company: a line of another company (a transfer between companies) has only its ids and `null` names and unit. `owner_name` is `null` both for the company's own stock (`owner_id` is `null` too) and for a partner `party` no longer finds (`owner_id` is set): the screens tell them apart by `owner_id` and write "Estoque da companhia" or "Parceiro removido". A removed product or harvest keeps its name. A harvest's costs items carry the product's `product_name`, `category`, `subcategory`, and `unit` the same way. `unit` is `kilogram`, `liter`, or `unit` |
| Q16 | The catalog of categories and sub-items of a product | A, with the table shared: the frontend bundles it (labels, sub-items, allowed units, and the 42 crops of the backend's `product-categories.md`) in `src/lib/product-categories.ts`, not inside `features/inventory`, because `ProductCombobox` (used by weighing, finance, and fiscal too) also needs it for its option line "Categoria · Tipo · unidade". An unknown code is shown as the code; the API has no route for it and validates what it receives (`invalid` on `category`, `subcategory`, or `unit`). The category, sub-item, and crop pickers stay local to the inventory screens (6.12) |
| Q17 | Filtering by the company's own stock and by "sem safra" | A, as two booleans: `company_stock=true` and `without_harvest=true`, in `GET /stock-balances` and `GET /movements`. An `owner_id` with `company_stock`, or a `harvest_id` with `without_harvest`, is a 422 `invalid`, so each control sends one or the other (12, URLs) |
| Q18 | Who did it, in the audit lists | A: `actor_name` comes in the list and in the detail of both audit records, through the API's `ActorDirectory`. It is `null` for `system` and `anonymous` and for an actor the directory does not know: a user whose account was removed or erased (an erased user's `actor_id` is a random UUID), and no other. A revoked integration key keeps its name |
| Q19 | Balances at zero | A: the API hides them and takes `include_zero=true` to show them |
| Q20 | Does the estorno of a movement take a reason? | B: `POST /movements/{id}/reverse` has no body. The estorno dialog has no "Motivo" field (6.5); the audit record holds who and when |
| Q21 | How a screen knows a movement was reversed | A: the movement carries `reversed_by_id`, the reversal that undid it, and a reversal's `origin_id` is the movement it undid. `POST /movements/{id}/reverse` answers the reversed movement with its `reversed_by_id` set |
| Q22 | Is the period required in the audit lists? | A: `from` and `to` are optional in `GET /change-records`, `GET /request-records`, and `GET /movements`. The screens send one by default (Hoje, Últimos 7 dias, Últimos 30 dias) and none when opened from a record (6.2) |
| Q24 | Names and links in the weighing responses | Answered as A, in a flat shape (as Q15). A ticket carries `scale_name`, `scale_responsible_user_id`, `scale_responsible_name`, `harvest_name`, and `corrected`; its `product` carries the code's `external_id`, the linked `product_id`, and `product_name`; each participant its `external_id`, `partner_id`, `partner_name`, and `own_stock`; each discount its `external_id`; each correction its `user_name`. A scale carries `responsible_name` and `last_ticket_at`; a code carries `scale_name` and `partner_name` or `product_name`. Names come only for the active company: a partner, product, or harvest no longer found, or a user who is no longer a member, gives `null`; a name the scale left blank is `null` too (7.10). The linked product's category, sub-item, and unit also come with the ticket's `product` and with each product code (`product_category`, `product_subcategory`, `product_unit`; Q69) |
| Q25 | Finding a ticket by plate or by name | Answered as B: `GET /tickets` takes `search`, a part of the ticket code, of the scale's ticket id, of a plate (letters and digits), or of a participant's or the product's name, as it came on the ticket or as its code is named now, without accents or capitals. `scale_code` still matches the whole code; the list does not offer it, because `search` covers it |
| Q32 | A scale that stopped sending | Answered as A for the field: a scale carries `last_ticket_at` (when its latest ticket arrived, removed or not; `null` before the first) and the list shows it. A warning after a limit is not in the module (Q71) |
| Q33 | Request and response shapes of the weighing routes | Answered by the module's routes. `PATCH /tickets/{id}` takes `reason` and only the fields that change: `scale_code`, `direction`, the weights, the weighing times, `tractor_plate` (`null` or blank clears it), `trailer_plates` (the whole list), `product` (an alias id, or `null`), `participants` (an object keyed by `producer`, `customer`, `carrier`, `driver`, `grain_merchant`, each an alias id or `null`), `discounts` (the whole list of `{ alias_id, measured_value, discount_percentage, weight_kg }`), and `third_party`; an unknown field is a 400. `POST /tickets/{id}/repost` takes `{ harvest_id }`: a harvest, `null` to let the stock pick it, or nothing (`{}`) to keep the ticket's choice. The code updates are `{ partner_id }`, `{ own_stock: true }`, `{ partner_id: null, own_stock: false }`, `{ product_id }`, and `{ product_id: null }`; choosing a partner and the own stock together is a 422. The lists take `linked`, `partner_type` (with `partner_id`), `from`, `to`, and `search` |
| Q62 | `ContactInput`: how it tells an e-mail from a phone, and its keyboard | The backend's rule: a value with "@" is an e-mail, anything else a phone. The field classifies the text on every change, applies the phone mask only to text with no "@" and no letters, and always opens the e-mail keyboard, with no switch to the phone keypad (7.8). The helper is silent while the text has a letter and no "@" (the screen's neutral line returns only when the field is empty), and a phone that fails has two messages: "Informe o celular com DDD. Exemplo: (14) 99999-9999." when there are no digits or too few ("+" alone included), and "Confira o celular. Exemplo: (14) 99999-9999." for anything else that is not a phone |
| Q63 | The slots of `CodeInput` | Joined, 44 × 44 px each, with a shared border and no gaps (6 × 44 = 264 px), not slots 8 px apart (7.9; `screens/auth/confirm.md`) |
| Q64 | The name of the button that ends the current session in "Minhas sessões" | "Sair" (its visible text is its accessible name, WCAG 2.5.3); the buttons of the other sessions keep "Encerrar a sessão de {dispositivo}" (`screens/auth/sessions.md`) |
| Q65 | A quantity too large to store exactly | The message "Quantidade grande demais. Confira o número." (7.2); the form value is never rounded |
| Q66 | Should the permission matrix show the permissions of modules the company's kind does not serve? | B: the matrix hides them. `GET /permissions` stays one catalog for every company; `lib/permissions.ts` maps each resource to its module and each module to its kinds (copied from `COMPANY_KINDS`), and the matrix draws a row only when the active company's kind is served. A farm's matrix has no scale, ticket, or code of the scale. A resource missing from the map is shown; a permission already held in a hidden resource stays in the form value and is sent back unchanged (6.10). Whether `POST /members` and `POST /integration-keys` refuse such a code is not documented, and the screens never send one they created |
| Q68 | The small texts the frontend wrote that no spec had fixed | Confirmed as written: "Nenhuma safra encontrada." (an empty `HarvestSelect`, 6.12), "Trilha de navegação" (the breadcrumb's name, 3.5), "Você não tem permissão para ver os parceiros." and "…as safras." (a picker without permission to read its list, 6.12), "Informe o município." and "Informe o código IBGE do município." (the address fallback, `screens/party/partner-form.md`), and "Essa sessão já tinha terminado." (an info toast, 6.8, `screens/auth/sessions.md`). A preselected record that answers 404 in a picker shows the placeholder (6.12). All of them are in the table of small texts in section 11 |
| Q73 | The texts and decisions that came up while building and testing the party, inventory, and audit screens | Confirmed as built and written into the specs: **party** (`contact-change.md`, `profile.md`, `members.md`, `member-form.md`, `partner-form.md`) the focus on the contact field after "Já tenho um código" and the step-2 descriptions of both paths, the celular variants of the "ainda não mudou" warning and of the hidden status, "Nenhum membro" with no sentence, the read-only member view ("Parceiros: Ver, Criar", "Todas", "Nenhuma"), the read-only partner address (one row per field, or a single "Endereço —"), the inscrição estadual capped at 14 digits, an owner sent with no `permissions`, and an unchanged edit that sends nothing and still says "Alterações salvas."; **inventory** (`movement-form.md`, `movement.md`, `stock-balances.md`, `product-form.md`, `harvest-form.md`, and 6.12) the "Data" and "Hora" fields inside "Data e hora" and how an untouched or half-empty time is sent, "Escolha a companhia", "Motivo" cleaned of control characters, "Disponível" and "Usar tudo" only for kinds that take stock out, what "Registrar e adicionar outro" keeps, the texts of the local pickers, "Valor e custo médio" at 768 to 1023 px, the name of the balances' row menu, "Remover produto" and "Remover safra" in the read-only views, and the estorno text for a member without `movement:create`; the price line of "Venda" and the baixa warning in the estorno of the movement page, which waited for the finance screens and are specified now (Q87); **audit** (`request-record.md`, `change-record.md`, `change-records.md`, `request-records.md`) "Busca: não guardado", "Quem fez: Pessoa não encontrada", the anonymization action offered under Conta de acesso, Parceiro, and Companhia, the small texts of the filters' comboboxes, the four labels and the copy buttons of the support block, the words of the address sub-fields and of the partner types, role, and kind, text that only looks like a date, and the "Resultado" text in the row with its badge in the title. **Replaced** (the code must follow): "A data não pode ser no futuro." became "A data e a hora não podem ser no futuro." (a time later today is refused too), and the audit's "Cidade" and "Código do município" became "Município" and "Código IBGE do município", the words of the partner form |
| Q34 | Names and links in the finance responses | Answered as A, in the flat shape of Q15 and Q24, not as nested objects. A record carries `partner_name`, `producer_name`, `buyer_name`, `supplier_name`, or `carrier_name`, `product_name` (an input purchase item also `product_category`, `product_subcategory`, and `product_unit`), `harvest_name`, `account_name`, `category_name` (a conta also `category_system_key`), and `ticket_scale_code`; each is `null` when the other module no longer finds the record, and the screens then write "Parceiro removido", "Produto removido", and so on; the response to a remove, purge, or cancel carries every name as `null`, so the page reads the record again. An operation carries its conta as `title_id`, `title_description`, `title_amount`, `title_status`, `title_overdue`, `title_next_due_on`, `title_installments_count`, and `title_has_settlements` (all `null` without one) and its contract as `contract_id`, `contract_kind`, `contract_partner_name`, `contract_quantity`, `contract_pricing`, `contract_price_per_sack`, `contract_premium`, and `contract_payment_modality`. A conta carries `origin`, `origin_id`, and `origin_status` with no label, so the screens write the kind of origin ("Compra de grão", "Frete") and link by the id; the `parcelas` of a conta come with `open`, `status`, and `overdue`. A fixação is a link to its contract through `GET /fixations/{id}` |
| Q35 | Totals and a running balance | Answered as A for the contas and the extrato: `meta.totals` on `GET /titles` (`open_amount` and `overdue_amount` of the whole filtered set, not the page) and `balance_after` on each lançamento (the balance of the row's own account after it). The other lists give no total (Q81); an account carries `balance` and `has_transactions` |
| Q36 | List parameters the finance screens need | Answered as A, all of them: `contract_id` on the purchase and sale lists, `ticket_id` and `movement_id` on the sale and withdrawal lists, `origin` and `origin_id` on the contas, `status=open\|closed` on the contracts, `status=open` includes the partial and the overdue contas (`overdue` is a parcela past due, `settled` the rest), the `category_id` filter of the lançamentos also finds a baixa's lançamento, and the lousa takes `in_effect_at` (a moment) and `in_effect_on` (a date: the entries in effect at some moment of it, which are the ones a purchase of that date may name). `from` and `to` are **dates** in the finance and fiscal lists and **moments** in the lousa's history (6.2) |
| Q37 | How a purchase tells the screen that the stock moved the grain, or refused | Answered as A: `stock_movement_id` (`null` until the grain moved) and `rejection_code` (on a canceled or reverted purchase). The codes are `invalid`, `insufficient_stock`, `product_not_found`, `owner_not_found`, and `harvest_not_found`, all handled the same way by finance; the texts are in `purchase.md` and in Q84 |
| Q39 | Does the estorno of a baixa take a reason? | A: `DELETE /settlements/{id}` has no body, so the dialog has no field, as the stock's estorno (Q20) |
| Q42 | A contract's price for the margin and the part waiting for a fixation | Answered as A: a contract carries `effective_price` and, for a sale contract a fixar, `unpriced_delivered` (grams; `null` otherwise). `margin_total` can be `null` with `margin_per_sack` given (7.12) |
| Q46 | Editing who pays on an existing freight | Answered as B by the API: `freight_payer_fixed` (422) refuses a change of `company_pays`; a change that keeps it (the terms of a freight without a ticket) is allowed even with a baixa, and a change to the carrier, the value, or the due date is refused while the conta has a baixa (`title_has_settlements`) |
| Q47 | The fiscal profile's API | Answered as A: `GET /fiscal-profile` answers 404 until the first save; `PATCH /fiscal-profile` creates it (every field but `trade_name`, `series`, and `next_number`, which default); `POST /fiscal-profile/certificate` is multipart with exactly `file` (up to 64 KB) and `password`; `POST /fiscal-profile/environment` takes `{ environment }`; the profile carries `document` and `document_kind` and, of the certificate, `owner` and `expires_at` only |
| Q49 | Names and links in the fiscal responses | Answered as A in the flat shape, with differences: an invoice has `recipient_name` (the buyer, for an issued note), `issuer_name`, `operation` and `operation_id` (no label), `files` (kind, content type, size), and `issue.tax_rule_name`; a rule has `profile_name`; a partner's profile has `partner_name`, `partner_document`, `state_registration`, `profile_name`, `source`, `derived_profile_id`, and `derived_profile_name`; a product's fiscal data has `product_name`, `category`, and `subcategory` |
| Q54 | Finding the record a received note belongs to | B: the finance lists have no `search`, so the picker filters the 50 newest on the screen and each operation's page has "Anexar nota" with the link set |
| Q55 | The purge request in the company responses | Answered as A with changes: `GET /company` and each item of `GET /companies?removed=true` carry `purge: { status, purge_at, requested_by, requested_by_name }` (`requested_by` is the user's **id**, `requested_by_name` the name, `null` if the user was removed), while the request is `scheduled` (an active company) or `scheduled` or `exporting` (a removed one), and `null` when there is none or it is `awaiting_code` or `canceled`. `POST /company/purge` and `POST /companies/{id}/purge` take `{ channel }` and answer 202 with the request (`id`, `company_id`, `requested_by`, `channel`, `status`, `purge_at`, `canceled_by`, `created_at`); the cancels answer 200 with it; `POST /auth/company-purge-confirmations` takes `{ purge_request_id, code }` and answers 200 `{ data: { purge_request_id } }` or 422 `invalid_code`. The removed list is newest removal first, owners only. The cancel of a removed company in export is 422 `purge_not_cancelable` |
| Q83 | A value too large to show (decided by the user) | The text is "Valor muito grande", with the raw value in a tooltip (a popover on touch), produced by `Money` and `Quantity` themselves above `Number.MAX_SAFE_INTEGER`; for a `margin_total` that is `null` with `margin_per_sack` given, the tooltip says the total passes what the system can calculate. `MoneyInput` refuses a typed value the browser cannot keep with "Valor grande demais. Confira o número.", as the quantity does (Q65). The exact digits above 2^53 are Q79 (7.12) |
| Q84 | The purchase refusal text for `invalid` (decided by the user) | "A quantidade da compra é inválida." for `rejection_code` `invalid` (the stock refused a quantity that was not positive), beside the four existing texts and the fallback "O estoque recusou a compra." with "Código: {código}". The data export writes the same sentences, so the page and the file say one thing (`purchase.md`) |
| Q85 | What the finance and fiscal specs changed to fit the API, in one place | **Dates:** the finance lists and the notes list send `from` and `to` as dates, not times (6.2). **Lists:** the "Safra" filter of purchases, sales, and withdrawals lost "Sem safra" (Q76); the lançamentos list gained a "Saldo" column when one account is chosen; the contas list gained the totals line and the overdue sum in the strip; "Sem safra" and the totals of the other lists wait for the API (Q76, Q81). **Forms:** the bank code of an account is free text (the API takes any text up to 200 characters), not three digits; the unit and the names carry the API's limits (60 characters for the names on a note, 5.000 for the legal text, 200 elsewhere, 64 KB for the certificate); the purchase's `PATCH` takes one of `spot_price` or `contract` and cannot clear a choice, so "Tirar a escolha atual" was removed; a freight's terms are locked with a ticket (they decide who pays) and free without one; a freight with a baixa keeps its carrier, value, and due date read-only and the rest editable; the contract form locks the harvest while it has links (`contract_linked`) and no longer locks the price by a link. **Errors:** a 404 of a form that names several records is an `Alert` of the form, not a field (9); the codes `account_name_in_use`, `category_name_in_use`, `tax_profile_name_in_use`, `tax_rule_name_in_use`, `tax_rule_scope_in_use`, and `contract_link_exists` go to their fields or `Alert`s by name instead of the generic 409 |
| Q86 | Fiscal screens whose job changed with the API | `partner-tax-profiles.md` lists the partners with a profile **chosen** (the API's list holds only those) and has a picker to open any partner, replacing the earlier list of every partner with a search (Q77); `product-taxes.md` joins the stock's product list with the API's list of fiscal data, on the screen, and orders "Sem NCM" first itself (Q78); `invoices.md` picks the buyer or the issuer by the direction of the note, and writes the operation as its kind with no label; `issue-invoice-dialog.md` lists the refusals `sale_not_priced`, `nfe_data_pending`, `nfe_not_buildable`, and `series_exhausted` with their wording and what each offers, and says the truck's plate is not on the note yet (Q80); `invoice.md` shows the refusals of "Reenviar nota" in its status block and the cancel's `invoice_not_authorized`, `fiscal_profile_incomplete`, and `cancel_rejected`; the DANFE download is `GET /invoices/{id}/pdf` (rendered from the authorized XML when it was never stored; a 502 means it could not be rendered) |
| Q87 | The two pieces of the stock pages that waited for finance | Specified: the price line of "Venda" in the movement form reads `withdrawal_markup_per_sack` from `GET /finance/settings` and is left out, never guessed, if the read fails (`movement-form.md`); the warning about a baixa in the estorno dialog of a movement page finds the conta through the operation's own read (`GET /purchases/{origin_id}`, `GET /input-purchases/{origin_id}`, or `GET /sales?movement_id=`) and gives the amount only with `title:read` (`movement.md`) |
| Q88 | What the purge and export pages do with the API's answers | The cancel of a request that is already gone (404) is an info toast, "Esse pedido já tinha sido cancelado."; the cancel of a removed company in export (`purge_not_cancelable`) is an `Alert` in the dialog and the row becomes "Preparando o arquivo"; "Pedido por {nome}" is left out when `requested_by_name` is `null`; the export list shows an `expired` row without a size, and the download is a plain link whose file name the API builds (`Content-Disposition`), with `Cache-Control: no-store` |
| Q69 | The sacas beside a ticket's weights, the crop of the relaunch's harvest, and the unit of a linked product (decided by the user) | Answered as A: the stock's product catalog gives `weighing` the product's category, sub-item, and unit, and the ticket's `product` and each product code carry `product_category`, `product_subcategory`, and `product_unit` (`null` when the code has no linked product, or the product is gone). A product is grain when `product_category` is `grain`; the crop is `product_subcategory`. The ticket page, the relaunch dialog, and the correction form read them from the ticket or from the code just picked, so "Sacas" and the "Safra" field show for a member **without** `product:read`, and no `GET /products/{id}` is made for them (`ticket.md`, `ticket-correction.md`, 6.12). The list of tickets and the list of product codes carry the fields too and still do not show them (`tickets.md`; Q94) |
| Q70 | The search of the code lists (decided by the API) | Answered as A: `search` of `GET /participant-aliases`, `/product-aliases`, and `/discount-aliases` matches part of the name or part of the scale's code (`external_id`), without accents, capitals, or punctuation ("prd087" finds "PRD-087"), so a code the scale sent without a name is found by typing it. The placeholder of the three searches becomes "Buscar pelo nome ou código na balança" (the code still says "pelo nome": it must follow, see Q93) |
| Q89 | What the period button says, and the `label` and `description` of `PeriodFilter` | The closed button shows the period alone ("Últimos 30 dias"), with "Período:" as the hidden start of its name; only "Todo o período" shows the word. The wireframes and `Label` columns that wrote "Período: Últimos 30 dias" mean the accessible name and were corrected in the specs this pass touched. The due-date lists keep "Vencimento: Todo o período" and their helper, which come through two new props of the shared component, `label` and `description`; until they exist the build shows "Período: Todo o período" and the helper as a line under the filters (6.2, 5.2) |
| Q90 | The accessible name of a filter chip | One rule (6.2): a chip that is one button is named "{texto} (remover filtro)", as the fiscal chips already are; a chip with a separate `X` button names that button "Remover o filtro: {texto em minúsculas}", as the stock, audit, and weighing chips already do. The contas and freights chips, which had only their text, take the first form |
| Q91 | The purge pages: three wordings the first version got wrong | (a) The scheduled view of a **removed** company says "Até lá, nada muda: a companhia continua removida, com os dados guardados. Qualquer dono pode cancelar o pedido. Depois do prazo, o pedido não pode mais ser cancelado.", because "a companhia funciona como sempre, e o que for registrado também vai no arquivo" is untrue for a company nobody uses; the active company keeps the old sentence. (b) "O que vai no arquivo" for a **fazenda** leaves out "da balança" (a farm has no scale, and its .zip has no `balanca/` folder). (c) The breadcrumb of the pages about companies that are gone follows 3.5, not a fixed "Companhias" (3.7). `company-purge.md` has the texts |
| Q92 | Creating a tax rule while Pending 1 of `fiscal` is open | The shape of a rule's `taxes` is not defined, so no rule can be saved: the form opens and can be filled, but "Cadastrar regra" is disabled and a note says why ("Os campos dos tributos ainda estão sendo definidos com o contador. Até lá, não é possível cadastrar uma regra."); editing a rule (the update does not send `taxes`) and removing one work. The entry points of the grid and of the page stay (`tax-rules.md`, `tax-rule-form.md`; Q96) |
| Q93 | The small texts the developers had to invent for the weighing, finance, fiscal, purge, export, and shared screens | Confirmed as built and written into the specs. **Weighing:** the responsible's combobox ("Escolha o responsável", "Buscar responsável", "Nenhuma pessoa encontrada.", "1 pessoa" · "{n} pessoas", the role on a second line), the code pickers (6.12), the titles of the link dialog for a code with no name ("Trocar o vínculo do código 15") and its unlink ("Desfazer o vínculo do código 15?"), the warning for the company's own stock, "Novo produto", the accessible names of the link buttons ("Vincular: Produtor", "Trocar vínculo do código 15, Marco", "Ações do código 15"), the correction form's "Placa {n} da carreta" and "Remover desconto {n}", and "Mais recente · Disponível: 12.500 kg" in the relaunch. **Finance:** "Campos de entrada mostrados", "Campos de saída mostrados", and "Campos da conta bancária mostrados"; "Conta removida", "Categoria removida", and "Transferência para (de) uma conta removida"; "Nenhuma categoria cadastrada"; the icons of Despesa (`ArrowUpFromLine`) and Receita (`ArrowDownToLine`), the same as Saída and Entrada; "Salvando…" on the confirm of the fee; the singular settings sentences; the description of Contas a receber; "(na única conta do filtro)"; the generator's labels and errors, "Soma das parcelas: R$ X", and the phone headings "Parcela {n}" and "Item {n}" (6.14); "O valor que entra na conta precisa ser maior que zero."; "Sai da conta: R$ X" before an account is chosen; "…sai de uma conta removida."; "Nenhuma baixa nesta conta."; "Ao atualizar, o que você digitou se perde."; "Escolha o ticket"; "Escolha a forma de cobrança"; "Só esta origem: {tipo}"; "e mais 1 item". **Fiscal:** the note of the disabled rule form and the four names under "Tributos"; "Escolha o regime tributário"; the operation picker's texts (6.12); the label and column "Vínculo"; the name "Perfis de cliente" of the sibling navigation; "Voltar" in the read-only views (a rule of 6.3 now: one `outline` "Voltar" instead of the form buttons, in every module). **Purge and export:** the step-2 text of the e-mail path, the two lines of the scheduled block of `/companhia`, the title and description of the page of a removed company, the hidden "Ações" header of the download column, and the download's name "Baixar .zip de {companhia}, {tamanho}" (it replaces "Baixar o arquivo de {companhia}, 48,3 MB": the visible word starts the name, WCAG 2.5.3). **Shared (section 11):** "Ações da nota {n}", "Situação da nota {n}: {situação}.", the captions and empty lines for a purchase and a freight, "Ver a conta a receber", "Copiar chave de acesso", "Tente de novo.", and "1 KB". **Replaced** (the code must follow): the search placeholder of the three code lists, "Buscar pelo nome na balança" became "Buscar pelo nome ou código na balança"; "Campos da conta bancária escondidos" became "Campos da conta bancária ocultos" (the fiscal form already says "ocultos"); the four sentences of the settings that ended "com ela" became "com essa taxa"; "(na 1 conta do filtro)" became "(na única conta do filtro)"; the chips of the contas and freights lists got the name of Q90; the note of the disabled rule form moved to the top of the form |
| Q97 | The small texts the developers had to invent for the lousa, contracts, fixation, and link screens | Confirmed as built and written into the specs. **Lousa** (`board-prices.md`, `purchase-form.md`): "Atualizar a lousa de {produto}", the accessible name of the button of "Em vigor agora"; the hidden labels "Data" and "Hora" under the legend "Vale a partir de"; "desde as 08:00" for today and "desde 09/03/2026 às 08:00" for another day, and "desde 09/03/2026 08:00" in the phone rows; the line under the price stopping after "desde …" until a price above zero is typed; "Escolha a lousa", and "Não há lousa deste produto em vigor nesse momento." when the product's name is not known. **Contracts** (`contracts.md`, `contract.md`, `contract-form.md`): "Parceiro" and "Escolha o parceiro." while no kind is chosen, and "Dias depois de cada operação" in the same case; the days in the singular and at zero, in the sentence ("1 dia depois dela", "no mesmo dia") and in the list ("A prazo · 1 dia", "A prazo · no dia", "Por fixação · 1 dia"); "Entregas (compras)" and "Entregas (vendas)" as the headings of the deliveries; "Alterar a quantidade da ligação com {parceiro}" as the accessible name of that menu item; "Encerrando…" and "Removendo…"; "Ao atualizar, o que você digitou se perde." in the refresh alert of the edit form. **Fixation** (`fixation-dialog.md`): the four endings of the due date ("que vence 10 dias depois da fixação (20/03/2026)", "1 dia depois", "no dia da fixação", "em 30/04/2026"). **Link** (`contract-link-dialog.md`): "Margem prevista: R$ 5,00 por saca." with no total while the quantity is empty, and "deste produto" and "nesta safra" when the names are not known. None of these needs a change in the code |
| Q98 | The small texts the developers had to invent for the purchase, sale, and withdrawal screens | Confirmed as built and written into the specs (`purchase-form.md`, `purchase.md`, `sale.md`, `withdrawal.md`, and the three lists). The five announcements of the price and the payment ("Campos da lousa mostrados", "Campos do contrato mostrados", "Campos do preço ocultos", "Campos das parcelas mostrados", "Campos das parcelas ocultos") and the sale dialog's "Campos do preço digitado mostrados". The Resumo: the labels "Preço", "Valor", and "Vencimento" (only for "Definir depois"), and the details "(lousa R$ 59,00 + adicional R$ 2,00)", "(preço do contrato)", and "(lousa R$ 120,00 + adicional do contrato R$ 1,00)". The due lines: they sit under "Como pagar", and the singular and zero forms are "1 dia depois da compra" and no tail for 0 days or "por fixação"; a sale writes them with "A conta a receber" and "venda". "Salvando…" as the pending label of "Definir preço", "Definir comprador e preço", "Definir taxa", and "Não cobrar", and "Alterações salvas." when a dialog is confirmed with nothing changed. "Produto removido" and "Safra removida" in the lists and the pages. "Nenhum contrato aberto de {comprador} para a safra {safra}." (with "Parceiro removido" and "Safra removida" for unknown names). "Fixação de {produto} em {data}", the link to each fixation's conta, and the label "Contas a receber" when a sale's value is in the contas of its fixations. "O financeiro ainda não respondeu. Isso pode levar alguns minutos." and "Situação da venda: {situação}." on the sale's page. The strip line of a member who is not an owner, one text with both sentences. **Corrected in the spec** (the code was right): the due line of a sale was written as "cobrada" and is "A conta a receber vence em …"; 6.12 said the newest lousa is marked "mais recente" and the marks are "(em vigor agora)", "(a última do dia)", and "(vinda do dia anterior)". **Replaced** (the code must follow): inside the "Definir preço" dialog of a purchase, the note "Contratos são de uma safra. Escolha a safra da compra." became "Contratos são de uma safra, e esta compra não tem safra.", because that dialog cannot choose a safra (the form keeps the old text) |
| Q99 | Ids that no longer exist (QA fixes) | A list filtered by the id of a partner or product that the registry no longer has keeps the filter and names it, never "Todos": "Produtor: Parceiro não encontrado", "Comprador: Parceiro não encontrado", "Parceiro: Parceiro não encontrado", "Produto: Produto não encontrado"; "Limpar filtros" removes it (section 11). A form opened with such an id in the URL (producer, product, harvest, partner, or contract) clears that field and asks for it again, and never sends the dead id, as the preselected record that answers 404 of 6.12 and Q68. An unknown `safra` in a list is the exception: it is dropped from the URL with no message (Q106) |
| Q100 | The sign of the lousa's change (decided by the user) | The change shown under the price is `new price − price now`: a rise is "+R$ 1,50" and a fall "−R$ 2,00". The first spec wrote the opposite (`price now − new price`), which would have shown a rise as a fall; the code was right (`board-prices.md`) |
| Q101 | Account, category, and parcela pickers on phones (decided by the user) | They are `Select`s, as the finance pickers table says, not bottom sheets: a 44-px trigger and a list that opens under the field. Bottom sheets stay for the comboboxes (`ProductCombobox`, `PartnerCombobox`, `ContractSelect`). `transaction-form.md` and `settlement-dialog.md` said "bottom sheets" and were aligned; 6.12 says it now |
| Q102 | The primary button of the purchase page, and "Lançar lousa" in its dialog (decided by the user) | The status block's "Definir preço" is the primary button at every width, and the header's one shows only below 768 px, so a desktop page has one (as the sale's page already said; 6.15). Inside the "Definir preço" dialog, "Lançar lousa" is a link to `/comercial/lousa?produto={id}`, not a second dialog on top of the first (`purchase.md`) |
| Q103 | Rules of the contract screens (decided by the user) | (a) The list offers no "Editar" on a closed contract. (b) A closed contract's notes are read-only: its edit page is read-only, with the closed alert. (c) The edit page opens with `contract:read` and is read-only without `contract:update`. (d) In the deliveries of a sale contract, a sale priced by fixations at different prices shows "—" as its price, and its value still shows. (e) Between 768 and 1279 px the "Situação" badge of the list moves to the second line of the first column |
| Q104 | Rules of the purchase form (decided by the user) | (a) The only open contract of the producer for the product and the harvest is preselected. (b) The harvest suggestion never suggests "Sem safra". (c) `safra=sem` in the URL opens the form on "Sem safra"; "Registrar compra" from a refused purchase that had no harvest uses it. (d) An id in the URL that does not exist clears its field (producer, product, harvest), and a `contrato` that does not exist opens a common purchase |
| Q105 | The "Dias" field of the contract (decided by the user) | Letters are dropped as the person types, and the signs "-", ",", and "." stay so that "-1" and "1,5" are answered with "Use um número inteiro, de 0 em diante." |

Follow-up on Q11: the purge (#14) and the list of removed companies (#22) now have screens, so "apagar" is used for them and only for them (glossary, section 11); "remover" stays for everything the system keeps.

### 14.2 Open

Each was designed with the recommended option so that work can go on; when the answer differs, the specs that cite it change. Move an item to 14.1 when it is decided and written into the module's `CLAUDE.md` or here.

| # | Decision | Options | Recommendation (designed so) |
|---|---|---|---|
| Q10 | Terms of use and privacy policy at sign-up (LGPD): no text or link exists | A) a line under the button with links, plus a record of the acceptance (a backend change) · B) links only · C) nothing now | A or B before production; the product owner decides. Not in the screen today |
| Q12 | A support contact to show where the screens can not help (a document already registered by someone else, a lost access to both contacts): both are "Pending" and decided as "contact support" | the owner supplies a contact (e-mail or WhatsApp) and the screens add a line with it | none shown until a contact exists |
| Q14 | Restricted members: is a member with no permission valid? May an editor remove a permission they do not hold from someone else's list? | the owner of the rule decides | the screens let both through and show the API's answer; permissions the editor does not hold stay checked and disabled |
| Q23 | A transfer to another company of the same owner needs the destination's products, harvests, and partners; the client sends `X-Company-Id` of the active company only. The API has no route for the destination's choices, and `POST /movements` answers 404 `not_found` (no `field`) when a product, harvest, or partner does not exist in the destination | A) the form sends the destination's id in `X-Company-Id` on those reads (the person is a member of both; the API accepts any company the user belongs to, so it needs no backend change) · B) the API offers the destination's choices in one route | A, in the movement form only (`movement-form.md`). It touches the rule in `frontend/CLAUDE.md` that the header is the active company's, so it is the frontend's decision; B only if the team wants to keep that rule whole |
| Q26 | A total of the weight of the tickets the filters select ("how much avulsa weighing do we do", "how much came in this week") | A) `GET /tickets` returns `meta.totals` (`net_weight_kg`, `final_weight_kg`) for the filtered set · B) no total | A. The paginated list can not answer it. Not designed until the API offers it (as the total per product in the balances) |
| Q27 | The unit of a discount's `measured_value` (the docs say "e.g., 18.0 for 18% moisture", not that every kind is a percentage) | A) always a percentage, shown "18,0%" · B) the discount code carries its unit · C) show the plain number | C for now (as designed, with the column "Medido" and no unit). If the owner confirms they are all percentages, A is a one-line change |
| Q28 | Choosing a scale's responsible when the editor has `scale:create` or `scale:update` but not `member:read` (the picker needs the members list, and only members who see tickets are valid) | A) the field needs `member:read`; without it the editor sees the current responsible, and a new scale defaults to the editor when eligible · B) the API offers the eligible members in one route that needs only the scale permissions | A (as designed). B if clerks without `member:read` are expected to register scales. Owners always have both |
| Q29 | The harvest in "Relançar no estoque": the weighing doc says the frontend suggests the most recent harvest and the user can pick an earlier one | A) the field starts on "Deixar o estoque escolher" (the harvest chosen is the one a first posting would get) and lists the harvests newest first, the newest tagged "Mais recente", with each harvest's balance for an exit · B) the newest harvest is preselected | A. Preselecting the newest would put a retroactive entry in the wrong harvest by default, with a field the person may not look at. B is a change of the default in `ticket.md` if the doc is meant literally |
| Q30 | "Salvar e relançar" in the correction form for a ticket already Recusado or Lançamento desfeito: the correction and the relaunch are two calls, not atomic | A) offer it; if the relaunch fails, the correction stays saved and the ticket page shows the situation · B) only "Salvar correção", and the person relaunches from the ticket | A. It saves a step on the most common chain (revert, correct, relaunch) once the reversal has finished. The feature leaves a one-click chain for posted tickets out of scope; this one starts after the reversal |
| Q31 | A producer code may be linked to any partner (the rules check only that the partner exists); should the picker favor or limit by the partner's types? | A) every partner is offered · B) partners of the type of the code first · C) only partners of that type | A. The rules do not limit it, and a producer who is also a carrier is common. If the owner wants B, the picker only reorders |
| Q38 | A conta kept by a `Reverted` operation: the stock undid a purchase, a sale, or a withdrawal, but its conta already had a baixa, so finance kept both. A generated conta can not be removed (`title_generated`), so nothing says how it leaves the lists | A) when the last baixa is estornada, finance removes the conta and finishes the operation by itself · B) a conta whose operation is `Reverted` and which has no baixa may be removed by hand · C) it stays as it is, marked Desfeita | B, or A if the team prefers it automatic. Designed with C and a clear alert, so nothing is lost: the page asks the person to estornar the baixas, and says nothing more |
| Q40 | A contract with a fixed date (`payment_due_on`) that is already past: what is the due date of a purchase, sale, or fixation made after it? The rule says "never before the purchase, sale, or fixation it pays" | A) the conta falls due on its own date · B) the API refuses the operation | A: refusing a delivery because the contract's date passed is hostile at the counter. The forms preview the due date as A and say so in the line; confirm with the owner |
| Q41 | A freight has no date of its own (only `created_at` and the payable's `due_on`), yet its list takes "a period" | A) the list filters by the registration date, and the column is "Registrado em" · B) the freight gets a date, the trip's (default: the ticket's second weighing) | B. The owner thinks of a freight by the day of the trip. Designed with A, which is also what the API as built does (`from` and `to` are dates on the registration, in Brasília time, and the freight has no date of its own) |
| Q43 | A contract has no number or reference, and people talk about contracts by the buyer's number | A) none: a contract is told apart by partner, product, safra, and quantity (the notes can hold a number) · B) an optional `reference` ("Nº do contrato") | B: a small text column that saves a lot of confusion. Designed with A |
| Q44 | A contract closed by mistake: the docs have `close` and no way back | A) no way back (as the docs) · B) a `reopen` usecase | B. Designed with A: the confirmation says it can not be undone |
| Q45 | A purchase, sale, or fixation above what the contract still has (the quantity registered is more than "falta entregar") | A) the API refuses (a new code) · B) it is allowed and the contract shows more delivered than its quantity | A for fixations (the docs already refuse them: `fixation_exceeds_contract`); for purchases and sales the docs are silent. Designed as a warning in the form (non-blocking) until decided |
| Q48 | May the environment go back from `Produção` to `Homologação`? The docs say how to go to production (owner, complete profile, valid certificate), not how to come back | A) it is allowed, and the profile shows a button "Voltar para homologação" · B) it is not offered: once in production the section shows the state and no button | B, designed so. A mistaken return would make a company issue test notes, without fiscal value, believing they are real, with a truck at the gate. If the owner needs A, it is one more button and a `strong` confirmation |
| Q50 | What the fiscal API still lacks after being built (the period parameters are `from` and `to`, dates on `issued_on`; the partner-profile list has `profile_id`; a new note is refused only while another is Processando or Autorizada, as assumed): a `search` on the notes (number, access key, name); a flag or a total that says whether any note was issued (the profile's "próximo número" is locked after the first), which the page reads from `GET /invoices?direction=issued&per_page=1`; and the download of a cancellation's XML (the module names only `/xml` and `/pdf`, and `/xml` returns the authorized one) | A) the API adds: `search` on `GET /invoices`; a download for the cancellation XML (`GET /invoices/{id}/cancellation-xml`) · B) the screens go without | A. A clerk with a number in hand cannot find the note by it (the gap the tickets list had, which the weighing API closed with a `search`, Q25), and the cancellation XML is one the law asks the company to keep. Designed with B: the notes list has the period and the document, and `invoice.md` has no button for the cancellation's XML. The partner and product lists have their own questions (Q77, Q78) |
| Q51 | The exact fields of `TaxRule.taxes` (Pending 1 of the fiscal module): the CST or CSOSN and the rates of ICMS (with the deferral), PIS, COFINS, IBS, and CBS, and the IBS/CBS classification, defined with the accountant during the homologation tests | the accountant and the product owner decide; the shape must also stay readable by later versions (`backend/CLAUDE.md`, Stored JSON) | **Blocked.** The rule form (`tax-rule-form.md`) places the section "Tributos" and leaves its fields to be specified once the shape exists; meanwhile "Cadastrar regra" is disabled (Q92), because a rule with empty taxes must never be saved. Production waits for it too |
| Q52 | The unit of a product on a note (`ProductTax.unit`, default `KG`) while the note's quantity is in kilograms and the unit price is the saca's price ÷ 60 | A) the unit is editable, with the helper "A nota leva a quantidade em quilos. Mude só se o seu contador pedir." · B) the unit is fixed at `KG` for grain until the engine converts quantities | A, designed so, because the docs make it a field. B is safer: a unit other than KG with a quantity in kilos would be a wrong note. Ask the accountant |
| Q53 | A clerk with `invoice:create` cannot read the fiscal profile (owner only), so they do not know the environment or whether the certificate is valid before issuing a note; they learn from the module's refusal | A) a small read for `invoice:read` or `invoice:create`: `GET /fiscal-profile/status` → `{ ready, environment, certificate_expires_at }` (no secrets), so the sale's block shows "Homologação" and disables the button with a reason · B) only owners know | A, small and harmless. Designed with B: the dialog shows the environment to owners only, and the refusal `fiscal_profile_incomplete` carries the instruction for everyone else |
| Q56 | How the shell knows to offer "Companhias removidas" and "Dados exportados" without asking on every page: two small reads after the first paint (`GET /companies?removed=true&per_page=1`, `GET /company-exports`), cached for 5 minutes | A) the two reads, as designed (3.7) · B) `GET /me` carries `has_removed_companies` and `has_exports` · C) the items are always shown | A, designed so, because it needs nothing from the backend. B is cheaper for every page load and is the better long-term answer. C puts two items nobody needs in front of most people |
| Q57 | The data export can fail and is retried by the job; the list shows only `building`, `ready`, and `expired` and never `attempts`, so the page cannot tell a slow build from a failing one | A) the list item carries `attempts` (or `failing: true`), and the row says "Está demorando mais que o normal. Vamos tentar de novo sozinhos." after the first failure · B) nothing | A. The owner asked for the company to be erased and is waiting for the only copy of its data. Designed with B: the row says "Montando o arquivo" |
| Q58 | The page "Dados da companhia" has two danger sections, "Remover a companhia" (takes it out of use and keeps the data) and "Apagar a companhia" (the export and the end). The backend has both and the owner can go straight to "Apagar" without removing first | A) both sections, each saying what the other does not · B) one section "Encerrar a companhia" with the two choices · C) only "Apagar", and "Remover" becomes a step the system takes | A, designed so, as the backend has both. B or C are clearer for a person who does not know the difference; the product owner decides |
| Q59 | The default of the channel that receives the purge's code (WhatsApp or e-mail) | A) WhatsApp, as at sign-up (Q13) · B) the channel the person used to sign in · C) no default: the person must choose | A, designed so, for consistency. The code goes to the owner's own contact, so the risk is low |
| Q60 | The export's .zip is a plain link to the API (large, only the session cookie), so on a 404 (it expired between the list and the click) the browser shows the API's error instead of the page | A) a plain link, and the page refreshes its list on focus (designed) · B) the page checks with a `HEAD` request first and shows a message · C) the API redirects a 404 to a page of the app | A. It is rare (30 days apart), and B or C cost more than they save. The cookie must be sent on a top-level navigation to the API's subdomain (`SameSite=Lax` is enough) |
| Q61 | Phone validation: the backend's `Phone` only normalizes (10 or 11 digits, no leading 0, second digit not 0); it does not check that the DDD exists or that an 11-digit number has a 9 as its third digit. The frontend had started to check both | A) the frontend matches the backend and is never stricter (7, 7.7), and the two checks are asked of the backend (`shared_kernel` `Phone`), to be added to the frontend in the same release · B) the frontend stays stricter in these two cases only · C) neither check, anywhere | A, designed so, because the backend is the authority and a stricter field refuses values the API accepts (numbers stored by integrations, a new area code). A real mobile number has the 9, so the check is worth asking for: the product owner decides and `backend-dev` adds it |
| Q67 | The request-record list takes one `status` code (100 to 599), so "todos os erros" or "todas as recusas" cannot be asked | A) the API also takes a class (`4xx`, `5xx`) · B) one code at a time, as designed | A, small, and it is the filter a manager wants when investigating (`screens/audit/request-records.md`). Designed with B |
| Q71 | A scale that stopped sending: the list shows the date of its last ticket (Q32), but nothing says when quiet becomes stuck, and the module does not alert on it | A) only the date (designed) · B) a warning on the row after a limit of hours that the owner sets (a setting and a rule the docs do not have) · C) the module alerts the scale's responsible, as it does for stuck tickets | A for now. A normal quiet interval depends on the season and the weekday, so the product owner decides between B and C |
| Q72 | The tickets search accepts a plate, and a list keeps its search in the URL (`busca`, 6.1); `screens/weighing/ticket.md` says plates never go in a URL | A) `busca` in the URL as in every list (the partners' search holds documents the same way), and the rule on the ticket page is about that page's own address · B) the tickets search is not kept in the URL | A. A list that survives a reload and the back button is the standard (6.1), and the address stays in the person's own browser. B costs the reload; the product owner or `security-qa` decides |
| Q74 | In the movement form, a date cleared while the time is still filled sends no `occurred_at` (the API uses the moment of registration), so the typed time is dropped without a message | A) leave it, as built · B) when the time is filled and the date is empty, ask for the date: "Informe a data." under "Data" | B. It is a one-line rule, it keeps the form from recording a different moment than the one typed, and an untouched pair still sends nothing. Documented as built (`movement-form.md`) until decided |
| Q75 | The copy buttons of the audit's complete data do nothing visible when the browser refuses the clipboard (an insecure page, a denied permission), so the person believes the id was copied | A) as built: the button stays "Copiar" · B) an error toast, "Não foi possível copiar. Selecione o texto e copie.", and the value stays selectable | B. A wrong or stale id pasted into a support ticket is worse than one extra toast; the value is already in `font-mono` text that can be selected. Documented as built (`change-record.md`) until decided |
| Q76 | The purchase, sale, and withdrawal lists filter by `harvest_id` only, so a purchase, sale, or withdrawal **without a harvest** ("Sem safra", a normal case) cannot be isolated. The stock lists have `without_harvest=true` for it (Q17) | A) the three finance lists also take `without_harvest=true`, with the same 422 when sent together with a `harvest_id` · B) no filter | A, small, and the same pattern as Q17. Designed with B: the "Safra" filter of `purchases.md`, `sales.md`, and `withdrawals.md` has no "Sem safra" option |
| Q77 | `GET /partner-tax-profiles` lists only the partners that have a profile **set**, ordered by partner id, and filters by profile only. The effective profile of any other partner (the one the system derives) is read one partner at a time. A clerk who asks "which rule will this partner's note use?" cannot browse the partners by name | A) the list can also return every partner with his effective profile (`source` `set` or `derived`), with `search` by name or document and a `source` filter · B) keep the list of the exceptions and the picker | A. It is the question the clerk asks when a note comes out with an unexpected rule, and every row is cheap (the module already derives the profile from the partner's data). Designed with B: `partner-tax-profiles.md` lists the Definidos and has a picker for any partner |
| Q78 | `GET /product-taxes` lists only the products that **have** fiscal data, ordered by product id, with no `search` and no filter, and updates with `PATCH`. The page's job is to show first the products that miss the NCM | A) the list also returns the company's products without data (`ncm` null), ordered with those first, and takes `search` and a `configured` filter · B) the screen joins `GET /products` with `GET /product-taxes`, reading both whole | A, so the screen does not read the whole catalogue to find what is missing (a company with a few hundred products makes several calls per visit). Designed with B (`product-taxes.md`), which works for catalogues up to 1.000 products |
| Q79 | A "Valor muito grande" (7.12) should show the raw value in a tooltip, but a plain `JSON.parse` rounds an integer above 2^53 before any component sees it, so the digits shown would not be exact | A) the API client reads the response's integers as text when they pass 2^53 (a custom parser or reviver in `lib/api/client.ts`), so `Money` and `Quantity` can show the exact digits · B) show the number the browser holds, marked "(valor aproximado)" | A, because the user asked for the raw value and a wrong digit in a money figure is worse than none. It touches the typed client, whose generated types say `number` for these fields, so how to do it is `frontend-dev`'s decision. Designed with B until decided |
| Q80 | The module reads the ticket's plates but leaves them out of the note's XML until the source of the vehicle's UF is defined (its Pending 4). A clerk who invoices a sale of a ticket may expect the plate on the note | A) a plain line in the issue dialog, "A placa do caminhão ainda não vai na nota." · B) the same line plus advice to type the plate in "Informações adicionais" · C) nothing | A, designed so. B would advise on the content of a tax document, which is the accountant's call; the product owner decides |
| Q81 | The lists of lançamentos, purchases, sales, withdrawals, and purchases of supplies give no total for the filter (`meta` has `page`, `per_page`, and `total` only). The contas lists do (`meta.totals`). The owner's questions "quanto entrou e saiu neste mês" and "quanto comprei no período" have no number on the screen | A) `meta.totals` on the lists that need it: `in` and `out` for lançamentos, `value` for purchases, sales, and withdrawals · B) none | A for lançamentos (the extrato's monthly totals), B for the others for now. Not designed until the API offers it: the headers show the count only |
| Q82 | `POST /invoices/{id}/retry` accepts a new `additional_info`, which replaces the text kept with the note, but no response returns the text kept, so a field on the retry would start empty and could erase what the clerk typed when the note was issued | A) the retry has no field: it sends the kept text again · B) the note's response returns `issue.additional_info` and the retry offers a prefilled field | A, designed so. B is worth it only if SEFAZ's refusals often point at the additional information |
| Q94 | The API now gives the linked product's category, sub-item, and unit with each product code (Q69), and the list of product codes still shows only the product's name | A) a second line under the linked product, "Categoria · Tipo · unidade" ("Grãos · Milho · kg"), as the product picker shows it · B) the name alone | A, small: it tells two products of the same name apart and says at a glance whether the code is grain. Designed with B (as built, `product-aliases.md`) |
| Q95 | A ticket that went out of the stock became a sale or a withdrawal (finance), and the ticket's page does not lead to it; the lists of sales and withdrawals now open "only this ticket" (`ticket`, Q36) | A) in "Mais ações" of an outbound ticket, "Ver a venda do ticket" (owner or `sale:read`) and "Ver a retirada do ticket" (owner or `withdrawal:read`), going to `/comercial/vendas?ticket={id}` and `/comercial/retiradas?ticket={id}` · B) none | A, small: the clerk who asks "was this ticket charged?" has no way from the ticket to the answer. Designed with B (`ticket.md`) |
| Q96 | While the taxes of a rule are not defined (Q92), the grid's "Cadastrar regra" and the page's "Nova regra" lead to a form that cannot be saved | A) the entries stay, and the form says it at the top, before the fields (designed) · B) the list also says it in an `Alert` above the grid, and the entries are disabled with the reason · C) the entries are hidden until the taxes are defined | A: the state is temporary, the form can already be filled with the accountant to see what is asked, and nothing is lost by opening it. B if the owner starts using the grid before the taxes exist |
| Q106 | A finance list opened with a `safra` that no longer exists (contracts, purchases, sales, withdrawals): an unknown partner or product is named ("Produto: Produto não encontrado", Q99), but an unknown harvest is dropped from the URL and the list shows every harvest, with no message | A) as built: dropped without a word · B) the filter stays and reads "Safra: Safra não encontrada", like the other two | B: the person who followed an old link learns that the harvest is gone, instead of reading a list of every harvest as if the filter had worked, and all the filters follow one rule. Designed with A (as built), which loses nothing: the list is never empty by mistake |
| Q107 | A purchase without a harvest that waits for a price (Sem preço) can be priced by the lousa but not by a contract, because contracts are of a harvest (AC-2) and the "Definir preço" dialog cannot give the purchase one. The only other way is to estornar the purchase and register it again with a harvest | A) as designed: "Por um contrato" is disabled in the dialog with the note "Contratos são de uma safra, e esta compra não tem safra." · B) the API lets a purchase without a harvest receive one while it is Sem preço (a backend change), and the dialog offers "Safra" | A for now; B only if purchases without a harvest are common at the counter, which the product owner knows. Designed with A |

The audit of the person's own profile (name, e-mail, phone, sessions) has no company, so it is not shown in any screen yet (audit "Pending", platform admin #23).

Left out on purpose, because they belong to other backlog items or to "Pending" in the module docs: the platform admin (#23), account recovery, the document dispute, and, in fiscal, the exact taxes of a rule (Pending 1, Q51), the note of a sale a fixar (#15), the correction letter (#16), voiding unused numbers (#17), contingency (#18), the return of stored grain (#19), and the transfer to another owner's company (#20). `invoice purge` (owner only, received notes) has no screen: there is no list of removed notes to purge from.
