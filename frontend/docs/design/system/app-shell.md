# App shell (section 3)

## 3. App shell

Four layouts exist. Nothing else is allowed.

| Layout | Used by | Contains |
|---|---|---|
| **Public** | `/entrar`, `/cadastro`, `/confirmar` | brand mark, one centered card |
| **Bare** | `/companhias`, `/companhias/nova`, and `/perfil*` while there is no active company; `/companhias/removidas`, `/companhias/removidas/{id}/apagar`, and `/companhias/exportacoes` always (3.7) | header with brand mark and user menu; no sidebar, no company switcher; the connection banner (3.4) |
| **App** | everything else, with an active company | sidebar, header with company switcher and user menu, banner slot, content |
| **Admin** | `/admin/*`, the platform admin's area (3.8) | its own sidebar and header (no company switcher), the connection banner only, content; nothing of it is drawn until the admin check passes |

The shell decides which one to render from `GET /me` and the active company: no session is a redirect to `/entrar?retorno={path}`; a session without an active company in a company page opens the picker (`/companhias`).

**On the home screen** (user, 2026-12-24). The system can be installed on a phone or a computer (`src/app/manifest.ts`): it opens at `/`, full screen, with the page's background as the theme color, and its icons are drawn from `src/app/icon.svg`. There is no service worker: nothing is stored to work offline, and signing in and out is the same as in the browser.

### 3.1 App layout

