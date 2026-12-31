# Cadastrar ou editar contrato de sócio

**Routes:** `/comercial/contratos-de-socios/novo` (optional `socio`, `produto` and `safra` in the URL) and `/comercial/contratos-de-socios/{id}/editar` · **Layout:** App · **Users:** the office clerk, the owner · **Permission to open:** owner or `partner_contract:create` (new); owner or `partner_contract:read` (edit), which is read-only without `partner_contract:update` and for a closed contract. Choosing the buyer, product and harvest needs `partner:read`, `product:read` and `harvest:read` · **Company kinds:** grain merchant only

Rules: `docs/product/features/shareholder-contracts.md` AC-1 to AC-7, AC-9, AC-34. Calls and names follow ADR 0019 (`build/arch-partner-contracts` @ 7b30a0a8; see `partner-contracts.md`). Patterns: `design-system.md` 6.3, 6.12, 7.1, 7.2, 7.5, 8, 9. The model is `contract-form.md`, with most of it left out.

## Purpose

Register what the sócio agreed with his buyer: who sells, who buys, which grain of which harvest, how much, at what price per saca, and when it is delivered. The form is **much smaller than a company contract's**: no kind, no "a fixar", no payment, no broker, no classification standard, no other buyers and no barter (AC-34). The money goes from the buyer to the sócio, so nothing here creates a conta (AC-9), and the form says so once.

## Layout

New contract, desktop:

```
+------------------------------------------------------------------+
| Contratos de sócios / Novo contrato de sócio                     |
|                                                                  |
| Novo contrato de sócio                                           |
| A venda é do sócio: o comprador paga direto a ele e nada entra   |
| nas contas nem no resultado da empresa.                          |
|                                                                  |
| O contrato                                                       |
| Número do contrato                                               |
| [ 004/2026 ]                                                     |
| Sugerido pelo sistema. Os contratos de sócios têm numeração      |
| própria, separada dos contratos da empresa.                      |
| Vendedor (sócio)                   Comprador                     |
| [ Magno Antonio Moreira Lemos v ]  [ Trading Y              v ]  |
| Produto                            Safra                         |
| [ Soja                    v ]      [ Soja 2025/26           v ]  |
| Quantidade                         Preço por saca                |
| [ 5.000,00 ] [ sc v ]              [ R$ 121,00 ] por saca        |
|                                                                  |
| +--------------------------------------------------------------+ |
| | Saldo de Magno em Soja 2025/26                               | |
| |   No armazém hoje                         18.430,00 sc       | |
| |   A entregar em outros contratos de sócio  3.000,00 sc       | |
| |   Livre para este contrato                15.430,00 sc       | |
| | É só um aviso: as cargas saem do saldo dele quando saírem.   | |
| +--------------------------------------------------------------+ |
|                                                                  |
| Entrega                                                          |
| De                                 Até                           |
| [ 10/11/2026 ] [cal]               [ 30/11/2026 ] [cal]          |
| Observações (opcional)                                           |
| [____________________________________________]                  |
|                                                                  |
|                  [ Cancelar ] [ Cadastrar contrato de sócio ]    |
+------------------------------------------------------------------+
```

- **Width and sections:** `max-w-2xl`. Two sections with an `h2` and a `Separator`: "O contrato" and "Entrega".
- **The line under the title** is the page's description, never dismissible. It is the one place in the form that says no money goes through the company (AC-9).
- **Edit mode:** the title is "Contrato de sócio {número} · {sócio} para {comprador}" and the breadcrumb "Contratos de sócios / {número} / Editar".

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `Select` (the seller), `PartnerCombobox` (the buyer), `ProductCombobox` (grain), `HarvestSelect`, `QuantityInput`, `MoneyInput`, `DateInput`, `Textarea`, `Alert`, `LabeledValue`, `FormActions`, `ConfirmDialog` (`simple`, the leave guard of 6.20), `Skeleton`, `Spinner`. The balance block is `SellerBalanceHint`, local to `features/finance`.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Número do contrato | `Input`, up to 30 characters, `tabular-nums`, `autocomplete="off"` | no on a new contract (empty: the system chooses on saving); **yes** on edit | the suggestion of `GET /partner-contracts/next-number` | "Informe o número do contrato." (edit) · "Use no máximo 30 caracteres." · from the API (409 `partner_contract_number_in_use`), under the field: "Já existe um contrato de sócio com o número {número}." | `number` |
| Vendedor (sócio) | `Select` of the **current** sócios of the settings (`GET /finance/settings`, `shareholders`, by name). New only: on edit it is a `LabeledValue` with the line "O vendedor não muda depois de cadastrado." (AC-4) | yes | the URL's `socio` when that partner is a current sócio; else none | "Escolha o sócio que vende." · from the API (AC-2, 422 `partner_contract_seller_not_shareholder`): "Só um sócio cadastrado nas configurações pode ser o vendedor." | `seller_id` |
| Comprador | `PartnerCombobox` (every partner), with the seller **left out** of the options | yes | empty | "Escolha o comprador." · "O comprador não pode ser o próprio vendedor." (AC-2; also from the API, 422 `invalid` on `buyer_id`) | `buyer_id` |
| Produto | `ProductCombobox` of grain | yes | the URL's `produto` | "Escolha o produto." · `product_not_grain`: "Escolha um produto do tipo grão." | `product_id` |
| Safra | `HarvestSelect` of the product's crop, no "Sem safra"; disabled until a product is chosen ("Escolha o produto primeiro.") | yes | the URL's `safra`; else the only harvest of that crop in progress today, marked "Sugerida" | "Escolha a safra do contrato." · `harvest_crop_mismatch`: its message | `harvest_id` |
| Quantidade | `QuantityInput` (7.2), `sc` by default, `kg` in the unit `Select`; on edit, the saved value is selected on the first click or tap, so what is typed replaces it (2026-12-24) | yes | empty | "Informe a quantidade." · "A quantidade deve ser maior que zero." · "Use até 2 casas decimais." | `quantity` (grams) |
| Preço por saca | `MoneyInput` with the addon "por saca"; **zero allowed** (AC-1); on edit, the saved value is selected on the first click or tap, so what is typed replaces it (2026-12-24) | yes | empty | "Informe o preço por saca. Use R$ 0,00 se não houver." | `price_per_sack` (cents) |
| Entrega, de | `DateInput` | yes | today | "Informe o início da entrega." · "Data inválida. Use dd/mm/aaaa." | `delivery_from` |
| Entrega, até | `DateInput` | yes | the end of the harvest's period, once a harvest is chosen; empty when the harvest ended before the start of the delivery | "Informe o fim da entrega." · "A data final não pode ser antes da inicial." | `delivery_until` |
| Observações (opcional) | `Textarea`, 3 rows | no | empty | — | `notes` |

