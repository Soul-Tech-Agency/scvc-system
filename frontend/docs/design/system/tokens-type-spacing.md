# Tokens: typography, spacing, radius, brand (sections 2.2 to 2.5)

### 2.2 Typography

IBM Plex Sans for everything; IBM Plex Mono only for secrets that are copied (the integration key), for identifiers that are copied into another system (a scale's identifier, `screens/weighing/scale-form.md`; the access key of a nota fiscal, `screens/fiscal/invoice.md`), and for the raw JSON block of the audit detail (`screens/audit/change-record.md`). Loaded with `next/font/google` (`IBM_Plex_Sans` weights 400, 500, 600, 700; `IBM_Plex_Mono` weight 400), `subsets: ['latin']`, `display: 'swap'`, exposed as `--font-plex-sans` and `--font-plex-mono`. `<html lang="pt-BR">`.

| Use | Class | Size / line | Weight |
|---|---|---|---|
| Page title (h1) | `text-2xl`, `text-xl` below 640 px | 24/32, 20/28 | 600 |
| Display figure: the one number a page exists to answer (the receiving capacity, the closing's "Resultado total") | `text-3xl` | 30/36 | 600 |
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
| Touch targets below 768 px | 44 px minimum (buttons `h-11`, inputs `h-11`, menu items `min-h-11`) |
| Touch targets from 768 px | buttons and inputs `h-10`; icon buttons `size-9` at least; never below 24 px |

Content widths: lists fill the width; settings and simple forms `max-w-2xl`; forms with a permissions matrix or an address `max-w-3xl`; the auth card `max-w-sm`; dialogs `sm:max-w-md`, and `sm:max-w-lg` for dialogs with forms.

### 2.4 Radius, elevation, motion, icons

- **Radius:** `--radius: 0.5rem`. Buttons, inputs, badges, and menu items `rounded-md` (about 6 px); cards, dialogs, sheets, and popovers `rounded-lg` (8 px); avatars `rounded-full`. One radius per component class; nothing is rounder than `rounded-xl`.
- **Elevation:** none on the page. `shadow-md` on popovers, dropdowns, and toasts; `shadow-lg` on dialogs and sheets. Separation of regions uses `border`.
- **Motion:** 150 ms ease-out for opening and closing layers (shadcn defaults via `tw-animate-css`). No entrance animations on page load, no hover lift. Skeletons pulse slowly (`animate-pulse`). Everything respects `prefers-reduced-motion`: pulse and slide are turned off, the content just appears.
- **Icons:** `lucide-react`, 16 px (`size-4`) inside buttons, inputs, badges, and table cells; 20 px (`size-5`) in the sidebar and alerts; 24 px in the `Empty` media. Stroke 2 (default). An icon never replaces a word on a button, except the row "more actions" button (`MoreHorizontal`) and the close buttons, which have `aria-label`.

### 2.5 Brand

Product name `SCVC Sistemas` (decided by the user, 2026-10-27), kept in one constant (`lib/brand.ts`, `APP_NAME`). The mark is a 32 px rounded square in `primary` with the app's initial in `primary-foreground` and a 3 px `grain` bar on its left edge. The final logo replaces it without changing sizes (see Q8 in section 14).

---
