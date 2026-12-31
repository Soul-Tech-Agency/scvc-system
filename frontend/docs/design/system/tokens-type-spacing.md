# Tokens: typography, spacing, radius, brand (sections 2.2 to 2.5)

### 2.2 Typography

IBM Plex Sans for everything; IBM Plex Mono only for secrets that are copied (the integration key), for identifiers that are copied into another system (a scale's identifier, `screens/weighing/scale-form.md`; the access key of a nota fiscal, `screens/fiscal/invoice.md`), and for the raw JSON block of the audit detail (`screens/audit/change-record.md`). Loaded with `next/font/google` (`IBM_Plex_Sans` weights 400, 500, 600, 700; `IBM_Plex_Mono` weight 400), `subsets: ['latin']`, `display: 'swap'`, exposed as `--font-plex-sans` and `--font-plex-mono`. `<html lang="pt-BR">`.

| Use | Class | Size / line | Weight |
|---|---|---|---|
| Page title (h1) | `text-[1.625rem]/8`, `text-[1.75rem]/8` below 640 px | 26/32, 28/32 | 600 |
| Display figure: the one number a page exists to answer (the receiving capacity, the closing's "Resultado total") | `text-3xl` | 30/36 | 600 |
| Section title (h2), dialog title | `text-lg` | 18/28 | 600 |
| Subsection (h3), card title | `text-base` | 16/24 | 600 |
| Body, inputs on phones | `text-base` | 16/24 | 400 |
| Table cell, button, menu, label, helper | `text-sm` | 14/20 | 400 (labels and buttons 500) |
| Caption, badge, count | `text-xs` | 12/16 | 500 |

- Inputs are `text-base` below 768 px and on every touch screen (`pointer: coarse`), at any width: anything smaller makes iOS zoom the page on focus. With a mouse they are `text-sm` from 768 px (`md:pointer-fine:text-sm`).
- Headings have `tracking-tight`. Body text is never below 14 px; 12 px is only for badges and captions that repeat information shown elsewhere.
- Numbers in tables, totals, money, quantities, dates, documents, and codes use `tabular-nums`. Table number columns are `text-right`.
- `--font-heading` (token in `@theme inline`, 2.1) is the same family as the body (`var(--font-plex-sans)`), so there is one typeface. shadcn's generated components use the `font-heading` class and keep working; a different heading face would be a change to this token only.
- Prose (descriptions, help, empty states) has `max-w-prose` (about 65 characters). Never center body text; headings and the auth page's brand are the only centered things. **One exception:** shadcn's `Empty` keeps its centered layout (icon, title, and sentence centered in the table's container), as generated.
- The display figure is `tabular-nums`, one per page, right below a visible label; a negative value has the minus sign and `text-destructive` (7.1).
- Sentence case everywhere: no ALL CAPS labels, no Title Case Buttons. **One exception, decided by the owners (Q149):** the two alarm texts of the receiving-capacity panel, "SEM CAIXA — NÃO RECEBA" and "RISCO — você paga antes de receber" (voice and tone, 11; 6.25).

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
| Touch targets below 768 px | 44 px minimum (inputs and filters `h-11`, menu items `min-h-11`); a button's default size is 48 px (`h-12`), and a `size="sm"` button is 44 px there (`max-md:h-11`, `max-sm:h-11`) |
| Touch targets from 768 px | buttons and inputs `h-10`; icon buttons `size-9` at least; never below 24 px |

Content widths: lists fill the width; settings and simple forms `max-w-2xl`; forms with a permissions matrix or an address `max-w-3xl`; the auth card `max-w-sm`; dialogs `sm:max-w-md`, and `sm:max-w-lg` for dialogs with forms.

### 2.4 Radius, elevation, motion, icons

- **Radius:** `--radius: 1rem`. Menu items `rounded-sm` (8 px); buttons and inputs `rounded-md` (12 px); alerts, menus, and popovers `rounded-lg` (16 px); cards and list containers `--radius-card` (20 px below 768 px, 16 px from 768 px; `rounded-xl` and `surface` use it); dialogs `rounded-2xl` (24 px); bottom sheets, and dialogs below 640 px, `rounded-t-3xl` (28 px); badges, filters, chips, icon buttons, and avatars `rounded-full`.
- **Elevation:** two levels, both variables of `globals.css`. `--elevation-card` (`shadow-sm`) on cards, list containers, filters, and `outline` buttons: a soft shadow in the light theme, a thin line of `--border` in the dark one. `--elevation-float` (`shadow-md`, `shadow-lg`) on menus, popovers, dialogs, sheets, and toasts.
- **`surface`:** the class of every card and list container: `card` background, `--radius-card`, `--elevation-card`, and a transparent border, which appears in the high contrast mode of Windows, where shadows do not, and is drawn on paper. Never a `surface` inside another. In that mode the current page of the bottom bar and of the side menu keeps its mark in `Highlight`, and an outline means focus only.
- **What comes next in the look:** the company's settings (the frame of "Apagar os dados"), the dialogs of a title's payment, and the dialogs of a document model still draw their own container or set their own button height, and change with their module. Everywhere else a card is a `surface` and a button of the default size takes its height from `Button`; no screen sets it. These keep 44 px below 768 px (`max-md:h-11`): a `size="sm"` button, a link drawn as text, and the parts of a switch between views. Frames stay on choice rows, upload rows, code blocks, dashed drop areas, warning notices, and blocks inside a `surface` or a dialog. A table on the page without a container stays without one.
- **`on-surface`:** what a dialog, a sheet, and a popover carry. Inside it, and inside a `surface`, an `outline` button takes the `secondary` background and no shadow, because a white button on a white card cannot be seen.
- **Motion:** 150 ms for menus and centered dialogs; 280 ms with `ease-app` for what slides up from the bottom of a phone. No entrance animations on page load, no hover lift. **A list of options closes at once:** every `Select` and every searchable picker (popover and phone sheet) opens with the motion above and has none on closing, because until a list is gone the page does not answer, and the next tap, Tab, or number would be lost (`closesAtOnce` in `PopoverContent` and `SheetContent`). Skeletons pulse slowly (`animate-pulse`). Everything respects `prefers-reduced-motion`: pulse and slide are turned off, the content just appears.
- **Icons:** `lucide-react`, 16 px (`size-4`) inside buttons, inputs, badges, and table cells; 20 px (`size-5`) in the sidebar and alerts; 24 px in the `Empty` media. Stroke 2 (default). An icon never replaces a word on a button, except the row "more actions" button (`MoreHorizontal`) and the close buttons, which have `aria-label`.

### 2.5 Brand

Product name `SCVC Sistemas` (decided by the user, 2026-10-27), kept in one constant (`lib/brand.ts`, `APP_NAME`). The mark is a 32 px rounded square in `primary` with the app's initial in `primary-foreground` and a 3 px `grain` bar on its left edge. The final logo replaces it without changing sizes (see Q8 in section 14).

---
