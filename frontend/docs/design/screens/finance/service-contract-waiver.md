# Isenção da taxa de secagem e limpeza por sacas medidas (#84, W1)

**Where:** blocks of `service-contract.md` (`/comercial/contratos/servico/{id}`), the unlink confirmation there, the toast of `service-contract-ticket-suggestions.md`, and `withdrawal.md` / `withdrawals.md` · **Users:** the office clerk (links and unlinks tickets), finance (approves or dismisses a pending charge), the owner · **Company kinds:** grain merchant only · **Feature:** `docs/product/features/service-contracts.md` (W1, AC-19 to AC-20l, AC-27), ADR 0034 D15, `backend/crates/finance/docs/service-contracts.md` ("Withdrawal fee waiver", "WaiverShortfallCharge") · **Track:** Full (money)

Patterns: 6.5, 6.8, 6.9, 6.15, 6.16, 7.1, 7.2, 7.5, 8, 9. Status: decided. Q-W12 to Q-W15 and the texts answered by the user on 2026-12-01 17:40 (`docs/delivery/decisions.md`, parts B and D).

## What changed (W1)

There is no switch, field, or date any more. Every service contract waives the withdrawal fee of its client's withdrawals of its product **only up to the sacas measured on it** (the final weight of its linked tickets), and only until **30 days after the period's end**. The excess pays the Settings fee. Removed from the screens: the row "Taxa de retirada", the dialog "Mudar a isenção", the "Isenta até" badge (header and list), and the form's "Isenta taxa de retirada" and "Isenta até" fields.

## 1. The block "Isenção da taxa de secagem e limpeza" (contract page, AC-20g)

An `h2` section `id="isencao"`, right after "Andamento", for every service contract, **open or closed** (the window doesn't depend on it). Drawn for owner or `service_contract:read` (the page's own permission).

```
Isenção da taxa de secagem e limpeza
As retiradas de Soja de Prado Cereais não pagam a taxa de secagem e limpeza
até as sacas medidas neste contrato, até 30/12/2026. O que passar paga a taxa.

  Sacas medidas                     1.500,00 sc   (90.000 kg)
  Sacas retiradas isentas       1.280,00 sc   (76.800 kg)
  Saldo de isenção                    220,00 sc   (13.200 kg)
  Isenção vale até                  30/12/2026
```

Negative balance (warning), with the pending charges below it:

```
  Saldo de isenção                 (!) −30,00 sc  (−1.800 kg)
  +--------------------------------------------------------------------------+
  | (!) Saldo de isenção negativo: 30,00 sc retiradas sem taxa além do medido.|
  |     1 cobrança pendente espera o financeiro.      [ Ver cobranças ]       |
  +--------------------------------------------------------------------------+
```

| Label | Content | API field |
|---|---|---|
| Sacas medidas | `Quantity` in sc (2 decimals) with the kilos in parentheses; the helper (`text-muted-foreground`, under the label on phones, a `title` on desktop): "Peso final dos tickets vinculados, depois dos descontos." | `waiver_balance.measured_quantity` |
| Sacas retiradas isentas | the same; helper "Retiradas do cliente que não pagaram a taxa por este contrato. Retirada cancelada ou desfeita devolve as sacas." | `waiver_balance.waived_quantity` |
| Saldo de isenção | the same, **signed**; below 0 in `text-warning` with `TriangleAlert` and a "−" (U+2212), and the `Alert` `warning` under the `dl`: "Saldo de isenção negativo: {x} sc retiradas sem taxa além do medido." (AC-20g) plus, when the contract has pending charges, "{n} cobrança(s) pendente(s) espera(m) o financeiro." and the link "Ver cobranças" (to `#cobrancas`) | `waiver_balance.remaining_quantity`; the count `pending_shortfall_charges` |
| Isenção vale até | `dd/mm/aaaa`; after that day the muted line "A isenção terminou: as retiradas de agora pagam a taxa." | `waiver_balance.until` |

- The intro sentence uses the contract's product, client and `until`: "As retiradas de {produto} de {cliente} não pagam a taxa de secagem e limpeza até as sacas medidas neste contrato, até {até}. O que passar paga a taxa."
- Nothing here is editable; it is computed by the API on every read. No ticket linked yet: the three figures read "0,00 sc" and the line "Vincule os tickets do cliente: sem tickets vinculados, as retiradas pagam a taxa." (the linking discipline of D15.11).
- Labels **Sacas medidas**, **Sacas retiradas isentas**, **Saldo de isenção**, **Isenção vale até**: approved 2026-12-01 17:40.

