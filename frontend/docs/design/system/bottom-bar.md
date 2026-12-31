# The phone's bottom bar (section 3.9)

Item 8 of the improvement round of 2026-12-24, part of the approved app look. **App layout only** (not Public, Bare or Admin), **below 768 px**, where the sidebar is already a `Sheet`. It adds a way to move; it removes none: the header's menu button stays.

```
| page content                                     |
+--------------------------------------------------+
|  [ico]     [ico]     [ico]     [ico]     [ico]   |  56 px + safe area
| Dashboard Tickets   A pagar   Saldos     Mais    |
+--------------------------------------------------+
```

Up to **4 destinations + "Mais"**. Each is a 20 px icon over a `text-xs` label, equal widths, at least 44 px high. `fixed inset-x-0 bottom-0 z-20 border-t bg-background`; no new token. The icons are the menu's.

## What goes in the bar

A destination appears only if the menu would show it to this person (`isNavItemVisible`, same registry, same kinds and permissions). Take the first 4 visible of the list for the company's kind. A missing one gives its place to the next.

| Order | Grain merchant | Farm |
|---|---|---|
| 1 | Dashboard | Dashboard |
| 2 | Tickets (without `ticket:read`, "Novo ticket" if the menu has "Novo ticket manual") | Aplicações |
| 3 | A pagar | Colheitas |
| 4 | Saldos | A pagar |
| next | Contratos | Saldos |
| next | A receber | Contratos |
| next | Compras | Compras |
| next | Lousa | A receber |
| next | Vendas | Talhões |
| last | Minhas tarefas | Minhas tarefas |

- **Linked employee who cannot see Dashboard:** "Meu ponto" goes first, before the list.
- **Still under 4:** fill from the menu in its order, skipping the groups "Companhia" and "Auditoria", "Para revisar" (its count is on "Mais"), "Câmeras" (it depends on the permission catalog, which the bar does not wait for), and every label with a word wider than a place at 320 px (64 px, semibold): Comparação da safra, Movimentos, Lançamentos, Fechamento, Pagamentos a funcionários, Configurações, Observações, Formulários emitidos, Funcionários. The next one that fits takes the place; no label is shortened for this.
- **A member without any permission:** "Início", "Meu ponto" (linked employee only), "Minhas tarefas". No "Mais": there is nothing else. This covers "only Minhas tarefas" (2 items) and "only the time clock" (3).
- **"Mais"** is drawn when the menu has any item that is not in the bar.

Short labels, only in the bar: "A pagar", "A receber", "Novo ticket". All others are the menu's words. The accessible name is the menu's full label ("Contas a pagar").

## Active item and "Mais"

