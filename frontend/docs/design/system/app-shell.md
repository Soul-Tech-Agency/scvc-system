# App shell (section 3)

## 3. App shell

Four layouts exist. Nothing else is allowed.

| Layout | Used by | Contains |
|---|---|---|
| **Public** | `/entrar`, `/cadastro`, `/confirmar` | brand mark, one centered card |
| **Bare** | `/companhias`, `/companhias/nova`, and `/perfil*` while there is no active company; `/companhias/removidas`, `/companhias/removidas/{id}/apagar`, and `/companhias/exportacoes` always (3.7) | header with brand mark and user menu; no sidebar, no company switcher; the connection banner (3.4) |
| **App** | everything else, with an active company | sidebar, header with company switcher, the bell of notices and user menu, banner slot, content |
| **Admin** | `/admin/*`, the platform admin's area (3.8) | its own sidebar and header (no company switcher), the connection banner only, content; nothing of it is drawn until the admin check passes |

The shell decides which one to render from `GET /me` and the active company: no session is a redirect to `/entrar?retorno={path}`; a session without an active company in a company page opens the picker (`/companhias`).

**On the home screen** (user, 2026-12-24). The system can be installed on a phone or a computer (`src/app/manifest.ts`): it opens at `/`, full screen, with the page's background as the theme color, and its icons are drawn from `src/app/icon.svg`. There is no service worker: nothing is stored to work offline, and signing in and out is the same as in the browser.

### 3.1 App layout

