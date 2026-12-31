# Devoluções de corretor (COR-21, COR-22)

**Route:** `/financeiro/comissoes/devolucoes` · **Layout:** App · **Users:** the financial clerk, the owner · **Permission to open:** owner, or `commission:read` with `title:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/brokerage.md` ("Undoing a sale", "The broker's debit after the reversal"). Contract: `finance_broker_debit_list`, `_get`, `_confirm`, `_decline`.

A load was undone after its commission had been paid. The system only proposes what the broker gives back: nothing is charged until a person confirms it. The page answers four questions about each proposal: from which load the money comes, how much of its commission was already paid, how much is to be given back now, and why that changed or left by itself.

## Entry

- "Comissões" (`commissions.md`): only with `title:read` (without it nothing is asked of the server). The button "Devoluções" in the header, once the company has at least one return (`meta.total` of `per_page=1`); then the notices "2 devoluções de corretor para decidir. Ver" (`?situacao=waiting`, so the filters of the last visit don't come back) and "1 devolução de corretor a conferir. Ver" (`?situacao=to_check`), each while there is one.
- **Hidden** while the server's `BROKER_DEBIT_ACTIVE` is off: its list answers empty, so neither the button nor the notices show. By its address the page is empty.
- The broker's receivable (`title.md`): "Ver a devolução de comissão" and "Origem" open this page with `?situacao=confirmed&proposta={id}`, which opens the history of that one.

## List

```
| Comissões / Devoluções de corretor                                                                  |
| Devoluções de corretor                                                                              |
| 1 devolução                                                                                         |
| Comissão já paga de uma entrega desfeita. Só vale se você confirmar.                                |
| [ Situação: Para decidir v ] [ Corretor: Todos os corretores v ]                                    |
| Corretor · Contrato     Entrega                              Devolução               Situação       |
| João                    Venda de 12/03/2026                    R$ 30,00  [Para decidir]  [Confirmar]|
| [Venda] 004/2026 ·      500 sc (30.000 kg)           Comissão: R$ 50,00  Diminuiu de     [Recusar]  |
| Empresa B               Desfeita em 20/03/2026: Já estava paga: R$ 40,00 R$ 40,00 para…  [Histórico]|
| Soja · Soja 2025/26     o ticket foi estornado.                                                     |
```

| Column | Content | API |
|---|---|---|
| Corretor · Contrato | the broker (link with `partner:read`; "Parceiro removido") and the contract, as on "Comissões" | `broker_id`, `broker_name`, `contract_*`, `product_name`, `harvest_name` |
| Entrega | "Venda de {data}" (link with `sale:read`), what of it was under this contract, and why it no longer counts | `sale_id`, `sold_on`, `quantity`, `undone_on`, `undone_reason` |
| Devolução | the amount of now, in medium weight; below, "Comissão: R$ …" (the load's, before it was undone) and "Já estava paga: R$ …" (when it was undone: a payment may have been taken back since) | `amount`, `commission_amount`, `proposed_amount` |
| Situação | the badge and one line that explains it (below) | `status`, `last_change`, `decided_at`, `decided_by_name`, `decline_reason`, `title_id`, `title_amount`, `title_open_amount` |
| (buttons) | "Confirmar", "Recusar", "Histórico", `outline`, one under the other; the first two only while it waits | |

| `undone_reason` | Line under the sale |
|---|---|
| `ticket_reversed` | "Desfeita em 20/03/2026: o ticket foi estornado." |
| `sale_canceled` | "Desfeita em 20/03/2026: a venda foi cancelada." |
| `allocation_ended` | "Saiu deste contrato em 20/03/2026." |
| `fixation_released` | "Sem preço desde 20/03/2026: a fixação foi removida." |
| `not_charged` | "Não cobrada em 20/03/2026: o dono usou “Não cobrar”." |
| another | "Desfeita em 20/03/2026." |

| Situation | Badge | Line |
|---|---|---|
| Waits | "Para decidir", `warning`, `Clock` | none; after a change, "Diminuiu de R$ 40,00 para R$ 30,00: parte do pagamento ao corretor foi estornada." or "…: a entrega voltou valendo menos."; a removed broker: "O corretor foi removido: só dá para recusar.", without "Confirmar" |
| Confirmed | "Confirmada", `success`, `CircleCheck` | "Ver a conta a receber" and "Em aberto: R$ 10,00", what is still open on it |
| Confirmed, to check | also "A conferir", `warning`, `TriangleAlert` | the load came back after he gave the money back: "A entrega voltou depois que o corretor devolveu. Confira."; the conta is due in a closed month: "A entrega voltou, e a conta desta devolução vence em mês fechado. Acerte esta conta com a da comissão num encontro de contas."; the payment was undone: "O pagamento ao corretor foi estornado, mas a conta desta devolução já tem baixa. Confira: para acertar, estorne a baixa dela." Each ends with "Hoje a devolução seria de R$ 10,00, e a conta é de R$ 40,00." |
| Refused | "Recusada", `secondary`, `CircleSlash` | "Por Maria em 23/03/2026: {motivo}"; who may not read reasons sees only the person and the date |
| Left by itself | "Cancelada", `outline`, `Ban` | "Saiu sozinha: a entrega voltou." or "Saiu sozinha: o pagamento ao corretor foi estornado." |

Filters, in the address and always in sight: `situacao` ("Para decidir", the default, sends `status=waiting`; Confirmadas; "A conferir" (`to_check`), the confirmed ones to be checked; Recusadas; Canceladas; Todas, which sends none) and `corretor`.

**Phone (320 px):** a card with the same lines, "Devolução: R$ 30,00" in one line, and the buttons one under the other, 44 px.

## Confirm and refuse

| | Confirmar | Recusar |
|---|---|---|
| Title | "Confirmar a devolução?" | "Recusar a devolução?" |
| Text | "João passa a dever R$ 30,00. Cria uma conta a receber na categoria de devolução de comissão." (no exact name: it is “Devolução de comissão”, or “Devolução de comissão (a receber)” when an expense category has the first) "Depois de confirmar, só um dono pode desistir, com “Não cobrar” na conta." | "João fica com R$ 30,00." "Nada é cobrado, e a comissão continua paga. Esta ação não pode ser desfeita." |
| Field | Vencimento, starts today: "Informe o vencimento.", "O vencimento não pode ser antes de hoje." | Motivo, 10 to 200 characters: "Escreva o motivo da recusa (pelo menos 10 caracteres)." |
| Button | "Confirmar devolução" ("Confirmando…") | "Recusar" ("Recusando…") |
| Sent | `{ version, due_on }` | `{ version, reason }` |
| Done | "Devolução confirmada." | "Devolução recusada." |

After either one the focus goes to the page's heading; without a decision it goes back to the button.

**Who:** confirming needs `title:create`; refusing, only an owner. Who can't do one doesn't see its button, and one line under the list says who can: "Para recusar uma devolução, peça a um dono." or "Para confirmar ou recusar uma devolução, peça a um dono."

| Refusal | Where |
|---|---|
| 409 `broker_debit_changed`: "Esta proposta mudou. Confira antes de decidir." | at the top of the window with "Atualizar", which closes it; the button stops, and the list behind is already the new one |
| 422 `invalid` on `due_on` or `reason` | the field |
| closed month, removed broker, 403, 404, 409 `conflict`, no answer, others | the API's message at the top of the window; the list behind is read again |

## Histórico

A window with the same lines of the row and, under them, each event, oldest first: what happened, the amount ("De R$ 40,00 para R$ 30,00"), the moment, and who did it ("Sistema" when nobody did). Events: "Entrega desfeita", "Diminuiu", "Saiu sozinha", "A conferir", "Confirmada", "Recusada", with the cause after a colon. An id that doesn't exist shows the API's message and "Tentar de novo".

## States

| State | What the user sees |
|---|---|
| Empty | `HandCoins`, "Nenhuma devolução para decidir", "Aparece quando uma entrega é desfeita depois de a comissão ser paga." |
| Empty, filtered | "Nada encontrado", "Nenhuma devolução corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.", "Limpar filtros" |
| Loading, error, no permission | as on "Comissões" |

**Screen reader:** the table is "Lista de devoluções de corretor"; the buttons are "Confirmar devolução de R$ 30,00 de João, venda de 12/03/2026", "Recusar devolução de…", "Histórico da devolução de…"; each badge is a word with an icon.

## Not drawn

Closing one "a conferir", and taking a refusal back. The undone purchases, whose paid commission is settled by hand.
