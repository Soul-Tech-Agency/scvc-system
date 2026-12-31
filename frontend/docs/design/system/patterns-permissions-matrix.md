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

- A table-like grid in a `FieldSet` with a `FieldLegend` "Permissões". Rows are resources, columns are actions in this order: Ver (`read`), Criar (`create`), Editar (`update`), Remover (`delete`; the column of "Remover" reads "Revogar" for `integration_key` and "Cancelar" for `employee_payment`). Cells that do not exist for a resource are empty with a "—" and the hidden text "não existe".
- **Hint line.** A resource may carry one short sentence under its label when its columns would mislead (`lib/permissions.ts` holds it beside the label): a `FieldDescription` (`text-sm text-muted-foreground`), tied to the row by `aria-describedby`; on phones under the resource name. Today: `purchase_request`, `quote`, `purchase_approval`, `field_application`, `routine`, `payroll_summary`, and `camera`.

  | Resource | Hint line |
  |---|---|
  | `purchase_request` | Pedir e acompanhar. Remover cancela o pedido. Não mostra preços. |
  | `quote` | Preços das lojas e a compra. Editar também escolhe a loja, marca a compra e a desfaz. Dê Ver junto. |
  | `purchase_approval` | Criar aprova ou não aprova a compra. Dê Ver em Pedidos de compra junto. |
  | `field_application` | Remover cancela a aplicação. Criar também lança de novo no estoque. |
  | `routine` | Editar também conclui a execução de outra pessoa. Remover não apaga as execuções passadas. |
  | `payroll_summary` | Numa empresa pequena, o total pode ser o salário de uma pessoa. |
  | `camera` | Editar também gera uma nova chave para a câmera. |
  | `movement` | Criar inclui perda, ajuste, correção, transferência sem cobrança e estorno, além de Entradas e saídas de estoque. |
  | `stock_entry_exit` | Só entrada, saída, venda por transferência e transferência para outra companhia. |