```
+-----------------------------------------------------------------------------+
| [=] [ Cerealista Boa Safra  Cerealista v ]               (bell 3) (LT) Lauro v |  header, h-14
+------------------+----------------------------------------------------------+
|[S] SCVC Sistemas | (banner slot: no connection, company to be erased)        |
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
| [=] [Cerealista     v] (bell)(LT)|
|     [Boa Safra       ]           |  header, h-14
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

A header narrower than 32rem hides the kind of the company and the first name of the user, so the company's name has the room. When the header is narrower than 18rem (large text on a phone) it takes two lines: the menu button, "Abrir o Claude", the bell and the user on the first, the company and the harvest on the second, so the company's name is still seen. Its real height is in `--header-height`; the fields of a form use `scroll-mt-header`, so the header never hides the one that takes the focus. Below 768 px the page also has the bottom bar of 3.9 (`bottom-bar.md`). The `[=]` opens the sidebar as a `Sheet` from the left (shadcn `Sidebar` does this by itself below 768 px). Tapping a link closes it. The sheet's accessible title is "Menu" and its description "Menu de navegação da companhia." (visually hidden, for assistive technology).

### 3.2 Sidebar

`Sidebar` (collapsible `icon`) from shadcn, composed in `AppSidebar` (`components/shared`). `ui/sidebar.tsx` is not edited; the amber marker is applied in `AppSidebar` with a `before:` pseudo-element class on the active `SidebarMenuButton`: `before:absolute before:inset-y-0 before:left-0 before:w-1 before:bg-sidebar-primary`, with `data-[active=true]:font-semibold` on the label. In the icon rail (no label) the same bar and the `aria-current` carry the state, and the tooltip names the item.

- **Initial state:** expanded from 1024 px; icon rail between 768 and 1023 px; sheet below 768 px. The user's choice is kept in the `sidebar_state` cookie (shadcn's own). `Ctrl/Cmd+B` toggles it (shadcn's own shortcut).
- **Header:** the brand mark and `APP_NAME`. In the rail, only the mark.
- **Groups:** `SidebarGroup` with a `SidebarGroupLabel` (sentence case, `text-xs`, `text-muted-foreground`), one per module area. Items are `SidebarMenuButton` with a 20 px icon and a label; in the rail, the label becomes a tooltip.
- **Active item:** the route starts with the item's `href` or with one of its `alsoActiveFor` prefixes. The longest match wins; when two items name the same prefix, the last one the person sees in the menu does ("Rotinas" over "Hoje" on a routine's run).
- **No footer.** The user menu is in the header.
- **Navigation is data**, a registry in `lib/navigation.ts`; each module's specs add rows. A row:

| Field | Meaning |
|---|---|
| `group` | one of the groups below |
| `label` | pt-BR text |
| `href` | pt-BR path |
| `icon` | lucide icon |
| `kinds` | company kinds that see it (`farm`, `grain_merchant`), copied from the module's `COMPANY_KINDS`. A row may be narrower than its group: the row's own `kinds` is the one that counts, and the narrower wins (4) |
| `requires` | the permission that makes it visible (`partner:read`), or none when every member sees it; a list means any one of them is enough; the word `owner` means only an owner sees it (the fiscal profile); the word `employee` means only a member whose account is linked to a current employee of the company (the shell reads `GET /employees/me` once after the first paint, `staleTime` 5 minutes, and on a 404 or an error does not draw the entry, as 3.7 does for the removed companies) |
| `catalog` (optional) | a permission code that must be listed by `GET /permissions` for the row to exist at all, for an owner too: the gate of a module behind a feature flag, whose permissions the API leaves out of the catalog while the flag is off (`Câmeras`, `catalog: 'camera:read'`, `FEATURE_CAMERAS`). The shell reads the catalog once per session (`staleTime` 1 hour; the matrix of 6.10 shares the same query); while it loads, and on an error, the row is not drawn |
| `alsoActiveFor` (optional) | extra route prefixes for which the item is the active one, for pages that belong to it and have another prefix ("Safras" is also active on `/comercial/fechamentos-de-safra`) |

An item shows only when the active company's `kind` is in the row's `kinds` **and** the member is an owner or holds `requires` (any of them, when it is a list); with `requires: employee`, only a linked employee; a row with `catalog` also needs its code in `GET /permissions`. A group with no visible item is not rendered. A page of a row that the company's kind does not serve shows the "not available" state (6.7) when someone opens it by its address.

### 3.3 Header

`h-14`, `border-b`, `bg-background`, sticky. From left to right:

1. `SidebarTrigger` (icon button, `aria-label` "Abrir ou fechar o menu").
2. `CompanySwitcher`, then the "Safra padrão" button (below).
3. Space.
4. "Abrir o Claude" (below), when it applies.
5. The bell, "Avisos" (below).
6. `UserMenu`.

**CompanySwitcher** (`Popover` + `Command`). The trigger is an outline `Button` showing the company name (truncated at 240 px, full name in `title`; in a header narrower than 32rem, which is every phone and a larger screen with large text, in `text-xs` on up to two lines, so that "Cerealista Boa Safra" and "Cerealista Boa Vista" are told apart at 360 px, in a header as high as before; in a header from 18rem to 22rem, a 320 px phone, where a word no longer fits, on one line with an ellipsis and without the `ChevronsUpDown`, which leaves its place to the name) and a `ChevronsUpDown` icon; from 768 px a small neutral `Badge` with the kind ("Fazenda" or "Cerealista") sits between. The popover lists the user's companies (`GET /companies`): name, kind, and the document masked in `text-muted-foreground`; the active one has a `Check`. With more than 5 companies, a search field appears at the top ("Buscar companhia"). A company the user owns, other than the active one, with partners' payment accounts changed in the last 30 days has a `Badge` `warning` under its document, "{n} mudanças em contas de pagamento" ("1 mudança em conta de pagamento"), and the trigger has one with the sum, read as "{n} mudanças em contas de pagamento em outra companhia". Never a partner's name; choosing the company opens it, where the bell tells the rest. `GET /payment-account-changes/companies`, every 60 seconds and on focus, only for who owns another company; when it fails, nothing shows until the next reading. No sound and no toast. At the bottom, after a `Separator`, the item "Criar companhia" (`Plus`) goes to `/companhias/nova`. Under it, "Companhias removidas" (`Archive`) goes to `/companhias/removidas`; it is shown only when the user owns at least one removed company (3.7).

Choosing another company: make it the company of this tab (the other open tabs keep theirs, and a new tab opens on the one of the tab last used; `frontend/CLAUDE.md`, "Active company"), clear the query cache, go to `/`, and announce "Companhia ativa: {nome}" in a polite live region. No confirmation, no toast. Choosing the active one only closes the popover. With a single company the switcher still opens (to offer "Criar companhia").

**Safra padrão** (user request 2026-11-04). A `ghost` button right after the switcher, with a `CalendarRange` icon; when a safra is chosen, its name follows the icon from 768 px (truncated at `max-w-32`, full name in `title`). Its accessible name is "Safra padrão", or "Safra padrão: {safra}" when one is chosen. It opens a `DropdownMenu` titled "Safra padrão" with the line "A safra que as telas mostram ao abrir. Em cada tela você ainda pode escolher outra." and a radio group: "Todas as safras", then the company's safras (`GET /harvests`, newest first, name and period). Choosing applies at once, closes the menu, and announces "Safra padrão: {safra}" politely. Shown only to members with `harvest:read`.

The choice is kept in `localStorage` per user and company (`safra_padrao:{user id}:{company id}`), never sent to the API; storage blocked or missing, or a stored safra that is no longer in the list, means "Todas as safras". It is a default, not a lock: how the lists use it is in `patterns-filters.md` ("Safra padrão").

**States of the Safra padrão menu (ruled 2026-11-17).** One rule holds in all of them: **the stored choice changes only when the person chooses an option of a loaded list.** Until `GET /harvests` has answered, the menu cannot say which option is the current one, so no option can be chosen: Enter, Space, and a click on "Todas as safras" do nothing, the menu stays open, nothing is stored and nothing is announced. The trigger always opens the menu (it is never disabled), and Escape always closes it and returns focus to the trigger.

| State | The menu shows | Keyboard and assistive technology |
|---|---|---|
| **Loading** (`GET /harvests` pending, also after "Tentar de novo") | Title and help line as always. "Todas as safras" **disabled** (`aria-disabled`; checked only when nothing is stored), then 2 `Skeleton` options in an `aria-busy` block, so nothing shifts when the list arrives (6.6) | No option takes focus; focus stays on the menu itself. The hidden text "Carregando…" is a polite status (`role="status"`), said once when the menu opens |
| **Loaded** | The radio group of the paragraph above, the current option checked | As any `DropdownMenu`. When the list arrives with the menu open, the options appear in place and focus is not moved; ArrowDown reaches the first option |
| **Error** (the request failed) | "Todas as safras" stays **disabled**, then, after a `DropdownMenuSeparator`, the one item "Não foi possível carregar. Tentar de novo." (the pickers' error option, `patterns-pickers.md`) | The retry item is the only one that takes focus, and has it when the menu opens or when the failure arrives with the menu open. Choosing it asks again, keeps the menu open, and shows Loading |
| **Empty** (loaded, no safra) | "Todas as safras" checked and enabled, then the line "Nenhuma safra cadastrada." in `text-muted-foreground` | Choosing "Todas as safras" closes the menu and changes nothing. No link to create a safra here |

- **A stored safra while its name is not loaded** (loading or error): the lists already use it (the filter is sent with the stored id), so the trigger keeps its dot; the name after the icon and "Safra padrão: {safra}" in the accessible name come when the list loads. If the loaded list does not have it, the rule above applies ("Todas as safras", the stored value kept).
- **Why "Todas as safras" is not left enabled while loading or in error:** it is the first item, so it has the focus when the menu opens from the keyboard, and it is not checked when a safra is stored. An Enter right after opening (or a click) would replace the stored safra with "Todas" without the person having seen what was chosen. A person who wants every safra on one screen still has that screen's own filter; the default can be changed as soon as the list loads.
- **Tests** that drive this menu with the keyboard wait for an option of the list before moving (`default-harvest-qa.spec.ts`).

The same list is used by the `CompanyPickerDialog` that opens on `400 company_required` (see `screens/party/company-picker.md`).

**Abrir o Claude** (user decision and texts approved, 2026-12-24). `OpenClaudeButton`, a `ghost` button with a `Bot` icon, right before the bell; the label shows from 1024 px while the header is at least 42rem wide (so not at 1024 px with the text at 200%, where it would make the page scroll sideways), and otherwise only the icon does (44 px on phones), with the label as `title` and accessible name. App layout only, since it depends on the active company. It is not a sidebar row: on the phone the menu is closed, and the shortcut must be one tap away on every screen. No Claude logo.

| Case | What it is |
|---|---|
| Assistant enabled, the member has a connection with access to the active company | a link to `https://claude.ai` in another tab (`noopener noreferrer`), with nothing else in the address |
| Assistant enabled, no such connection | a button that opens the dialog "Conecte o Claude antes": "O seu Claude ainda não tem acesso à companhia {companhia}. Você conecta uma vez só; depois, este botão abre o Claude direto.", three steps, `Ver assistentes conectados` (`outline`, `/assistentes`) and `Abrir o Claude` (`default`, the same link) |
| Assistant disabled, owner | a button that opens the dialog "O assistente está desativado": "Para usar o Claude com os dados da companhia {companhia}, ative o assistente de IA em Dados da companhia. Só o dono pode ativar." and `Ativar em Dados da companhia` (`/companhia`) |
| Assistant disabled, any other member | nothing |
| A member without any permission, the assistant enabled or not | nothing (time-clock-invite AC-8) |

