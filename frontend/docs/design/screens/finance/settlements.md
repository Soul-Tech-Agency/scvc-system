# Settlements (baixas)

## Purpose, users, route

- **Purpose:** register the payment or receipt of an installment (dar baixa), with interest and fine (juros e multa) or a discount, from or into an account; see every baixa of a period; undo a wrong one (estorno da baixa).
- **Users:** the office clerk, many times a day, keyboard first; the owner checks the period.
- **Route:** list `/financeiro/baixas` (assumed, A2). The register dialog opens from the titles list and detail (`titles.md`), never from this list alone (a baixa always belongs to an installment). Menu: Financeiro > Baixas, owner or `settlement:read`. Both company kinds.
- **API:** `POST /settlements` (`title_id`, `installment_number`, `account_id`, `amount`, `interest`, `discount`, `settled_on`), `GET /settlements?page&per_page&title_id&account_id&from&to` (`from`/`to` on `settled_on`, dates, inclusive), `GET /settlements/{id}`, `DELETE /settlements/{id}` (estorno da baixa: also removes its transaction).
- `SettlementData`: `id`, `title_id`, `installment_number`, `account_id`, `amount`, `interest`, `discount`, `total` (= `amount + interest − discount`), `settled_on`, `created_at`, `deleted_at`.

## Register a baixa (`ResponsiveDialog`, `Dialog` 32rem; bottom `Drawer` on `base`)

```
Dar baixa · parcela 1 de 2
Compra de Milho em 21/11/2026 · João da Silva
Vence em 21/12/2026 · Falta pagar R$ 10.980,00

Valor da parcela    [ R$ 10.980,00 ]        [Pagar tudo]
Juros e multa       [ R$ 0,00 ]  (opcional)
Desconto            [ R$ 0,00 ]  (opcional)
Total               R$ 10.980,00   (sai da conta)
Conta               [ Banco do Brasil - c/c 1234   v]   Saldo: R$ 52.300,00
Data da baixa       [21/11/2026]
                                     [Cancelar]  [Registrar pagamento]
```

| Label | Component | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Parcela | `Select` of the title's installments not settled ("1 · vence 21/12/2026 · falta R$ 10.980,00"); fixed when opened from an installment row | yes | the first open | "Escolha a parcela." | `installment_number` |
| Valor da parcela | `MoneyInput`; button "Pagar tudo" / "Receber tudo" fills what the installment still owes (`amount − settled`) | yes | what it still owes | "Informe um valor maior que zero." / "O valor passa do que a parcela ainda deve (R$ {resta})." | `amount` |
| Juros e multa | `MoneyInput`, label "Juros e multa (opcional)" | no | 0 | "O valor não pode ser negativo." | `interest` |
| Desconto | `MoneyInput`, label "Desconto (opcional)" | no | 0 | "O valor não pode ser negativo." | `discount` |
| Total | read-only, live: Valor + Juros − Desconto, with "(sai da conta)" for a payable and "(entra na conta)" for a receivable | | | "O total precisa ser maior que zero." | (computed) |
| Conta | `Select` of accounts (`GET /accounts`; name, kind, balance) | yes | the last account used in a baixa on this computer, when it is still in the list (below); else none | "Escolha a conta." | `account_id` |
| Data da baixa | `DateInput` | yes | today | "Informe a data." | `settled_on` |

- Title and primary label by kind: "Dar baixa" / "Registrar pagamento" for a payable, "Registrar recebimento" for a receivable.
- Payable over the account's balance: warning, not a block (accounts may go negative): "A conta fica com saldo negativo (R$ {saldo})."
- Partial payment is allowed: a value below what the installment owes leaves it "Parcial"; the dialog says under the value: "Fica faltando R$ {resto}." (`aria-live="polite"`).
- On submit success: toast "Pagamento registrado." / "Recebimento registrado.", dialog closes, title, titles list, account, and transactions queries are invalidated.
- **Keyboard:** the dialog opens with focus on Valor; Enter submits.

### Last used account (U-A, Q48: accepted exception to design-system 5.2)

- After a baixa is registered (201), the browser keeps its `account_id` in `localStorage` under `finance.settlement.last_account.{user_id}.{company_id}` (`user_id` from `GET /me`, `company_id` the active company): one value per user and company on that computer. Only the id is stored, nothing else.
- When the dialog opens, Conta is preselected with that id only if it is among the accounts of `GET /accounts` (not removed); else Conta stays empty and the key is deleted. No message either way.
- Payables and receivables share the same remembered account. The clerk can always change it; the value saved is the one of the last successful baixa (a failed or canceled dialog changes nothing).
- Nothing on the API: the default is lost when browser data is cleared, on another computer, or in a private window. Reading or writing `localStorage` is wrapped so that a failure behaves as "no default".
- The over-balance warning and the balance shown beside Conta work the same for a preselected account.

