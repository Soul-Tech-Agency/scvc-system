# Navigation by company kind (section 4)

## 4. Navigation by company kind

`CompanyKind`: `farm` (Fazenda) and `grain_merchant` (Cerealista). The kind decides the menu (see Company kinds in `backend/docs/authorization.md`); modules that do not serve the kind are absent from the sidebar, and a direct link to them shows the "not available" state (6.7). The permissions matrix (6.10) hides the resources of those modules the same way (Q66).

A row may be narrower than its group: a group serves the kinds in the table below, but a row sets its own `kinds`, and the narrower one wins (3.2). A group with no visible row is not drawn. A page of a row that a company's kind does not serve shows the "not available" state (6.7) when someone opens it by its address, **without calling the API** when the API itself answers both kinds (the receiving capacity, Lousa, the grain purchases, Impostos retidos, Configurações (Financeiro), and the closing pages: `finance` serves farms and cerealistas, but these are a cerealista's; decided by the user, 2026-10-26, `backend/crates/finance/docs/company-kinds.md`). The same rule covers every page of the rows marked `grain_merchant` only in the Kinds column.

Group order in the sidebar, top to bottom (Q142). A group is added by the spec of the module that owns it.

| Group (label) | Module | `farm` | `grain_merchant` | Entries |
|---|---|---|---|---|
| Geral | `finance` | yes | yes | the member's dashboard page: Dashboard (#68, #80) |
| Meu trabalho | `staff` | yes | yes | the employee's own screens: Início, Meu ponto |
| Lavoura | `farming` | yes | no | defined by the farming specs |
| Balança | `weighing` | no | yes | defined by the weighing specs |
| Estoque | `inventory` | yes | yes | defined by the inventory specs |
| Comercial | `finance`, `procurement` | yes | yes (some rows are `grain_merchant` only: see the Kinds column and `backend/crates/finance/docs/company-kinds.md`) | defined by the finance specs: the grain trade (contracts, lousa, purchases, sales, withdrawals); the entry "Compras" also holds the purchase requests of `procurement` |
| Financeiro | `finance` | yes | yes (Impostos retidos and Configurações are `grain_merchant` only: see the Kinds column) | defined by the finance specs: the money (contas a pagar e a receber, accounts, lançamentos, supplies, freight, taxes withheld, commissions, payments to employees, categories) |
| Fiscal | `fiscal` | yes | yes | defined by the fiscal specs |
| Tarefas | `tasks` | yes | yes | defined by the tasks specs |
| Equipe | `staff` | yes | yes | Funcionários, Ponto |
| Folha | `payroll` | yes | yes | Folhas, Encargos, Provisões, Conciliação, Rateio, Custo por setor, Configurações |
| Monitoramento | `monitoring` | yes | yes | Câmeras (#85; only while the cameras' flag is on, see "Entries defined by the cameras specs" below) |
| Cadastros | `party` | yes | yes | Parceiros |
| Companhia | `party`, `auth` | yes | yes | Dados da companhia, Membros, Chaves de integração, Assistentes conectados |
| Auditoria | `audit` | yes | yes | defined by the audit specs |

Why this order. **Geral** is first: it is the one page that is not about one module (user's home counter, #68). **Meu trabalho** is next: it is the employee's own work, and only a linked employee sees it. **Lavoura** is the farm's own work and goes before Estoque (a farm has no Balança). **Tarefas** goes after Fiscal and before Cadastros, and **Equipe** after Tarefas, so the entries every member sees (Hoje, Minhas tarefas) come before the registries and the company's settings. **Folha** goes after Equipe: it is about the same people (user, 2026-12-29). **Monitoramento** (the cameras, #85) goes after Folha: it is looked at, not worked in, so it never becomes the landing page of a member who has other work (Q161, decided 2026-11-30).

Entries defined by the foundation:

| Group | Label | Route | Icon | Visible when |
|---|---|---|---|---|
| Cadastros | Parceiros | `/parceiros` | `Handshake` | `partner:read` |
| Companhia | Dados da companhia | `/companhia` | `Building2` | every member |
| Companhia | Membros | `/membros` | `Users` | `member:read` |
| Companhia | Chaves de integração | `/chaves-de-integracao` | `KeyRound` | `integration_key:read` |
| Companhia | Assistentes conectados | `/assistentes` | `Bot` | every member |

Entries defined by the stock and audit specs (backlog #4 and #5); both groups serve both company kinds:

| Group | Label | Route | Icon | Visible when |
|---|---|---|---|---|
| Estoque | Saldos | `/estoque/saldos` | `Boxes` | `stock_balance:read` |
| Estoque | Movimentos | `/estoque/movimentos` | `ArrowLeftRight` | `movement:read` |
| Estoque | Saídas na cerealista | `/estoque/saidas-na-cerealista` | `Truck` | `movement:read`; `farm` only (`screens/inventory/farm-exits.md`) |
| Estoque | Produtos | `/estoque/produtos` | `Package` | `product:read` |
| Estoque | Resíduo da limpeza | `/estoque/residuo-da-limpeza` | `Recycle` | `product:read`; `grain_merchant` only (`screens/inventory/residue-settings.md`) |
| Estoque | Safras | `/estoque/safras` | `Sprout` | `harvest:read`; on a `grain_merchant` also `finance_report:read` (the closings only) |
| Auditoria | Alterações | `/auditoria/alteracoes` | `History` | `change_record:read` |
| Auditoria | Requisições | `/auditoria/requisicoes` | `Activity` | `request_record:read` |

Entries defined by the weighing specs (backlog #6 to #8); the group serves grain merchants only, so a farm never sees it and a direct link shows the "not available" state:

| Group | Label | Route | Icon | Visible when |
|---|---|---|---|---|
| Balança | Tickets | `/balanca/tickets` | `ReceiptText` | `ticket:read` |
| Balança | Para revisar (an outline `Badge` with the count of exclusões and alterações while above 0, `screens/weighing/scale-review-banner.md`) | `/balanca/revisao` | `ListChecks` | `ticket:read` |
| Balança | Códigos da balança | `/balanca/codigos` (opens the first of Participantes, Produtos, Descontos the member may read) | `Link2` | any of `participant_alias:read`, `product_alias:read`, `discount_alias:read` |
| Balança | Balanças | `/balanca/balancas` | `Scale` | `scale:read` |

Entries defined by the finance and contract specs (backlog #9 and #10). `finance` has two groups so that the grain buyer and the financial clerk each find their work together; both serve both company kinds, but the **Kinds** column narrows some rows to the cerealista (decided by the user, 2026-10-26; `backend/crates/finance/docs/company-kinds.md`). The order inside each group is the order below, with the later entries placed as the paragraph after the tables says:

| Group | Label | Route | Icon | Visible when | Kinds |
|---|---|---|---|---|---|
| Comercial | Contratos | `/comercial/contratos` (opens the first of the tabs "Compra e venda" and "Prestação de serviço" that the member may read; see "The entry Contratos" below) | `FileSignature` | any of `contract:read`, `service_contract:read` | both (a farm: sale contracts only, `screens/finance/contracts.md`; the service tab is `grain_merchant` only) |
| Comercial | Lousa | `/comercial/lousa` | `TrendingUp` | `board_price:read` | `grain_merchant` only |
| Comercial | Compras | `/comercial/compras` (opens the first of the tabs "Grão (produtores)" and "Pedidos de compra" that the member may read, as Códigos da balança does; see "The entry Compras" below) | `ShoppingCart` | any of `purchase:read`, `purchase_request:read` | both (a farm: purchase requests only, see "The entry Compras") |
| Comercial | Vendas | `/comercial/vendas` | `BadgeDollarSign` | `sale:read` | both |
| Comercial | Retiradas | `/comercial/retiradas` | `PackageOpen` | `withdrawal:read` | both (a farm: read-only, without the fee, `screens/finance/withdrawals.md`) |
| Financeiro | Contas a pagar | `/financeiro/contas-a-pagar` | `HandCoins` | `title:read` | both |
| Financeiro | Contas a receber | `/financeiro/contas-a-receber` | `Coins` | `title:read` | both |
| Financeiro | Contas e caixa | `/financeiro/contas` | `Landmark` | `account:read` | both |
| Financeiro | Previsão do caixa | `/financeiro/previsao` | `ChartLine` | `title:read` and `account:read`, both (`alsoRequires`) | both |
| Financeiro | Lançamentos | `/financeiro/lancamentos` | `BookText` | `transaction:read` | both |
| Financeiro | Fechamento | `/financeiro/fechamento` | `CalendarCheck` | any of `account:read`, `bank_statement:create`, `bank_statement:reconcile` (#129) | both |
| Financeiro | Compras de insumos | `/financeiro/compras-de-insumos` | `PackagePlus` | `input_purchase:read` | both |
| Financeiro | Fretes | `/financeiro/fretes` | `Truck` | `freight:read` | both |
| Financeiro | Categorias | `/financeiro/categorias` | `Tags` | `category:read` | both |
| Financeiro | Configurações | `/financeiro/configuracoes` | `SlidersHorizontal` | any of `sale:read`, `withdrawal:read` | `grain_merchant` only |

Entries added by the batch-1 specs (taxes withheld from purchases, brokers on contracts, quality standard of sale contracts); both groups serve both company kinds, and **Impostos retidos** is `grain_merchant` only. **Impostos retidos** and **Comissões** sit in Financeiro after "Fretes", the order of the money that is owed:

| Group | Label | Route | Icon | Visible when | Kinds |
|---|---|---|---|---|---|
| Financeiro | Impostos retidos | `/financeiro/impostos-retidos` (opens the first of "Retenções" and "Impostos cadastrados" the member may read, as Códigos da balança does) | `Percent` | any of `purchase:read`, `withholding_tax:read` | `grain_merchant` only |
| Financeiro | Comissões | `/financeiro/comissoes` | `BadgePercent` | `commission:read` | both |

**Removed screens** (user, 2026-12-24, improvement round item 2): the group Secagem ("Turnos", "Custo da secagem", "Secadores e silos"), "Capacidade de recebimento", "Posição da safra", "Padrões de classificação", "Resumo por categoria" and "Relatório de gastos" are out of the menu and have no page. `REMOVED_SCREENS` in `next.config.ts` redirects each old address to the closest living screen; the data, the API reads, the exports and the assistants' operations stay.

**Of these, "Posição da safra" left only the grain merchant** (user, 2026-12-24): on a farm it stays, after "Vendas" (`/comercial/posicao-da-safra`, icon `ChartNoAxesCombined`, group Comercial, any of `field_cost:read` and `contract:read`; `screens/finance/harvest-position-farm.md`). The page itself takes a grain merchant to Safras, so this address is not in `REMOVED_SCREENS`. Old Secagem addresses lead to `/`, the home of each person, because a farm has no Tickets.

The closing pages (`/comercial/fechamentos-de-safra/novo?safra=` and `/comercial/fechamentos-de-safra/{id}`) are `grain_merchant` only (on a farm they show "not available", 6.7, without calling the API) and are not in the sidebar: they are reached from "Safras" (group Estoque; the row's actions and the harvest's page), which stays the active item on them (`alsoActiveFor`, 3.2).

Entries defined by the employee-pay specs (backlog #37); the group Financeiro serves both company kinds. **Pagamentos a funcionários** sits after "Comissões" and before "Categorias":

| Group | Label | Route | Icon | Visible when |
|---|---|---|---|---|
| Financeiro | Pagamentos a funcionários | `/financeiro/pagamentos-a-funcionarios` (the page has a `SectionNav` named "Pagamentos a funcionários": "Pagamentos", "Salários do mês", `/financeiro/pagamentos-a-funcionarios/salarios`, and "Resumo", `/financeiro/pagamentos-a-funcionarios/resumo`) | `WalletCards` | `employee_payment:read` |

Since 2026-12-29 the entry is shown only to who has `shareholder_account:read` and no `partner:read`; everyone else reaches the list from the header of Parceiros. For those members the entry is also the active one on `/parceiros/{id}/posicao`. Entry defined by the sócio position spec (#128 S0, `screens/finance/shareholder-position.md`); **`grain_merchant` only**, after "Categorias" and before "Configurações". The detail `/financeiro/posicao-de-socios/{partner_id}` keeps it active (`alsoActiveFor`):

| Group | Label | Route | Icon | Visible when | Kinds |
|---|---|---|---|---|---|
| Financeiro | Posição dos sócios | `/financeiro/posicao-de-socios` | `Handshake` | `shareholder_account:read` (owner-granted; the owner always) | `grain_merchant` only |

**The order inside Comercial** is: Contratos, Lousa, Compras, Vendas, Retiradas. **The order inside Financeiro** is: Contas a pagar, Contas a receber, Contas e caixa, Lançamentos, Compras de insumos, Fretes, Impostos retidos, Comissões, Pagamentos a funcionários, Categorias, Posição dos sócios (cerealista only), Configurações.

**The entry Contratos has two tabs on a cerealista** (backlog #84, `screens/finance/service-contracts.md`; designed 2026-11-24, **provisional until the user approves**, Q157). The Comercial entry "Contratos" holds two lists as two tabs, with no new group, drawn with `SectionNav` under the `PageHeader` of each page (the same pattern as Compras, below; `Tabs` is for panels of one page, 5.1):

| Tab | Route | Shown to |
|---|---|---|
| **Compra e venda** (first) | `/comercial/contratos` (with `/novo`, `/{id}`, `/{id}/editar`) | owner or `contract:read`; both kinds |
| **Prestação de serviço** | `/comercial/contratos/servico` (with `/novo`, `/{id}`, `/{id}/editar`, `/{id}/sugerir-tickets`, `/{id}/medicoes/nova`, `/{id}/medicoes/{medicao}`) | owner or `service_contract:read`; `grain_merchant` only |

The bar is drawn only when the member may read both; a farm never has it (the service routes by address show `NotAvailableState` without an API call), and a member who reads only one list sees that page with no bar, the entry opening it. The static segment `servico` comes before `{id}` in the router; an id is a UUID, so the two never meet. The entry is active for `/comercial/contratos` and every route below it (a segment match: `/comercial/contratos-de-socios` is not one). The pages keep their own `h1`: "Contratos" and "Contratos de prestação de serviço". The header of both has the button "Contratos de sócios" for who has `partner_contract:read` (2026-12-30): that list has no entry of its own.

**The entry Compras is one screen with two tabs** (`screens/finance/purchases.md` and `screens/procurement/purchase-requests.md`; decided by the user, Q143). The Comercial entry "Compras" holds two lists as two tabs, with no new group. The tabs are links to sibling routes drawn with `SectionNav` (not `Tabs`: 5.1), under the `PageHeader` of each page:

| Tab | Route | Shown to |
|---|---|---|
| **Grão (produtores)** (first, highlighted: the main business) | `/comercial/compras` | `grain_merchant` only: owner or `purchase:read` |
| **Pedidos de compra** | `/comercial/compras/pedidos` | owner or `purchase_request:read` |

**On a farm** the tab "Grão (produtores)" does not exist: the entry "Compras" opens `/comercial/compras/pedidos` with no tab bar and shows only to the member with `purchase_request:read` (an owner too); the grain purchases' pages by address (`/comercial/compras`, `/comercial/compras/nova`, `/comercial/compras/{id}`) show the "not available" state (6.7) without calling the API. A member who may read only one of them sees that page and no tab bar. The entry is active for any route that starts with `/comercial/compras` (the grain purchases' pages and the requests' pages alike). The pages below the second tab are `/comercial/compras/pedidos/novo`, `/{id}`, `/{id}/editar`, and `/comercial/compras/pedidos/configuracoes` (the last is reached from a button of the list, not from the sidebar). The routes of the grain purchases do not change. The label is "Compras" (the user's word); the grain page keeps its own `h1`, "Compras de grão".

The settings page has no permission of its own in the module (any member may read it, only an owner changes it); the entry shows to the members who work with sales and withdrawals, so a member with no finance permission does not see a menu item that leads nowhere.

Entries defined by the staff specs (backlog #34 and #36); the groups serve both company kinds. **Meu trabalho** is for the member whose account is linked to a current employee of the active company (`requires: employee`, 3.2): it has no permission, because the employee reads his own data without one. The shell reads `GET /employees/me` once after the first paint (`staleTime` 5 minutes) and, on a 404 or an error, does not draw the group, as 3.7 does for the removed companies. The two employee screens are phone-first (6.22).

| Group | Label | Route | Icon | Visible when |
|---|---|---|---|---|
| Geral | Dashboard | `/painel` (also current on `/`) | `LayoutDashboard` | who may read some figure or notice: any of `account:read`, `title:read`, `stock_balance:read`, `contract:read`, and in a cerealista also `finance_report:read`, `receiving_capacity:read`, `board_price:read` (#80, `screens/dashboard/home.md`) |
| Meu trabalho | Início | `/inicio` | `House` | a linked current employee |
| Meu trabalho | Meu ponto | `/meu-ponto` | `Clock` | a linked current employee |
| Equipe | Funcionários | `/funcionarios` | `HardHat` | `employee:read` |
| Equipe | Ponto | `/ponto` | `CalendarClock` | `time_punch:read` |

The employee's page (`/funcionarios/{id}`), his month (`/funcionarios/{id}/ponto`), and the sheet to print (`/funcionarios/{id}/ponto/{yyyy-MM}/folha`) are not in the sidebar: they are reached from the list and from the day's view. The icons may be aliases in the installed `lucide-react`.

Entries defined by the tasks specs (backlog #35); the group serves both company kinds. The first two are for every member, because the responsible always sees his own work; who has no permission at all keeps the short menu ("Before the rule", below), without Hoje, and reaches it from Início. The icon of the group is `ListTodo`.

| Group | Label | Route | Icon | Visible when |
|---|---|---|---|---|
| Tarefas | Hoje | `/tarefas/hoje` (also current on a run's page for who doesn't see Rotinas) | `Sun` | every member with at least one permission |
| Tarefas | Minhas tarefas (an outline `Badge` with the count of the person's tasks that are new, due today or late, while above 0; hidden text ", {n} precisam de você") | `/tarefas/minhas` | `ListChecks` | every member |
| Tarefas | Vistoria | `/tarefas/vistoria` | `Footprints` | `observation:create` |
| Tarefas | Tarefas | `/tarefas` | `ListTodo` | `task:read` |
| Tarefas | Observações | `/tarefas/observacoes` | `MessageSquareText` | `observation:read` |
| Tarefas | Relatório do dia | `/tarefas/relatorio` | `ClipboardList` | `observation:read` |
| Tarefas | Rotinas | `/tarefas/rotinas` (also current on `/tarefas/execucoes` and on a run's page) | `Repeat` | `routine:read` |
| Tarefas | Áreas e setores | `/tarefas/areas` | `MapPinned` | any of `sector:create`, `sector:update`, `sector:delete` |

"Tarefas" and "Resumo do mês" (`/tarefas/resumo`) are joined by a `SectionNav` named "Páginas de tarefas"; "Rotinas" and "Execuções" (`/tarefas/execucoes`) by a `SectionNav` named "Páginas de rotinas". "Quem recebe o relatório" (`/tarefas/relatorio/destinatarios`, owner only) is reached from the report page, not from the sidebar. The page "Áreas e setores" opens for every member (reading needs no permission) but its entry shows only to who can change something. The icons may be aliases in the installed `lucide-react`.

Entries defined by the farming specs (backlog #39); the group serves farms only, so a grain merchant never sees it and a direct link shows the "not available" state. The icon of the group is `Tractor`. Daily work first, then the report, then the registry:

| Group | Label | Route | Icon | Visible when |
|---|---|---|---|---|
| Lavoura | Aplicações | `/lavoura/aplicacoes` | `SprayCan` | `field_application:read` |
| Lavoura | Colheitas | `/lavoura/colheitas` | `Wheat` | `field_harvest:read` |
| Lavoura | Comparação da safra | `/lavoura/comparacao` | `GitCompareArrows` | `field_cost:read` |
| Lavoura | Talhões | `/lavoura/talhoes` | `LandPlot` | `field:read` |
| Lavoura | Máquinas | `/lavoura/maquinas` | `Tractor` | `field:read` |

"Talhões" and "Propriedades" (`/lavoura/propriedades`) are joined by a `SectionNav` named "Páginas de talhões e propriedades". The plantio's page (`/lavoura/plantios/{id}`) is not a menu entry: it is reached from the comparison, the talhão's page, and the lists.

Entries defined by the fiscal specs (backlog #11 to #13); the group serves both company kinds. The order is the one below: the daily work first, the set-up after it. "Perfil fiscal" shows to the owner and to who has `fiscal_profile:read`. The icons may be aliases in the installed `lucide-react`.

| Group | Label | Route | Icon | Visible when |
|---|---|---|---|---|
| Fiscal | Notas | `/fiscal/notas` | `FileText` | `invoice:read` |
| Fiscal | Regras fiscais | `/fiscal/regras` | `Grid3x3` | `tax_rule:read` |
| Fiscal | Perfis de cliente | `/fiscal/perfis` (opens the first of Perfis and Parceiros the member may read, as Códigos da balança does) | `UserRoundCog` | any of `tax_profile:read`, `partner_tax_profile:read` |
| Fiscal | NCM dos produtos | `/fiscal/produtos` | `ScanBarcode` | `product_tax:read` |
| Fiscal | Perfil fiscal | `/fiscal/perfil` | `Stamp` | `fiscal_profile:read` |

Entries defined by the payroll specs (#74; in the menu by the user's decision of 2026-12-29); the group serves both company kinds and sits after Equipe. A member without `payroll:read` sees no group. Conciliação, Rateio and Relatórios get their rows only when their pages exist.

| Group | Label | Route | Icon | Visible when |
|---|---|---|---|---|
| Folha | Folhas | `/folha` (also current on `/folha/nova`, `/folha/importar`, `/folha/{id}`) | `FileSpreadsheet` | `payroll:read` |
| Folha | Encargos | `/folha/encargos` | `Receipt` | `payroll:read` or `payroll_guide:manage` |
| Folha | Provisões | `/folha/provisoes` | `PiggyBank` | `payroll:read` |
| Folha | Rateio | `/folha/rateio` | `Split` | `payroll:read` |
| Folha | Custo por setor | `/folha/relatorios/centros-de-custo` | `ChartColumn` | `payroll:read` |
| Folha | Configurações | `/folha/configuracoes` (also current on its rubrics and sectors) | `SlidersHorizontal` | `payroll:read` |

Entries defined by the cameras specs (backlog #85, slice 1; placement decided 2026-11-30, Q161; texts provisional until the user approves); the group serves both company kinds and sits after Folha and before Cadastros. The icon of the group is `Cctv`:

| Group | Label | Route | Icon | Visible when | Kinds |
|---|---|---|---|---|---|
| Monitoramento | Câmeras | `/cameras` | `Cctv` | any of `camera:read`, `camera:watch` (Assistir includes Ver, Q163), **and** the catalog lists `camera:read` (`catalog: 'camera:read'`, 3.2) | both |

The camera's page (`/cameras/{id}`, `/cameras/{id}/configuracao`) and the register (`/cameras/nova`) are not sidebar entries; the item stays active on them. The cameras sit behind `FEATURE_CAMERAS`: with it off, `GET /permissions` lists no `camera:*` code, so the row is not drawn **even for an owner**, and `/cameras` by address shows "Página não encontrada" (6.7) without calling the API (decision of 2026-11-27 (3): inert in production, no visible route or menu). With the flag on but the media server not configured, the row shows and the page says so (`screens/monitoring/cameras.md`, The feature gate; Q164, decided 2026-11-30: the catalog stays independent of the media server's configuration).

The partner's own pages ("Contas para pagamento" and "Impostos retidos" of a partner) are **not** sidebar entries: they are reached through the `SectionNav` of the partner (`screens/party/partner-form.md`) and the row menu of the list of partners.

The two pages about a company that is gone (`/companhias/removidas`, `/companhias/exportacoes`) are not in the sidebar: they are in the Bare layout and are reached as 3.7 says.

Icon suggestions for the groups, so later specs stay consistent: Balança `Scale`, Estoque `Warehouse` (the group's own icon, when the rail needs one), Comercial `Wheat`, Financeiro `Wallet`, Fiscal `FileText`, Auditoria `ScrollText`, Tarefas `ListTodo`, Lavoura `Tractor`. Meu trabalho and Equipe have none: their entries carry the icons.

**The home (`/`)** shows the "Dashboard" page, the same as `/painel`, to a member with `contract:read` or with at least one card (`screens/dashboard/home.md`, ADR 0030 D11); for everyone else it redirects. `/painel` never redirects. "Dashboard" is not counted as "the first visible item" in the rule below, so the landing of the other members does not change. The rule, in order (Q144):

**Before the rule:** a member **without any permission** goes to **Início** (`/inicio`), linked to an employee or not: it has the punch, or says what is missing (`screens/staff/employee-home.md`). A member without any permission also has a short menu: only Início, Minhas tarefas, and, once his account is linked to a current employee, Meu ponto; Hoje is one tap from Início ("Minhas tarefas de hoje"). With one permission or more, the menu is the full one of the tables above (time-clock-invite AC-7, AC-8).

1. A member linked to a current employee who sees **no entry other than the ones every member sees** (Meu trabalho, Hoje, Minhas tarefas, Dados da companhia) goes to **Início** (`/inicio`): it has the punch, which is what he opens the app for.
2. Otherwise, the first visible item of the sidebar in the order of the groups above, **not counting the group Meu trabalho and the entries every member sees** (Hoje, Minhas tarefas, Dados da companhia), so a manager who is also an employee, and a clerk who only has a registry, land where they always did: Aplicações for a farm member who may read applications; Tickets for a cerealista member who may read tickets; Turnos for a dryer operator who may read shifts and not tickets (the operator's phone opens on the shift); Saldos for a member who may read balances and not tickets, and on a farm; Parceiros for a member who may read only partners.
3. **Hoje**, for a member who is not an employee and has nothing else to read (it is the first entry every member sees).

"Safras" is not a landing for a cerealista member without `harvest:read`, who sees only the closings there (`landsWith` in `lib/navigation.ts`).

When a module adds a real home, it replaces this redirect (see Q9 in section 14).

---
