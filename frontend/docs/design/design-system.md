# Design system

Web app for farms and grain merchants (armazenagem e comercialização de grãos). Stack: Next.js, Tailwind, shadcn/ui (Radix), lucide-react, TanStack Table, React Hook Form, Zod, nuqs, sonner. Rules for code live in `frontend/CLAUDE.md`; this file is the visual and interaction contract. Texts users read are pt-BR; everything else is English.

Status: v1, written before any screen spec. Sources: `frontend/CLAUDE.md`, `backend/CLAUDE.md`, `backend/app/CLAUDE.md`, the module docs, and `docs/architecture/` (slice 0, wave 1, and wave 2 contracts; wave 2 read from branch `agent/w3`, read-only).

## 1. Users and devices

| User | Device | Needs |
|---|---|---|
| Owner or manager | Desktop | Money, stock, reports; decides |
| Office clerk | Desktop, many hours | Speed and keyboard: links scale codes, registers purchases, payments, notes |
| Scale operator | Phone or tablet, outdoors | Checks tickets and their stock status |
| Farm manager | Phone in the field | Registers what was used in each harvest |

Breakpoints (Tailwind defaults): `base` 360 px and up (phone), `md` 768 px (tablet), `lg` 1024 px (desktop), `xl` 1280 px.

- Desktop first for dense work, but **every screen works at 360 px**.
- **Tablet (`md`) is a first-class target for the scale (tickets, scale codes) and stock screens** (balances, movements): tables stay tables, touch targets are 44 px, no hover-only actions.
- **Field screens** (register an exit or loss used in a harvest, check a ticket) are designed at 360 px first: one column, big controls, the primary action fixed at the bottom.

## 2. Theme tokens

shadcn CSS variables, OKLCH, in `app/globals.css`. Components use only these tokens (Tailwind classes such as `bg-primary`, `text-muted-foreground`); no hard-coded colors anywhere. Brand direction: earthy green primary (grain/field), neutral warm grays, one amber for attention. Contrast targets: text 4.5:1, large text and UI boundaries 3:1; the values below were chosen for that and must be re-checked with axe when changed.

### 2.1 Colors

```css
:root {
  --radius: 0.5rem;

  --background: oklch(0.99 0.002 100);
  --foreground: oklch(0.21 0.015 150);
  --card: oklch(1 0 0);
  --card-foreground: oklch(0.21 0.015 150);
  --popover: oklch(1 0 0);
  --popover-foreground: oklch(0.21 0.015 150);

  --primary: oklch(0.45 0.10 150);
  --primary-foreground: oklch(0.985 0.005 150);
  --secondary: oklch(0.96 0.008 120);
  --secondary-foreground: oklch(0.28 0.02 150);
  --muted: oklch(0.96 0.005 100);
  --muted-foreground: oklch(0.46 0.015 150);
  --accent: oklch(0.94 0.02 140);
  --accent-foreground: oklch(0.28 0.04 150);

  --destructive: oklch(0.52 0.20 27);
  --destructive-foreground: oklch(0.985 0 0);

  --success: oklch(0.48 0.12 155);
  --success-foreground: oklch(0.985 0 0);
  --warning: oklch(0.78 0.15 80);
  --warning-foreground: oklch(0.25 0.05 70);
  --info: oklch(0.50 0.12 250);
  --info-foreground: oklch(0.985 0 0);

  --border: oklch(0.90 0.008 120);
  --input: oklch(0.86 0.01 120);
  --ring: oklch(0.55 0.13 150);

  --chart-1: oklch(0.55 0.12 150);
  --chart-2: oklch(0.65 0.14 80);
  --chart-3: oklch(0.55 0.12 250);
  --chart-4: oklch(0.60 0.15 30);
  --chart-5: oklch(0.55 0.10 320);

  --sidebar: oklch(0.97 0.008 120);
  --sidebar-foreground: oklch(0.28 0.02 150);
  --sidebar-primary: oklch(0.45 0.10 150);
  --sidebar-primary-foreground: oklch(0.985 0.005 150);
  --sidebar-accent: oklch(0.92 0.02 140);
  --sidebar-accent-foreground: oklch(0.25 0.04 150);
  --sidebar-border: oklch(0.90 0.008 120);
  --sidebar-ring: oklch(0.55 0.13 150);
}

.dark {
  --background: oklch(0.18 0.01 150);
  --foreground: oklch(0.95 0.005 100);
  --card: oklch(0.22 0.012 150);
  --card-foreground: oklch(0.95 0.005 100);
  --popover: oklch(0.22 0.012 150);
  --popover-foreground: oklch(0.95 0.005 100);

  --primary: oklch(0.72 0.14 150);
  --primary-foreground: oklch(0.18 0.03 150);
  --secondary: oklch(0.27 0.015 150);
  --secondary-foreground: oklch(0.95 0.005 100);
  --muted: oklch(0.27 0.012 150);
  --muted-foreground: oklch(0.72 0.015 120);
  --accent: oklch(0.30 0.03 150);
  --accent-foreground: oklch(0.95 0.005 100);

  --destructive: oklch(0.70 0.18 25);
  --destructive-foreground: oklch(0.18 0.02 25);

  --success: oklch(0.72 0.14 155);
  --success-foreground: oklch(0.18 0.03 155);
  --warning: oklch(0.82 0.14 85);
  --warning-foreground: oklch(0.22 0.04 80);
  --info: oklch(0.72 0.12 250);
  --info-foreground: oklch(0.18 0.03 250);

  --border: oklch(1 0 0 / 12%);
  --input: oklch(1 0 0 / 16%);
  --ring: oklch(0.65 0.13 150);

  --chart-1: oklch(0.72 0.14 150);
  --chart-2: oklch(0.80 0.14 85);
  --chart-3: oklch(0.72 0.12 250);
  --chart-4: oklch(0.72 0.15 30);
  --chart-5: oklch(0.72 0.12 320);

  --sidebar: oklch(0.20 0.012 150);
  --sidebar-foreground: oklch(0.95 0.005 100);
  --sidebar-primary: oklch(0.72 0.14 150);
  --sidebar-primary-foreground: oklch(0.18 0.03 150);
  --sidebar-accent: oklch(0.28 0.03 150);
  --sidebar-accent-foreground: oklch(0.95 0.005 100);
  --sidebar-border: oklch(1 0 0 / 12%);
  --sidebar-ring: oklch(0.65 0.13 150);
}
```

`--success`, `--warning`, `--info` are additions to shadcn's set; expose them in the Tailwind theme (`@theme inline { --color-success: var(--success); ... }`). Theme switch: light, dark, system (default system), in the user menu.

### 2.2 Semantic use of color

Color is never the only signal: every status has a text label and an icon (section 6.3).

| Meaning | Token | Examples |
|---|---|---|
| Primary action, current navigation item | `primary` | "Registrar", active menu |
| Danger, destructive, errors | `destructive` | Excluir, field errors, `Rejected` ticket |
| Done, correct | `success` | `Posted` ticket, settled installment |
| Needs attention, waiting | `warning` | `AwaitingLinks`, overdue soon |
| Neutral information, in progress | `info` | `Requested`, `ReversalRequested` |
| Inactive, secondary text | `muted` | `Skipped`, `Reverted`, removed |

Money sign: income and entries are not colored green nor red by default; the sign (`+`/`-`) and a column label carry the meaning. Negative amounts use `text-destructive` plus the minus sign.

### 2.3 Typography

- Font: Inter (via `next/font`, variable, subset latin), fallback `system-ui`. Mono (`Geist Mono` or `ui-monospace`) only for ids, scale codes, and plates.
- Base size 16 px on forms and phones (avoids iOS zoom on inputs); data tables use 14 px (`text-sm`) on desktop and tablet.
- Scale: `text-xs` 12 (help, badges), `text-sm` 14 (tables, labels), `text-base` 16 (body, inputs), `text-lg` 18 (card titles), `text-xl` 20 and `text-2xl` 24 (page title: 24 on desktop, 20 on phone). Weights: 400, 500 (labels, table heads), 600 (titles).
- **Tabular numbers**: any money, quantity, date, time, plate, document, or code column uses `tabular-nums` (`font-variant-numeric: tabular-nums`) and is right-aligned (except dates, codes, and plates: left). A utility class `.num` = `tabular-nums text-right` is defined in `globals.css`.

### 2.4 Spacing, radius, elevation

- Spacing: Tailwind 4 px scale. Page padding `p-4` phone, `p-6` desktop. Vertical rhythm between sections `gap-6`; inside forms `gap-4`; table cell padding `px-3 py-2` (dense) or `py-3` (comfortable on tablet).
- Radius: `--radius: 0.5rem` (`rounded-md` controls, `rounded-lg` cards and dialogs, `rounded-full` only avatars and badges).
- Elevation: flat. Borders (`border`) over shadows; `shadow-sm` for cards, `shadow-md` for popovers and sheets.
- Minimum touch target 44x44 px on `base` and `md` (use `size="lg"` buttons or padding); 32 px high controls allowed on `lg` tables.
- Focus: 2 px ring with `--ring`, 2 px offset, always visible (never `outline-none` without a ring). Meets WCAG 2.2 focus appearance and target size.

## 3. App shell

Route groups: `(public)` has `/entrar`, `/cadastro`, `/confirmar` (no shell, centered card). `(app)` has the shell below.

```
Desktop (lg+)
+--------------------------------------------------------------+
| [=] Logo   [ Fazenda Boa Vista  v ]            [?] [sino] [JS v]|  header, 56 px
+----------+---------------------------------------------------+
| Início   |  Page title                         [Primary action]|
| Parceiros|  breadcrumb / help text                             |
| Estoque  |  +-----------------------------------------------+ |
|  Produtos|  | filters ...                                    | |
|  Safras  |  +-----------------------------------------------+ |
|  Moviment|  | table                                          | |
|  Saldos  |  |                                                | |
| Balança  |  +-----------------------------------------------+ |
| Financeir|  | pagination                                     | |
| ...      |  +-----------------------------------------------+ |
+----------+---------------------------------------------------+

Phone (base)                       Tablet (md)
+------------------------+         sidebar collapsed to icons (rail),
| [=] Fazenda Boa V.. [JS]|         expands over content on tap
+------------------------+
| content                |
| ...                    |
| [   Primary action   ] |   fixed bottom bar on field forms
+------------------------+
```

### 3.1 Components

- `SidebarProvider`, `Sidebar` (`collapsible="icon"` on `md`, `offcanvas` as a `Sheet` on `base`), `SidebarMenu`, `SidebarMenuButton`, `SidebarGroup`, `SidebarTrigger`. Width 16rem expanded, 3rem rail. State persisted in a cookie by shadcn.
- Header: `SidebarTrigger`, company switcher (3.3), spacer, help, notifications placeholder is **not** designed now, user menu (3.4).
- Page: `PageHeader` (shared) with title, optional description, optional breadcrumb, primary action on the right (on `base`, the primary action moves to the bottom bar for forms, stays in the header for lists as an icon+text button).
- Skip link "Ir para o conteúdo" as the first focusable element; landmarks: `header`, `nav aria-label="Principal"`, `main id="conteudo"`.