- The current item is `activeNavHref(pathname, all visible menu items)`, so a sub-page keeps its parent active. A bar destination is active when it is that item: `aria-current="page"`, semibold label, `bg-accent` pill behind the icon and a 4 px `sidebar-primary` mark on the top edge (never color alone).
- When the current item is not in the bar, "Mais" takes the same look, with hidden text ", contém a página atual".
- "Mais" opens the **present side menu sheet** (`setOpenMobile(true)`), unchanged. It is a `button` with `aria-haspopup="dialog"` and `aria-expanded`. Closing the sheet returns focus to "Mais"; choosing a link closes it as today, and so does a page that changes under it (the browser's Back).
- **Counters:** "Para revisar" is never in the bar. When it is above 0, "Mais" shows the same dot as the icon rail, with hidden text ", {n} para revisar". "Minhas tarefas" shows its number over the icon, with hidden text ", {n} precisam de você"; when it has no place in the bar, "Mais" shows the dot, with ", {n} precisam de você em Minhas tarefas" (**proposal**).

## Never two bars

Every sticky or fixed **action bar of a page** carries `data-bottom-actions`. While one is on screen, the bottom bar is not. CSS only, no state:

```css
body:has([data-bottom-actions]) [data-slot="bottom-bar"] { display: none; }
[data-slot="bottom-bar"] { transition: visibility 0s 300ms; }
body:has(:is(textarea, [contenteditable="true"], input:not([type="checkbox"], [type="radio"], [type="file"])):focus) [data-slot="bottom-bar"] { visibility: hidden; transition-delay: 0s; }
```

A sticky action bar stays at the edge of the screen at the end of the page too: the page gives up its own bottom padding (`--page-end`).

| Screen | Bar |
|---|---|
| Lists, details, Dashboard, Meu ponto, task lists, settings without unsaved changes | shown |
| Forms and step forms (`FormActions`, `StepActions`), harvest closing, ticket correction, payroll run form, document issue, reconciliation selection bar, a task with its action bar, attach pages | hidden |
| Início of an employee while "Registrar ponto" is fixed at the bottom | hidden; the page's links and the menu button move the person |
| Document editor | hidden (its own bar) |
| Dashboard in "Editar", and while the cards are being put in order | hidden: both carry `data-bottom-actions` |
| Settings once changed (`stickyWhenDirty`) | hidden while the save bar is stuck |

Footers inside a `Sheet` or `Dialog` are not marked: the overlay already covers the bar.

## Keyboard open, dialogs, toasts, focus

- **Keyboard open:** the second selector above hides the bar while a text field has focus. It comes back 300 ms after the field loses the focus, so it never takes the tap that left the field.
- **Dialogs and sheets:** they sit above the bar (`z-50`); nothing to do.
- **Toasts:** 24 px above whichever is taller: the bar (`--bottom-bar-height`), the page's own action bar on the phone (`--bottom-actions-height`) or the safe area. The same at every width, because the bar goes up to 767 px.
- **Focus never hidden (2.4.11):** under the same conditions that show the bar, `main` gets `padding-bottom` and `html` gets `scroll-padding-bottom` equal to the bar's height plus the safe area. While a text field hides the bar they keep its last visible height, so the control that Tab reaches next is not behind the returning bar; with a page action bar or on a short screen the padding is 0.
- **iPhone safe area:** `padding-bottom: env(safe-area-inset-bottom)` on the bar. The root layout must export `viewport = { viewportFit: "cover" }`; without it every `env(safe-area-inset-*)` in the app is 0 on iOS. Check landscape: header and page need the left and right insets.

## Text at 200%, 320 px, short screens

- At 320 px and 100% the five fit (64 px each).
- When the bar is narrower than 19rem (large text), it shows the first 2 destinations and "Mais" (container query; the rest are in the menu). Labels may take two lines, breaking between words: a place grows to its longest word (`overflow-wrap: break-word`); the bar grows and the reserved padding follows it (CSS variable set from the bar's height). Never `vw` font sizes, never a cut label.
- At a viewport height under 480 px (landscape phone, 400% zoom) the bar is hidden.

## Company change and loading

- The bar is computed from the active company's kind, membership and employee link. Switching company goes to `/` as today and the bar changes with the menu.
- Until the membership and the employee link are known, the bar keeps its height with no items, so nothing jumps. An error reading the employee link counts as "not an employee", as the menu does.

## Keyboard and screen reader

`nav` named "Atalhos", after `main` in the DOM, so it comes last in the Tab order. Links, not `tablist`. Icons are `aria-hidden`. The skip link stays. Printing hides it (`print:hidden`). The pill's transition respects reduced motion.

## Slices, one day each

| Slice | Build | Tests |
|---|---|---|
| 1 | `bottomBarItems(kind, membership, options)`, pure, next to `lib/navigation.ts` | Vitest table: owner of each kind; scale operator (`ticket:read`, `stock_balance:read`); only `manual_ticket:create`; farm manager (applications and harvests); employee with permissions and no Dashboard; no permission, employee and not; fill order; never a hidden item |
| 2 | `data-bottom-actions` on every page action bar listed above, `viewportFit`, toast offset. No visible change except safe areas | Each shared bar renders the attribute; a search of `bottom-0` in `features/` and `components/shared/` has no unmarked page bar |
| 3 | `BottomBar` in `AppShell`, CSS rules, padding, "Mais", active state, review dot | Component: active on a sub-page; "Mais" active; focus back to "Mais"; no "Mais" when nothing is left; dot and hidden text; company change. Playwright at 360 and 320 px with axe: list, a form (bar hidden), a focused search field (hidden), last row and focused control not covered, 200% text, height under 480 px |

Slice 3 goes out only with slice 2, or two bars would stack. A real iPhone check of the safe area is still needed.
