# Troca por insumos no contrato de venda (barter), e "Compensado na troca" nas contas

**Routes:** no new route. Changes four existing screens:

| Screen | Route | Spec | What changes |
|---|---|---|---|
| Cadastrar ou editar contrato | `/comercial/contratos/novo`, `/comercial/contratos/{id}/editar` | `contract-form.md` | the section "Troca por insumos" (choose the buyer's input purchases; sacas, value, and the rest in money) |
| Um contrato | `/comercial/contratos/{id}` | `contract.md` | the section "Troca por insumos" (what was offset and what is left) and the payment line |
| Uma conta | `/financeiro/{tipo}/{id}` | `title.md`, `settlement-dialog.md` | a baixa of kind "Compensado na troca", and its estorno |
| Uma compra de insumos | `/financeiro/compras-de-insumos/{id}` | `input-purchase.md` | the line "Na troca do contrato …" |

**Users:** the owner and the office clerk of a farm or a cerealista · **Permissions:** the contract's own (`contract:create`, `contract:update`, `contract:read`); choosing the input purchases needs `input_purchase:read`; the baixas follow `settlement:read` and `settlement:delete` as today · **Company kinds:** farm and grain merchant (AC-10)

Rules: `backend/crates/finance/docs/contracts.md` (Barter, Errors), `backend/crates/finance/docs/titles-and-settlements.md` (Settlement, the offset), `docs/adr/0003-barter-offset.md` (API contract slice 1), `docs/product/features/barter.md` (slice 1: AC-1 to AC-6, AC-8 to AC-12). API: `backend/openapi.json` of `build/barter` (`BarterBody`, `BarterData`, `BarterPurchaseData`, `SettlementData.kind` and `offset`, `GET /input-purchases?in_barter=`). Decisions: `docs/delivery/decisions.md`, 2026-10-27. Patterns: `design-system.md` 6.1, 6.3, 6.5, 6.9, 6.12, 7.1, 7.2, 8, 9.

## Purpose

A buyer delivers fertilizer, seed, or agrochemicals before planting and is paid in sacas at the harvest. The person marks, on the sale contract, which input purchases the grain pays; from then on every delivery pays them down by itself, with no money moving in any account. The screens answer three questions in the business's words: **how many sacas are in troca and how many in money**, **how much of the troca is still owed**, and, on a conta, **why it was settled with no account** ("Compensado na troca").

## Words

| Word on screen | Meaning |
|---|---|
| Troca | the barter part of the contract |
| Compras de insumos da troca | the input purchases the contract pays |
| Em dinheiro | the contract's sacas beyond the troca, paid by its modality |
| Compensado na troca | a baixa with no account: the sale's conta a receber against the inputs' conta a pagar |
| Compensação | the pair of baixas; estornar one estorna both |

## Contract form (`contract-form.md`): section "Troca por insumos"

### Where and when

- **With other buyers on the contract** (#71): the group shows the `Alert` (info) "A troca ainda não aceita mais de um comprador. Tire os outros compradores para montar a troca." and no fields (`barter_several_buyers`); see `contract-buyers.md`.

A `Collapsible` "Troca por insumos (opcional)" between "Pagamento" and "Entrega", closed on a new contract; it opens by itself on a contract that has a troca, or when one of its fields has an error. It is a sale contract's part:

- **On a farm** (always a sale): always drawn.
- **On a cerealista**: drawn only while "Venda" is chosen. Choosing "Compra" hides it, keeps the choice in the form's state, and sends nothing (as the classification standard does). If the API still answers that a troca is on a purchase contract, the form shows the API's message, "A troca só vale para contrato de venda.", in an `Alert` at the top of the section.
- **Needs the buyer and a fixed price.** Until a buyer is chosen, the group shows only "Escolha o comprador primeiro." With "A fixar", it shows only the `Alert` (info) "A troca precisa de preço fixo no contrato." and no list.
- A member without `input_purchase:read` sees, in the group, "Você não vê as compras de insumos, por isso não pode montar a troca." and no list; an existing troca stays as it is (nothing is sent).

```
| v Troca por insumos (opcional)                                     |
|   Insumos que o comprador entregou e que este contrato paga em     |
|   sacas.                                                           |
|   Compras de insumos de Agro Insumos                               |
|   +--------------------------------------------------------------+ |
|   | [x] 10/09/2025  NF 1234   Adubo 04-14-08   R$ 120.000,00     | |
|   | [ ] 02/10/2025  NF 1290   Semente soja      R$  35.000,00     | |
|   +--------------------------------------------------------------+ |
|   Troca        1.000,00 sc  (R$ 120.000,00)                        |
|   Em dinheiro    500,00 sc                                         |
```

### The list of input purchases

A compact `Table` with a `Checkbox` per row (6.1, a multiple choice inside a form; not a combobox, because the person compares dates and values side by side, and a buyer has few of them).

| Column | Content | API field |
|---|---|---|
| (choose) | `Checkbox`, accessible name "Usar na troca a compra de {data}, nota {número}, {valor}" | `id` |
| Data | `dd/mm/aaaa`, right | `purchased_on` |
| Nota | "NF {número}"; "Sem nota" in `text-muted-foreground` | `invoice_number` |
| Itens | the first item's product name, then "+{n}" when more; truncated with the full list in `title` | `items[].product_name` |
| Valor | `Money`, right | `total` |

- **Source:** `GET /input-purchases?supplier_id={partner_id}&in_barter=false&status=registered&per_page=100` (`finance_input_purchase_list`), newest first. On edit, the contract's own purchases (`barter.input_purchases` of `GET /contracts/{id}`) are added on top, checked: `in_barter=false` leaves them out.
- Above the table, the subtitle "Compras de insumos de {comprador}". Changing the buyer reloads the list and **clears the choice**, saying "As compras de insumos da troca foram tiradas: elas eram de outro fornecedor." (only the buyer's own purchases may be in the troca, Q5 (a)).
- Changing the price from "Preço fixo" to "A fixar" clears the choice, saying "A troca precisa de preço fixo no contrato. As compras de insumos foram tiradas da troca." (the same polite clearing as the modality "Por fixação").
- **None to choose:** "Nenhuma compra de insumos de {comprador} livre para a troca. Registre a compra de insumos com ele como fornecedor antes." with the link "Registrar compra de insumos" (`/financeiro/compras-de-insumos/nova`, with `input_purchase:create`). The form keeps what was typed (the link opens in a new tab, with the external-link icon and "(abre em nova aba)" in its accessible name).
- Loading: three `Skeleton` rows. Error: inline `Alert` "Não foi possível carregar as compras de insumos." with "Tentar de novo"; the rest of the form still saves (without a troca).

### The figures under the list

Computed on the client from the checked purchases and the price; the API answers the same numbers after saving (AC-1).

| Line | Content |
|---|---|
| Troca | "{sacas} sc (R$ {soma})": sacas = sum of the checked `total` ÷ `price_per_sack`, to 2 places (half up); `Quantity` and `Money`, `tabular-nums` |
| Em dinheiro | "{quantidade − sacas da troca} sc"; "Nenhuma: todas as sacas pagam a troca." when 0 |
| No price yet | instead of both lines: "Informe o preço por saca para ver quantas sacas a troca vale." |
| Above the contract | the troca's sacas above the contract's quantity: the line "Troca" turns into the field error, `text-destructive` with `CircleAlert`: "A troca passa da quantidade do contrato." (also the API's message, field `barter`); the submit still goes, so the API is the judge |

### The sentence of the payment

The sentence of "How the payment is told" gets a prefix when a troca is chosen and the price is set:

- With money left: "As primeiras {x} sc pagam a troca, sem movimentar conta. As outras {y} sc: {frase da modalidade}" (e.g. "As primeiras 1.000,00 sc pagam a troca, sem movimentar conta. As outras 500,00 sc: cada venda é cobrada 30 dias depois dela.").
- All in troca: "Todas as sacas pagam a troca, sem movimentar conta. Se entregar mais que o contrato, o excedente segue: {frase da modalidade}"
- The modality stays required, as the API asks it of every contract.

### Fields

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Compras de insumos da troca | the checklist above | no | none (new); the contract's purchases (edit) | "A troca passa da quantidade do contrato." · from the API, under the group: `barter_supplier_not_buyer` ("A troca só paga insumos comprados do próprio comprador do contrato."), `barter_purchase_linked` ("Esta compra de insumos já está em outro contrato de troca."), `pricing` on the field "Preço" ("A troca precisa de preço fixo no contrato."), the purchase contract's ("A troca só vale para contrato de venda.") | `barter.input_purchase_ids` |

**What is sent.** `POST /contracts`: `barter: { input_purchase_ids }` only when at least one is checked; else nothing. `PATCH /contracts/{id}`: `barter` only when the choice changed; an emptied choice sends `barter: null` (clears the troca).

### Editing

One row added to the table of "Editing a contract":

| Part | Editable when | Locked text |
|---|---|---|
| Troca por insumos | no delivery and no fixation yet (`delivered` and `fixed` zero), like the price (ADR 0003 Q-1 (a)); the API refuses otherwise with `contract_in_use` | the group shows the chosen purchases as a read-only list (no checkboxes) and "Já há entregas neste contrato: a troca não muda mais." |

- **The quantity on edit** gets one more floor: not below the troca's sacas (`contract_quantity_below_used`, "A quantidade não pode ficar abaixo do que já foi entregue, fixado ou ligado."); the helper "Pelo menos {x} sc." takes the largest of delivered, fixed, covered, and the troca.
- Unchecking every purchase on edit opens no confirmation: nothing was offset yet (the troca can only change before the first delivery).

## Contract page (`contract.md`)

### "O contrato", the payment line

"Pagamento" shows the same sentence as the form, with the troca's prefix ("As primeiras 1.000,00 sc pagam a troca, sem movimentar conta. As outras 500,00 sc: cada venda é cobrada 30 dias depois dela.").

### Section "Troca por insumos"

Drawn only when `barter` is not `null`, right after "O contrato" (before "Padrão de classificação"), because it is part of what was agreed and the first thing the farm checks at the harvest.

```
| Troca por insumos                                        [Faltam 400,00 sc] |
|   Troca            1.000,00 sc  (R$ 120.000,00)                             |
|   Em dinheiro        500,00 sc                                              |
|   Compensado       600,00 de 1.000,00 sc  (R$ 72.000,00)  [barra]           |
|   Falta compensar  400,00 sc  (R$ 48.000,00)                                |
|   +-----------------------------------------------------------------------+ |
|   | Data        Nota      Valor            Em aberto na conta a pagar     | |
|   | 10/09/2025  NF 1234   R$ 120.000,00    R$ 48.000,00                   | |
|   +-----------------------------------------------------------------------+ |
|   Cada entrega deste contrato compensa a conta a receber dela com a        |
|   conta a pagar destes insumos, sem movimentar conta.                      |
```

A `dl` (`LabeledValue`), then a `Table`, then the line in `text-muted-foreground`.

| Label | Content | API field |
|---|---|---|
| (badge beside the heading) | "Faltam {x} sc" (`warning`, `Clock`) while `remaining_quantity` > 0; "Troca quitada" (`success`, `CheckCircle2`) when 0 | `barter.remaining_quantity` |
| Troca | "{sacas} sc (R$ {valor})" (AC-1) | `barter.quantity`, `barter.value` |
| Em dinheiro | "{quantity − barter.quantity} sc"; "Nenhuma" when 0 | `quantity`, `barter.quantity` |
| Compensado | "{barter.quantity − remaining_quantity} de {barter.quantity} sc (R$ {offset_value})" and a `Progress` (decoration) | `barter.offset_value`, `barter.remaining_quantity` |
| Falta compensar | "{remaining_quantity} sc (R$ {remaining_value})"; the line is not drawn when 0 | `barter.remaining_quantity`, `barter.remaining_value` |

Table "Compras de insumos da troca":

| Column | Content | Alignment | API field |
|---|---|---|---|
| Data | `dd/mm/aaaa`, a link to `/financeiro/compras-de-insumos/{id}` (with `input_purchase:read`) | right | `purchased_on`, `id` |
| Nota | "NF {número}" or "Sem nota" | left | `invoice_number` |
| Valor | `Money` | right | `total` |
| Em aberto na conta a pagar | `Money`; "Quitada" (`success` badge) when 0; when `no_longer_owed_amount` comes, "Nada em aberto" and "R$ 600,00 não são mais devidos. Estorne as baixas para fechar a conta." (on a phone, without "Em aberto" before it) | right | `payable_open_amount`, `no_longer_owed_amount` |

Phone (360 px): the pairs stack; the table becomes one block per purchase ("10/09/2025 · NF 1234", then "Valor R$ 120.000,00", then "Em aberto R$ 48.000,00").

A **closed** contract shows the section the same way (slice 2 adds "Troca não quitada: {n} sc"; not in this slice). The "Andamento" lines don't change: the troca's sacas are part of "Entregue" like any other.

**Entregas (vendas):** no new column. A sale whose receivable was offset is a sale like the others; its baixas say "Compensado na troca" on the conta.

## Conta page (`title.md`): baixas of kind "Compensado na troca"

`settlements[]` now carries `kind` (`payment` or `offset`), `account_id` and `account_name` (`null` for an offset), and `offset` (`id`, `contract_id`, `sale_id`; `null` for a payment).

In the table "Baixas", a row of kind `offset`:

| Column | Content |
|---|---|
| Conta | the badge **Compensado na troca** (`secondary`, `ArrowLeftRight`), then the link "Ver contrato" to `/comercial/contratos/{offset.contract_id}` (with `contract:read`) and, on a conta a pagar, "Ver venda" to `/comercial/vendas/{offset.sale_id}` (with `sale:read`; on the sale's conta a receber the sale is already the conta's origin) |
| Juros e multa, Desconto | `R$ 0,00`, as the API answers |
| Saiu da conta (Entrou na conta) | "—" with the `sr-only` text "não movimenta conta" (no money moved) |
| (Ações) | "Estornar" (`outline`, `sm`) with `settlement:delete`; accessible name "Estornar a compensação de {data}" |

Under the table, when at least one row is an offset, a second line: "Compensado na troca: a conta a receber da venda e a conta a pagar dos insumos se quitam uma com a outra, sem movimentar conta." The status of the conta and of its parcelas (Em aberto, Parcial, Paga, Recebida) doesn't change: an offset settles like any baixa.

### Estornar a compensação (`ConfirmDialog`, `simple`; in `settlement-dialog.md`)

Same flow as "Estornar a baixa", other texts, because it undoes two contas at once (AC-6):

```
+--------------------------------------------------------------+
| Estornar a compensação de 12/03/2026?                        |
| A compensação é desfeita dos dois lados: a conta a receber   |
| da venda e a conta a pagar dos insumos voltam a ficar em     |
| aberto em R$ 72.000,00. Nenhuma conta bancária muda.         |
| A compensação continua no registro de alterações.            |
|                                                              |
| Motivo do estorno                                            |
| [                                                          ] |
|                                                              |
|                  [ Cancelar ] [ Estornar compensação ]       |
+--------------------------------------------------------------+
```

- "Motivo do estorno": required, as in "Estornar a baixa".
- Confirm `destructive` "Estornar compensação"; pending "Estornando…", both buttons disabled; the dialog closes only when the API answers.
- Success: toast "Compensação estornada."; the conta reloads; focus on the "Baixas" heading.
- **404 `not_found` on saving a contract with a troca:** the API answers it with no `field` and no entity, so the screen cannot say that it was an input purchase (it may as well be the partner, product, or safra). It shows no troca-specific text: the form-level `Alert` carries **the API's message**, the pickers and the troca's purchase list reload (`refreshPickers`, `refreshBarter`), and the person reviews the checked purchases (one that vanished is unchecked by the reload; the contract keeps what was typed). Any text naming the input purchase would be a guess.
- Errors as "Estornar a baixa": 404 → toast "Essa compensação não existe mais." and reload; 409 `conflict` → `Alert` in the dialog with the API's message and "Atualizar"; any other → toast with the API's message, dialog stays open.
- Call: `DELETE /settlements/{id}` (`finance_settlement_remove`) on either side; the API reverses both.

"Dar baixa" doesn't change: a person never creates an offset by hand.

## Input purchase page (`input-purchase.md`)

When `barter_contract_id` is not `null`, a `LabeledValue` "Troca": "Paga em sacas pelo contrato" and the link "Ver contrato" (`/comercial/contratos/{barter_contract_id}`, with `contract:read`). Cancelling a purchase whose payable has an offset is refused by the API as today (`title_has_settlements`, "A conta já tem baixas. Estorne as baixas antes."): no new text.

## Badges (6.9)

New: **Compensado na troca** (`secondary`, `ArrowLeftRight`), the kind of a baixa; **Faltam {x} sc** (`warning`, `Clock`) and **Troca quitada** (`success`, `CheckCircle2`), the troca's progress on the contract. Added to `system/patterns-badges.md`.

## States and texts

| State | Where | What the user sees |
|---|---|---|
| No buyer | form | "Escolha o comprador primeiro." |
| A fixar | form | `Alert` (info) "A troca precisa de preço fixo no contrato." |
| Compra (cerealista) | form | the section hidden |
| No purchases free | form | "Nenhuma compra de insumos de {comprador} livre para a troca. …" with the link |
| Above the contract | form | "A troca passa da quantidade do contrato." under the figures |
| Locked on edit | form | "Já há entregas neste contrato: a troca não muda mais." |
| `contract_in_use` from the API | form | `Alert` (destructive) at the top of the form with the API's message (someone delivered meanwhile); the form reloads the contract |
| 403 | form, page | as today (section 8, 9) |
| Saved | form | the toasts of `contract-form.md` ("Contrato … cadastrado.", "Alterações salvas.") |
| Troca quitada | contract | the success badge; "Falta compensar" not drawn |
| Offset baixa | conta | the badge, the "—", the line under the table |

## Responsive

The checklist table keeps four columns from 640 px; below, each row is a block with the checkbox at the left (44 px target): "10/09/2025 · NF 1234" on the first line, "Adubo 04-14-08 · R$ 120.000,00" on the second. The figures stack. On the stepped form of phones (6.20), the troca is its own optional step "Troca por insumos" after "Pagamento", skipped by "Continuar" with nothing checked, and shown in "Conferir" as "Troca: {x} sc (R$ {y}) · {n} compras de insumos" or "Sem troca".

## Accessibility

- The checklist is a `fieldset` with the `legend` "Compras de insumos da troca"; the figures under it are a polite live region (`role="status"`), so a screen reader hears "Troca: 1.000,00 sacas, R$ 120.000,00. Em dinheiro: 500,00 sacas." after each check.
- The error "A troca passa da quantidade do contrato." is tied to the fieldset with `aria-describedby` and `aria-invalid` on it; focus goes to the first checkbox on a submit error.
- Badges carry text and icon, never color alone. The "—" of an offset baixa carries its `sr-only` meaning.
- Units are written in full for screen readers ("sacas", "reais") as the shared `Quantity` and `Money` do.

## Acceptance criteria covered

AC-1 (Troca and Em dinheiro, on form and page), AC-2 (A fixar: no list, the message; API's on "Preço"), AC-3 (only the buyer's purchases listed; the API's two messages), AC-4 and AC-5 (Compensado and Falta compensar; the conta's offset baixa; the rest by the modality in the payment sentence), AC-6 (estorno of either side reverses both, the dialog says so), AC-8 (no account moves: "—", nothing in the extrato, which the API never fills with offsets), AC-9 (no change: the harvest position counts the contract's whole quantity), AC-10 (works on a cerealista's sale contract), AC-11 (permissions as today; `input_purchase:read` to choose), AC-12 (no screen change to stored data). AC-7 (short at the closing) is slice 2.

## Open points

None blocking. Decided: the barter part on the sale contract (Q1 a), `Fixed` only (Q2 a), part in troca and the rest in money (Q3 a), the automatic offset (Q4 a), buyer only (Q5 a), changes only before the first delivery (ADR Q-1 a), refused above the contract (Q-2 a), dated on the sale's date (Q-3 a), "A troca só vale para contrato de venda." (provisional, Maestro). The contracts list (`contracts.md`) shows nothing new in this slice.