### 3.2 Navigation by module

Menu items are filtered by one rule: the member's **effective permissions** in the active company, from `GET /me/membership` (dashboard-contract D2, D3). They already exclude the permissions of modules the company's kind doesn't serve (a `Farm` never holds `ticket:read`, not even its owner; an owner holds every permission that applies), so the frontend **never gates by company kind**: a menu item, button, card, or request is shown when its permission is in the list. The Kinds column below only documents why an item is absent. A hidden item has no disabled twin: it does not exist for that user. A route typed by hand without access shows the no-permission state (6.6). A 404 `not_found` answered because the module does not serve the kind shows the same "not available" state.

Routes are pt-BR; proposed paths below follow `frontend/CLAUDE.md` examples; screen specs may refine them.

| Group | Item | Route | Needs (read permission) | Kinds |
|---|---|---|---|---|
| (top) | Início | `/` | none | both |
| Cadastros | Parceiros | `/parceiros` | `partner:read` | both |
| Estoque | Saldos | `/estoque/saldos` | `stock_balance:read` | both |
| Estoque | Movimentos | `/estoque/movimentos` | `movement:read` | both |
| Estoque | Produtos | `/estoque/produtos` | `product:read` | both |
| Estoque | Safras | `/estoque/safras` | `harvest:read` | both |
| Balança | Tickets | `/balanca/tickets` | `ticket:read` | GrainMerchant |
| Balança | Códigos da balança | `/balanca/codigos` | `participant_alias:read` or `product_alias:read` or `discount_alias:read` | GrainMerchant |
| Balança | Balanças | `/balanca/balancas` | `scale:read` | GrainMerchant |
| Financeiro | Contas a pagar e a receber | `/financeiro/titulos` | `title:read` | both |
| Financeiro | Baixas | `/financeiro/baixas` | `settlement:read` | both |
| Financeiro | Contas e lançamentos | `/financeiro/contas` | `account:read` | both |
| Financeiro | Compras | `/financeiro/compras` | `purchase:read` | both |
| Financeiro | Vendas | `/financeiro/vendas` | `sale:read` | both |
| Financeiro | Retiradas | `/financeiro/retiradas` | `withdrawal:read` | both |
| Financeiro | Compras de insumo | `/financeiro/compras-de-insumo` | `input_purchase:read` | both |
| Financeiro | Lousa | `/financeiro/lousa` | `board_price:read` | both |
| Financeiro | Fretes | `/financeiro/fretes` | `freight:read` | both |
| Financeiro | Categorias e relatório | `/financeiro/categorias` | `category:read`, `finance_report:read` | both |
| Fiscal | Notas fiscais | `/fiscal/notas` | `invoice:read` | both (module not built yet) |
| Auditoria | Registros de alteração | `/auditoria/alteracoes` | `change_record:read` | both |
| Auditoria | Registros de requisição | `/auditoria/requisicoes` | `request_record:read` | both |
| Configurações | Empresa | `/configuracoes/empresa` | `company:update` or any member | both |
| Configurações | Membros | `/configuracoes/membros` | `member:read` | both |
| Configurações | Chaves de integração | `/configuracoes/chaves` | `integration_key:read` | both |

- Groups with a single visible item collapse to a plain item; empty groups disappear. Sub-items are shown as `SidebarMenuSub` under a collapsible group (`Collapsible`), open by default for the group of the current route.
- Items for modules not built yet (Fiscal, contracts, data export) are **not shown** until their spec exists.
- The group "Balança" does not exist for a `Farm`. Labels: "Balança" (module), "Tickets", never "pesagens" (a "pesagem avulsa" is a flag on a ticket, not a menu).
- Mobile bottom navigation is **not** used; the offcanvas sidebar is. Field users reach their one or two screens through "Início" shortcuts (the dashboard is out of scope here, see 3.5).

### 3.3 Company switcher

- `DropdownMenu` (or `Popover` + `Command` when the user has more than 7 companies) in the header; trigger shows company name (truncated, `max-w-[12rem]`) and a small badge with the kind: "Fazenda" or "Cerealista". Avatar-less.
- Items: each company from `GET /companies` with name, document (masked), kind; the active one has a check icon and `aria-current`. Last item: "Cadastrar empresa" (`POST /companies`, form in a `Dialog`/page, asks for name, CPF/CNPJ, kind) and, for owners with removed companies, "Empresas apagadas" (`GET /companies?removed=true`, for the purge request flow; screen spec later).
- Choosing a company: saves `active_company_id` in `localStorage`, clears the TanStack Query cache, navigates to `/` (not the same sub-route, since the new kind may not have it). Toast not needed; the header changes.
- Right after login with no stored id (or when the API answers 400 `company_required`, or the stored company is no longer in the list): a blocking `Dialog` "Escolha a empresa" with the same list, not closable until chosen. User with one company: selected automatically, no dialog. User with none: the page "Você ainda não tem uma empresa" with the action "Cadastrar empresa".
- A user whose own account purge is scheduled sees, in every layout, the banner "Sua conta será apagada em {dd/MM/yyyy} às {HH:mm}." with "Cancelar exclusão", above the company's (`party/account-purge.md`).
- A company with a scheduled purge shows a persistent `Alert` banner (variant destructive) under the header: "Esta empresa será apagada em {dd/MM/yyyy} às {HH:mm}." (text from the party doc); owners get the button "Cancelar exclusão".

### 3.4 User menu

`DropdownMenu` on an `Avatar` (initials) with the user's name and e-mail as label: "Meu perfil" (`/conta`), "Sessões e dispositivos" (`/conta/sessoes`), "Tema" (submenu: Claro, Escuro, Automático), separator, "Sair" (`DELETE /auth/sessions/current`, then `/entrar`) and "Sair de todos os dispositivos" (confirm with `AlertDialog`, `DELETE /auth/sessions`).

### 3.5 Home (`/`): the dashboard

The home route is the customizable dashboard, fully designed in `screens/home/dashboard.md` (slices A fixed, B customizing, C charts, D formulas; patterns in section 17). Until slice A ships, `/` renders only a placeholder inside the shell: `PageHeader` title "Início" and an `Empty` state: icon `LayoutDashboard`, title "Seu painel vem aí", text "Em breve você poderá montar aqui o resumo da sua empresa. Use o menu para acessar as telas.", no action. The placeholder must be a replaceable component (`HomePlaceholder`) so the dashboard replaces it without touching the shell. Everything else about the dashboard (cards, grid, default layout, charts, formulas) is in `screens/home/dashboard.md`.

## 4. Components: what to use for what

| Need | shadcn component | Notes |
|---|---|---|
| Buttons | `Button` | variants: `default` (one primary per screen), `secondary`, `outline`, `ghost` (toolbar, row actions), `destructive` (only inside confirmations or as the confirming button), `link` |
| Icon-only buttons | `Button size="icon"` + `Tooltip` + `aria-label` | Tooltip is not the only label |
| Text, number, money inputs | `Input` inside `Field`/`FormField` (RHF `Controller`) | masks in 5.2 |
| Long text | `Textarea` | counter when there is a limit (ex.: reason 3 to 500) |
| Pick one from a short list (up to 7) | `RadioGroup` (2 to 4 visible choices) or `Select` | |
| Pick one from a long or remote list (partner, product, harvest, account) | `Combobox` = `Popover` + `Command`, remote search with `search` filter | the clerk types, Enter picks; shows document or category as secondary line |
| Multiple (partner types, permissions) | `Checkbox` group; large sets use grouped `Checkbox` list inside `Card` | permissions grouped by resource (5.8) |
| Yes/no setting | `Switch` | |
| Date | `Input` with date mask `dd/MM/yyyy` plus `Popover`+`Calendar` button (pt-BR locale from date-fns) | typing wins; calendar helps on touch |
| Date range / period | two date inputs "De" and "Até", or presets in a `Select` (Hoje, 7 dias, Mês atual, Safra) | |
| Tables | `Table` + TanStack Table, wrapped in shared `DataTable` | 5.3 |
| Tabs | `Tabs` | switching views of one record (Dados, Linhas, Histórico); not for navigation between modules |
| Cards | `Card` | grouping on detail screens; not around tables |
| Badges | `Badge` | status with icon + text (6.3) |
| Side details of a row | `Sheet` (side="right", 480 px; full width on `base`) | view or quick edit without leaving the list |
| Create/edit with up to ~8 fields | `Dialog` on `lg`, `Drawer`/`Sheet side=bottom` on `base` (shared `ResponsiveDialog`) | |
| Create/edit with more fields, or several sections | its own page (`/.../novo`, `/.../[id]/editar`) | |
| Confirmation of a destructive or irreversible action | `AlertDialog` | 5.5 |
| Messages inside a page | `Alert` | persistent info, warning, error; banners |
| Success/transient feedback | `sonner` `toast` | 4 s; never for errors that need action |
| Loading | `Skeleton` | same shape as the final content; `Spinner` only inside buttons |
| Empty/zero results | `Empty` (shadcn) | 6.2 |
| Menus of row actions | `DropdownMenu` | "..." button with `aria-label="Ações"`; at most 5 items; destructive last, separated |
| Command palette (future) | `Command` | not now |
| Pagination | shared `Pagination` bar built on `Button` + `Select` (per page) | |
| Breadcrumbs | `Breadcrumb` | on detail pages only |
| Copy secret/code | `Button` + toast "Copiado" | integration key shown once |
| Charts | shadcn `Chart` (Recharts) | dashboard bar and donut only (17.5); other charts need their own spec |

Never fork a shadcn component; wrap it in `components/shared/` (`DataTable`, `PageHeader`, `MoneyInput`, `QuantityInput`, `DocumentInput`, `PhoneInput`, `DateInput`, `EntityCombobox`, `StatusBadge`, `ResponsiveDialog`, `ConfirmDialog`, `ErrorState`, `EmptyState`, `Money`, `Quantity`).

## 5. Patterns

### 5.1 Lists: the home of each area

Every area opens on a list. Anatomy, top to bottom:

```
Title                                              [+ Registrar]
+-------------------------------------------------------------+
| [Buscar...        ] [Safra v] [Situação v] [De..] [Até..] [Limpar] |
+-------------------------------------------------------------+
| Col A        Col B      Col C        Quantidade   Valor      [...] |
| ...                                                                |
+-------------------------------------------------------------+
| 1-20 de 134            [20 v] por página      [<] 1 2 3 ... [>]    |
+-------------------------------------------------------------+
```