## List `/financeiro/baixas`

```
Baixas
+---------------------------------------------------------------------------+
| [Conta v] [De 01/11/2026] [Até 21/11/2026] [Limpar filtros]               |
| Filtro: Este mês (x)                                                      |
+---------------------------------------------------------------------------+
| Data        Conta            Conta paga ou recebida          Parcela  Valor    Juros  Desconto  Total (R$)   [..]|
| 21/11/2026  Banco do Brasil  Energia novembro · Copel        1/1      1.240,00  12,40  0,00     -1.252,40        |
| 20/11/2026  Caixa            Taxa de secagem... · J. Silva   1/1      360,00    0,00   0,00     +360,00          |
+---------------------------------------------------------------------------+
| Total da página: entradas +R$ 360,00 · saídas -R$ 1.252,40                |
+---------------------------------------------------------------------------+
```

- **Columns:** Data (`settled_on`), Conta (account name), Conta paga ou recebida (title description and partner, link to the title; needs the title: `useEntityNames` titles, Q42), Parcela ("{n}/{total}"), Valor, Juros e multa, Desconto, Total (signed: `-` for a payable, `+` for a receivable; the sign needs the title's kind, from the same lookup), row actions.
- **Filters** (URL): `account_id` (`Select`), `from`/`to` (`PeriodFilter` date mode; default **Este mês**, chip). `title_id` only from links (chip "Desta conta").
- **Row actions:** "Ver conta" (the title), "Estornar baixa" (`settlement:delete`, destructive).
- **`base`:** cards: date, title description, account, total `text-lg` signed.
- **`md`:** Juros and Desconto hidden below `lg`.

## Estorno da baixa

Pattern 5.6. `ConfirmDialog`:

- Title: "Estornar esta baixa?"
- Body: "{Pagamento | Recebimento} de R$ {total} em {data}, da parcela {n} de {descrição}, na conta {conta}." then "A parcela volta a ficar em aberto e o lançamento sai da conta. O estorno fica registrado no histórico."
- Buttons "Cancelar" / "Estornar baixa" (`destructive`).
- `DELETE /settlements/{id}`. 200: toast "Baixa estornada."; title, settlements, account, transactions invalidated.
- The removed baixa disappears from the lists (the API lists only those not removed); its history is in the audit (link "Ver histórico" in the title detail).
- When the user came from a blocked operation ("estorne a baixa primeiro, depois estorne a transferência", 5.6 chains), the toast adds the next step as an action: "Estornar a compra" → `/estoque/movimentos?origin=purchase&origin_id=…`.

## Error mapping

| Status / code | Placement |
|---|---|
| 422 `invalid` + `field` (`installment_number`, `account_id`, `amount`, `interest`, `discount`, `settled_on`) | under the field |
| 422 `settlement_exceeds_installment` | under Valor |
| 422 `settlement_total_not_positive` | under Total |
| 404 `not_found` (account removed, title gone) | top `Alert` with the message; on estorno, toast and refetch (board question 41: estorno in a removed account) |
| 409 `conflict` (the title changed: someone else settled or edited it) | `Alert` in the dialog: message + "Recarregar" (refetches the title and keeps the typed values) |
| 403 | toast |

## States

| State | Text |
|---|---|
| Loading | dialog: skeleton of the summary; list: table skeleton |
| No accounts yet (dialog) | inside the dialog: `Alert` "Cadastre uma conta bancária ou um caixa para registrar baixas." + "Cadastrar conta" (`account:create`) |
| Empty in the default period | `Empty` icon `HandCoins`, "Nenhuma baixa neste mês", "As baixas aparecem quando você paga ou recebe uma conta.", "Ir para contas a pagar e a receber" |
| Empty, filtered | "Nada encontrado" / "Limpar filtros" |
| Error | `ErrorState` |
| No permission | "Você não tem acesso a esta tela" |

## Responsive and accessibility

- 360 px: bottom `Drawer`; money inputs 48 px, `inputmode="decimal"`; total `text-lg`; primary fixed at the bottom.
- The total line is a live region; signs are text ("menos", "mais" `sr-only`).
- Table caption "Baixas de {De} a {Até}".

## Acceptance criteria covered

No feature spec. Follows `crates/finance/CLAUDE.md` Settlement: amount > 0 and at most what the installment owes; interest and discount ≥ 0; total > 0; one transaction per baixa, `In` for receivables and `Out` for payables; removing a baixa removes its transaction; filters title, account, period.

## Questions

Q42 (title names in the list), board question 41. Q48 decided (U-A, 2026-11-23): last used account, above.