**The seller's list:**
- **No sócio in the settings:** the page does not show the form. It shows the empty state of `partner-contracts.md` ("Só um sócio cadastrado nas configurações pode vender por aqui…", with "Informar os sócios" for an owner).
- **A sócio whose name the member may not see:** shown as "Sócio sem nome visível" and still selectable. The settings already send `partner_name: null` in that case (`settings.md`).
- **A purged sócio** is not in the settings, so it is not offered.

**Kept consistent by the form:**
- **Changing the product** clears the harvest.
- **Choosing a seller** removes him from the buyer's options; if he was the chosen buyer, the buyer is cleared with the polite status "O comprador não pode ser o próprio vendedor. Escolha outro."
- **No sentence of payment:** none applies. The line under the title replaces it.

## The number

- **Same behaviour as `contract-form.md`** ("The number on the form"): the suggestion, sending only a typed number, the toast that names the number saved, and the 409 under the field. The sequence is the partner contracts' own (AC-3), so there is no kind to wait for: the suggestion is asked as the page opens.
- **The helper** says why: "Sugerido pelo sistema. Os contratos de sócios têm numeração própria, separada dos contratos da empresa." Once the person types, it reads only "Os contratos de sócios têm numeração própria, separada dos contratos da empresa."
- **When the suggestion fails:** "Não foi possível buscar o próximo número. Deixe em branco: o sistema escolhe ao salvar."

## The seller's balance, as advice (AC-6)

`SellerBalanceHint` appears under "Quantidade" and "Preço por saca" once the seller, the product and the harvest are chosen. It is advice: **it never disables the button and never blocks saving.**

- **Its content:** three `LabeledValue` rows from the API, using the figure for the chosen seller, product and harvest, minus what is still to deliver on his **other** open partner contracts (on edit, this one is left out of "outros").
  - "No armazém hoje": the seller's balance of the product in the harvest, which may be negative, written "−300,00 sc".
  - "A entregar em outros contratos de sócio".
  - "Livre para este contrato": the first minus the second, which may also be negative.