## 2. Cobranças pendentes (contract page, AC-20i to AC-20l)

An `h2` section `id="cobrancas"`, "Taxas de retirada a cobrar", after the waiver block. Drawn for owner or `withdrawal:read`; without it, the section is absent (the waiver block still shows the count from the contract's `get`, `pending_shortfall_charges`). Absent too when the contract never had a charge.

The line under the heading: "Quando um ticket sai do contrato ou tem o peso corrigido para baixo depois das retiradas, a taxa das sacas que ficaram sem cobertura espera aqui o financeiro aprovar ou dispensar."

```
Taxas de retirada a cobrar                      [ Pendentes v ]
+--------------------------------------------------------------------------------------+
| Criada em     Motivo                              Sacas      Taxa        Valor  Situação |
| 02/12/2026    Ticket desvinculado · ticket 48240  30,00 sc   R$ 3,00/sc  R$ 90,00 [Pendente] [Aprovar] [..] |
|               por Ana Souza                                                          |
| 03/12/2026    Peso do ticket corrigido · 48213    10,00 sc   Sem taxa    —        [Pendente] [Aprovar] [..] |
|               pelo sistema                                                         |
+--------------------------------------------------------------------------------------+
```

`GET /waiver-shortfall-charges?service_contract_id={id}&status=pending` (default) or without `status` ("Todas"); `created_at DESC`; 20 per page with the pager.

| Column | Content | API field |
|---|---|---|
| Criada em | `dd/mm/aaaa`; under it "por {nome}" or "pelo sistema" (`created_by` null) | `created_at`, `created_by_name` |
| Motivo | "Ticket desvinculado" (`ticket_unlinked`) or "Peso do ticket corrigido" (`ticket_corrected`), then " · ticket {código}" (a link with `ticket:read`) | `origin`, `ticket_id`, `ticket_scale_code` |
| Sacas | `Quantity` in sc, the kilos in the `title`. A **reduced** charge (Q-W15) shows the current sacas and, under them in `text-muted-foreground`, "Reduzida de {antes} sc" with one line per reduction in the row's history (below) | `quantity`, `original_quantity` ("antes"), `reduced` |
| Taxa | `Money` `per="sc"`; "Sem taxa" (`text-muted-foreground`) when `fee_per_sack` is null | `fee_per_sack` |
| Valor | `Money`; "—" without a fee | `value` |
| Situação | the badge (below); for Aprovada, under it "vence {data}" with the conta's situation badge as a link to the conta (`title:read`); for Dispensada and Cancelada, under it the reason in `text-muted-foreground` (truncated at 2 lines, full in a `Tooltip` and in the history), "por {nome}" or "pelo sistema", and the date | `status`, `title_*`, `reason`, `decided_by_name`, `decided_at` |
| (Ações) | while Pendente, owner or `withdrawal:update`: the `outline` `sm` button **Aprovar** and the menu "Ações da cobrança de {data}" with "Dispensar" (`text-destructive`); nothing otherwise | |

**Reductions and automatic cancels (Q-W15, decided).** When the uncovered sacas drop (a ticket linked again, a weight corrected upward, whatever the cause), the system cancels the contract's **pending** charges newest first; when the drop is smaller than the newest pending charge, that charge is **reduced** instead, and the reduction is recorded with its cause. The row shows it:

```
| 02/12/2026    Ticket desvinculado · ticket 48240  20,00 sc   R$ 3,00/sc  R$ 60,00 [Pendente] [Aprovar] [..] |
|               por Ana Souza                       Reduzida de 30,00 sc                                     |
|                                                   [ Ver as reduções ]                                      |
```

- "Ver as reduções" (`link` button, `aria-expanded`; drawn when `reduced` is true) opens, inside the row (a `Collapsible`; on phones inside the block), one line per reduction, oldest first: "{dd/mm/aaaa} · de {antes} sc para {depois} sc · {causa} · {por {nome} | pelo sistema}". The list does not carry `reductions[]`: opening it reads `GET /waiver-shortfall-charges/{id}` (its `reductions[]`: `created_at`, `quantity_before`, `quantity_after`, `cause`, `cause_text`, `ticket_id`, `ticket_scale_code`, `withdrawal_id`, `created_by_name`, null for the system). The cause is the API's `cause_text` (Q29, decided by the user 2026-12-02 16:02): "Novo ticket vinculado ao contrato" (`ticket_linked`), "Peso do ticket corrigido para cima" (`ticket_corrected_up`), "Retirada isenta cancelada" (`withdrawal_canceled`), "Retirada isenta estornada" (`withdrawal_reversed`); for the two ticket causes, " · ticket {código}" follows.
- A charge canceled whole keeps the badge **Cancelada** with the same cause and actor under it (as before).
- Approving a reduced charge uses its current sacas; the dialog's description adds "Reduzida de {antes} sc."
- The value column always shows the current value.

Filter: a `Select` "Pendentes" / "Todas" next to the heading (`cobrancas=todas` in the URL). Empty (pending): "Nenhuma cobrança pendente." with "Ver todas" when the contract has decided ones.

### Badges (6.9, `patterns-badges.md`)

| API value | Word | Variant | Icon |
|---|---|---|---|
| `pending` | Pendente | `warning` | `Clock` |
| `approved` | Aprovada | `success` | `CheckCircle2` |
| `dismissed` | Dispensada | `outline` neutral | `Ban` |
| `canceled` | Cancelada | `secondary` | `Undo2` |

### Aprovar (dialog, AC-20j)

`Dialog` `sm:max-w-md`, title "Aprovar a cobrança de {x} sc", description "{cliente} · {produto} · contrato {número}".

```
+--------------------------------------------------------------+
| Aprovar a cobrança de 30,00 sc                          [x]  |
| Prado Cereais · Soja · contrato 001/2026                     |
|                                                              |
| Taxa por saca                                                |
| [ R$ 3,00 ] por saca                                         |
| Taxa da configuração quando a cobrança foi criada.           |
|                                                              |
| Vencimento                                                   |
| [ 09/12/2026 ]                                               |
| Hoje mais 5 dias úteis, o prazo da configuração.             |
|                                                              |
| Será criada uma conta a receber de Prado Cereais de          |
| R$ 90,00, vencendo em 09/12/2026.                            |
|                                                              |
|                         [ Cancelar ] [ Aprovar cobrança ]    |
+--------------------------------------------------------------+
```

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Taxa por saca | `MoneyInput`, addon "por saca" | yes when the charge has no fee; otherwise sent only when changed | the charge's `fee_per_sack`; empty when null, with the helper "A configuração não tinha taxa quando a cobrança foi criada. Informe a taxa."; a filled fee is selected on the first click or tap, so what is typed replaces it (2026-12-24) | "Informe a taxa por saca." · "Informe um valor maior que zero." | `fee_per_sack` (cents) |
| Vencimento | `DateInput` (7.5), not before today (Brasília) | yes | today plus the Settings term "Prazo da cobrança de isenção" in **business days** (Q-W12, decided; `shortfall_charge_term_business_days` of `GET /finance/settings`); today when the term is not set. Helper: "Hoje mais {n} dias úteis, o prazo da configuração." or, without a term, "A configuração não tem prazo: vence hoje. Mude se precisar." | "Informe o vencimento." · "O vencimento não pode ser antes de hoje." | `due_on` |

- The preview line: "Será criada uma conta a receber de {cliente} de {valor}, vencendo em {data}." (`valueOf` of the sacas × fee, 7.1); a value of R$ 0,00 reads "O valor é R$ 0,00: a cobrança é aprovada sem conta a receber."
- **Aprovar cobrança** (`default`; pending "Aprovando…") → `POST /waiver-shortfall-charges/{id}/approve` `{ version, fee_per_sack?, due_on }`. Success: toast "Cobrança aprovada. Conta a receber criada." (or "Cobrança aprovada." for R$ 0,00); the section and the contract are read again; focus on the section heading.
- The receivable is described by the API "Taxa de secagem e limpeza de {produto}: isenção excedida em {dd/mm/aaaa}", category "Taxa de secagem e limpeza".
- Errors: 422 `invalid` on `fee_per_sack` or `due_on` under the field; 422 `shortfall_charge_decided` "Esta cobrança já foi decidida." as an `Alert` with "Atualizar" (it was canceled by a relink or decided by someone else); 409 `conflict` "Esta cobrança mudou desde que você abriu. Atualize e tente de novo." with "Atualizar"; 404 closes the dialog and reads the list.

### Dispensar (dialog, AC-20k)

`Dialog` (not an `AlertDialog`: it has a field) `sm:max-w-md`, title "Dispensar a cobrança de {x} sc?", description "{cliente} · {produto} · contrato {número}".

- Text: "Nada é cobrado do cliente por essas sacas. A dispensa fica registrada com o motivo e quem dispensou." and (Q-W14, decided) "Essas sacas não serão cobradas de novo se o saldo cair outra vez."
- Field **Motivo** (`Textarea`, required, 1 to 500 characters after trimming, counter "{n}/500"): "Informe o motivo da dispensa." · "Use no máximo 500 caracteres." → `reason`. Personal data: never in a toast or the URL.
- Buttons "Cancelar" and **Dispensar cobrança** (`destructive`; pending "Dispensando…") → `POST /waiver-shortfall-charges/{id}/dismiss` `{ version, reason }`. Success: toast "Cobrança dispensada."
- Errors: as in Aprovar (`invalid` on `reason` under the field).

## 3. Desvincular with a shortfall warning (AC-20h, AC-20i)

The confirmation of `service-contract.md` ("Desvincular") gains a computed warning. Before opening it the page has the contract's `waiver_balance` and the row's ticket final weight `t` (`ticket.final_weight_grams`). With `r` = `remaining_quantity`:

- If `r − t ≥ 0`: the dialog is as today, plus the line "O saldo de isenção fica em {r − t} sc."
- If `r − t < 0`: an `Alert` `warning` inside the dialog, before the buttons: "O saldo de isenção ficará negativo em {−(r − t)} sc. Será criada uma cobrança pendente da taxa de secagem e limpeza sobre essa diferença, para o financeiro aprovar ou dispensar." (AC-20h, the spec's text). When `r` was already below 0, the second sentence becomes "Será criada uma cobrança pendente da taxa de secagem e limpeza sobre a parte nova, {min(t, −(r − t))} sc, para o financeiro aprovar ou dispensar." (what is already uncovered is in earlier charges).
- The unlink stays allowed (only unbilled tickets, as today); the button stays "Desvincular" (not destructive: the charge is a proposal).
- Success: the API answers 200 `{ data: { shortfall_charge } }`; with a `shortfall_charge` (not null), the toast "Ticket desvinculado. Cobrança pendente de {x} sc criada." and focus on "Taxas de retirada a cobrar"; without it, "Ticket desvinculado." The page reads the contract and the charges again.
- The warning is a preview from the page's figures; the API's leveling decides the real quantity (the toast uses the answer's).

Example (AC-20h): measured 300,00 sc, waived 280,00 sc, unlink of a 50,00 sc ticket: "O saldo de isenção ficará negativo em 30,00 sc. …"; a second unlink of 10,00 sc: "…sobre a parte nova, 10,00 sc, …".

**Linking again** (`service-contract-ticket-suggestions.md`): when the answer reports pending charges canceled or reduced (`canceled_shortfall_charge_ids` for {n}, `reduced_shortfall_charges` for {m}, each `{ id, quantity_before, quantity_after, cause }`, Q-W15), the toast adds a second line "Taxas de retirada a cobrar: {n} cancelada(s), {m} reduzida(s). O saldo voltou." (only the parts that apply: "1 cancelada", "1 reduzida").

**A correction at the scale** (AC-20i, `ticket_corrected`) and a ticket undone or removed at the scale (Q-W13, decided: a correction to 0) come by event: no dialog warns; the charge appears in the list with "Peso do ticket corrigido" and "pelo sistema".

## 4. The withdrawal: waived and charged quantities (AC-20, AC-20a, AC-20c)

Changes to `withdrawal.md` and `withdrawals.md` (written there; replaces section 5 of `service-contract-messages.md`).

**`withdrawal.md`, "A retirada"**, after "Quantidade", for a withdrawal with `waived_quantity` above 0:

| Label | Content | API field |
|---|---|---|
| Isenta | `Quantity` in sc (kilos beside) and, for a caller with `service_contract:read`, " · pelo contrato de serviço {número}" (a link) per allocation; several: one line per contract in `position` order, "40,00 sc · contrato 001/2026" then "30,00 sc · contrato 002/2026" (AC-20c). Without `service_contract:read`, only the quantity and "por contrato de serviço" | `waived_quantity`, `waiver_allocations[]` |
| Cobrada | `Quantity` in sc; "0,00 sc" when everything was waived | `charged_quantity` |
| Taxa | as today; it applies to "Cobrada" only | `charge.fee_per_sack` |

**Status block**, new sentences:

| Case | Sentence |
|---|---|
| All waived (`charged_quantity` 0 with `waived_quantity` above 0) | title **Isenta pelo contrato de serviço**: "A taxa de secagem e limpeza não foi cobrada: as {x} sc saíram dentro do saldo de isenção do contrato de serviço {número}." (without `service_contract:read`: "…de um contrato de serviço."); link "Ver o contrato". No "Definir taxa" (the allocations never change, AC-20a; the fee has no sacas to apply to) |
| Part waived, fee set | the usual "Taxa definida" sentence on the charged part: "A retirada está registrada: {valor} a receber de {produtor}, com a taxa de {taxa} por saca sobre {cobrada} sc. {isenta} sc saíram com isenção do contrato de serviço {número}." |
| Part waived, no fee yet | the usual "Sem taxa", with "O que falta:" "A taxa de secagem e limpeza por saca, sobre {cobrada} sc." |

**Dialog "Definir taxa"**: the value line uses the charged quantity, "Valor: {cobrada} sc × {taxa} = {valor}." and the line "{isenta} sc saíram com isenção e não entram no valor."

**`withdrawals.md`**: the badge **Isenta pelo contrato** (`outline` neutral, `FileSignature`) stays beside the situation when everything was waived; a partly waived withdrawal shows **Isenção parcial** (`outline` neutral, `FileSignature`) and, under the quantity, "{isenta} sc isentas". "Valor" is the charged part's value (unchanged API field).

## 5. Settings: the term of the charge (Q-W12, decided)

Written in `settings.md`, section "Prazos de pagamento (cerealista)": the field **Prazo da cobrança de isenção** (business days, 0 to 365, empty = due on the approval date). The approval dialog proposes the approval date plus this term, editable.

## 6. States and texts

| State | What the user sees |
|---|---|
| Loading | the waiver block's skeleton with the contract's; the charges section its own 3-row skeleton |
| Charges error | the section shows the `Alert` with "Tentar de novo"; the waiver block stays |
| Without `withdrawal:read` | no charges section; the waiver block's count line keeps "Ver cobranças" out |
| Without `withdrawal:update` | the list without "Aprovar" and "Dispensar" |
| Approve / dismiss success | the toasts above |

## 7. Responsive and accessibility

- 360 px: the waiver `dl` stacks (label over value); each charge is a block (date and badge on top; reason; sacas, fee, value; "Aprovar" full width, the menu at 44 px).
- The negative balance is a "−" sign, an icon with hidden text "negativo", the warning word and the `Alert` sentence: never color alone. The waiver block's `dl` has the hidden heading text as its label; the charges table has the hidden caption "Taxas de retirada a cobrar do contrato {número}".
- The unlink warning is inside the dialog's description region (`aria-describedby`), so it is read when the dialog opens.
- After approve or dismiss, focus goes to the section heading (the row's buttons are gone).

## 8. Acceptance criteria covered

AC-19 (no switch, field, or date: removed from the form, the page, and the list), AC-20 and AC-20a (the withdrawal's Isenta and Cobrada, the fee on the charged part), AC-20b (Isenção vale até), AC-20c (one line per covering contract), AC-20f (canceled withdrawals give back: the helper), AC-20g (the block and the negative warning), AC-20h (the unlink warning, exact text), AC-20i (the charges and their origins), AC-20j (Aprovar with fee and due date), AC-20k (Dispensar with reason; Cancelada with the system's reason), AC-20l (the list), AC-27 (the detail's waiver balance, the removed parts).

## 9. Decisions and open points

- **Decided 2026-12-01 17:40:** Q-W12 (the Settings term, section 5), Q-W13 (a ticket undone or removed at the scale = corrected to 0), Q-W14 (dismissed sacas are never charged again), Q-W15 (pending charges canceled newest first, whatever the cause; the newest reduced when the drop is smaller, with the reduction and its cause recorded and shown), and the texts ("Sacas retiradas isentas", "Taxas de retirada a cobrar").
- **API (as built, `backend/openapi.json`):** the charge read has `created_by_name`, `decided_by_name`, `ticket_scale_code`, `original_quantity`, `reduced`, and `reductions[]` only in `get` and the approve and dismiss answers (D15.5); the link register answers `canceled_shortfall_charge_ids` and `reduced_shortfall_charges`; the unlink answers 200 `{ data: { shortfall_charge } }`; the contract `get` has `pending_shortfall_charges`; the Settings term is `shortfall_charge_term_business_days`.