The steps: (1) "No Claude, abra a página Conectores e adicione um conector personalizado."; (2) "Use o nome {APP_NAME} e cole este endereço:" with `ConnectorAddress` under it, or, when the API gives no address, "Use o nome {APP_NAME} e cole o endereço do conector. Se você não tem o endereço, peça a quem cuida do sistema."; (3) "Toque em Conectar, entre com a sua conta do {APP_NAME} e escolha a companhia {companhia}.". The dialog does not link to `/conectar-assistente`: that page only answers a request that Claude started, and opened by itself it says "Este pedido não vale mais".

`ConnectorAddress`: the address (`connector_url` of `GET /assistant-connections`) in a `font-mono` line and, under it, the `CopyButton` "Copiar endereço" (accessible name "Copiar endereço do conector").

The connection comes from `GET /assistant-connections?view=own`, asked only when the assistant is enabled. While it loads, and on an error, the shortcut is the direct link. When the member comes back connected, the list is read again, the dialog closes, and focus goes to the link.

**Avisos, the bell** (user request 2026-12-26: no full-width bands for these notices, a bell at the top right). `NoticeBell`, a `ghost` icon button with a `Bell`, right before the user menu, on every page of the App layout and at every width (44 px on phones). The Bare and Admin layouts have no company and no bell.