- **The line under it:** "É só um aviso: as cargas saem do saldo dele quando saírem."
- **When the quantity is greater than "Livre para este contrato",** the block becomes an `Alert` `warning` (`TriangleAlert`) with the AC-6 sentence as its text: "O saldo de {sócio} hoje é menor que o contrato. As cargas ainda saem; o que faltar fica como saldo negativo." The rows stay under it.
- **When it is announced:** the change to the warning gets one polite status. Typing never makes it announce at every key; it waits 500 ms after the last change of the quantity.
- **Loading:** a `Skeleton` of three rows. **A failed read:** the block reads "Não foi possível ler o saldo de {sócio}. Você pode cadastrar mesmo assim." with "Tentar de novo".
- **On edit**, the block shows only when the quantity is **raised** above the saved one (AC-6, "or raising the quantity"). Lowering it or changing other fields shows nothing.
- **Who sees the numbers** (ADR 0019 Decision 5, the PO's rule): the owner, or a member who **also** has `stock_balance:read`. For anyone else the API answers `data: null`, and the block is **not drawn at all**: no rows, no warning, no line in its place. The form works the same without it. The frontend does not check `stock_balance:read` itself; it follows `null`.
- **When it is asked:** only by the owner or a member with `partner_contract:create` (new) or `partner_contract:update` (edit); the call is the only one allowed to them.

Call: `GET /partner-contracts/seller-balance?seller_id=&product_id=&harvest_id=[&exclude_id=]` (on edit, `exclude_id` is this contract) answering `{ data: { balance, open_to_deliver, available } | null }` in grams. The rows map as: "No armazém hoje" = `balance`, "A entregar em outros contratos de sócio" = `open_to_deliver`, "Livre para este contrato" = `available`. Register and update never call it, and nothing is refused by it.

## Editing

- **What changes:** the buyer, the quantity, the price, the period and the notes, while the contract is open (AC-4). The seller is the `LabeledValue` above. The number changes too, required.
- **A closed contract:** the edit page is read-only, showing the values as `LabeledValue`s and an `Alert` `info` "Este contrato está encerrado. Reabra-o para mudar." With `partner_contract:update`, the alert carries the button "Reabrir contrato", whose confirmation is in `partner-contract.md`.
- **What is sent:** only the changed fields, with the contract's `version`. A 409 `conflict` shows an `Alert` "Este contrato foi alterado por outra pessoa." with "Atualizar".
- **Quantity below what was delivered:** this is allowed and refused by nothing, because delivering above the contract is allowed (AC-13). The contract's page then shows "Entregue acima do contrato".

## Actions

| Action | What it does | Call |
|---|---|---|
| Cadastrar contrato de sócio (pending "Cadastrando…") | 201: toast "Contrato de sócio {número} cadastrado." and goes to its page | `POST /partner-contracts` |
| Salvar alterações (pending "Salvando…") | 200: toast "Alterações salvas." and goes to its page | `PATCH /partner-contracts/{id}` with `{ version, …changed fields }` |
| Cancelar | back to where the person came from; the leave guard of 6.20 asks first when something was typed; a new one without `partner_contract:read` goes to `/`, and the list in the breadcrumb is not a link | none |

**Submitting:**
- **Double submit:** the button is disabled from the first click until the answer.
- **Errors:**
  - A 422 on a field goes under that field, and the first invalid field takes the focus.
  - A 422 not on a field, or a 403, shows an `Alert` destructive at the top.
  - A 403 also refreshes the member's permissions.
  - A network failure shows an `Alert` "Sem conexão com o servidor. Confira a internet e tente de novo." and keeps what was typed.

## States

| State | What the user sees |
|---|---|
| Loading (edit, or the sócios on new) | the header, then the skeleton of the fields |
| No sócio | the empty state above, no form |
| Not found (edit) | 6.7, "Voltar para contratos de sócios" |
| No permission | `ForbiddenState` |
| A picker without permission | "Você não tem permissão para ver os parceiros." (or produtos, safras) in place of the field, and the button is disabled with that reason |
| Lost answer on a register (no response, a timeout, a 5xx) | `Alert` destructive at the top of the form, focused: "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; what was typed stays (see "Sending again") |
| Already saved (200), in the form that lost the answer of the key's first request | info toast "Este registro já tinha sido salvo. Nada foi duplicado.", then as a success |
| Already saved (200) in any other case, 422 `idempotency_key_reused`, `idempotency_record_removed` | `Alert` destructive at the top of the form, focused, with "Este registro já tinha sido salvo. Nada foi duplicado." or the API's message; under it, the link "Ver contratos de sócios", in another tab (only with `partner_contract:read`), and the button "Registrar outro"; what was typed stays |

## Sending again

The same rules as in `title-form.md`, "Sending again". What is particular here:

- The pending key is of the path `/partner-contracts`.
- After a lost answer or an earlier record the contracts of sócios are read again.
- Who can't read them gets no link, and goes to the home (`/`) instead of the list or the contract.

## Responsive

Two columns from 768 px, one column below. The balance block is full width. At 360 px the footer stacks with the primary button on top, at 44 px. No sideways scroll at 320 px.

## Accessibility

- **Fields:** each has a visible label, with its helper and error tied by `aria-describedby` and `aria-invalid`.
- **The seller on edit** is text, not a disabled input.
- **The balance block:** a `section` named "Saldo de {sócio} em {safra}". Its rows are a `dl`, and negative figures carry the minus sign (U+2212), never color alone. The warning is the `Alert` with its icon and words.
- **Focus:** it goes to the first field on new and to the title on edit. After an error it goes to the first invalid field.
- After a lost answer or an earlier record, focus goes to the `Alert`, and "Ver contratos de sócios" says that it opens in another tab.

## Acceptance criteria covered

AC-1 (the fields and their rules), AC-2 (seller must be a sócio; buyer not the seller), AC-3 (own number, suggested, changeable), AC-4 (what changes while open; the seller never; closed is read-only until reopened), AC-6 (the advisory balance and its sentence), AC-9 (no conta, said under the title), AC-34 (none of the company contract's parts).