```
+-----------------------------------------------------------------------------+
| [=] [ Cerealista Boa Safra  Cerealista v ]                     (LD) Luan v   |  header, h-14
+------------------+----------------------------------------------------------+
|[S] SCVC Sistemas | (banner slot: company-wide notices; empty when none)     |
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

When the header is narrower than 18rem (large text on a phone) it takes two lines: the menu button, "Abrir o Claude" and the user on the first, the company and the harvest on the second, so the company's name is still seen. Its real height is in `--header-height`; the fields of a form use `scroll-mt-header`, so the header never hides the one that takes the focus. Below 768 px the page also has the bottom bar of 3.9 (`bottom-bar.md`). The `[=]` opens the sidebar as a `Sheet` from the left (shadcn `Sidebar` does this by itself below 768 px). Tapping a link closes it. The sheet's accessible title is "Menu" and its description "Menu de navegação da companhia." (visually hidden, for assistive technology).

### 3.2 Sidebar

`Sidebar` (collapsible `icon`) from shadcn, composed in `AppSidebar` (`components/shared`). `ui/sidebar.tsx` is not edited; the amber marker is applied in `AppSidebar` with a `before:` pseudo-element class on the active `SidebarMenuButton`: `before:absolute before:inset-y-0 before:left-0 before:w-1 before:bg-sidebar-primary`, with `data-[active=true]:font-semibold` on the label. In the icon rail (no label) the same bar and the `aria-current` carry the state, and the tooltip names the item.

- **Initial state:** expanded from 1024 px; icon rail between 768 and 1023 px; sheet below 768 px. The user's choice is kept in the `sidebar_state` cookie (shadcn's own). `Ctrl/Cmd+B` toggles it (shadcn's own shortcut).
- **Header:** the brand mark and `APP_NAME`. In the rail, only the mark.
- **Groups:** `SidebarGroup` with a `SidebarGroupLabel` (sentence case, `text-xs`, `text-muted-foreground`), one per module area. Items are `SidebarMenuButton` with a 20 px icon and a label; in the rail, the label becomes a tooltip.
- **Active item:** the route starts with the item's `href` or with one of its `alsoActiveFor` prefixes.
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

An item shows only when the active company's `kind` is in the row's `kinds` **and** the member is an owner or holds `requires` (any of them, when it is a list); with `requires: owner`, only an owner; with `requires: employee`, only a linked employee; a row with `catalog` also needs its code in `GET /permissions`. A group with no visible item is not rendered. A page of a row that the company's kind does not serve shows the "not available" state (6.7) when someone opens it by its address.

### 3.3 Header

`h-14`, `border-b`, `bg-background`, sticky. From left to right:

1. `SidebarTrigger` (icon button, `aria-label` "Abrir ou fechar o menu").
2. `CompanySwitcher`, then the "Safra padrão" button (below).
3. Space.
4. "Abrir o Claude" (below), when it applies.
5. `UserMenu`.

**CompanySwitcher** (`Popover` + `Command`). The trigger is an outline `Button` showing the company name (truncated at 240 px, full name in `title`) and a `ChevronsUpDown` icon; from 768 px a small neutral `Badge` with the kind ("Fazenda" or "Cerealista") sits between. The popover lists the user's companies (`GET /companies`): name, kind, and the document masked in `text-muted-foreground`; the active one has a `Check`. With more than 5 companies, a search field appears at the top ("Buscar companhia"). At the bottom, after a `Separator`, the item "Criar companhia" (`Plus`) goes to `/companhias/nova`. Under it, "Companhias removidas" (`Archive`) goes to `/companhias/removidas`; it is shown only when the user owns at least one removed company (3.7).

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

**Abrir o Claude** (user decision and texts approved, 2026-12-24). `OpenClaudeButton`, a `ghost` button with a `Bot` icon, right before the user menu; the label shows from 1024 px while the header is at least 42rem wide (so not at 1024 px with the text at 200%, where it would make the page scroll sideways), and otherwise only the icon does (44 px on phones), with the label as `title` and accessible name. App layout only, since it depends on the active company. It is not a sidebar row: on the phone the menu is closed, and the shortcut must be one tap away on every screen. No Claude logo.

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

A region right under the header, above the page, for notices that concern the whole company and every screen (for example, a company scheduled to be erased). Empty in the foundation: nothing renders and it takes no space. A banner is an `Alert` (`role="status"`), full width, with an icon, one sentence, and at most one action. Later specs add banners to this slot; a screen never draws its own company-wide banner.

The only banner the shell owns is the connection one: when the browser goes offline, `Alert` (`warning`) "Sem conexão com a internet. Você pode ver o que já carregou, mas não pode salvar." It disappears when the connection returns. It shows in the Bare layout too (the company picker, creating a company, the profile with no active company), right under its header, not only in the App layout.

**Catalog and order.** Several banners can show at once. They stack with 8 px between them, in this order, and none of them can be dismissed: each goes away when its cause does. A banner's action is an `outline` `sm` `Button` inside the `Alert` (to the right of the sentence on desktop; under it, full width at 44 px, on phones).

| Order | Banner | Who sees it | Variant | Spec |
|---|---|---|---|---|
| 1 | Connection | everyone, in both layouts | `warning` | this section |
| 2 | Company to be erased | every member of the company (App layout); the owners also get the button | `warning` | `screens/party/purge-banner.md` |
| 3 | Digital certificate expiring or expired | the owners of the company (App layout) | `info`, `warning`, or `destructive` | `screens/fiscal/certificate-expiry-notice.md` |
| 4 | Balança: exclusões e alterações para revisar (one sentence per nonzero count, one action "Revisar"; hidden on `/balanca/revisao`) | owner or `ticket:update`, grain merchant companies (App layout); not a read-only user | `warning` | `screens/weighing/scale-review-banner.md` |
| 5 | Tickets excluídos na balança sem motivo (action "Informar motivo"; hidden on `/balanca/revisao`) | the same | `info` | `screens/weighing/scale-review-banner.md` |

A banner whose text is a count (4 and 5) is rendered **without** `role="status"`: it refreshes in place and a live region would announce every change. Banner 4 has one sentence per count, which is the one case of more than one sentence in a banner.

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

`PageHeader`: title (h1), optional description (`text-muted-foreground`, `max-w-prose`), optional count under the title ("134 parceiros"), and actions on the right. The primary action is a `Button` with a leading icon (`Plus` for creating). Below 640 px the actions go under the title and the primary one is full width. The links to other pages (`links`: "Contas removidas", "Transferir") are `outline` buttons from 640 px; below it, beside a primary action, they go into the menu "Mais ações", so the page shows one main action. There is at most one primary button per screen.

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

