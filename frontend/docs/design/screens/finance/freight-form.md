# Registrar ou editar frete

**Routes:** `/financeiro/fretes/novo` (register; optional `ticket` in the URL) and `/financeiro/fretes/{id}` (edit; also the read-only view) · **Layout:** App · **Users:** the office clerk and the owner · **Permission to open:** `freight:create` (new), `freight:read` (view), `freight:update` (edit), `freight:delete` (remove); the ticket and the carrier need `ticket:read` and `partner:read` · **Company kinds:** farm and grain merchant (the ticket field exists only for a grain merchant)

Rules: `backend/crates/finance/docs/freights.md` (Freight, Value objects: FreightTerms and FreightMethod, Freight usecases, Errors), `backend/crates/finance/CLAUDE.md` (Money, prices, and quantities). Contract: `src/infra/http/freight.rs` (`finance_freight_*`). Patterns: `design-system.md` 6.3, 6.5, 6.12, 7.1, 7.5, 8, 9.

## Purpose

Register the freight of one trip: the carrier, the terms, who pays, and, if the company pays, how the value is worked out and when the conta a pagar falls due. The form asks for as little as the case needs: with a ticket, the system already knows the direction, the net weight, and often the carrier, so **who pays** is decided for the clerk and shown as a sentence; without a ticket (a farm, or a trip with no weighing) the clerk chooses.

```mermaid
flowchart TD
    A["Ticket (opcional)"] -->|"com ticket"| B["Sentido do ticket + condição CIF ou FOB"]
    B -->|"saída com CIF, ou entrada com FOB"| C["a companhia paga"]
    B -->|"saída com FOB, ou entrada com CIF"| D["o outro lado paga"]
    A -->|"sem ticket"| E["a pessoa escolhe quem paga"]
    E --> C
    E --> D
    C --> F["Forma de cobrança, taxa, medida e vencimento: gera a conta a pagar"]
    D --> G["Valor informado pela transportadora (opcional): só registro"]
```

## Layout

A freight the company pays, with a ticket, desktop:

```
+------------------------------------------------------------------+
| Fretes / Registrar frete                                         |
|                                                                  |
| Registrar frete                                                  |
|                                                                  |
| Ticket (opcional)                                                |
| Ticket 48213 · Saída · Soja · 18.000 kg líquidos · 14/10/2026    |
|                                                       [ Trocar ] |
|                                                                  |
| Transportadora                     Condição do frete             |
| [ Transp. Alfa            v ]      (•) CIF  ( ) FOB              |
|                                    CIF: o vendedor paga o frete. |
| (i) A companhia paga este frete: é uma saída com CIF.            |
|                                                                  |
| Forma de cobrança                                                |
| [ Por tonelada                                            v ]    |
| Valor por tonelada                 Toneladas                     |
| [ R$ 300,00 ] por tonelada         [ 18,000 ] t                  |
| Peso líquido do ticket: 18,000 t. Você pode mudar.               |
| Vencimento da conta a pagar                                      |
| [ 20/11/2026 ] [cal]                                             |
|                                                                  |
| Valor do frete: R$ 5.400,00                                      |
|                                                                  |
|                         [ Cancelar ] [ Registrar frete ]         |
+------------------------------------------------------------------+
```