- **State in the URL** (nuqs): `page`, `per_page` (default 20; 10, 20, 50, 100), every filter, and `search`. Reload and the back button keep the view. Changing a filter resets `page` to 1. Filter names match the API (`search`, `from`, `to`, `harvest_id`, `stock_status`...).
- **Good defaults**: the latest harvest for stock and ticket lists, the current month (or today) for period filters on movements and tickets, the active company implicitly. A default filter is visible as a filter chip so the user sees and can clear it. A "Limpar filtros" button appears when anything differs from the defaults.
- **Search**: one `Input` with search icon, debounce 300 ms, 2 characters minimum, Enter applies at once; `/` focuses it (keyboard shortcut, shown in a `kbd` hint on desktop). Placeholder says what it searches: "Buscar por nome ou documento".
- **Filters** on `lg`: inline row of `Select`/`Combobox`/date inputs. On `base` and `md`: a "Filtros" button with a count badge opens a `Sheet` (bottom on `base`) with the same fields and "Aplicar" and "Limpar". The search box stays visible.
- **Table**: sticky header, `text-sm`, row height 40 px desktop / 48 px tablet. Order is the API's deterministic order; sortable columns only where the API supports an order (none now), so no sort icons. Row click opens the detail (page or `Sheet`); the row is a link (the first cell is an `<a>`), and the whole row is clickable as a convenience, never the only way. Last column: row actions `DropdownMenu`; the single most common action may be a visible `ghost` button.
- **Columns**: identity first (name/number), then state, then numbers right-aligned with units in the header ("Quantidade (kg)", "Valor (R$)") **and** the unit in each cell where the unit can vary (sc/kg). Dates `dd/MM/yyyy` with time `HH:mm` in a second muted line or separate column only when time matters (tickets, movements).
- **Phone (`base`)**: the table becomes a list of cards (`<ul>` of `Card`s) showing 3 to 4 key fields (title, status badge, main number, date) with a "chevron" to the detail. Same data, same URL state. On `md` the table stays, with less important columns hidden by `hidden md:table-cell`/`lg:table-cell` (the spec says which).
- **Totals**: when a list has a meaningful sum (kg and R$), show it in a footer row labelled "Total da página" or, if the API supplies it, "Total do filtro". Do not sum on the client across pages.
- **Pagination bar**: "{from}-{to} de {total}", per-page `Select`, previous/next, page numbers on `lg`. Uses `meta.total`. Buttons `aria-label`: "Página anterior", "Próxima página".
- **Refetch**: `staleTime` 30 s; `isFetching` with data shows a thin progress line at the top of the table and keeps old rows (`placeholderData: keepPreviousData`), never a flash of skeleton.
- **Keyboard** (desktop, clerk): `/` focus search; `j`/`k` or arrows move the row focus within the table (`role="grid"` is **not** used; native table with `tabindex` on rows is enough in v1); `Enter` opens; `n` opens "Registrar" when the list has one. Shortcuts are off when focus is in an input.

### 5.2 Forms

- React Hook Form + Zod, `FormField` pattern of shadcn. Label above the input (always visible, never placeholder-only), required marker: fields are **required by default; optional ones say "(opcional)"** in the label, so no asterisks.
- Fewest fields: ask only what the API requires; the rest goes in a collapsed "Mais detalhes" (`Collapsible`) when there are optional fields. Sensible defaults: today's date, the latest harvest, the active company, the last used account/scale (remembered per user in `localStorage` only if the spec says so; the only thing allowed in `localStorage` by the frontend rules is `active_company_id`, so **defaults come from the API or the URL, not storage**).
- **Help text** under the field (`text-sm text-muted-foreground`), one line. Error text replaces nothing: it is added below, in `text-destructive`, with an alert icon, linked by `aria-describedby`, and the input gets `aria-invalid`.
- **Validation timing**: on blur for the first time, then on change (`mode: "onTouched"`). On submit with errors, focus moves to the first invalid field and an `Alert` summary appears at the top only for forms with more than 6 fields ("Corrija os campos destacados.").
- **Messages say what to do**: "Informe o nome." / "Informe um CPF ou CNPJ válido." / "A data não pode ser futura." Never "Campo inválido".
- **Layout**: single column up to `md`; two columns on `lg` for forms with many short fields (grid `md:grid-cols-2`), long fields full width. Primary button at the bottom right of the form (desktop) and fixed to the bottom on `base` (`sticky bottom-0` bar with safe-area padding); Cancel is `outline`/`ghost` and to the left of the primary on desktop. Enter submits (single-line fields). The primary button label is the verb ("Registrar compra", "Salvar"), not "Enviar" or "OK".
- **Submit**: the button is disabled while the request runs and shows a spinner and "Salvando..." (`aria-busy`); the form never submits twice. On success: toast with what happened ("Compra registrada.") and navigate to the list or detail; for fast data entry forms in a `Dialog`, the dialog stays open with a "Registrar e adicionar outro" secondary button that resets keeping defaults.
- **Dirty form guard**: leaving a form with unsaved changes asks via `AlertDialog` "Descartar alterações?" ("Continuar editando" / "Descartar").

**Masks** (inputs as shared components; the displayed value is masked, the submitted value is raw):

| Field | Component | Mask while typing | Sent to the API | Notes |
|---|---|---|---|---|
| CPF / CNPJ | `DocumentInput` | `000.000.000-00` up to 11 digits, switches to `00.000.000/0000-00` from the 12th; CNPJ accepts letters in the first 12 positions (alphanumeric CNPJ) | no punctuation, uppercase | validation of check digits is the API's; client checks length and shape only |
| Phone | `PhoneInput` | `(00) 00000-0000` (mobile) or `(00) 0000-0000` | with `+55` | |
| CEP | `CepInput` | `00000-000` | 8 digits | |
| Money (R$) | `MoneyInput` | `inputmode="decimal"`, shows `R$ 1.234,56`, accepts digits and `,`; integer-cents math only | integer cents | right-aligned, `R$` prefix as a non-editable adornment; never a float |
| Price per saca | `MoneyInput` with suffix "/sc" | same | cents per saca | |
| Quantity in kg | `QuantityInput unit="kg"` | thousands separator `.`, decimals `,` up to 3 | grams (integer) | converts kg to grams with integer math |
| Quantity in sacas | `QuantityInput unit="sc"` | up to 2 decimals shown | grams (1 sc = 60.000 g) | see 5.9 on rounding |
| Quantity in L or units | `QuantityInput unit="L" or "un"` | L: up to 3 decimals; un: integer | milliliters or units | unit follows the product |
| Date | `DateInput` | `dd/MM/yyyy` | `yyyy-MM-dd` | Brasília time |
| Date and time | `DateInput` + time `Input` `HH:mm` | | ISO 8601 with `-03:00` offset | "now" button when the API default is now |
| E-mail | `Input type="email"` | lowercase on blur, trimmed | as typed, normalized by the API | |
| Plate | `Input` | uppercase, strips spaces and hyphens | normalized plate | monospace |
| Access code | `InputOTP` (shadcn) | 6 digits, `autocomplete="one-time-code"`, `inputmode="numeric"` | 6-digit text | auto-submits on the 6th digit |

- Fields that cannot change after creation (document and kind of a company, category and unit of a product, crop of a harvest) are shown as read-only text with a lock icon and the help "Não pode ser alterado depois de criado.", not as disabled inputs.
- Money and quantity fields next to each other show the computed result live ("= R$ 12.000,00") under the inputs when the spec defines a computation (e.g., value of a quantity at a price per saca), flagged `aria-live="polite"`.

### 5.3 Tables: `DataTable` contract

Props the shared component takes: `columns`, `data`, `meta.total`, `isLoading`, `isError`, `emptyState`, `rowHref`, `rowActions`, `mobileCard` (renders the card on `base`). It uses TanStack Table in manual mode (`manualPagination`, `manualFiltering`). It renders the states of section 6 itself. Table semantics: `<caption class="sr-only">` naming the list, `scope="col"`, row actions with labels naming the row ("Ações do ticket 12345"). Wide tables scroll horizontally inside a `ScrollArea` with a visible focus and the first column sticky on `md`.

### 5.4 Dialogs and sheets