- Each row has a row-level checkbox ("Marcar linha"); the header has "Marcar tudo" and "Limpar" (`ghost`, `sm`). Each action column header is a text; a click on it marks the column (button).
- Every checkbox has an accessible name: "{Ação} {recurso}" ("Ver Parceiros").
- **Owner-granted permissions (outside the grid).** A permission whose action is not Ver/Criar/Editar/Remover and that only an owner may grant is a separate `Checkbox` `Field` **inside the same `FieldSet` "Permissões", after the matrix and its helper line**, with a `Separator` above, its label in a `FieldLabel`, and its help in a `FieldDescription`. Today: `shared_account:use`, "Usar conta de outra companhia" (#78; the full rules are in `screens/finance/intercompany-payment.md` section 5), and, cerealista only (#128 S0, `screens/finance/shareholder-position.md`), `shareholder_account:read`, "Ver conta corrente de sócios" (help: "Ver quanto cada sócio deve à Cerealista e quanto ela deve a ele.") and `shareholder_account:post`, "Lançar na conta corrente de sócios" (help: "Marcar contas pagas em nome de um sócio. Exige também Ver conta corrente de sócios e Ver em Contas a pagar."); the two are drawn only on a grain merchant and are independent of each other. Two more, on both kinds, for the bank statement (#129 Q-32; PER-09): `bank_statement:create`, "Enviar extrato" (help: "Enviar o arquivo do extrato do banco no Fechamento. Exige também Ver em Contas e caixa."), and `bank_statement:reconcile`, "Conciliar extrato" (help: "Conferir o extrato do banco com os lançamentos, no Fechamento. Exige também Ver em Contas e caixa e Ver em Lançamentos."); the first is here although its action is Criar, so the matrix has no row for the statement. One more, on a grain merchant only (#173): `linked_ticket:manage`, "Desfazer ticket ligado a nota, contrato ou conta", right after "Aprovar ticket manual" (help: "Desfaz o lançamento de um ticket que já tem nota, contrato ou conta. Exige também Editar em Tickets. Por enquanto, o sistema ainda não bloqueia quem não tem esta permissão."; its last sentence leaves in the release that turns the refusal on). Before it, on a grain merchant only, `manual_ticket:create`, "Criar ticket manual", and `manual_ticket:manage`, "Aprovar ticket manual"; after it, on both kinds, `payroll_guide:manage`, "Registrar as guias de encargos da folha". Common rules: shown to every editor who sees the matrix (never hidden by role); for an editor who is not an owner it is **unavailable when unchecked**, with the reason as text (not a tooltip only), and stays **enabled when checked**, so it can be removed; "Marcar tudo", "Limpar" and the row/column buttons do not touch it; it is drawn only when `GET /permissions` lists it; integration keys do not show it. Unavailable means `aria-disabled="true"` (focusable, toggles ignored), not the `disabled` attribute, so the reason is read by keyboard and screen-reader users. It is part of the same `permissions` value as the grid.
- **Owner-granted permissions inside the grid** (`FISCAL_OWNER_GRANTED`): `tax_rule:create`, `tax_rule:update`, `tax_rule:delete`, `fiscal_profile:read` ("Perfil fiscal: Ver"), `product_tax:update`, `tax_profile:create`, `tax_profile:update`, `tax_profile:delete`, `partner_tax_profile:update`, `withholding_tax:create`, `withholding_tax:update`, and `withholding_tax:delete` keep their cells. For an editor who is not an owner they are disabled, whatever he holds, with the `Tooltip` "Só um dono pode dar esta permissão." and, under the matrix, "Só um dono pode dar Ver em Perfil fiscal e as mudanças em Regras fiscais, Perfis fiscais de cliente, Perfis fiscais dos parceiros, Dados fiscais dos produtos e Impostos retidos."; one the member already has stays enabled, so it can be taken away. An integration key's matrix draws one of them only when the key already holds it, and an editor who is not an owner may only untick it.
- **Disabled cells:** a permission the person editing does not hold (when they are not an owner) is disabled and shown unchecked with a `Tooltip` and the helper under the matrix: "Você só pode liberar permissões que você mesmo tem." A permission a member already has but the editor lacks stays checked and disabled; on a key it stays enabled while ticked, so anyone who may edit the key can take it away, and is disabled once unticked. A code may have a reason of its own in the place of that sentence, in the `Tooltip` and in the helper (`notGrantableReasons`): "Criar" in Tickets on an integration key (`screens/auth/integration-key-form.md`).
- **Resources that only served removed screens are shown only to be taken away** (`HIDDEN_RESOURCES` in `lib/permissions.ts`; user, 2026-12-24): `drying_cost`, `dryer`, `drying_shift` and `quality_standard`. The API still checks them (the assistants, the integration keys and the exports), so nothing is taken from anyone by itself: on the page of a member or key that already has one of these permissions, the matrix draws the row with only the cells saved as granted, and unticking and saving removes them. Nobody else sees the row, so none can be granted; until the save, ticking the cell again undoes the change.
- **Two codes are never a row** (#158, `ROWLESS_RESOURCES` in `lib/permissions.ts`): `title_without_salary:read` and `salary:read`. No row, column, or "Marcar tudo" marks them; they have a name for the lists that print a permission.
- **Excluded resources** are not shown (`integration_key`, `camera` with `camera:watch`, `manual_ticket`, `linked_ticket`, `printable_form`, `printable_form_template`, and `input_receipt` in a key's matrix).
- **Resources of modules the company's kind does not serve are not shown** (decided in Q66, option B). `GET /permissions` is one catalog for every company, so `lib/permissions.ts` also holds a map from each resource to its module and, for each module, the company kinds it serves (copied from the module's `COMPANY_KINDS`, the same copy the navigation's `kinds` make, 3.2). A row is drawn only when the active company's `kind` is among the kinds of the resource's module. Today three modules are not for both kinds: `weighing` and `drying` serve grain merchants only, and `farming` serves farms only. A farm's matrix has no `scale`, `ticket`, `participant_alias`, `product_alias`, `discount_alias`, `drying_cost`, `dryer`, or `drying_shift` row; a cerealista's has no `field`, `field_application`, `field_harvest`, or `field_cost` row. **A resource may also narrow its module's kinds on its own,** as a navigation row does (4): `receiving_capacity` belongs to the panel, which only a cerealista has, so it is hidden from the matrix of a farm although its module, `finance`, serves both. Decided by the user, 2026-10-26 (`backend/crates/finance/docs/company-kinds.md`): a farm's matrix also has no `board_price`, `purchase`, `withholding_tax`, `harvest_closing`, `partner_contract`, `service_contract`, or `service_statement` row, nor the `price:negotiate` field (all `grain_merchant` only, like `receiving_capacity`), and its `withdrawal` row has only "Ver" (user, 2026-12-29); `purchase_request`, `contract`, `sale`, `quality_standard`, `commission`, and the rest of `finance` stay. A permission already granted in a hidden resource stays stored and is sent back unchanged. A resource that is not in the map is shown, so a new module's rows are never hidden by a missing line. "Marcar tudo", "Marcar linha", and "Marcar coluna" touch only the rows that are shown. A permission the member or key already holds in a hidden resource is not shown, stays in the form's value, and is sent back unchanged: the matrix hides, it never removes. The screens never create such a permission; whether the API refuses one anyway is not documented.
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
| `stock_entry_exit` | Entradas e saídas de estoque |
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
| `title_without_salary` | Contas a pagar e a receber, sem os salários (never a row) |
| `salary` | Salário de cada pessoa (never a row) |
| `settlement` | Baixas |
| `contract` | Contratos |
| `partner_contract` | Contratos de sócios |
| `service_contract` | Contratos de prestação de serviço |
| `service_statement` | Medições dos contratos de serviço |
| `fixation` | Fixações |
| `contract_link` | Ligações entre contratos |
| `purchase` | Compras de grão |
| `sale` | Vendas |
| `board_price` | Lousa |
| `freight` | Fretes |
| `withdrawal` | Retiradas |
| `input_purchase` | Compras de insumos |
| `input_receipt` | Receber insumos |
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
| `receiving_capacity` | Capacidade de recebimento |
| `harvest_closing` | Fechamento de safra |
| `employee_payment` | Pagamentos a funcionários |
| `purchase_request` | Pedidos de compra |
| `quote` | Cotações e compra |
| `purchase_approval` | Aprovação de compras |
| `sector` | Áreas e setores |
| `task` | Tarefas |
| `observation` | Vistoria e observações |
| `routine` | Rotinas |
| `employee` | Funcionários |
| `time_punch` | Ponto |
| `payroll` | Folha |
| `payroll_summary` | Custos de pessoal (totais) |
| `face_check` | Conferência facial |
| `field` | Talhões, propriedades e plantios |
| `field_application` | Aplicações nos talhões |
| `field_harvest` | Colheitas dos talhões |
| `field_cost` | Custos dos talhões |
| `drying_cost` | Custo da secagem |
| `dryer` | Secadores e silos |
| `drying_shift` | Turnos de secagem |
| `camera` | Câmeras |

  `ticket:update` ("Editar" in the matrix) covers correcting a ticket, relaunching it into the stock, and undoing its launch. A key for the scale automation needs "Criar" in Tickets. Each module's spec adds its resources to this table. A resource not in the table is shown with its code (`finance_report`), so a missing label is visible and never breaks the screen; `lib/permissions-server.test.ts` reads the list of every module of the server and fails when a code has no name. A resource that has only some actions (`company` has only Editar; `movement` has only Ver and Criar; `stock_balance`, `request_record`, and `change_record` only Ver; `participant_alias`, `product_alias`, and `discount_alias` only Ver and Editar, where Editar of `discount_alias` marks the code that means moisture) shows "—" in the others.

  **Finance resources** and the actions each one has (the others show "—"): `account`, `title`, `contract`, `contract_link`, `freight`, and `category` have the four; `transaction`, `settlement`, `fixation`, and `board_price` have Ver, Criar, and Remover; `purchase` has Ver, Criar, and Editar; `sale` and `withdrawal` have Ver and Editar; `partner_contract` (shareholder-contracts AC-30, `grain_merchant` only; granted to nobody by default) has Ver, Criar, and Editar, where "Editar" also closes, reopens and removes a partner contract, links and unlinks its loads, and adds and removes the sócio's notes; `service_contract` (#84, `grain_merchant` only, granted to nobody by default; `contract:*` gives nothing here and the reverse holds) has the four, where "Editar" also closes and reopens a service contract, changes its waiver's end date, links and unlinks its tickets, and sends and removes its signed copies, and "Remover" removes the contract; `service_statement` has Ver, Criar, and Remover, where "Criar" opens the preview and confirms a statement and "Remover" is the **estorno** of a statement (the module calls it `delete`); a member who reads a service contract sees its tickets' weights and moisture without `ticket:read` (accepted, ADR 0034 security I4); `input_purchase` has Ver and Criar; `input_receipt` (#107, both kinds) has only Criar, which receives, closes and reopens, and says in its hint that it has no effect until receiving is on; `finance_report` has only Ver (its label also covers the harvest position and the closings; see "Receiving capacity and harvest closing" below). In this module "Editar" has a wider meaning in four places, and the screens say so in their spec: `contract:update` also closes a contract; `sale:update` also cancels a sale; `withdrawal:update` also cancels a withdrawal and links and unlinks it to a partner contract (ADR 0019 Decision 8); `purchase:update` and `sale:update` set the price. Sales and withdrawals have no "Criar": they follow the stock and are never typed.

  **Taxes, brokers, standards, and payment accounts (batch 1):** `withholding_tax` has the four actions ("Editar" also changes a producer's own setting for a tax; choosing the taxes of a purchase is part of `purchase:create` and `purchase:update`, not of this resource); `commission` has only Ver (commissions follow the deliveries and are never typed; setting a contract's broker is part of `contract:create` and `contract:update`); `quality_standard` has Ver and Editar ("Editar" sets, replaces, and removes a product's standard; a sale contract's own items follow `contract:create`, `contract:update`, and `contract:read`); `partner_payment_account` has the four, and it is its own resource because changing where money goes is a fraud risk (the owners are told whenever one is added or changed). Their modules are `finance` (the first three) and `party` (the last), both for farm and cerealista.

  **Fiscal resources:** `invoice`, `tax_rule`, and `tax_profile` have the four actions; `partner_tax_profile` and `product_tax` have only Ver and Editar (the others show "—"). In `invoice`, "Criar" also issues a note for a sale, sends a rejected one again, and attaches a received one; "Editar" also cancels an issued note and edits a received one; "Remover" removes a received note only. The fiscal profile and the certificate have no permission: they are owner only (`screens/fiscal/profile.md`), so no row exists for them. The company's data export (`data_export`) has none either: only the owner who asked reaches it.

  **Receiving capacity and harvest closing** (backlog #31 and #32; module `finance`): `receiving_capacity` has only Ver (the person at the scale holds it without the rest of finance); `harvest_closing` has only Criar ("Criar" opens the preview and closes a harvest; reopening a closing is the owner's and has no permission). Reading the position and the closings is `finance_report:read` ("Ver" of "Relatórios financeiros", whose label now also covers them), and `harvest_closing:create` is meant to go with it: alone, a member can preview and close but the module hides the position and the closings from him. `receiving_capacity` is cerealista only (the bullet on kinds above); `harvest_closing` is shown on both kinds.

  **Purchase requests (procurement)** and the actions each one has (the others show "—"): `purchase_request` and `quote` have the four; `purchase_approval` has only Criar. Where an action reaches further, the screens say so: `purchase_request:delete` is the **cancel** of a request (a request is never removed); `quote:update` also chooses the store, undoes the choice, marks the purchase (with or without a quote), and undoes it, and sends and removes a quote's files; `quote:create` also sends files to the quotes the member registered; `quote:read` is what shows the prices at all (a member without it sees requests with no quotes, choice, approval, or expense); `purchase_approval:create` is **approving and refusing** a choice, by a logged user (an integration key is refused). The company's setting «Exigir aprovação» has no permission: any member reads it, only an owner changes it. Their module is `procurement`, for farm and cerealista.

  **Tasks resources** and the actions each one has (the others show "—"): `sector` has Criar, Editar, and Remover (no Ver: every member reads areas and sectors; the resource covers the areas too); `task` has Ver, Criar, and Editar (no Remover: a task is canceled, never deleted); `observation` has Ver, Criar, and Editar; `routine` has the four. Where "Editar" or "Ver" reaches further, the screens say so: `task:read` shows every task of the company (the responsible always sees his own without it); `task:update` also cancels and reopens a task; `observation:read` also reads the day's report and the round's state, and is needed to be a recipient of the report by message; `observation:update` also removes another person's photo or video; `routine:update` also concludes someone else's run. Their module is `tasks`, for farm and cerealista. The recipients of the day's report and the module's other owner-only actions have no permission.

  **Staff and employee-pay resources** and the actions each one has (the others show "—"): `employee` has the four; `time_punch` has Ver and Editar (no Criar and no Remover: the employee's own punch needs no permission, and a punch is never removed, it is disregarded); `face_check` has Ver and Editar (slice 2, photos of failed checks; not built); `employee_payment` has Ver, Criar, and a third action whose column reads **Cancelar** instead of "Remover" (`employee_payment:delete`, as "Revogar" does for `integration_key`). Where "Editar" or "Ver" reaches further, the screens say so: `employee:update` also links or unlinks the account and terminates; `time_punch:read` shows every employee's punches and sheets (an employee reads his own without it); `time_punch:update` also closes and reopens a month. The employee's access is a member, which `member:create` grants; the module's only access without a permission is the employee's own data. Their modules are `staff` (the first three) and `finance` (the last), for farm and cerealista.

  **Farming resources** and the actions each one has (the others show "—"): `field` has the four (it covers propriedades, talhões, and plantios); `field_application` has Ver, Criar, and Remover (no Editar: an application is never changed; **"Remover" cancels the application**, and "Criar" also does "Lançar de novo"); `field_harvest` has the four; `field_cost` has only Ver (it reads a plantio's costs and the safra's comparison, which also show the finance module's expenses, so it is its own resource). Their module is `farming`, for farms only.

  **Drying resources:** `drying_cost` has Ver and Editar (Editar changes what counts in the cost); `dryer` has the four (it covers dryers and silos); `drying_shift` has the four ("Criar" opens a shift and adds readings, a person only: an integration key cannot; "Editar" changes the shift's data and changes or removes a reading; "Remover" removes a shift). Their module is `drying`, for grain merchants only. Marking a scale's discount code as moisture is `discount_alias:update`.

  **Cameras** (backlog #85, module `monitoring`, both kinds; Q163 and Q164 decided by the user 2026-11-30; texts provisional until the user approves, `screens/monitoring/camera-messages.md`): `camera` has the four (Ver: the grid, the status, the camera's page; Criar: register a camera, which shows its URL once; Editar: name and place, and a new key; Remover). Its codes are in `GET /permissions` `data` only while `FEATURE_CAMERAS` is on, so with the flag off the row is not drawn (the bullet "Source of the list" above); `implied` and `not_configured` come in the same answer (ADR 0033 D17.1).
  - **`camera:watch`** is the one action of a resource outside the four columns that any editor may grant: a `Checkbox` `Field` after the matrix and its helper line (with the owner-granted ones, under the same `Separator`), label "Assistir às câmeras ao vivo", description "Abre o vídeo ao vivo das câmeras. Já inclui Ver em Câmeras." It follows the ordinary rule of the grid, not the owner-only one: an editor who does not hold it sees it disabled with the helper "Você só pode liberar permissões que você mesmo tem."; "Marcar tudo", "Limpar", and "Marcar linha" of Câmeras include it; it is drawn only when the catalog lists it.
  - **Assistir includes Ver (Q163, decided).** The server treats `camera:watch` as implying `camera:read`, at the authorization check, never as a stored grant. In the matrix: while "Assistir às câmeras ao vivo" is checked, the cell "Ver Câmeras" **shows checked and is locked** (`aria-disabled="true"`, focusable), with the `Tooltip` "Incluído em “Assistir às câmeras ao vivo”." and the same reason as text in the field's helper line, "Com Assistir marcado, Ver em Câmeras fica marcado e não pode ser desmarcado." (never a tooltip only). The form's value is not changed by the lock: `camera:read` is sent only if Ver was checked on its own; unchecking Assistir unlocks Ver and shows its own value again. "Limpar" and "Marcar linha" act on both. The same derivation holds everywhere in the interface: `useCan('camera:read')` is true for a member holding `camera:watch` (section 8), so an editor who holds only Assistir may also grant Ver.
  - **Not configured yet (Q164, decided: option C plus a badge; A rejected).** The catalog is not coupled to the media server's configuration: with the flag on and the video server not configured, the camera permissions stay visible and can be granted ahead (harmless: the camera screens show "As câmeras ainda não estão ligadas"). The matrix then marks them: beside the resource label "Câmeras" and the label "Assistir às câmeras ao vivo", a `Badge` `info` with `VideoOff`, "Ainda não ligadas", and under the row's hint the line "O servidor de vídeo ainda não foi configurado. Você já pode dar estas permissões; as telas de câmeras avisam até elas serem ligadas." The matrix knows it from the catalog itself (ADR 0033 D17.1): a code listed in `GET /permissions` `not_configured` gets the badge on its row or field; with `not_configured` empty, or missing in an older answer, no badge. No extra read.
  - **An integration key never shows `camera` nor `camera:watch`** (B11, AC-14: `auth` refuses `camera:*` and `camera_recording:*` on keys), as `integration_key` is excluded from a key's matrix. `camera_recording:read` (slice 2) is not in the catalog yet and is designed with slice 2.

  **Negociar preço** (backlog #97, module `finance`, grain merchant only): `price:negotiate` is a `Checkbox` `Field` after the matrix, with the ordinary rule of `camera:watch` (whoever holds it may give it; "Marcar tudo" and "Limpar" include it), and no resource row. It is shown in a key's matrix too. Label "Negociar preço". Description while nothing checks it: "Dê a quem vai poder usar um preço diferente do sugerido nas compras, nas fixações de compra, nas sacas acima de um contrato de compra e na venda de grão a produtor. Por enquanto, o sistema ainda não bloqueia quem não tem esta permissão." When the refusal is turned on, it becomes the text of `docs/product/features/lousa-suggested-price.md` (at the repository root).
