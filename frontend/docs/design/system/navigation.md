# Navigation by company kind (section 4)

## 4. Navigation by company kind

`CompanyKind`: `farm` (Fazenda) and `grain_merchant` (Cerealista). The kind decides the menu (see Company kinds in `backend/docs/authorization.md`); modules that do not serve the kind are absent from the sidebar, and a direct link to them shows the "not available" state (6.7). The permissions matrix (6.10) hides the resources of those modules the same way (Q66).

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

Entries added by the batch-1 specs (taxes withheld from purchases, brokers on contracts, quality standard of sale contracts); both groups serve both company kinds. **Padrões de classificação** closes the group Comercial, because it is set-up that the contracts use. **Impostos retidos** and **Comissões** sit in Financeiro after "Fretes" and before "Categorias", the order of the money that is owed:

| Group | Label | Route | Icon | Visible when |
|---|---|---|---|---|
| Comercial | Padrões de classificação | `/comercial/padroes-de-classificacao` | `ClipboardCheck` | `quality_standard:read` |
| Financeiro | Impostos retidos | `/financeiro/impostos-retidos` (opens the first of "Retenções" and "Impostos cadastrados" the member may read, as Códigos da balança does) | `Percent` | any of `purchase:read`, `withholding_tax:read` |
| Financeiro | Comissões | `/financeiro/comissoes` | `BadgePercent` | `commission:read` |

The partner's own pages ("Contas para pagamento" and "Impostos retidos" of a partner) are **not** sidebar entries: they are reached through the `SectionNav` of the partner (`screens/party/partner-form.md`) and the row menu of the list of partners. The order inside Financeiro becomes: Contas a pagar, Contas a receber, Contas e caixa, Lançamentos, Compras de insumos, Fretes, Impostos retidos, Comissões, Categorias, Resumo por categoria, Configurações.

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
