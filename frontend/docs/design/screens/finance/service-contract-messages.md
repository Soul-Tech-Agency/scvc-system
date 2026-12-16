# Contratos de serviço: messages, provisional register, and what the screens need from the API

**Not a route.** The texts of every error code of ADR 0034, the texts of the preview's flags, the register of what is provisional (open with the user), and the additions the screens ask of the API. · **Used by:** `service-contracts.md`, `service-contract-form.md`, `service-contract.md`, `service-contract-ticket-suggestions.md`, `service-statement-form.md`, `service-statement.md`

The API's `message` is already in pt-BR and is shown as it comes (section 9). The column "Text proposed for the API" is **what `ux-ui-designer` proposes the backend to answer** (ADR 0034 D8: "Texts come from `ux-ui-designer`, approved by the user"); every text below is **provisional until the user approves it** (AC-26). Where the screen has to say something the API does not (a flag in the preview carries only a code), the text is the screen's own.

## 1. Error codes

### 409

| Code | Text proposed for the API | Where the screen shows it |
|---|---|---|
| `service_contract_number_in_use` | "Já existe um contrato de serviço com o número {número}." | under "Número do contrato" (form, number dialog), focus on it |
| `statement_changed` | "O contrato mudou desde a prévia (preços, tickets ou medições), ou o total não bate. Nada foi cobrado. Refaça a prévia e confira os valores." | `Alert` destructive above the bar of "Gerar medição", with "Refazer a prévia" (`service-statement-form.md`) |
| `conflict` | "Este contrato de serviço foi alterado por outra pessoa. Atualize para ver o que mudou e tente de novo." | an `Alert` with "Atualizar" on the form, the page, and the dialogs; on a link, "Algum ticket da seleção foi vinculado por outra pessoa. Nada foi vinculado. Atualize a lista e tente de novo."; on an estorno, "A conta a receber desta medição mudou enquanto você estornava. Nada foi estornado. Atualize e tente de novo."; on a reopen, the generic text with "Atualizar" inside the dialog (the screens write these because one code means several things; the API's text is the generic one) |

**The stale version (ADR 0034, note for UX).** Every link, unlink, confirm, reverse, update, and close of a contract changes its `version`. A form or a preview read before it gets 409 on submit. The rule of the module: **the screen never retries by itself.** It shows the `Alert`, reads the contract again on "Atualizar" (or "Refazer a prévia"), and lets the person look and retry. A form loses what was typed (the alert says so); a preview is simply calculated again, and, if the total changed, the new `Alert` says from how much to how much.

### 422 with `ticket_id` (the ticket's code is shown in the message's place: "O ticket {código}: …")

| Code | Text proposed for the API | Notes |
|---|---|---|
| `ticket_not_linkable` | "Este ticket não pode entrar neste contrato de serviço. Confira se é uma entrada lançada no estoque, com peso, do cliente e do produto do contrato." | link, preview, confirm. The same body for another company's, a removed, and a nonexistent ticket (ADR 0034 D3): the text names no weight and no cause |
| `ticket_not_linked` | "Este ticket não está vinculado a este contrato de serviço." | preview (a flag), confirm |
| `ticket_already_linked` | "Este ticket já está vinculado a um contrato de serviço." | link. Covers "in this contract too"; the fragment's example said "em outro contrato de serviço" |
| `ticket_billed` | "Este ticket já foi cobrado em uma medição. Para desvinculá-lo ou cobrá-lo de novo, estorne a medição." | unlink, preview (a flag), confirm |
| `ticket_without_moisture` | "Este ticket não tem umidade medida. Corrija o ticket, ou marque o código de umidade da balança, para cobrar a secagem." | preview (a flag), confirm. The fragment's example was "O ticket não tem umidade medida." |
| `ticket_moisture_ambiguous` | "Não foi possível ler a umidade deste ticket: há mais de um desconto marcado como umidade ou o valor está fora de 0 a 100%. Corrija na balança para cobrar a secagem." (the text of the finance doc, adopted; approved by the user, 2026-11-27) | Final rule (#84 Q-2 and Q-7, decided 2026-11-25): two marked discounts with a value, or a moisture outside 0 to 100 (negative included, Delta 10), make the ticket not billable. One code and one text for both causes; the screens that know the cause (the contract's ticket list, the suggestions) say it apart: "Há mais de um desconto marcado como umidade." / "A umidade está fora de 0 a 100%." |

### 422 of the contract and of the statement

| Code | Text proposed for the API | Where the screen shows it |
|---|---|---|
| `service_contract_billed` | "Este contrato de serviço já tem medição confirmada. Só dá para mudar o número, as observações, o fim do período e a quantidade estimada." (Q30, decided by the user 2026-12-02 16:02) | `Alert` destructive at the top of the form, with "Atualizar" |
| `service_contract_in_use` | "Este contrato de serviço tem tickets vinculados ou medições (as estornadas também contam). Desvincule os tickets para trocar o cliente ou o produto. Para parar de usar o contrato, encerre-o." | the form's `Alert` (client or product); `Alert` inside the removal dialog |
| `service_contract_closed` | "Este contrato de serviço está encerrado e não aceita novos tickets nem medições. Reabra o contrato para cobrar de novo." for whoever can reopen (owner or `service_contract:update`); for any other member "Este contrato de serviço está encerrado e não aceita novos tickets nem medições. Alguém com permissão precisa reabrir o contrato para cobrar de novo." (RA-9, approved 2026-12-16; no variable parts) | `Alert` destructive in "Sugerir tickets" and "Gerar medição", with "Voltar ao contrato" and, with `service_contract:update`, "Reabrir contrato". On a closed contract's `PATCH` that changes another field than the number, the API names the field; the screens never send it |
| `service_contract_open` | "Este contrato de serviço já está aberto." | reopen: the dialog closes, the page reads the contract again, and the toast shows this text |
| `statement_reversed` | "Esta medição já foi estornada." | `Alert` inside the estorno dialog, with "Atualizar" |
| `title_has_settlements` | the existing text of the code: "A conta já tem baixas. Estorne as baixas antes." | `Alert` inside the estorno dialog, with "Ver a conta a receber" |
| `category_kind_mismatch` | the existing text of the code | under "Categoria da receita" |
| `product_not_grain`, `harvest_crop_mismatch` | the existing texts | under "Produto" and "Safra" |

### 422 `invalid` (the message goes under the field in `field`)

The form already refuses most of these before it sends (the Zod schema repeats the API's rules, never stricter). Texts proposed for the API, by field:

| `field` | Text |
|---|---|
| `number` | "Não pode ficar em branco depois de definido." (edit and the number dialog) · "Use no máximo 30 caracteres." · "O número tem caracteres inválidos." (on register the number may be omitted: the API gives the suggestion) |
| `partner_id`, `product_id`, `harvest_id` | "Escolha o cliente." · "Escolha o produto." · "Escolha a safra do contrato." |
| `delivery_from`, `delivery_until` | "Informe o início do período." · "Informe o fim do período." · "A data final não pode ser antes da inicial." |
| `estimated_quantity` | "A quantidade deve ser maior que zero." |
| `waives_withdrawal_fee_until` (obsolete since W1: the API answers 400 `bad_request`, section 5) | "Informe até quando a taxa é isenta." · "A data não pode ser antes do início do período." · "Só informe a data quando a taxa de retirada for isenta." (the form never sends it) |
| `payment_modality` | "Escolha como será o pagamento." · for the value `on_fixation`: "Contrato de serviço não tem pagamento por fixação." |
| `payment_term_days`, `payment_due_on` | "Informe os dias ou a data de vencimento, só um dos dois." · "Use um número inteiro, de 0 em diante." |
| `billing_basis` | "Escolha o peso usado na cobrança." |
| `lines` | "Escolha pelo menos um serviço." · "Cada serviço entra uma vez só no contrato." |
| `lines[i].pricing` | "Escolha como cobrar." · "Cobrança por ponto de umidade só vale para secagem." |
| `lines[i].price` | "Informe um valor maior que zero." · "Informe um valor de até R$ 100.000.000.000,00." |
| `lines[i].base_moisture` | "Informe a umidade base, de 0 a 100." · "A umidade base só vale para cobrança por ponto de umidade." · "Use até 3 casas decimais." |
| `ticket_ids` | "Escolha de 1 a 500 tickets." |
| `from`, `until` | "Informe o período." · "A data final não pode ser antes da inicial." · and, when both a period and tickets are sent, on `ticket_ids`: "Escolha os tickets ou um período, não os dois." |
| `issued_on` | "Informe a data da medição." · "A data da medição não pode ser no futuro." |
| `category_id` | "Escolha a categoria da receita." |
| `total` (overflow) | "O total passa do que o sistema consegue calcular." |
| `after` (a bad cursor) | "A lista de sugestões mudou. Comece de novo." |
| a trading field (`pricing`, `price_per_sack`, `premium`, `quantity`, `brokerage`, `quality_items`, `additional_buyer_ids`, `barter`, `on_fixation`) | "Contrato de serviço não tem este campo." (the fragment's example, "…não tem preço por saca de grão.", is the same idea). **A defect if it ever shows:** the forms never send these (AC-4) |

### The rest

| Status | What the screens do |
|---|---|
| 400 `bad_request` | toast with the API's message; it is a defect (an unknown or read-only field) |
| 401 | the app's rule (section 9) |
| 403 `forbidden` | `ForbiddenState` on a page's first query; a toast on an action, and the permissions are refreshed |
| 404 `not_found` | the "Registro não encontrado" state (6.7); on a farm, `NotAvailableState` (the API answers 404 to every service route, S15); on a register or update that names other records, an `Alert` with the API's message and the pickers refreshed (section 9) |
| 429, 500, 502, network | as section 9 |

## 2. The texts of the preview's flags (the API sends only the code)

`ticket_not_linkable`, `ticket_not_linked`, `ticket_billed`, `ticket_without_moisture`, `ticket_moisture_ambiguous` come as `{ ticket_id, code }`. The screen writes them in `service-statement-form.md` ("Ficaram de fora"), with the badge, the text (the API's text above), and the way to fix it. `ticket_changed_after_billing` is for **billed** tickets only, never for a preview: its text is "Ticket alterado depois da medição" (AC-17) with the line "Estorne a medição e cobre de novo.".

### Ticket counts in sentences

Decided 2026-11-30 (Maestro, the rule the user set for the Funrural message): a count of tickets is singular for 1 and plural otherwise; the rest of the sentence does not change.

| Plural (n ≠ 1) | Singular (n = 1) | Where |
|---|---|---|
| "Os {n} tickets voltam a poder ser cobrados." | "O ticket volta a poder ser cobrado." | estorno confirmation (`service-statement.md`) |
| "Os {n} tickets estão livres para uma nova medição." | "O ticket está livre para uma nova medição." | reversed notice (`service-statement.md`) |
| "Você tirou {n} tickets desta medição" | "Você tirou 1 ticket desta medição" | "Tirar da medição" chip (`service-statement-form.md`) |
| "{n} tickets · {peso} · {valor}" | "1 ticket · {peso} · {valor}" | statement header (`service-statement.md`) and the preview's summary (`service-statement-form.md`) |
| "Prévia calculada: {n} tickets, {valor}. …" | "Prévia calculada: 1 ticket, {valor}. …" | preview announcement (`service-statement-form.md`) |
| "… {m} ficaram de fora." | "… 1 ficou de fora." | preview announcement (`service-statement-form.md`) |
| "{n} tickets carregados" | "1 ticket carregado" | suggestions footer (`service-contract-ticket-suggestions.md`) |
| "Você marcou {n} tickets. Eles não serão vinculados." | "Você marcou 1 ticket. Ele não será vinculado." | leave-with-selection confirmation (`service-contract-ticket-suggestions.md`) |

## 3. Provisional register (open with the user)

The user decided #84 Q-1 to Q-8 on 2026-11-25; the specs follow the decisions and nothing about them is provisional any more (the number's suggestion, the assistant's rules, "Reabrir contrato", "Isenta até", the moisture rule). What is still provisional is the design's own choices and the texts.

| Item | Designed as | Fallback if the user answers otherwise | Where |
|---|---|---|---|
| The texts of section 1 and 2, and every new text of the 2026-11-25 round ("Reabrir contrato", "Mudar a isenção", "Não cobrável", the number's helper) | proposed | the user edits them | all |
| The pricing model without a default (this design) | no model chosen at the start | preselect "Por saca" | form |
| "Tirar da medição" (this design) | in the preview | removed | statement form |
| The tab as `SectionNav` and the routes under `/comercial/contratos/servico` (this design) | as written | any other route | navigation |

## 4. What the screens need from the API

The ADR fragment is enough to build the forms and the actions. These are small **additions to the read shapes** that the screens cannot work without or that make a screen much better; they change no rule. For the Software Architect and the PO (not for the user).

| # | Addition | Why | Priority |
|---|---|---|---|
| 1 | `StatementItem` and the preview's `flagged` entries carry the ticket's `scale_code` and `second_weighing_at` | the clerk cannot recognise "ticket 0c000000-…": the preview, the statement, and every refusal name the ticket by its scale code | **blocking** for `service-statement-form.md` and `service-statement.md` |
| 2 | `flagged_tickets` of the contract `get` carry `scale_code` and `statement_id` | the notice names the ticket and links to its statement | needed |
| 3 | the links list takes `billed=true\|false` | "Gerar medição" (tickets escolhidos) lists only the unbilled; the current list mixes them and pages by 100 | needed |
| 4 | `Statement` carries the conta's `title_status`, `title_overdue`, `title_next_due_on`, and the received amount (as `withdrawal` does) | the statements table and the page show the situation of the conta without a call to `GET /titles/{id}` that needs `title:read` | needed |
| 5 | the contract list item carries `partner_name`, `product_name`, `harvest_name` and `lines[]` (the ADR fragment's `ServiceContract` has ids and lines; the names are the flat names every finance list has) | the list's columns | needed |
| 6 | `POST /service-contracts/{id}/reopen` with `{ version }` (ADR 0034 D13.7; in the finance doc and the ADR, in the OpenAPI file) | "Reabrir contrato" (AC-5a) | settled |
| 7 | `waives_withdrawal_fee_until` on the contract's read and write shapes | "Isenta até" (AC-20) | dropped by W1: the field is gone (400 on write); the contract has `waiver_balance` and `pending_shortfall_charges` |
| 10 | `GET /service-contracts/next-number` response `{ data: { number, label } }` (in the OpenAPI file) | the number's suggestion (AC-7a) | settled |
| 11 | the contract list item carries `version` | "Reabrir contrato" from the list sends it; without it the list would read the contract first | settled: the list item carries `version` |
| 12 | the withdrawal's `waived_by_service_contract: { id, number }` (AC-20) replaces addition 8's flat names | section 5 | settled, then extended by W1: `waived_quantity`, `charged_quantity`, `waiver_allocations[]` (`id`, `service_contract_id`, `number`, `quantity`, `position`) |
| 8 | the withdrawal's `get` and list carry `waived_by_service_contract_id` and the contract's number and client name | `withdrawal.md` must say "Isenta pelo contrato de serviço 001/2026" instead of "Taxa definida R$ 0,00"; see section 5 | replaced by 12 |
| 9 | `PATCH` on a closed contract: answered (ADR D13.9, finance doc): it accepts the number; a changed value of another field is 422 `service_contract_closed` with that field (the waiver fields are gone since W1, 400) | the contract's page changes only the number | settled |

## 5. The withdrawal that was waived (AC-20)

**Replaced by W1 (2026-12-01):** the withdrawal's waived and charged quantities, its covering contracts, and the badges are specified in `service-contract-waiver.md`, section 4, and written in `withdrawal.md` and `withdrawals.md`. New error codes: 422 `shortfall_charge_decided` "Esta cobrança já foi decidida." (approve, dismiss); 422 `invalid` on `fee_per_sack` ("Informe a taxa por saca."), `due_on` ("O vencimento não pode ser antes de hoje."), and `reason` ("Informe o motivo da dispensa."). The `waives_withdrawal_fee_until` messages below are obsolete (the field is gone; the API answers 400).

## 6. Questions that this design raises (not in the spec yet)

| # | Question | Options | Recommendation |
|---|---|---|---|
| D-1 | Settled by AC-12: a ticket flagged for moisture is not billed on the drying line nor on the contract's other lines (a ticket goes in one statement), so it is left out of the whole medição until fixed at the scale | none | none |
| D-2 | Settled by the user's decisions and ADR D13.9, then by W1 (2026-12-01: no waiver field): a closed contract still changes the number; everything else is refused. The edit page stays read-only; there is no waiver to change (the dialog "Mudar a isenção" was removed: the waiver is automatic, `service-contract-waiver.md`) | none | none |
| D-3 | Unlinking tickets in bulk | (a) one at a time (the API has one `DELETE` per ticket; as designed); (b) a bulk `DELETE` with 1 to 500 ids, all or none, one audit record | (a) for v1; (b) if the first month shows wrong links by the dozen |
| D-4 | The category of a statement with both services | (a) the user picks, no default (as designed); (b) always "Receita de limpeza"; (c) split into two contas | (a); (c) would break "one conta per statement" (S13) |
| D-5 | A list of all statements across contracts | (a) none in v1; the contract's page lists its own, and the contas a receber list shows the contas (as designed); (b) a "Medições" tab | (a); the receivables list already answers "quanto cada cliente deve" (AC-21) |