`max-w-2xl`. When the company does not pay, the block from "Forma de cobrança" down is replaced by the optional "Valor informado pela transportadora". In edit mode the title is "Frete de {transportadora}" and "Remover frete" is an `outline` destructive button in the `PageHeader` actions (owner or `freight:delete`).

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `Input` (ticket code), `PartnerCombobox`, `RadioGroup`, `Select` (the method), `MoneyInput`, `Input` (the measure, decimal), `DateInput`, `Alert`, `Button` (`link`: "Trocar"), `FormActions`, `ConfirmDialog` (`simple`), `LabeledValue`, `Skeleton`, `Spinner`.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Ticket (opcional) | a `fieldset` whose legend is "Ticket (opcional)", with a text `Input` labelled "Código do ticket" (`inputMode="numeric"`; Enter searches) and the button "Buscar"; the result is a one-line summary ("Ticket 48213 · Saída · Soja · 18.000 kg líquidos · 14/10/2026") with "Trocar", which empties the choice and puts the focus back on the code. One match: it is taken; more than one (two scales with the same code): a `Select` labelled "Escolha o ticket" (same placeholder) of "Ticket {código} · {balança} · {data}"; none: "Nenhum ticket com este código." Only for a grain merchant with `ticket:read`; without the permission the field says "Você não tem permissão para ver os tickets." and the freight is registered with no ticket | no | the URL's `ticket` | "Nenhum ticket com este código." · from the API: `not_found` | `ticket_id` |
| Transportadora | `PartnerCombobox` (every partner, Q31) | yes | the partner linked to the ticket's carrier, when there is one ("Sugerida") | "Escolha a transportadora." | `carrier_id` |
| Condição do frete | `RadioGroup`: "CIF" ("O vendedor paga o frete."), "FOB" ("O comprador paga o frete.") | yes | none | "Escolha a condição do frete." | `terms` (`cif`, `fob`) |
| Quem paga | with a ticket: not a field, a sentence (below); without one: `RadioGroup` "A companhia paga", "O outro lado paga" | yes (without ticket) | none | "Escolha quem paga o frete." | `company_pays` (sent only without a ticket) |
| Forma de cobrança | `Select` with the placeholder "Escolha a forma de cobrança": Por km (`per_km`), Por tonelada (`per_ton`), Por hora (`per_hour`), Valor fixo (`fixed`) | when the company pays | none | "Escolha a forma de cobrança." | `payment.method` |
| Valor por km, por tonelada, por hora, or Valor do frete (fixed) | `MoneyInput` with the addon "por km", "por tonelada", "por hora", or none for a fixed value | when the company pays | empty | "Informe o valor." · "Informe um valor maior que zero." | `payment.rate` (cents) |
| Quilômetros, Toneladas, or Horas | `Input`, `inputMode="decimal"`, comma, up to 3 decimals, with the suffix "km", "t", or "h"; absent for a fixed value | when the company pays and the method is not fixed | for "Por tonelada" with a ticket: its net weight in tons | "Informe a medida." · "A medida deve ser maior que zero." · "Use até 3 casas decimais." | `payment.measure`: a **decimal string** with a dot and up to 3 places ("120.5"), built from the typed comma; absent for a fixed value (and, for "Por tonelada" with a ticket, the API takes the ticket's net weight when it is absent) |
| Vencimento da conta a pagar | `DateInput` | when the company pays | empty | "Informe o vencimento." · "Data inválida. Use dd/mm/aaaa." | `payment.due_on` |
| Valor informado pela transportadora (opcional) | `MoneyInput`, only when the company does not pay | no | empty | — | `informed_value` (cents) |

**Who pays, with a ticket** (the module's rule: true for an outbound ticket with CIF, or an inbound one with FOB): the sentence under the terms says it in words and updates when the terms change.

| Ticket | CIF | FOB |
|---|---|---|
| Saída | "A companhia paga este frete: é uma saída com CIF." | "O outro lado paga este frete: é uma saída com FOB." |
| Entrada | "O outro lado paga este frete: é uma entrada com CIF." | "A companhia paga este frete: é uma entrada com FOB." |

- **The value** is shown as "Valor do frete: R$ 5.400,00", worked out on the screen as the module does it: `rate × measure`, rounded half up to the cent (a fixed value is the rate itself). The API has the last word.
- **"Por tonelada" with a ticket** fills the measure with the ticket's net weight in tons (kilos ÷ 1.000, 3 decimals) when the person has not typed one, with the helper "Peso líquido do ticket: 18,000 t. Você pode mudar." (the ticket is read with `ticket:read`).
- **Not paid by the company:** the block of payment is not shown, and the sentence says "O outro lado paga este frete. Aqui ele fica só registrado, sem conta a pagar."
- **Autofocus:** the ticket code on a new freight with no `ticket` in the URL; otherwise the carrier.

## Editing a freight

The module lets any field but the ticket change, and refuses a change of **who pays** (`freight_payer_fixed`, 422, "Quem paga o frete não muda depois de registrado. Remova o frete e registre de novo."; Q46 answered). The form follows it:

- **The ticket is shown, never changed** ("Ticket 48213", without "Trocar").
- **Who pays is locked on edit** (shown as text, with the line "Para mudar quem paga, remova este frete e registre outro."; for who can't do both, "Para mudar quem paga, peça a quem pode remover e registrar o frete de novo."). **The terms** follow: with a ticket, the terms decide who pays (outbound with CIF, or inbound with FOB), so changing them would change it and the API refuses; the form shows "Condição" as text. Without a ticket the terms do not decide who pays and stay editable, even when the conta has a baixa.
- **A freight whose conta has a baixa** keeps its conta fixed: the carrier, the method, the rate, the measure, and the due date are read-only, with an `Alert` (info): "A conta a pagar deste frete já tem baixa, então a transportadora, o valor e o vencimento não podem mudar. Para mudá-los, estorne a baixa na conta." and the link "Ver a conta a pagar". The API refuses a change to them then (`title_has_settlements`) and allows one that leaves the conta as it is. A freight the company does not pay has no conta and is always editable.
- Changing the value or the due date of a freight that the company pays recalculates it and updates the conta; the helper under the save button says "A conta a pagar do frete é atualizada junto."

## Notas fiscais do frete (edit mode)

The freight has no detail page, so in edit mode, under the form and the buttons, the page shows the block `OperationInvoices` (`components/shared`, specified in `screens/fiscal/issue-invoice-dialog.md`) for `operation="freight"`: the carrier's CT-e (or another note) attached to this freight, and the button "Anexar nota" (owner or `invoice:create`), which opens `screens/fiscal/invoice-attach-form.md` with the freight already set as the link and returns here. It is drawn for a member who is an owner or holds `invoice:read` or `invoice:create`; a new freight, not yet saved, has no block. A freight whose conta has a baixa is read-only, but its block still lets a note be attached: the note is a record, not a change to the freight.

## Actions

| Action | What it does | Call |
|---|---|---|
| Registrar frete (submit; Enter) | on 201: toast "Frete registrado.", back to `/financeiro/fretes` (or to the ticket, when it came from one) | `POST /freights` (`finance_freight_register`) |
| Salvar (edit) | sends only what changed; toast "Alterações salvas."; back to the list | `PATCH /freights/{id}` (`finance_freight_update`): any of `carrier_id`, `terms`, `company_pays`, `payment`, `informed_value`; `null` clears `payment` or `informed_value`; the ticket never changes; an unknown field is a 400 |
| Buscar (ticket) | looks the ticket up by its code | `GET /tickets?scale_code={código}` (weighing, ticket list) |
| Remover frete (edit) | the `simple` `ConfirmDialog` of `freights.md`; success: toast "Frete removido." and back to the list | `DELETE /freights/{id}` |
| Cancelar | back to the list; with unsaved changes, asks "Descartar as alterações?"; a new one without `freight:read` goes to `/`, and the list in the breadcrumb is not a link | none |

The register body is `ticket_id`, `carrier_id` (required without a ticket; defaults to the ticket's), `terms`, `company_pays` (required without a ticket), `payment` (`method`, `rate`, `measure` as a decimal string, `due_on`) only when the company pays, and `informed_value` only when it does not; a payment when the company does not pay is a 422 `invalid`.

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit, or a prefilled ticket) | the real title area, then skeleton blocks; the ticket line shows a `Skeleton` |
| Submitting | "Registrando…" or "Salvando…" on the button; the form disabled |
| 422 `invalid` | the API's message under the field in `field` (`payment.rate` under the rate, `payment.measure` under the measure); a field not in the form goes to an `Alert` at the top |
| 404 `not_found` (the ticket or the carrier was removed) | the API answers with no `field`, so the screen does not guess: an `Alert` at the top with the API's message, and the pickers are refreshed (section 9) |
| 422 `title_has_settlements` | `Alert` destructive at the top with the API's message and the link "Ver a conta a pagar" |
| 422 `freight_payer_fixed` | `Alert` destructive at the top with the API's message; not expected, since the form locks it (it covers a page that was out of date) |
| 409 `conflict` (the freight or its conta changed at the same time) | `Alert` destructive with "Atualizar", which reloads the freight; the typed changes are lost, and the alert says so by adding to the API's message the sentence "Ao atualizar, o que você digitou se perde." |
| Not found (edit) | the not-found state (6.7), "Voltar para fretes" |
| Read-only (edit without `freight:update`) | the fields as `LabeledValue`s, no buttons except "Voltar", and the `Alert` info "Você pode ver estes dados, mas não pode alterá-los." |
| A conta with a baixa | the carrier and the payment block as `LabeledValue`s and the `Alert` above; the rest of the form works |
| A picker without permission | "Você não tem permissão para ver os parceiros." (or "os tickets"); a required one keeps the button disabled with an `Alert` info at the top |
| No permission | `ForbiddenState` |
| Lost answer (no response, a timeout, a 5xx) | `Alert` destructive at the top, focused: "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; what was typed stays (see "Sending again") |
| Already saved (200), in the form that lost the answer of the key's first request | info toast "Este registro já tinha sido salvo. Nada foi duplicado.", then as a success |
| Already saved (200) in any other case, 422 `idempotency_key_reused`, `idempotency_record_removed` | `Alert` destructive at the top, focused, with "Este registro já tinha sido salvo. Nada foi duplicado." or the API's message; under it, the link "Ver fretes", in another tab (only with `freight:read`), and the button "Registrar outro"; what was typed stays |
| Network failure (edit) | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| Success | the toasts above; a member without `freight:read` who didn't come from a ticket goes to `/`, which opens the first page he can read |

## Sending again

The same rules as in `title-form.md`, "Sending again". What is particular here:

- Only for a new freight, not for an edit. The pending key is of the path `/freights`, with and without a ticket.
- After a lost answer or an earlier record the freights and the contas a pagar are read again. The ticket, the carrier and the tons already in the form stay.

## Responsive

360 px: one column, every field full width at 44 px; the terms as two 44 px options; the rate and the measure stacked; the ticket line wraps, with "Trocar" at 44 px; `FormActions` is a sticky bottom bar with "Cancelar" and the primary button side by side. The measure and the rate have `inputMode="decimal"` and `numeric`.

## Accessibility

- The terms and who pays are `fieldset`s with legends and real radios; the meaning of CIF and FOB is visible text, not only a tooltip. When the terms change, the sentence of who pays is `role="status"` and updates politely; when "Quem paga" decides whether the payment block shows, the change is announced ("Campos do pagamento mostrados").
- "Valor do frete" is plain text tied to its fields by `aria-describedby`, updated at most once per second.
- The ticket lookup reports its result politely, in a hidden `role="status"` paragraph ("Ticket 48213 encontrado.", "Nenhum ticket com este código."); a failed lookup is a toast with the API's message. The not-found text is also the field's error, tied by `aria-describedby`.
- After a lost answer or an earlier record found, focus lands on the `Alert`; the next stops are the link and "Registrar outro", when they are shown.

## Acceptance criteria covered

None (no feature spec). Derived from `Freight`: the carrier is a partner of the company, defaulting to the one linked to the ticket's carrier; `company_pays` follows the ticket and the terms (outbound with CIF, or inbound with FOB) and is chosen without a ticket; when the company pays it has a payment (method, rate, measure, value, due date) and makes the conta a pagar in the same step; when it does not, the carrier's informed value is optional; the update recalculates the payment only while the conta has no baixa; remove only while it has no baixa.

## Open points

- A freight's date (Q41) is open in `design-system.md`, 14.2. The effect of changing who pays (Q46) is answered: the API refuses it (`freight_payer_fixed`), as the form already assumed. The embedded names and conta (Q34) are answered by the API as built.
- The ticket lookup by whole code is the weighing list's own filter (`scale_code`, Q25).
- A link "Registrar frete" on the ticket's page (`screens/weighing/ticket.md`) leads here with `ticket` set.