- **The number.** A small `Badge` on the icon with how many notices the list has, one per reason (12 tickets waiting for a link are one notice); nothing when there is none. The accessible name and the `title` are "Avisos" or "Avisos: {n}", and the badge is `aria-hidden`. The bell is **not** a live region: the numbers refresh while the page is open and each change would be announced.
- **Open.** From 768 px a `Popover` (`w-96`, aligned to the end of the bell, scrolling inside when it does not fit); below it a `Sheet` from the bottom. Both are a dialog named "Avisos". Escape, a click outside, and "Fechar" on the sheet close it and give the focus back to the bell.
- **A notice is a card** (`NoticeList`; look chosen by the user, 2026-12-27) in the color of its **category**: the category's icon on the left, a short title, one line of detail, the count in a pill, and a `ChevronRight`. The whole card is one link to the screen that solves it, with no button. A second way out, when there is one ("Vincular códigos"), is a separate underlined link over the card, never a link inside a link; it has 44 px on phones. Following either closes the bell.
- **Categories.** Balança (`Scale`, `success-soft`), Tickets (`Ticket`, `warning-soft`), Estoque (`Warehouse`, `warning-soft`; for owners also "Perda", "Ajuste", "Correção" or "Transferência sem cobrança" "no estoque de {produto}", what someone else registered in the last 7 days, linking to the movement; "Por {nome}", "Por uma integração" or, for who left the company, "Por usuário removido"; the reason in up to 3 lines; the 20 newest and then a card "E mais {n}", linking to the movements), Fazenda (`Tractor`, `info-soft`; only in a farm), Notas fiscais (`FileText`, `info-soft`), Compras (`ShoppingCart`, `secondary`), Fechamento (`CalendarCheck`, `warning-soft`: "Conta {nome} reaberta" or "Mês reaberto", for owners, until 7 days after it closes again; and, for owners, for 7 days while the month stays closed, "Nota cancelada depois do fechamento", "A nota {n} de {mm/aaaa} foi cancelada na SEFAZ depois do fechamento do mês." ("Uma nota de…" without a number), linking to the month), Ponto (`CalendarClock`, `muted`), Tarefas (`ListChecks`, `info-soft`). The color says only the category; the name of the category opens the accessible name of every card.
- **Urgent.** What already stops the work (today only the expired certificate) is red (`destructive-soft`) in any category, has the word "Urgente" in the pill, and comes first in the list. The sound follows the urgency, not the color.
- **Filter.** With two or more categories in the list, a row of buttons above it (`role="group"`, "Filtrar por categoria", `aria-pressed`): "Todos {n}", "Balança {n}", "Tickets {n}", "Estoque {n}", "Fazenda {n}", "Notas {n}", "Compras {n}", "Fechamento {n}", "Ponto {n}", "Financeiro {n}", "Tarefas {n}", only for the categories that have something, counting notices. With one category there is no filter. It goes back to "Todos" when the bell closes or the chosen category empties.
- **Large text.** When the card is narrower than 16rem the icon and the pill go above the text and the arrow is hidden, so no word is cut at 200% on a 360 px phone.
- **Nothing is marked as read:** a notice goes away when its cause does. Only what happened and blocks nothing, today "Saldos negativos", has **"Estou ciente"** (2026-12-29), an underlined button under the detail, outside the link, 44 px on phones, named "Estou ciente: {título}". It hides the balances counted now for that person only, in that company, on every device; the card comes back when another balance goes below zero, when a hidden one gets at least twice as negative as when it was hidden, or when one that was covered goes below zero again, counting only the ones not hidden. It hides up to 100 balances at a time; the ones beyond stay counted. The records do not change. Toast "Aviso escondido para você." and the focus on the next card, or on the title "Avisos" when none is left. On a failure the card stays, with the count read again, and the toast says "Não foi possível esconder o aviso. Tente de novo."

| State | Inside |
|---|---|
| No notice | "Nenhum aviso." |
| Loading, nothing to show yet | "Carregando…" |
| A read failed, or waits for the connection with nothing read yet | the notices of the reads that answered, then the button "Não foi possível carregar. Tentar de novo.", which asks again only for what failed. Never "Nenhum aviso." |
| A read answered 403 or 404 | the same as no notice from it |

**Notices and order.** A new company-wide notice is a row here, not a band.