| Use | When |
|---|---|
| `Dialog` | short form or content up to ~8 fields, focused task, desktop; width `sm` (24rem) to `lg` (32rem) |
| `Sheet` right | look at or lightly edit a record while keeping the list visible (ticket details, alias linking, a movement's lines); 480 px, full width on `base` |
| `Sheet`/`Drawer` bottom | the phone version of dialogs and filters |
| `AlertDialog` | confirmation only (5.5); never holds a form with more than one field (the reason field of an estorno is the exception) |
| Page | more than ~8 fields, several sections, or a flow with steps |

Rules: title always; description when the action is not obvious; close button `X` with `aria-label="Fechar"`; Escape closes (not for `AlertDialog` with a typed confirmation); focus goes to the first field (dialog) or to the safe button (`Cancelar`) in destructive confirmations; focus returns to the trigger. Footer: primary on the right, cancel on the left of it; on `base` buttons are stacked, primary on top, full width.

### 5.5 Confirmations

Same pattern everywhere (`ConfirmDialog` wrapping `AlertDialog`):

- Title is the action as a question: "Excluir o produto Milho?" Description says the consequence in one or two sentences and whether it can be undone. Buttons: "Cancelar" (default focus) and the action verb in `destructive` ("Excluir"), never "Sim"/"Não".
- Levels:
  1. **Reversible/soft** (`remove`, which sets `deleted_at`): simple `ConfirmDialog`.
  2. **Irreversible** (`purge`, owner only): the dialog asks to type the record's name (or "APAGAR") to enable the button; description states "Esta ação não pode ser desfeita."
  3. **Company purge** (`POST /company/purge`) and **own account purge** (`POST /me/purge`): dedicated flows (code by e-mail/WhatsApp, 24 hours to cancel; `party/removed-companies.md`, `party/account-purge.md`); do not use level 2 for them.
  4. **Warning confirmation, not destructive** (#32): the action is allowed but has a consequence the user should see first (a grain movement that leaves a balance negative, `movement-form.md`). `ConfirmDialog` with the default (not `destructive`) primary button labeled with the action ("Registrar saída"), a `warning` icon plus text, "Cancelar" focused. Used only where the API doesn't refuse; never for something the API will refuse. A user who cannot read the data that decides the warning (no `stock_balance:read`) always gets the dialog, with a generic body ("Este movimento pode deixar o saldo negativo. Deseja continuar?").
- After success: toast "Produto excluído." and the list refetches. Removing never offers "Desfazer" because the API has no restore (do not promise it).
- Not a confirmation: ordinary saves, registers, and filters.

### 5.6 Estorno (reversal) pattern

The business says **estorno** for undoing what was posted without deleting it (stock movements are never edited or deleted; tickets are reverted; a settlement removal is "estorno da baixa"). One pattern for every module:

- **Trigger**: a row action or a detail-page button labelled "Estornar" (tickets: "Desfazer lançamento" per the weighing glossary; settlements: "Estornar baixa"; movements: "Estornar movimento"). Visible only when the record's state allows it; when not allowed, hidden, and the detail shows why in a muted line ("Este movimento já foi estornado.", from the rule codes).
- **Dialog** (`AlertDialog` variant with one `Textarea` "Motivo" only where the API takes a reason; most estornos here take none, so only the confirmation):
  - Title: "Estornar este movimento?"
  - Body: a compact summary of what will be undone (kind, product, quantity with unit, owner, date) and what happens next ("O saldo de {produto} de {dono} volta a {qtd}. O estorno fica registrado no histórico.").
  - Buttons: "Cancelar" / "Estornar" (`destructive`).
- **Result**: the original keeps showing in the list with a `Badge` "Estornado" (muted, `Undo2` icon) and links to its reversal; the reversal appears as its own row with kind "Estorno" linking back to the original. Amounts of the reversal show with the flipped sign. Nothing is struck from the ledger.
- **Asynchronous estornos** (ticket `revert` publishes an event and waits for `inventory`): after confirming, the row shows "Desfazendo..." (`info` badge `ReversalRequested`, spinner icon) and the list refetches every 5 s while any visible row is in a transient state (`Requested`, `ReversalRequested`), stopping when none is. The final answer is a toast if the user is still on the page; a failure shows the rejection text in the row detail (6.5).
- **Chains**: an estorno that depends on another ("remova a baixa primeiro, depois estorne a transferência", per the inventory doc) shows the blocking rule's text in an `Alert` inside the dialog and disables the action, with a link to the thing to do first when the spec has one.
- Error `insufficient_stock` on an estorno: shown in the dialog (the dialog stays open) with the API's text. Since #32 it only happens for products outside Grãos: a grain estorno is written even when the balance goes negative.

### 5.7 Detail screens

Header with title, status badge, and the actions (primary action, then `DropdownMenu` "Mais ações" for estorno and exclude). Body: `Card`s by theme or `Tabs` (Dados, Linhas, Histórico). Key-value pairs in a description list (`<dl>`), two columns on `lg`. Identifiers (ids, codes) in monospace with a copy button. Related partners/products/harvests are shown by **name** (the API sends ids; names come from `party` and `inventory`, joined on the client with a batch query), as links; while names load, the cell shows a `Skeleton` and never the raw id.

### 5.8 Permissions UI

Permissions are `resource:action`. Member and integration-key screens show them as a grouped checklist: one `Card` per module, one row per resource with columns Ver, Criar, Editar, Excluir (`Checkbox`), using business names ("Parceiros", "Produtos", "Tickets"); actions that don't exist for a resource are an empty cell with `aria-hidden`. A "Dono" role is a `RadioGroup` choice (Dono / Restringido). A restricted member can only grant what they hold: other boxes are disabled with the help "Você não tem esta permissão." Resource/action label table lives in `lib/permission-labels.ts`; its pt-BR content is defined per screen spec.

### 5.9 Money and quantity display

Shared `Money` and `Quantity` components; never format inline.

| Value | Format | Example | Alignment |
|---|---|---|---|
| Money | `Intl.NumberFormat('pt-BR', { style: 'currency', currency: 'BRL' })` from integer cents | `R$ 1.234,56` | right, `tabular-nums` |
| Negative money | minus sign before `R$`, `text-destructive` | `-R$ 1.234,56` | right |
| Negative grain quantity (#32; only grain can be negative: grain the owner owes) | minus sign before the number, `text-destructive`, kg and the sacas line both negative; in lists a `Saldo negativo` badge (`destructive` outline, `TrendingDown`) so color and sign are not the only signal; `sr-only` "menos {n} quilos" | `-12.000 kg`, `-200,00 sc` | right |
| Price per saca | money + `/sc` | `R$ 112,50/sc` | right |
| Weight in kg | grams / 1000, up to 3 decimals, trailing zeros trimmed only in prose; tables use a fixed number of decimals per column | `48.250 kg` or `48.250,000 kg` | right |
| Grain in sacas | grams / 60.000, 2 decimals, `sc` | `804,17 sc` | right |
| Liters | milliliters / 1000, up to 3 decimals | `2.000 L` | right |
| Units | integer | `12 un` | right |
| Percent | pt-BR, up to 3 decimals | `4,5%` | right |
| Date | `dd/MM/yyyy` | `13/10/2026` | left |
| Date and time | `dd/MM/yyyy HH:mm` (Brasília) | `13/10/2026 15:05` | left |
| Plate | uppercase, monospace | `ABC1D23` | left |

Rules:

- **The unit is always present**: in the cell or in the column header, plus in inputs as an adornment. Never a bare number.
- **Grain shows kg and sc together** where the user decides by saca (stock balances, purchases, sales, movements of grain): primary in the unit the screen's spec chooses, the other as a second muted line ("48.250 kg" / "804,17 sc"). Tickets show kg (the scale's unit; weights are whole kilograms). Fuel, fertilizer, etc. show the product's unit.
- Rounding for display is half up and display-only; the screen never recomputes stock or money from rounded values. **Average cost** unit and rounding are open (question Q3).
- Signed quantities in a ledger show `+` or `-` explicitly; the sign is part of the text, color is secondary.
- Zero shows `0` with unit, not an empty cell; unknown/not applicable shows an en dash `–` with `aria-label="Não informado"`.
- Wrapped in `<data value>`/`<span>` is not needed; screen readers read the text as is.

## 6. States

Every view designs: loading, empty, error, no permission, success. The shared components render them so the texts stay uniform.

### 6.1 Loading

`Skeleton` with the shape of the content (table: header + 8 rows; detail: card blocks; form: label+input blocks). Container has `aria-busy="true"`; a `sr-only` "Carregando..." in a live region. Show skeleton only on first load; later refetches keep the old data (5.1). No full-page spinners. Buttons show a spinner and keep their width.

### 6.2 Empty

`Empty` with an icon, a title, one line of why, and **the next action**. Two kinds:

| Kind | Title | Text | Action |
|---|---|---|---|
| Never had data | "Nenhum {item} ainda" | one line on what it is for | primary: "Registrar {item}" (only if the user can create) |
| Filter has no result | "Nada encontrado" | "Nenhum resultado para os filtros escolhidos." | "Limpar filtros" |

Example: "Nenhum produto ainda" / "Cadastre os produtos que você guarda ou usa para controlar o estoque." / [Cadastrar produto]. Lists fed only by other systems (tickets from the scale automation) have no create action: the text explains ("Os tickets chegam da automação da balança. Quando ela enviar o primeiro, ele aparece aqui.") and links to "Chaves de integração" for owners.

### 6.3 Status badges

`StatusBadge` = `Badge` + icon + text, never color alone. Mapping for the states the docs define (labels are proposals for pt-BR; confirm in screen specs):

| State | Label | Variant | Icon |
|---|---|---|---|
| Ticket `Skipped` | "Não vai ao estoque" | muted | `Ban` |
| Ticket `AwaitingLinks` | "Aguardando vínculos" | warning | `Link2Off` |
| Ticket `Requested` | "Lançando no estoque" | info | `Loader` |
| Ticket `Posted` | "Lançado" | success | `CheckCircle2` |
| Ticket `Rejected` | "Rejeitado" | destructive | `XCircle` |
| Ticket `ReversalRequested` | "Desfazendo" | info | `Loader` |
| Ticket `Reverted` | "Desfeito" | muted | `Undo2` |
| Ticket corrected | "Corrigido" | outline | `Pencil` |
| Pesagem avulsa | "Avulsa" | outline | `Truck` |
| Title/installment open / overdue / settled | "Em aberto" / "Vencida" / "Paga" or "Recebida" | secondary / destructive / success | `Clock` / `AlertTriangle` / `CheckCircle2` |
| Purchase/sale pending | "Pendente" | warning | `Hourglass` |
| Movement reversed | "Estornado" | muted | `Undo2` |
| Alias linked / unlinked | "Vinculado" / "Sem vínculo" | success / warning | `Link2` / `Link2Off` |
| Removed record (when shown) | "Excluído" | muted | `Trash2` |

Transient states (`Requested`, `ReversalRequested`) use a spinner animation disabled under `prefers-reduced-motion`.

### 6.4 Error

Four kinds, one component `ErrorState` / `Alert`:

- **List or detail failed to load** (network, 5xx): in place of the content, `Alert` destructive or `Empty` with icon `CloudOff`, title "Não foi possível carregar", text from the API when it has one, else "Verifique sua conexão e tente de novo.", button "Tentar de novo" (refetch). Page chrome stays.
- **Form submit failed**: see 7 (field errors inline; other errors in a toast, or inline `Alert` at the top of the form when the error needs a decision).
- **404 `not_found` on a record route**: page "Não encontramos este registro" with "Voltar para a lista".
- **Offline**: when `navigator.onLine` is false, a persistent slim banner "Sem conexão. Reconectando..." and mutations disabled with a tooltip; essential for field users on weak signal.

Route-level `error.tsx` catches render errors: "Algo deu errado", "Tentar de novo", and the request id when known (`X-Request-Id`), small, copyable, with the text "Informe este código ao suporte: {id}".

### 6.5 Domain "failed" states shown to users

Ticket `Rejected`, `stock_rejection` codes, `PurchaseRejected`, estorno failures: shown in the record's detail as an `Alert` (destructive for rejected, warning for waiting) with the text for the code (7.3) and the next action ("Relançar", "Vincular produto"). Codes of events are not HTTP errors, so their texts are open (Q2).

### 6.6 No permission and not available

- **Menu**: items without access are hidden (3.2).
- **Typed URL without permission** (403 `forbidden`): page-level `Empty` with `Lock` icon: "Você não tem acesso a esta tela", "Peça ao dono da empresa para liberar.", button "Voltar ao início".
- **Action without permission** inside an accessible screen: the button is hidden when the permission is known to be missing; if the API still answers 403, a toast with the message and no change.
- **Module not available for the company's kind** (404 from the kind check on a typed route): "Esta tela não existe para {Fazenda|Cerealista}." with "Voltar ao início". No "contact sales" tone.

### 6.7 Success

Toast (`sonner`, bottom-right desktop, top on `base`, 4 s, `role="status"`) with the done thing: "Produto cadastrado.", "Compra registrada.", "Baixa estornada." Inline success only for one-time secrets: an integration key is shown once in an `Alert` (success) with a copy button and "Esta chave não aparece de novo. Guarde agora." and the page cannot be left without a confirmation checkbox "Guardei a chave". After create, navigate to the new record or back to the list with the new row highlighted for 2 s (`bg-accent` fade; none under reduced motion).

## 7. API errors: mapping and display

### 7.1 Shape

Every error is `{ "error": { "code", "message", "field" } }` (`field` only for 422 `invalid`). `lib/api/client.ts` turns it into `ApiError` (`status`, `code`, `message`, `field`, plus `requestId` from `X-Request-Id`). **`message` is already pt-BR and is shown as the API sends it.** The frontend adds no texts of its own for API errors, except the transport errors below (no body).

### 7.2 Mapping by status and code

| Status / code | Where it comes from | What the UI does |
|---|---|---|
| 401 `unauthenticated` | any request | Redirect to `/entrar?voltar=<relative path>`; clear the cache. Only relative paths are accepted for `voltar`. No toast. |
| 400 `company_required` | request without company | Open the blocking company picker (3.3), then retry the failed query. |
| 400 `bad_request` | malformed input / header | Toast with `message`. (A bug, not a user error; send to monitoring.) |
| 403 `forbidden` | missing permission, not a member, CSRF, privilege escalation | Screen load: no-permission state (6.6). Action: toast with `message`. |
| 404 `not_found` | record or reference missing; module not serving the kind | Record route: "not found" page (6.4); kind check: "not available" state (6.6); a reference missing inside a form: toast with `message`. |
| 405 `method_not_allowed` | bug | Toast with `message`; monitoring. |
| 409 `conflict` and other 409 codes (`ticket_conflict`) | race or version mismatch | `Alert` in the dialog/form or toast with `message`; for `conflict` also a "Recarregar" action that refetches the record, because someone changed it first. |
| 422 `invalid` + `field` | validation | `setError(field, { message })` on that field and focus it. Field names map: `address.<field>` to the nested address field; `participants.0.name` to the indexed field; if the field is not on the form, show the message in the top `Alert` of the form. |
| 422 with a rule `code` (`insufficient_stock`, `harvest_overlap`, `last_owner`, `document_in_use`...) | business rule | Shown as the message: inline under the related field when the spec maps the code to a field (e.g., `document_in_use` to the document field, `name_in_use` to the name), otherwise as an `Alert` at the top of the form/dialog (stays visible, not a toast, because the user must act); in a row action, a toast. Codes with a `field` mapping live in each screen spec's table. |
| 429 `too_many_requests` | rate limit on `/auth/*` and sign-up | Inline `Alert` in the form: "Muitas tentativas. Aguarde um minuto."; the submit button is disabled for 60 s with a countdown. |
| 502 `gateway_error` | e-mail/WhatsApp/SEFAZ failed | Toast with `message`; offer retry. |
| 500 `internal` | server | Toast "Erro interno. Tente novamente." with the request id in `Copiar código`. |
| network failure, timeout (no body) | transport | Frontend texts (the only ones): "Sem conexão. Verifique a internet e tente de novo." and "A resposta demorou demais. Tente de novo." |

`invalid_code` (login, sign-up confirmation, contact change, purge confirmation) is a 422 rule error: shown under the code input (`InputOTP`) and the input is cleared and refocused.

### 7.3 Texts known today (provisional, not approved: use as they are)

Source: `docs/architecture/slice-0-contract.md`, `wave-1-contract.md`, `wave-2-contract.md`, and the module docs. The frontend never hard-codes these (the API sends them); the table exists so screen specs, tests (MSW), and the states above agree. Any change comes from the user and flows through the API.

| Code | Text (pt-BR) | Field mapping |
|---|---|---|
| `internal` | Erro interno. Tente novamente. | none |
| `method_not_allowed`, unknown route | Requisição inválida. | none |
| `too_many_requests` | Muitas tentativas. Aguarde um minuto. | none |
| `last_owner` | A empresa precisa ter pelo menos um dono. | top alert |
| `sole_owner` | Você é o único dono da empresa {nome}. Defina outro dono antes de excluir sua conta. | top alert |
| `email_in_use` | Este e-mail já está cadastrado. (placeholder; party doc: "...Entre com o código que enviaremos para ele.") | e-mail |
| `phone_in_use` | Este telefone já está cadastrado. (placeholder) | phone |
| `document_in_use` (sign-up) | Este CPF ou CNPJ já está cadastrado. (placeholder) | document |
| `document_in_use` (company) | Já existe uma empresa com este CPF ou CNPJ. | document |
| `document_in_use` (partner) | Já existe um parceiro com este CPF ou CNPJ. | document |
| `name_in_use` (key) | Já existe uma chave com este nome. | name |
| `user_not_found` | Nenhuma conta confirmada com este e-mail ou telefone. Peça para a pessoa se cadastrar primeiro. | contact |
| `contact_unchanged` | Este já é o seu contato atual. | contact |
| `contact_in_use` | Este e-mail ou telefone já está em uso por outra conta. | contact |
| `purge_already_scheduled` | Já existe um pedido para apagar esta empresa. | top alert |
| `invalid_code` | (from the auth doc; text not given) | code input |
| `insufficient_stock` (since #32: only for products outside Grãos, seeds included; for grain, only a `Purchase` transfer from a producer, i.e., a purchase, still raises it) | Saldo insuficiente. | quantity |
| `partner_has_stock` | O parceiro ainda tem saldo em estoque, positivo ou negativo. (decided 2026-11-23, #32 N12) | row action |
| `harvest_overlap` | Já existe uma safra desta cultura neste período. | dates |
| `harvest_has_stock` | A safra ainda tem saldo em estoque. | row action |
| `harvest_in_use` | A safra já foi usada em movimentos e não pode ser apagada. | row action |
| `product_has_stock` | O produto ainda tem saldo em estoque. | row action |
| `product_in_use` | O produto já foi usado em movimentos e não pode ser apagado. | row action |
| `movement_not_reversible` | Este movimento não pode ser estornado. | row action |
| `companies_not_same_owner` | Só é possível transferir entre empresas do mesmo dono (mesmo CPF ou raiz de CNPJ). | destination company |
| `name_in_use` (product, harvest) | Já existe um produto / uma safra com este nome. | name |
| `ticket_not_repostable` | Só é possível relançar um ticket rejeitado ou desfeito. | row action |
| `ticket_not_posted` | Só é possível desfazer um ticket lançado no estoque. | row action |
| `ticket_in_stock` | Desfaça o lançamento do ticket no estoque antes de excluí-lo. (for corrections, the weighing doc: "Desfaça o lançamento do ticket no estoque antes de corrigir este campo.") | row action |
| `invalid_responsible` | O responsável precisa ser membro da empresa com acesso aos tickets. | responsible |
| `scale_has_tickets` | A balança tem tickets e não pode ser apagada. | row action |
| `product_not_in_kilograms` | O produto precisa ser medido em quilos. | product |
| `ticket_conflict` | Este ticket já foi enviado com outros dados. | none (integration only) |
| `name_in_use` (scale, account, category) | Já existe uma balança / conta / categoria com este nome. | name |
| `category_kind_mismatch` | A categoria não é do tipo certo (despesa ou receita). | category |
| `account_has_balance` | A conta ainda tem saldo. | row action |
| `account_has_transactions` | A conta tem lançamentos e não pode ser apagada. | row action |
| `transaction_before_opening` | A data é anterior à abertura da conta. | date |
| `transaction_from_settlement` | Este lançamento veio de uma baixa: estorne a baixa. | row action |
| `title_total_fixed` | O total deste título vem da operação e não pode mudar. | total |
| `title_generated` | Este título foi gerado por uma operação e não pode ser excluído. | row action |
| `title_has_settlements` | O título já tem baixas. Estorne-as antes. | row action |
| `settlement_exceeds_installment` | O valor passa do que a parcela ainda deve. | amount |
| `settlement_total_not_positive` | O valor da baixa, com juros e desconto, precisa ser maior que zero. | amount |
| `fixation_exceeds_delivered` | A quantidade passa do que foi entregue e ainda não foi fixado. (**provisional**, #29) | quantity |
| `contract_has_unfixed_grain` | O contrato ainda tem grão entregue a fixar. Fixe o restante ou estorne as entregas antes de encerrar. (**provisional**, #29) | close dialog |
| `contract_harvest_mismatch` | A safra da compra ou da venda não é a safra do contrato. | harvest |
| `purge_already_scheduled` (own account) | Sua conta já está marcada para ser apagada. (provisional, party Pending 2) | toast |
| `purchase_not_pending` / `sale_not_pending` | Só é possível alterar uma compra / venda pendente. | top alert |
| `installments_total_mismatch` | A soma das parcelas é diferente do valor total. | installments |
| `product_is_grain` | Compras de insumo não aceitam produtos da categoria Grãos. | product |
| `product_not_grain` | Este produto não é da categoria Grãos. | product |
| `board_price_not_in_effect` | Esta lousa não estava em vigor nessa data. | board price |
| `board_price_in_use` | Esta lousa já foi usada em compras ou vendas. | row action |
| `system_category` | Categorias do sistema não podem ser excluídas. | row action |
| `category_in_use` | A categoria está em uso. | row action |
| `harvest_crop_mismatch` | A safra não é da cultura do produto. | harvest |
| `withdrawal_not_open` | Esta retirada foi cancelada ou desfeita e não pode mudar. | top alert |
| Ticket stock rejections (shown on the ticket, from `stock_rejection`; `insufficient_stock` only for products outside Grãos since #32, and old rejections of grain tickets until reposted): `insufficient_stock`, `product_not_found`, `product_unit_not_kilogram`, `owner_not_found`, `harvest_not_found`, `invalid_quantity`, `counterparty_not_found` | `invalid_quantity`: A quantidade do ticket é inválida. `counterparty_not_found`: O cliente do ticket não está cadastrado nesta empresa. The others have no text yet (Q2). | ticket detail |
| Company scheduled purge banner | Esta empresa será apagada em {dd/MM/yyyy} às {HH:mm}. | banner |
| Own account scheduled purge banner | Sua conta será apagada em {dd/MM/yyyy} às {HH:mm}. (**provisional**, `screens/party/account-purge.md`) | banner |
| `invalid` (kernel) | "Informe o nome." is an example; other field messages come from the API | field |

Missing and needed before screens ship: texts of `unauthenticated`, `forbidden`, `not_found`, `conflict`, `bad_request`, `gateway_error`, `company_required` (they exist in the API as `ErrorBody` messages, but the docs do not state them), and the stock rejection texts above (Q2).

### 7.4 Rules for mapping new codes

1. Screen specs list every code the screen can receive with its placement (field, top alert, or toast).
2. A code the screen does not list falls back to: top `Alert` for 422 in forms, toast elsewhere, always with the API's `message`.
3. A code never changes what the screen does beyond display (no business logic keyed on `message`); logic keys on `code` and `status` only.
4. Screens must not show `code`, `field`, stack, or status numbers to users, except the request id on 500 and route errors.

## 8. Voice and tone (pt-BR)

- **Language of the business**, never IT: saca (not "unidade de 60 kg"), lousa, safra, ticket, baixa, estorno, retirada, dono, parceiro, empresa (never "companhia"), cerealista/fazenda, saldo, movimento, entrada, saída, perda, ajuste, transferência, conta a pagar/receber, parcela, vencimento. Avoid: "registro" for a business record when a business word exists, "entidade", "payload", "token", "request", "sessão expirada" (say "Entre de novo"), "ID".
- **Short and direct**: verbs in the infinitive on buttons ("Registrar compra", "Salvar", "Estornar", "Vincular"); titles are nouns ("Movimentos"). Sentences up to ~15 words. No exclamation marks, no "Oops", no blame ("você errou"). Respectful "você".
- **Say what to do**: errors give the next step ("Informe o nome.", "Escolha uma safra."). Rule errors keep the API's text.
- **Numbers and dates** in pt-BR formats (5.9). Singular/plural handled ("1 ticket", "2 tickets"). Gender agreed with the noun ("Nenhuma safra", "Nenhum produto").
- **Confirmations** name the thing ("Excluir o produto Milho?").
- **Success** in the past participle, short: "Compra registrada."
- **Empty states** explain value and next step in one line.
- Forbidden: emojis in UI texts, all-caps (except data like plates and "ISENTO"), placeholder text as label.
- Glossary words follow the module docs: *Dono*/*Restringido* for roles; *Chave de integração*; *Código de acesso* (login code); *Sair de todos os dispositivos*; *Código da balança* for the scale's own ids ("Código na balança"), *Código do ticket* for `scale_code`; *Situação no estoque* for `stock_status`; *Relançar*, *Desfazer lançamento* for repost/revert; *Safra*, *Sem safra*; *Estoque próprio* for company's own stock; *Saldo*; *Custo médio*.

## 9. Accessibility (WCAG 2.2 AA)

- **Contrast**: tokens above target 4.5:1 for text and 3:1 for UI; verify each light/dark pair with axe in e2e (rule `color-contrast`). `muted-foreground` on `background` and on `muted` must pass.
- **Keyboard**: everything operable by keyboard; logical tab order; no keyboard traps (Radix handles dialogs); skip link; visible focus ring (2.4.7, 2.4.11 focus not obscured: sticky headers and bottom bars must not cover the focused element, use `scroll-padding`).
- **Targets (2.5.8)**: 24x24 px minimum everywhere, 44 px on `base`/`md`.
- **Labels**: every input has a visible `<label>`; icon buttons have `aria-label`; tables have captions and header scopes.
- **Errors (3.3.1, 3.3.3)**: text + icon, `aria-invalid`, `aria-describedby`, error summary focus for long forms, live-region announcement of toasts (`role="status"`) and blocking errors (`role="alert"`).
- **Not color alone (1.4.1)**: status always icon + text; required/optional in text; money sign explicit.
- **Redundant entry (3.3.7)**: do not ask the same data twice in a flow; filters persist in the URL; a rejected form keeps the typed values.
- **Consistent help (3.2.6)** and **accessible authentication (3.3.8)**: the access code input allows paste and `autocomplete="one-time-code"`; no cognitive tests; "Reenviar código" in the same place on every code screen.
- **Motion**: respect `prefers-reduced-motion` (no spinner animation substitutes: show static icon plus text); no auto-playing animation longer than 5 s.
- **Zoom/reflow**: usable at 200 % zoom and 320 CSS px without horizontal scrolling of the page (tables scroll inside their container).
- **Language**: `<html lang="pt-BR">`; dynamic content with other languages marked.
- **Headings**: one `h1` per page (the page title); sections `h2`.
- **Screen reader text for numbers**: units written out in `sr-only` where the symbol is ambiguous ("quilos", "sacas", "reais").
- **Tests**: `@axe-core/playwright` on each screen in light and dark, at 360 px and 1280 px.

## 10. Responsive rules summary

| Element | `base` (360) | `md` (768, tablet) | `lg`+ |
|---|---|---|---|
| Sidebar | offcanvas `Sheet` | icon rail, expands over content | full, collapsible |
| Page padding | `p-4` | `p-6` | `p-6`, max width `max-w-screen-2xl` |
| Lists | cards | table, secondary columns hidden | full table |
| Filters | "Filtros" `Sheet` (bottom) | "Filtros" `Sheet` (right) or inline when it fits | inline |
| Forms | 1 column, fixed bottom action bar | 1 or 2 columns | 2 columns where useful |
| Dialogs | bottom `Drawer` | centered `Dialog` | centered `Dialog` |
| Detail | stacked cards, tabs scroll horizontally | two columns | two columns plus side `Sheet` |
| Pagination | prev/next + "{page} de {pages}" | + per-page | full |
| Touch target | 44 px | 44 px | 32 to 40 px |

Scale and stock screens: designed and tested at 768x1024 and 1024x768 (tablet in landscape); ticket status and the primary action (relançar, desfazer) are reachable without hover. Field screens at 360x640: no horizontal scroll, one primary action, numeric keyboards (`inputmode="decimal"`/`"numeric"`) on quantity fields, large quantity text (`text-lg`).

## 11. Auth and public screens (shell-less)

Specs: `screens/auth/login.md`, `screens/auth/sign-up.md`. Pattern: centered `Card` (max 28rem) on `background`, logo, title, one form. Login: contact field (e-mail or phone, one input, detects the type) then `InputOTP` for the 6-digit code ("Enviamos um código para {destino mascarado}. Vale por 10 minutos."), "Reenviar código" (disabled with a countdown; the API limits 1 per minute and 5 per hour but always answers 202 with the same body, so the UI never says whether the contact exists). Sign-up asks name, e-mail, phone, CPF/CNPJ, and where to receive the code (E-mail or WhatsApp, `RadioGroup`). Rate limit state: 7.2.

## 12. Open questions

See the report; each is tracked here for frontend-dev:

- Q1. How the frontend learns the member's permissions to filter the menu. **Answered:** `GET /me/membership` returns the role and the effective permissions (dashboard-contract section 3); gate by permission only, never by company kind.
- Q2. Texts for the ticket stock rejection codes and generic API errors.
- Q3. Average cost unit/rounding in `GET /stock-balances`.
- Q4. Where "sacas" are the primary unit.
- Q5. Notification area in the header.
- Q6. Dark mode in v1.

The menu uses the effective permissions of `GET /me/membership` (3.2). Q4 stays open: kg is primary on tickets and stock, sacas secondary for grain (the dashboard shows sacas and tons by decision, 17.1).

Slice 0 screen specs (`screens/auth/`, `screens/party/`) add the questions below. Each has options and a recommendation; the user's answer updates the spec named in brackets.

- Q7. Terms of use and privacy policy acceptance at sign-up [sign-up]. Options: (a) none now; (b) a required checkbox with links. Recommend (b) before launch (LGPD), but it needs the texts and a stored consent field in the API; left out of the spec until decided.
- Q8. "Excluir minha conta": `DELETE /me` (soft) or `POST /me/purge` (hard) [my-account]. Options: (a) soft only; (b) hard only; (c) both. Recommend (b) behind a typed confirmation, because a user asking to leave expects their personal data gone (LGPD); the spec is written for (b) and says where it changes. **Settled (2026-11-22, board question 7):** the purge, with a code and 24 hours to cancel (`screens/party/account-purge.md`); whether to offer `DELETE /me` too is Q52.
- Q9. `POST /members` (add member, feature add-member) is not in `openapi.json` yet [members]. The body is assumed from the party doc: `contact`, `role`, `permissions`. The add screen is specified but ships when the endpoint exists.
- Q10. Own permissions and the permission catalog [members, integration-keys; same as Q1]. Options: (a) `GET /companies` items gain `permissions`; (b) a `GET /me/membership` for the active company; (c) the permissions inside `GET /company`. And a `GET /permissions` with the catalog, so the checklist never drifts from the backend. Recommend (a) plus the catalog endpoint. **Answered in part:** the own permissions come from `GET /me/membership` (option b, effective set); buttons are hidden by those permissions and a 403 still becomes a toast. The catalog endpoint (`GET /permissions`) is not part of that work: the checklist keeps the static label table in `members.md`.
- Q11. Nobody owns a "Empresa" settings screen yet (`/configuracoes/empresa`: rename, remove the company, request its purge) [company-choose-create, removed-companies]. Recommend one more spec, since "removed companies" is only reachable after the company is removed.
- Q12. Removed companies and their purge: `GET /companies?removed=true`, `POST /companies/{id}/purge`, `/purge/cancel`, `POST /auth/company-purge-confirmations` are not in `openapi.json` (slice #14/#22) [removed-companies]. Also needed: each list item carrying its purge request (`id`, `status`, `purge_at`), and where the owner downloads the .zip. The screen is specified on these assumptions.
- Q13. The partner's address needs the IBGE city code (`city_code`, 7 digits) [partners]. Options: (a) the user types it; (b) the browser looks up the CEP in a public service (ViaCEP) and fills the address and the code; (c) the API offers a CEP lookup. Recommend (c); the spec uses (a) with a help link until then.
- Q14. Purge of a partner or a member from the screen [partners, members]. The API lists only records not removed, so a removed record can't be found to be purged. Options: (a) offer "Apagar definitivamente" (owner only, typed confirmation) on active records; (b) omit until a "removidos" view exists. Recommend (b) for members (no personal data of their own) and (a) for partners (LGPD erasure); the specs follow this.
- Q15. A member without `member:read` can't find their own membership id, so they can't leave the company [members]. Recommend an endpoint to leave the active company (for example `DELETE /me/membership`); until then "Sair da empresa" exists only on the members screen.
- Q16. Contact change bodies [my-account]: the docs say "the new contact and the code" without field names. Assumed `POST /me/contact-changes {email}` or `{phone}` and `POST /auth/contact-changes {contact, code}`. The endpoints are not in `openapi.json` yet (slice #2).
- Q17. Text of `invalid_code` is not given in the docs [login, sign-up, my-account, removed-companies]; shown as the API sends it (extends Q2).
- Q18. `PATCH /partners/{id}` can't clear the address or the state registration (a `null` is "unchanged" in a partial update) [partners]. The form offers no way to remove them until the API says how. Also: the list order is newest first; clerks usually look for a name, so alphabetical may be better (backend).

Wave 1 screen specs (`screens/inventory/`, `screens/audit/`, `screens/notification/`) add:

- Q19. Names by ids [movements, balances, harvests, movement form, change records]. The stock responses carry only `product_id`, `owner_id`, `harvest_id`, and `GET /partners`, `/products`, `/harvests` have no `ids` filter. Options: (a) an `ids` filter on those lists (one call per page and resource); (b) names inside the stock responses; (c) the frontend calls `GET /{resource}/{id}` per distinct id (up to ~40 calls per page, cached). Recommend (a). **Answered (a), on main:** `GET /partners?ids=`, `/products?ids=`, `/harvests?ids=` (at most 100, removed records included with `deleted_at`). The per-id workaround is gone; `useEntityNames` (14.1) makes one call per resource and page.
- Q20. Catalog of product categories, sub-items, and allowed units [products, harvests, balances]: an endpoint (e.g. `GET /product-categories`) so the static `lib/product-categories.ts` never drifts. Recommend the endpoint; until then the static table.
- Q21. Product list order: newest first today; alphabetical may serve the clerk better [products] (same as Q18 for partners).
- Q22. Purge of products and harvests from the screen [products, harvests]: the API offers it (owner only, never used in a movement), but the lists don't show removed records. Options: (a) offer "Apagar definitivamente" on active records never used; (b) omit. Recommend (b): they hold no personal data, and a soft removal is enough.
- Q23. Filter "Estoque próprio" only [movements, balances]: `owner_id` empty means any owner; there is no value for "owner is null". Recommend a filter value (e.g. `owner=own`). **Answered:** `own_stock=true` on `GET /movements` and `GET /stock-balances` (422 together with `owner_id`). The option can be shown; `movements.md` and `balances.md` still say "hidden" and need this update.
- Q24. Whether a movement was reversed, per row [movements]: the list can't show "Estornado" without one extra query per row. Recommend a `reversed_by` (id or null) in `MovementData`. **Answered:** `MovementData.reversed_by` is on main; the list can show "Estornado" per row (`movements.md` to update).
- Q25. `cost` on a manual entry or adjustment increase outside grain [movement form]: required (0 allowed), or optional meaning 0? The form treats it as required with 0 allowed. **Answered:** decided by the user (2026-11-22), built in wave 3.
- Q26. Totals of a filtered list (balances, later finance) [balances]: the API returns pages only; a "Total do filtro" needs a sum in `meta`. Only "Total da página" with a single product until then. **Answered (planned, slice A1):** `GET /stock-balances/totals` with the list's filters and a required `product_id` returns `quantity`, `value`, `count`; the balances screen shows "Total do filtro" when the product filter is set. Finance lists: not asked yet.
- Q27. Actor and record names in the audit [change records, request records]: actors are ids; names come from `GET /members` (needs `member:read`) and `GET /integration-keys` (needs `integration_key:read`), and former members aren't listed. Recommend the audit responses carry `actor_name` (as recorded, anonymized with the rest). **Answered:** `actor_name` in `ChangeRecordData` and `RequestRecordData`, resolved when read; `null` for a purged user or `System` (then "Ex-membro", no short id needed). The `GET /members` lookup is gone.
- Q28. Request record by `request_id` [audit]: `GET /request-records` has no `request_id` filter, so a change record can't link to its request. Recommend adding it. **Answered:** `request_id` filter on `GET /request-records` and on `GET /change-records`.
- Q29. Status class filter in request records ("any refusal", "any error") [request records]: the API filters one exact status. Recommend a `status_class` filter or a range; until then single statuses.
- Q30. Messages are plain text [notification]: a branded HTML e-mail, and a "Mensagens enviadas" history screen for owners (deliveries hold personal data; board question 14) are not designed. Recommend neither for now.

Wave 2 screen specs add, for weighing (`screens/weighing/`):

- Q31. Purge of a ticket from the screen [tickets]. It frees the `external_id`, so the scale can send the ticket again (a removed one can't come back). Options: (a) "Apagar definitivamente" for the owner on tickets not in the stock, typed confirmation; (b) omit. Recommend (a): it is the only way to receive a ticket again after a mistaken removal. The spec is written for (a).
- Q32. Ticket list filters `third_party` and `corrected`, and the "Corrigir ticket" action, are in the module doc but not in the API of wave 2 (they come with #7 and #8). The spec reserves their place; their screens come with those features.
- Q33. Linking several scale codes at once (e.g. "MARCO" and "MARCO ANTONIO" to one partner) [scale codes]. The API links one alias per request. Recommend keeping one at a time, with the keyboard flow that jumps to the next unlinked code; a bulk endpoint only if users ask.
- Q34. Prefilling a new integration key from the scale screen (name "Automação {balança}", permissions `ticket:create` and `scale:read`) [scales, integration keys]. Recommend query parameters on `/configuracoes/chaves/nova` (no secret involved); needs a line in `integration-keys.md`.
- Q35. Choosing a scale's responsible without `member:read` [scales]: the member list can't be read. Recommend a members lookup for this purpose limited to name and id (or accept that only owners set up scales).

For finance (`screens/finance/`):

- Q40. Enum fields typed as plain `string` in `openapi.json` (`kind`, `status`, `origin`, `direction`, `terms`, `method`, installment `status`) [all finance; weighing's `direction`, `stock_status`, `partner_type` too]. The generated types lose the unions. Recommend `ToSchema` enums, as `MovementKind` already is. **Answered:** every closed set is a `ToSchema` enum on main; `subcategory`, `RequestRecordData.method`, `ChangeRecordData.action`/`entity` stay `string` on purpose (open sets).
- Q41. Does `GET /titles?status=open` include partially settled and overdue titles? [titles] Options: (a) `open` = anything not fully settled; (b) only titles with nothing settled. Recommend (a); the default filter "Em aberto" assumes it. **Answered (a):** `open` includes partial and overdue; installments are `open` / `partial` / `settled` plus the `overdue` boolean.
- Q42. Title data outside the title screens [settlements, transactions]: `SettlementData` has only `title_id`. Options: (a) an `ids` filter on `GET /titles`; (b) `title_description`, `partner_id`, `kind` inside `SettlementData`. Recommend (b). **Answered in part:** `SettlementData.direction` is on main (the sign of a baixa no longer needs the title). `GET /titles?ids=` (at most 100, titles not removed, `title:read`) is planned in slice A2 and is **not built yet**; titles keep per-id `GET /titles/{id}` until it is.
- Q43. Category of a baixa's transaction [accounts]: null for `origin=settlement`, so statements can't show it and the category filter misses baixas. Recommend the API resolve it from the title. **Answered:** `TransactionData.category_id` resolves the title's category for `origin = settlement`, and the `category_id` filter matches them (`accounts.md` to update: no more `–`).
- Q44. Finding an operation's title [purchases, sales, withdrawals, freights, input purchases, titles]: `GET /titles` has `origin` without `origin_id`. Options: (a) an `origin_id` filter; (b) `title_id` in each operation. Recommend (a). **Answered (a):** `GET /titles?origin=&origin_id=`; the operation screens can open the title directly (`finance/README.md` to update).
- Q45. Statement with a running balance per transaction [accounts]. Recommend later, with reconciliation. Not designed. **Not an API gap:** a backlog feature.
- Q46. A sale's `source` (`exit` / `transfer`) is not exposed [sales]: the UI can't tell "aguardando lousa" from "falta o preço". Recommend `source` (or a waiting flag) in `SaleData`. **Answered:** `SaleData.source` (`exit` / `transfer`) and `occurred_at` (`sales.md` to update).
- Q47. Why a purchase was canceled [purchases]: the `PurchaseRejected` code isn't returned. Recommend `cancel_reason` in `PurchaseData`. **Answered:** `PurchaseData.rejection_code`; texts approved (U4); "any other": "A compra foi cancelada por uma regra do estoque. Confira o saldo do produtor." Still out of `compras.csv` until the user lifts it.

Own account purge (`screens/party/account-purge.md`) and the purchase contract a fixar (#29, `screens/finance/purchase-to-be-fixed.md`) add:

- Q52. Offer `DELETE /me` (remove without a code, data kept) beside the purge [account-purge]. Options: (a) no, only the purge; (b) both, "Desativar conta" and "Apagar minha conta". Recommend (a): a user who leaves expects their data gone, and two buttons confuse; the spec is written for (a).
- Q53. Own account purge API [account-purge]: `POST /me/purge` today deletes at once (200, no body); the flow needs it to take `{ channel }` and answer 202 with the request (`id`, `status`, `channel`), plus `POST /auth/user-purge-confirmations { purge_request_id, code }`, `POST /me/purge/cancel`, and `purge_request` (`id`, `status`, `purge_at`) in `UserData` of `GET /me` (the party doc says `get` returns it; `openapi.json` doesn't have it). Also: a user's purge expires their company exports not downloaded yet (`data_export`); should step 1 warn about it when they have one? Recommend a line only when `GET /me` says so (needs a flag); left out until decided.
- Q54. Contract screens of #10 (register and edit form, sale contracts, sale fixations, contract links and margin) have no spec [purchase-to-be-fixed]. Recommend one spec for #10 next; #29's spec defines the purchase-contract columns, figures, actions, and the two form fields it adds.
- Q55. No contract or fixation endpoint is in `openapi.json` (`/contracts`, `/contracts/{id}`, `/contracts/{id}/close`, `/fixations`, `/fixations/{id}`, `/contract-links`) [purchase-to-be-fixed]. Shapes assumed from the finance doc; `ContractData` needs `purchase_fixation_rule`, `fixation_deadline`, `delivered`, `fixed`, `to_fix`, `average_fixed_price`, `fixation_overdue`, `closed_at`, typed enums (Q40).
- Q56. Fields and filters for #29 [purchase-to-be-fixed, purchases]: `GET /purchases?contract_id`; `contract_id` in `RegisterPurchaseBody`; `fixation_id` in `PurchaseItemData`; in `FixationData` the lousa entry (`board_price_id`, `board_price`), `premium`, `value`, `establishment_id`, the payable's `title_id` and whether it has a settlement (to show "Desfazer fixação" only when allowed); the rule code for a fixation on a closed or removed contract (AC-14).
- Q57. Another lousa entry of the same day in a fixation [purchase-to-be-fixed]. The finance doc chooses the entry "as for a purchase's date", so the clerk may name an earlier entry of the day (the producer called at 11:00, registered at 15:00). Options: (a) the entry in effect, read-only, with "Usar outra lousa deste dia" when the day has several; (b) only the entry in effect. Recommend (a); the spec is written for it.
- Q48. Default account in "Dar baixa" [settlements]. **User question U-A, open** (design-api-gaps section 3). The API has nothing for a default. Options: (a) none, the clerk picks every time; (b) the browser remembers the last account used on that computer (no API change; lost when browser data is cleared; an exception to the 5.2 rule that defaults come from the API or the URL); (c) a per-user default kept by the API (a new stored preference). Backend recommends (b); the earlier design recommendation was (a). `settlements.md` stays on (a) until the user answers.
- Q49. Purge of titles and accounts [titles, accounts]. **API covered, screen decision U-B open:** `POST /accounts/{id}/purge` (owner, account without transactions) and `POST /titles/{id}/purge` (owner, manual title without baixas) exist. Options: (a) offer both, owner only, typed confirmation; (b) accounts only, titles keep "Excluir"; (c) neither. Recommend (b). `titles.md` and `accounts.md` stay as they are until the user answers.
- Q50. Which column `GET /freights?from&to` filters [freights]. **Answered (U3):** `created_at`, no trip date for now; the spec's assumption holds.
- Q51. Route and menu for finance settings [settings]: not in 3.2. **Answered:** `GET /finance/settings` (any member) and `PATCH /finance/settings` (owner). The route `/financeiro/configuracoes` (Financeiro > Configurações, shown when `role` is `owner` in `GET /me/membership`) is recommended and still to be added to the 3.2 table when the screen is built.

## 13. Patterns added by the slice 0 screens

### 13.1 Routes (assumed, awaiting the user's approval: see A2 below)

| Route | Screen | Group |
|---|---|---|
| `/entrar`, `/cadastro`, `/confirmar` | login, sign-up, sign-up code | `(public)` |
| `/empresas/nova` | create company (also the first screen of a user with no company) | `(app)` without sidebar |
| `/parceiros` | partners | `(app)` |
| `/configuracoes/membros`, `/configuracoes/membros/novo`, `/configuracoes/membros/[id]` | members | `(app)` |
| `/configuracoes/chaves`, `/configuracoes/chaves/nova`, `/configuracoes/chaves/[id]` | integration keys | `(app)` |
| `/conta`, `/conta/sessoes`, `/conta/empresas-apagadas` | my account (with the own account purge, `party/account-purge.md`), sessions, removed companies | `(app)`, no active company needed |

- **A1 (answered, = Q1/Q10):** the frontend reads `role` and the effective `permissions` of the active company from `GET /me/membership`. Screens say "if the user can X" for that: hidden when the permission is missing; a 403 still becomes a toast.
- **A2 (assumption):** the pt-BR paths above.
- `/empresas/nova` and `/conta/*` use the **account layout**: header with logo, company switcher when the user has companies, and user menu, but no sidebar. They work without an active company.

### 13.2 `CodeStep` (shared component)

One component for every "type the 6-digit code" step: login, sign-up, contact change, company purge. Rules:

- `InputOTP` with 6 slots, `inputmode="numeric"`, `autocomplete="one-time-code"`, paste allowed, visible `<label>` "Código de 6 dígitos", slots at least 44 px wide.
- Help under it: "Enviamos um código para {destino mascarado}. Vale por 10 minutos."
- Auto-submits on the 6th digit; while the request runs the slots are read-only and a line "Confirmando..." (`aria-live="polite"`) shows. No submit button is needed; a "Confirmar" button still exists for keyboard users who prefer it (disabled until 6 digits).
- `invalid_code` (422): the API's message under the slots with the alert icon (`role="alert"`), slots cleared, focus on the first slot.
- "Reenviar código": `Button variant="link"` just under the slots, disabled for 60 s after each send with the text "Reenviar em 0:45" (the countdown is not announced every second; announce only when it becomes available: "Você já pode reenviar o código."). After a resend: toast "Código reenviado." The UI never says whether a destination exists or whether the limit of 5 per hour was hit (the API answers 202 either way): the help text "Não chegou? Confira o contato digitado e espere alguns minutos." appears after the first resend.
- A "Voltar" link goes to the previous step.
- Masked destination (`maskContact`): e-mail shows the first character and the domain (`a•••@gmail.com`); phone shows the DDD and the last four digits (`(14) •••••-9999`).

### 13.3 Secrets and sensitive data in the browser

- Codes, integration keys, and session data are never put in the URL, `localStorage`, `sessionStorage`, or the TanStack Query cache. State handed from one auth step to the next (contact, channel) lives in memory (a small store); a reload returns to the first step.
- An integration key shown once is kept in component state only (`gcTime: 0` for its mutation) and cleared when the user leaves the page.

### 13.4 Partner type labels

`customer` Cliente, `producer` Produtor, `carrier` Transportadora, `grain_merchant` Cerealista, `driver` Motorista (from the kernel glossary). Shown as `Badge variant="secondary"`, text only (no status color).

### 13.5 Permission checklist (extends 5.8)

`PermissionMatrix` component, shared by members and integration keys; its label table is in `screens/party/members.md` section "Permission labels". Rows by resource, columns Ver, Criar, Editar, Excluir; cards by module, hidden for modules the active company's kind doesn't serve. A card header has "Marcar tudo" (only the boxes the editor may grant). Disabled boxes for permissions the editor doesn't hold carry the help "Você não tem esta permissão." through `aria-describedby`. On `base`, each resource is a row with its four boxes as a labelled group (`fieldset` with `legend`), never a wide table.

## 14. Patterns added by the wave 1 screens

### 14.1 Names of related records (`useEntityNames`)

Stock and audit responses carry ids. One shared hook, `useEntityNames({ products, partners, harvests, companies })`, takes the distinct ids of the visible page, fetches what it doesn't have with **one call per resource and page**: `GET /partners?ids=`, `GET /products?ids=`, `GET /harvests?ids=` (comma-separated, at most 100; Q19 answered; removed records come back with `deleted_at`, so a name never goes missing), deduplicated by TanStack Query, `staleTime` 5 min, and returns a lookup. Titles (finance) use `GET /titles?ids=` once it is built (Q42, slice A2); until then per-id `GET /titles/{id}`. Cells render a `Skeleton` while loading and "Não encontrado" (muted) when the record is gone; never the raw id. Ids of another company (transfer destination lines) are not resolved.

### 14.2 Period filter (`PeriodFilter`)

Two `DateInput`s "De" and "Até" plus a presets `Select` (Hoje, 7 dias, Este mês, Mês passado, Todos os períodos). Sent as the API's `[from, to)`: `from` = De at 00:00 `-03:00`, `to` = the day after Até at 00:00 `-03:00`. "Até" before "De": "A data final deve ser depois da inicial." A default period shows as a chip and in the empty state ("Nenhum movimento neste mês" + "Ver todos os períodos"). Defaults: movements Este mês; change records 7 dias; request records Hoje.

### 14.3 Stock labels

Movement kinds, transfer purposes, origins, "Estoque próprio", "Sem safra": `screens/inventory/movements.md`, in `lib/inventory-labels.ts`. Categories, sub-items, crops, units: `screens/inventory/products.md`, in `lib/product-categories.ts`. Kind badges are outline + icon (a classification, not a status); "Estornado" and "Estorno" are muted with `Undo2` (6.3).

### 14.4 Audit labels

Actor, verb, entity, field, and route labels: `screens/audit/change-records.md` and `request-records.md`, in `lib/audit-labels.ts` and `lib/audit-routes.ts`, each with a unit test that fails on a missing label. The audit screens are the only ones that show codes (in a "Detalhes técnicos" block) and HTTP statuses.

### 14.5 Routes added (assumed, A2)

| Route | Screen |
|---|---|
| `/estoque/saldos` | balances |
| `/estoque/movimentos` (`?movimento=<id>` detail), `/estoque/movimentos/novo` | movements, movement form |
| `/estoque/produtos` | products |
| `/estoque/safras`, `/estoque/safras/[id]` | harvests |
| `/auditoria/alteracoes` (`?registro=<id>`), `/auditoria/requisicoes` (`?registro=<id>`) | change records, request records |

## 15. Patterns added by the wave 2 screens

### 15.1 `PeriodFilter` date mode

Finance filters on date columns (`occurred_on`, `due_on`, `settled_on`, `purchased_on`, `sold_on`, `withdrawn_on`, the report) are `YYYY-MM-DD`, both inclusive: `from` = De, `to` = Até, no +1 day. Same presets and chips as 14.2. The date-time mode of 14.2 stays for tickets, movements, audit, `effective_at`, and freights.

### 15.2 Installments editor

One component for titles, purchases, and input purchases: a generator (total, number of installments, first due date, interval in days) splits the cents evenly with the remainder on the last; below it an editable table of due date and amount with a live sum against the expected total. Sent sorted by due date.

### 15.3 Value preview

Live "Valor estimado" wherever a quantity meets a price, with the API's rule (grams × price per saca / 60.000, or rate × measure for freight), integer math, half up, `aria-live="polite"`. The API's `value` wins after saving.

### 15.4 Operations follow the stock

Sales and withdrawals have no create action; purchases, sales, and withdrawals are never removed. Every detail shows how to undo (the movement's estorno, and "estorne a baixa primeiro" when the title has baixas). The `reverted` status explains that the title was kept and links to it.

### 15.5 Finance status labels

Commercial: Pendente / Com preço / Cancelada / Desfeita, com baixa. Installments: Em aberto / Parcial / Paga or Recebida / Vencida. Defined in `screens/finance/README.md`; extends 6.3.

### 15.6 Asynchronous follow-up

Whenever the screen waits for another module (a ticket going to the stock, a purchase's transfer, an input purchase's entries), it polls every 5 s while a visible record is in a transient state, with an info line saying what is happening ("Lançando no estoque...", "Movendo o grão no estoque..."), and stops when none is (tickets: until the state leaves `requested`/`reversal_requested`; finance: up to 1 minute). Same idea as the 5.6 asynchronous estorno.

### 15.7 Scale names versus system names

On tickets, the names are the scale's, as sent ("MARCO", "MILHO"), labelled "(balança)" in column headers; the system's partner or product appears only through a linked code (`AliasLinkDialog`, `screens/weighing/scale-codes.md`, shared with the ticket detail). Linking never rewrites a ticket.

### 15.8 Routes added (assumed, A2)

| Route | Screen |
|---|---|
| `/balanca/tickets` (`?ticket=<id>`), `/balanca/codigos` (`?aba=`), `/balanca/balancas` (`?balanca=<id>`) | weighing |
| `/financeiro/...` | see `screens/finance/README.md` |

## 16. Patterns added by the own account purge and #29

### 16.1 Purge flows

The own account purge follows the company purge: a request with the channel, the shared `CodeStep`, then 24 hours with a non-dismissible banner and "Cancelar exclusão". The request id lives in memory only (13.3).

### 16.2 Read-only computed prices

Where a price is computed by a rule and never typed (a purchase fixation: the lousa plus the contract's adicional), each part is read-only text with a lock icon, the result is live, and the help says "Não pode ser digitado." No `MoneyInput` appears for it.

### 16.3 `ContractFigures`

The contract's quantities (Contratado, Entregue, Fixado, A fixar, Falta entregar) and prices (Preço médio fixado, Valor fixado) in one component, full in the detail and compact in lists and dialogs; "A fixar" is the main number. Defined in `screens/finance/purchase-to-be-fixed.md`.

### 16.4 Routes added (assumed, A2)

| Route | Screen |
|---|---|
| `/financeiro/contratos` (`?tipo=compra`, `?prazo_vencido=1`), `/financeiro/contratos/[id]` (`?fixar=1`) | purchase contracts a fixar (#29); the rest of contracts with #10 |

## 17. Patterns added by the home dashboard (#27)

Spec: `screens/home/dashboard.md`.

### 17.1 Dashboard card (`DashboardCard`)

A `Card` that is a `section` with an `h2` title, one of five types (number, list, bar, pie, formula), each with the same state set: loading `Skeleton`, data, empty (the source's text), error ("Não foi possível carregar este dado." + "Tentar de novo"), metric gone ("Este dado não existe mais." + "Remover card"). A card whose source the member can't read is **not rendered** (no locked placeholder). Numbers: sacas with one decimal and scale weights in tons with one decimal (an exception to 5.9, by decision), money in R$ with two, units written out for screen readers.

### 17.2 Metric registry (`lib/dashboard-metrics.ts`)

One table of metric keys (labels, unit, format, permission, summary field, hint, link, product or account dimension). The backend stores keys without interpreting them, so a new metric is a frontend change; a key is never renamed or reused. Registry labels are the default card titles.

### 17.3 Grid and edit mode

12 columns, 16 px gap, row 72 px on `lg`; 6 columns derived on `md`; 1 column on `base`; only the 12-column layout is stored. Edit mode works on a local draft saved with one `PUT` and a version (409 `dashboard_changed` shows an `Alert` with "Recarregar"). **Every drag or resize has a menu equivalent** (WCAG 2.5.7), which is also the only way on `base` and `md`. Cards of a source the member can't see stay in the stored layout, unrendered.

### 17.4 Owing signal

A negative grain balance never hides inside a net total: where a card shows a product's total or third-party stock and producers owe, a destructive outline `Badge` with `TrendingDown` "Devendo -X sc" accompanies it (proposal Q-N4, awaiting confirmation); the one-product card has its own "Produtores devendo" row, drawn only below 0. Details: `screens/home/dashboard.md` 4.4.

### 17.5 Charts

shadcn `Chart` with `--chart-1` to `--chart-5`. Horizontal bars (up to 4 series, 10 categories), donut (up to 5 slices, "Outros" for the rest, negatives left out with a note). Each chart has `role="img"`, an `aria-label`, and "Ver como tabela". One unit per chart. No time axis.

### 17.6 Routes

| Route | Screen |
|---|---|
| `/` | dashboard (replaces `HomePlaceholder` when slice A ships) |
