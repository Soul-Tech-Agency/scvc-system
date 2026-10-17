# Patterns: the permissions matrix (section 6.10)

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
| `partner_payment_account` | Contas para pagamento dos parceiros |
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
| `withholding_tax` | Impostos retidos |
| `commission` | Comissões dos corretores |
| `quality_standard` | Padrões de classificação |
| `invoice` | Notas fiscais |
| `tax_rule` | Regras fiscais |
| `tax_profile` | Perfis fiscais de cliente |
| `partner_tax_profile` | Perfis fiscais dos parceiros |
| `product_tax` | Dados fiscais dos produtos |

  `ticket:update` ("Editar" in the matrix) covers correcting a ticket, relaunching it into the stock, and undoing its launch. A key for the scale automation needs "Criar" in Tickets. Each module's spec adds its resources to this table. A resource not in the table is shown with its code (`finance_report`), so a missing label is visible and never breaks the screen. A resource that has only some actions (`company` has only Editar; `movement` has only Ver and Criar; `stock_balance`, `request_record`, `change_record`, and `discount_alias` only Ver; `participant_alias` and `product_alias` only Ver and Editar) shows "—" in the others.

  **Finance resources** and the actions each one has (the others show "—"): `account`, `title`, `contract`, `contract_link`, `freight`, and `category` have the four; `transaction`, `settlement`, `fixation`, and `board_price` have Ver, Criar, and Remover; `purchase` has Ver, Criar, and Editar; `sale` and `withdrawal` have Ver and Editar; `input_purchase` has Ver and Criar; `finance_report` has only Ver. In this module "Editar" has a wider meaning in four places, and the screens say so in their spec: `contract:update` also closes a contract; `sale:update` also cancels a sale; `withdrawal:update` also cancels a withdrawal; `purchase:update` and `sale:update` set the price. Sales and withdrawals have no "Criar": they follow the stock and are never typed.

  **Taxes, brokers, standards, and payment accounts (batch 1):** `withholding_tax` has the four actions ("Editar" also changes a producer's own setting for a tax; choosing the taxes of a purchase is part of `purchase:create` and `purchase:update`, not of this resource); `commission` has only Ver (commissions follow the deliveries and are never typed; setting a contract's broker is part of `contract:create` and `contract:update`); `quality_standard` has Ver and Editar ("Editar" sets, replaces, and removes a product's standard; a sale contract's own items follow `contract:create`, `contract:update`, and `contract:read`); `partner_payment_account` has the four, and it is its own resource because changing where money goes is a fraud risk (the owners are told whenever one is added or changed). Their modules are `finance` (the first three) and `party` (the last), both for farm and cerealista.

  **Fiscal resources:** `invoice`, `tax_rule`, and `tax_profile` have the four actions; `partner_tax_profile` and `product_tax` have only Ver and Editar (the others show "—"). In `invoice`, "Criar" also issues a note for a sale, sends a rejected one again, and attaches a received one; "Editar" also cancels an issued note and edits a received one; "Remover" removes a received note only. The fiscal profile and the certificate have no permission: they are owner only (`screens/fiscal/profile.md`), so no row exists for them. The company's data export (`data_export`) has none either: only the owner who asked reaches it.