| Order | Category | Notice | Who sees it | Spec |
|---|---|---|---|---|
| 1 | Balança | "Exclusões e alterações para revisar" | owner or `ticket:update`, grain merchant companies | `screens/weighing/scale-review-banner.md` |
| 2 | Balança | "Excluídos sem motivo" | the same | the same |
| 3 | Tickets | "Aguardando vínculo", with "Vincular códigos" | owner or `ticket:read`, grain merchant companies | the same |
| 4 | Tickets | "Recusados pelo estoque" | the same | the same |
| 5 | Tickets | "Esperando o mês reabrir" | the same | the same |
| 6 | Tickets | "Conferir duplicado", "Esperam uma pessoa para entrar no estoque" ("Espera uma pessoa para entrar no estoque"): tickets that wait for a check because of another of the same load. The number comes from the summary of the scale | the same as 3 | `screens/weighing/ticket-do-not-post.md` |
| 6a | Tickets | "Esperando aprovação", "Ticket manual que só entra no estoque se você aprovar" ("Tickets manuais que só entram no estoque se você aprovar"); opens the list on that situation | owner, or `ticket:read` with `manual_ticket:manage`, grain merchant companies | `screens/weighing/ticket-manual.md` |
| 6b | Tickets | "Tickets com desconto para conferir" ("Ticket com desconto para conferir"; one discount or none), "Confira se não faltou algum" | the same as 3 | `screens/weighing/ticket.md` |
| 7 | Estoque | "Saldos negativos" ("Saldo negativo"), "Há saldo abaixo de zero", or "O estoque da companhia está abaixo de zero" when the company's own stock is one of them: without the closed harvests nor what the person hid; opens the list of negative balances, the hidden ones included; with "Estou ciente" | owner or `stock_balance:read`, every company | `screens/inventory/negative-balance.md` |
| 7a | Fazenda | "Saídas de grão na cerealista", "{n} cargas da fazenda nos últimos 7 dias." ("1 carga da fazenda nos últimos 7 dias."): the exits of the farm's own grain registered in the linked cerealistas in the last 7 days and not undone, one card for all of them, with the sound and the toast of each cerealista by itself; leads to `/estoque/saidas-na-cerealista`. The card goes away by itself. A cerealista the person has no access to is not counted | owner or `movement:read`, farms only | `screens/inventory/farm-exits.md` |
| 8 | Notas fiscais | "Certificado digital vencendo"; in its last 7 days right under the urgent ones, with the date in bold; first of all, and urgent, once expired | the owners of the company | `screens/fiscal/certificate-expiry-notice.md` |
| 8a | Compras | "Pedidos esperam aprovação" ("Pedido espera aprovação"), with "{n} pedidos de compra", or, with only one, "Pedido 012/2026: Cimento CP-II 50 kg": the requests whose store waits for the approval. For who chose the store himself, the card with no toast and no sound; leads to `/comercial/compras/pedidos?situacao=awaiting_approval&periodo=todos` | owner, or `purchase_request:read` with `purchase_approval:create`; every kind of company, only while it requires approval | `screens/procurement/approval-dialog.md` |
| 8b | Compras | "Pedidos aprovados, já pode comprar" ("Pedido aprovado, já pode comprar"), with the same detail; leads to `situacao=approved`. It leaves when the purchase is marked, the choice is undone, or the request is canceled. For who approved it himself, the card with no toast and no sound | owner, or `purchase_request:read` with `quote:update`; the same companies | `screens/procurement/choose-buy-dialog.md` |
| 8c | Compras | "Pedidos não aprovados, escolha outra loja" ("Pedido não aprovado, escolha outra loja"), as 8b; leads to `situacao=rejected`, and leaves when another store is chosen or the request is canceled | the same as 8b | the same |
| 9 | Compras | "Falta lançar a despesa", with "{n} pedidos comprados" ("1 pedido comprado"); leads to `/comercial/compras/pedidos?situacao=falta-lancar&periodo=todos`. It leaves when the expense of every bought order is recorded (at the next reading, at most 5 minutes later; at once on the request's page, where who recorded it lands), and comes back if one is undone | owner, or `purchase_request:read` with `title:create` or `input_purchase:create`; every kind of company | `screens/procurement/expense-from-request.md` |
| 9a | Contratos | "Cargas para escolher o contrato", "O cliente tem contrato aberto. Escolha para qual a carga vai.", one card with the count: the loads without contract and without price whose buyer has an open sale contract of that product and harvest, the ones that already waited included. Leads to `/comercial/vendas?escolher_contrato=1&periodo=todos&safra=todas`. No "Estou ciente": a load leaves when it gets a contract or a price, or is undone | owner, or `sale:read` with `sale:update` and `contract:read`; every kind of company | `screens/finance/sales.md` |
| 9b | Contratos | "Carga acima do contrato" and "Carga fora do prazo do contrato" (the sacas and the last load), and, for 30 days, "Contrato removido" (who, when and the reason, in up to 3 lines); each leads to the contract, the removed one included, and has "Estou ciente" for the whole company with `contract:update`. A removal leaves by itself when the contract comes back | owner or `contract:read`, every company | `screens/finance/contracts.md`, `contract-by-mistake.md` |
| 10 | Ponto | "Marcações incompletas" ("Marcação incompleta"), "Falta a saída: {nome} em {data}…", one card with the count of employee days; and, for 7 days, one card for each "Ajuste no próprio ponto" (who, before, after, reason), "Fechou o próprio mês de ponto" (who, month), "Mudou o próprio horário previsto" or "Removeu…" (who, from which day) and "Registrou a própria ausência" or "Removeu…" (who, which days; never its kind), the newest first, each with when it was done ("Feito em 17/10/2026 às 09:00."). Every new one has the toast and the sound, another change of the same schedule included. The toast shows only the title, the newest one's. Never told to the person who made the change | owner, or `time_punch:read` with `time_punch:update`; every kind of company | `backend/crates/staff/docs/time-clock.md` (The notices) |
| 11 | Compras | "Imposto tirado de uma compra", "Percentual de imposto mudou", "Imposto deixou de ser retido" and "Produtor ficou sem o imposto", each with who, when and the reason: the first leads to the purchase, the second and the third to `/financeiro/impostos-retidos/impostos`, the last to the producer's `/parceiros/{id}/impostos-retidos`; without `withholding_tax:read` (the last also `partner:read`), to `/financeiro/contas-a-pagar`. Each stays 7 days | the owners of a grain merchant company, except the one who made the change | `screens/finance/purchase-withholding-form.md` |
| 12 | Compras | "Retenção mudou de mês", from which month to which: a note moved the tax to its own month by itself. Leads to the purchase, or to `/financeiro/contas-a-pagar` without `purchase:read`. It stays 7 days | owner or `title:read`, grain merchant companies | the same |
| 13 | Financeiro | "Conta de pagamento alterada: {parceiro}", "{forma}, nova conta cadastrada (or conta alterada) por {nome} em {data} às {hora}. Confira antes de pagar.", never with the key or the account; right under the urgent ones, one card for each account and author, at most the 20 newest. With more than 20, the first card is "{total} mudanças em contas de pagamento", "Aqui aparecem só as 20 mais novas. Veja todas no registro de alterações.", and leads to `/auditoria/alteracoes` filtered by these accounts and the same 30 days. Each stays 30 days and leads to the partner's accounts, or to `/parceiros` when he was removed. Every new change has the toast and the sound, another one of the same account, one that reaches the audit late and the owner's own ("por você") included. With more than one new since the last reading the toast is "{n} mudanças em contas de pagamento."; one that came late shows the title of the total card, or of the newest when there is none. What changed in another company he owns shows in the `CompanySwitcher` (above) | the owners of the company | `backend/crates/party/docs/payment-accounts.md` (The owners are told) |
| 13a | Financeiro | "Pagamento estornado: lançado com dado errado", "Por {nome} em {data}. Motivo: {motivo}", in up to 3 lines: a baixa, or a payment with another company's account, reversed with "O pagamento existe, lancei com dado errado". One card each, at most the 20 newest and then "E mais {n}", which leads to `/auditoria/alteracoes`. Each stays 7 days and leads to its record in the registro de alterações. A new one has the toast and the sound | the owners of the company, except the one who reversed; every kind of company | `screens/finance/settlement-dialog.md` |
| 14 | Tarefas | "Tarefas novas para você" ("Tarefa nova para você"), "Abra cada uma para ver o que fazer" ("Abra a tarefa para ver o que fazer"): the ones someone else gave him and he has not opened; leads to Minhas tarefas. Each new one has the toast and the sound. Opening the bell marks none as seen: it leaves when he opens the task. What is due today or late stays on that page | every member, every kind of company | `screens/tasks/my-tasks.md` |

In the code, a card is one entry in `notice-sources.ts` and a category one entry in `notice-categories.ts`, whose order is the order of the list.

**How often the rows are read.** When the App layout loads, when the window gets focus, after something saved that changes the list, and:

- **the lists of the scale, every 30 seconds** while the tab is visible (promised to the user, 2026-12-29): `GET /scale-reviews/summary` (rows 1 to 6b);
- **the balances of row 7, every 5 minutes**: `GET /stock-balances?negative=true&exclude_closed_harvests=true&exclude_dismissed=true&per_page=100`, whose keys and quantities "Estou ciente" sends back;
- **the loads of row 7a, every 5 minutes**, only in a farm: `GET /movements/at-grain-merchants` with today as the period, which the count of the 7 days ignores;
- **rows 9 to 12 and 13a, the changes in the stock, and the months reopened or changed after their close, every 5 minutes** (every minute until 2026-12-31), so one of them can sound up to 5 minutes late while the tab stays open: `GET /purchase-requests?pending_expense=true&per_page=100`, `GET /sales?awaiting_contract=true&per_page=1`, `GET /contracts/notices`, `GET /time-sheets/notices`, `GET /withholding-notices`, `GET /movements/changes`, `GET /period-closes/reopened`, `GET /period-closes/changed`, and `GET /change-records`, once for each of the two actions of row 13a. What the person does here is read at once: an action on a contract, on a sale, or on a purchase reads the loads of row 9a and the notices of contracts again (a contract just registered, only the loads; a purchase undone, on its page, when the reversal ends; from the list, at the next reading); an exit registered or undone by hand, a manual ticket, and what is done on a ticket read the loads of row 9a at once and again 3 seconds later, because their sale is born or canceled after the answer; and reopening a month or an account, the months changed after their close;
- **the payment accounts of row 13 and the tasks of row 14, every 60 seconds**: `GET /payment-account-changes` and `GET /tasks/mine/notice`.

Rows 8a to 8c come from one list, `GET /purchase-requests?status=awaiting_approval,approved,rejected&per_page=100`, every 60 seconds, asked only while `GET /procurement/settings` says that the company requires approval; that rule is read when the layout loads and when the window gets focus, so another computer hears that it was turned on only then. With more than 100 requests in these situations, the cards count the 100 newest.

With every permission in a grain merchant, the shell makes 6.2 requests a minute with the tab visible (11.2 until 2026-12-31), and 7.2 where the purchases require approval; each one goes to the requests log: a new notice first uses what another query already brings.

**Som dos avisos** (user request 2026-12-26). Two short sounds of ours, made with Web Audio (`lib/notice-tones.ts`; no file, nothing downloaded): a light one (0.7 s) for a new notice in the bell, and a graver one (1 s) for what needs attention now, which is no connection, a company to be erased, and an expired certificate. The sound is never the only sign: whatever sounds is also written, in the bell (number and text) or in a band.

- **When.** Only when something new comes up while the App layout is open: a notice that was not there, or one more ticket, review, task, order, or balance in a notice that was (user, 2026-12-29). Never for what is already there when the page opens, reloads, or changes, when the company changes, when a count goes down, or again for the same notice (a certificate near its expiry sounds once, and once more, graver, when it expires). Several together make one sound, the graver one. The connection sounds at most once a minute.
- **How one more is told from the ones that were there.** One by one: the tickets of each list of the scale (`ticket_ids` of the summary), the balances (product, owner, and harvest), and the orders of rows 8a to 8c and of "Falta lançar a despesa". One that enters sounds also when another leaves in the same reading. With more than 200 tickets in a list, or 100 balances or orders, it does not come whole, and only the number going up sounds; the same with an API of the version before, which sends no `ticket_ids`, and always with row 7a, where a corrected load sounds nothing, and with row 9a, which reads only the number. Row 7a compares `standing_count`, the loads of any day, in each cerealista (the ones of the same name together), so one that comes in while another leaves the 7 days sounds, and a cerealista just linked, with only old loads, doesn't. What left a list and came back, such as a ticket relaunched and refused again, is new again. The tab keeps this only in its memory: the last reading of each list and the latest 500 that sounded, forgotten when the session ends or the company changes, and nothing of it goes to `localStorage`.
- **The switch.** "Som dos avisos" (`Switch`) at the end of the open bell, on by default, kept in this browser (`localStorage`, `som_dos_avisos`), for whoever uses it; the line under it, "Desligado, os avisos continuam aparecendo, sem som. Vale só neste aparelho.", is also its accessible description.
- **Before the first click or key** the browser blocks sound: the notice appears in silence, with no error or message, and does not sound later. The same when the audio is missing or blocked.
- **Several tabs:** only one sounds (`navigator.locks`), and it tells the others what it sounded (`BroadcastChannel`), so a tab that reads the same notice later stays silent. A tab that closes, or that the browser freezes with the `freeze` event, gives its turn to the others.
- **In a hidden tab it sounds too** (user, 2026-12-27), by the same rules. With the switch on, the lists of the scale, the orders of rows 8a to 8c, the payment accounts, and the person's tasks are still read there, every 60 seconds, and the others every 5 minutes, and they stop when the session ends; with the switch off, they wait for the tab to be seen again. The fiscal profile and the company are not read again in a hidden tab: a new certificate or a company to be erased is heard on a later read (focus or navigation), while the expiry of a certificate already read and the fall of the connection sound at once. The bell's little move is not kept for later.
- **What cannot be guaranteed.** No sound comes from a tab that the browser froze or discarded to save memory or battery, from a page opened or reloaded and not yet clicked, from a phone with the screen locked or the browser in the background, or from a computer asleep. In a hidden tab the browser may also delay the reading, so the sound can come a minute or two late. Where the browser suspends a tab without the `freeze` event while it is playing, the others wait 3 seconds and then play without their turn, so in rare cases two tabs can sound. A notice that another tab showed in silence (not yet clicked, or with the switch off then) can still sound in a hidden tab at its next reading, because the tabs tell each other only what sounded. When the tab wakes, what is new since its last reading sounds once. Sound with the system closed would need push notifications and their permission: a separate decision, not taken.
- **A toast too** (2026-12-29). When a review of the scale, "Aguardando vínculo", "Recusado pelo estoque", "Esperando o mês reabrir", "Conferir duplicado", "Esperando aprovação", "Ticket com desconto para conferir", "Saldo negativo" ("Estoque da companhia abaixo de zero." for the company's own), "Saídas de grão na cerealista", "Pedido espera aprovação", "Pedido aprovado, já pode comprar", "Pedido não aprovado, escolha outra loja", "Falta lançar a despesa", "Cargas para escolher o contrato", "Conta de pagamento alterada", or "Tarefa nova para você" is new, by the same rules as the sound, a warning toast (6.8) says the title of the card ("Exclusão para revisar.") or, with more than one card, "{n} avisos novos.", for 8 seconds, with "Fechar" and the action "Ver avisos", which opens the bell with the focus on the card (the first of them). One toast for what arrives together, in one tab only: `navigator.locks` and a `BroadcastChannel` of its own, because it does not depend on the sound. "Excluído sem motivo" has none (it arrives with the deletion), nor the certificate, nor what has a band (no connection, a company to be erased).
  - It shows with "Som dos avisos" off and before the first click, in silence. A hidden tab keeps it until it is seen, and drops it when another tab showed it or its cause is gone. Changing company removes it.
  - It is announced by the polite region of the toasts and never takes the focus; with reduced motion it does not slide. The bell stays without a live region.
- **The bell moves a little** (0.7 s, once) when a new notice comes into it, sound on or off; not with reduced motion.
- **No sound anywhere else:** not on "Salvo", not on a form error, not in the Bare and Admin layouts.

**UserMenu** (`DropdownMenu`). The trigger is a ghost button with an `Avatar` (the name's initials, `bg-secondary`) and, from 768 px, the first name and a `ChevronDown`. The content:

| Item | Does |
|---|---|
| (label block) | full name, and below it in `text-muted-foreground`, truncated, the e-mail or, for an account without e-mail (`email` is `null`), the celular as `(14) 99999-9999` |
| Meu perfil | `/perfil` |
| Minhas sessões | `/perfil/sessoes` |
| Dados exportados | `/companhias/exportacoes`; shown only when the user has an export being built or ready (3.7) |
| Falar com o suporte | opens the support dialog (`LifeBuoy`; `screens/admin/support-contact.md`); shown only when the platform has a contact set (`GET /support-contact`), in the App and the Bare layouts. A `Separator` follows it |
| Sair | ends the current session (`DELETE /auth/sessions/current`), clears the cache, `active_company_id`, and the remembered filters of everyone in the browser (`patterns-filters.md`, "Remembered filters"), goes to `/entrar`; the other open tabs drop their company, drafts, and cache too. A 401 or a 404 `not_found` ("the session is no longer active") means it was already over, so it is handled as done |

There is no theme item: the colors follow the system (see 2.1).

### 3.4 Banner slot

A region right under the header, above the page, only for the two notices that cannot wait inside the bell: no connection, and a company scheduled to be erased. With neither, nothing renders and it takes no space. A banner is an `Alert` (`role="status"`), full width, with an icon, one sentence, and at most one action. Every other company-wide notice goes to the bell (3.3; user, 2026-12-26); a screen never draws its own company-wide banner.

The only banner the shell owns is the connection one: when the browser goes offline, `Alert` (`warning`) "Sem conexão com a internet. Você pode ver o que já carregou, mas não pode salvar." It disappears when the connection returns. It shows in the Bare layout too (the company picker, creating a company, the profile with no active company), right under its header, not only in the App layout.

**Catalog and order.** Both can show at once. They stack with 8 px between them, in this order, and none of them can be dismissed: each goes away when its cause does. A banner's action is an `outline` `sm` `Button` inside the `Alert` (to the right of the sentence on desktop; under it, full width at 44 px, on phones).

| Order | Banner | Who sees it | Variant | Spec |
|---|---|---|---|---|
| 1 | Connection | everyone, in both layouts | `warning` | this section |
| 2 | Company to be erased | every member of the company (App layout); the owners also get the button | `warning` | `screens/party/purge-banner.md` |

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

`PageHeader`: title (h1), optional description (`text-muted-foreground`, `max-w-prose`), optional count under the title ("134 parceiros"), and actions on the right. The primary action is a `Button` with a leading icon (`Plus` for creating). Below 640 px the actions go under the title and the primary one is full width; a page whose only action there is the menu "Mais ações" keeps it beside the title (`actionsBesideTitle`), so it is never alone on a line; with a primary action too, that one goes full width under the title. The links to other pages (`links`: "Contas removidas", "Transferir") are `outline` buttons from 640 px; below it, beside a primary action, they go into the menu "Mais ações", so the page shows one main action. There is at most one primary button per screen.

`SectionNav` (when a page belongs to a group of sibling routes, such as Perfil and Sessões) sits right under the `PageHeader`, before the content. Each page keeps its own h1 and `<title>`.

Breadcrumb (`Breadcrumb`) only on pages that sit below a list (`Parceiros / Novo parceiro`); below 640 px it becomes a single `ghost` link with `ChevronLeft` and the parent's name ("Parceiros"). Its `nav` is named "Trilha de navegação" (`aria-label`), not shadcn's English default.

The `<title>` of each page is "{Page} · {APP_NAME}". Each page has exactly one h1, and it is the same text as the `<title>` before the dot.

### 3.6 Public layout

```
+--------------------------------+
|                                |
|          [S] SCVC Sistemas     |  brand mark, centered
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

### 3.8 Admin layout (the platform's area)

The platform admin's pages (`/admin/*`, `docs/product/features/platform-admin.md`) sit above the companies, so they never use the App layout. The full spec is `screens/admin/admin-shell.md`; the rules every admin page follows:

- **A gate first.** The layout calls `GET /admin/me` before drawing anything: a 404 renders the ordinary "Página não encontrada" (6.7), identical to an unknown route, so the area is not revealed (AC-1); a "second factor required" answer renders the authenticator step (`screens/admin/admin-verify.md`) in place, keeping the address; a 401 goes to `/entrar?retorno=...` as everywhere. While it checks, only the background and a hidden "Carregando." show.
- **Its own sidebar and registry** (`AdminSidebar`, `lib/admin-navigation.ts`), the same composition and amber marker as 3.2, with "Administração" under the brand. No `kinds`, no `requires`.
- **Header:** `SidebarTrigger`, `ShieldCheck` + "Administração da plataforma" (text, so the place never depends on color), "Voltar para o sistema" (`/`), and `AdminUserMenu` (name, e-mail, when the code will be asked again, "Sair"). No company switcher, no company banners; only the connection banner.
- **No company context:** admin calls never send `X-Company-Id`, use their own query keys, and leave `active_company_id` as it was.
- `<title>` is "{Página} · Administração · {APP_NAME}".

