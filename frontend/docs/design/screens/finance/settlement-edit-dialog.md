# Estornar e lançar de novo

**Route:** none of its own: two dialogs opened from the Baixas of the conta's page (`title.md`), and from the extrato through the conta's page (below) · **Layout:** App · **Users:** the financial clerk, the owner · **Permission:** owner, or `settlement:delete`, `settlement:create` and `account:read` together (without one of them the new baixa could not be registered after the reversal) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/titles-and-settlements.md` (Settlement `update`, FIN-S7). A baixa is never corrected in place: it is reversed with a reason and another is registered. This replaced "Editar a baixa" on 2026-12-29.

```mermaid
flowchart TD
    A["Baixas da conta: Corrigir"] --> B["Estornar a baixa de {data} e lançar de novo? (motivo)"]
    B -->|"Cancelar"| X["nada muda"]
    B -->|"recusado (mês fechado…)"| B
    B -->|"Estornar e lançar de novo"| C["baixa estornada; a conta fica em aberto"]
    C --> D["Dar baixa, preenchida com a baixa estornada"]
    D -->|"Dar baixa"| E["nova baixa registrada"]
    D -->|"Cancelar, X, Esc"| F["a conta continua em aberto"]
```

## Entry points

| Where | What | Visible when |
|---|---|---|
| Conta's page, Baixas table, from 1280 px | "Corrigir" (`outline`, `sm`) before "Estornar"; its name is "Corrigir a baixa de 25/09/2026" (two on the same date add ", parcela 2") | the permissions above, and the baixa is not a compensation, a refund, paid with another company's account or with a credit card |
| Conta's page, a baixa as a block (below 1280 px) | "Corrigir" beside "Estornar", both `flex-1` and 44 px | same |
| Extrato (`transactions.md`), row of a baixa's lançamento | "Corrigir a baixa": goes to the conta's page with `?baixa={settlement_id}`, which opens the first dialog and leaves the URL | same |

## First dialog: the reversal

"Corrigir" is not offered on the conta of an undone operation (`origin_status` `reverted`), whose last estorno closes it; `?baixa=` answers with the toast "A operação desta conta foi desfeita: a baixa não pode ser corrigida, só estornada.". The confirm sends `to_correct: true` (a plain "Estornar" sends `false`, also when it keeps the money as a credit), so the API refuses it too (`correction_of_undone_operation`) when the operation was undone after the page was read. On a fixation's receivable where an undone load waits, "Corrigir" is offered and the API refuses it: the dialog shows its text, which says to use "Estornar" and then register the right baixa, or, when every load of the conta is undone, that the conta would take no other. On a broker's conta paid for a load that was undone, the API refuses "Corrigir" with the same code when the conta wouldn't take the same value again: its text shows in the dialog, which stays open with the reason typed. A plain "Estornar" goes through and may take the conta away (`title.md`, States).

The `ConfirmDialog` of "Estornar" (`title.md`), with the title "Estornar a baixa de {data} e lançar de novo?", the field "Motivo do estorno" (required), one more sentence, "Em seguida abre a nova baixa, já preenchida. Enquanto ela não for registrada, a conta fica em aberto.", and the button "Estornar e lançar de novo". Its refusals are those of the estorno; the second dialog opens only after the reversal is saved and the conta was read again.

## Second dialog: the new baixa

`settlement-dialog.md` (Dar baixa), with these differences:

- Parcela, account or debit card, value, date, juros e multa, desconto and their reason start as in the reversed baixa. An account or card that is no longer offered leaves the field empty.
- An `Alert` (info) at the top: "A baixa de {data} já foi estornada. Enquanto você não registrar a nova, a conta fica em aberto."
- A broker's payable: the reversal frees the commissions the baixa had marked, and "Comissões pagas (opcional)" (`settlement-dialog.md`) starts with none marked.
- When the reversed baixa has comprovantes, a checked `Checkbox`: "Anexar à nova baixa o comprovante da baixa estornada" (more than one: "Anexar à nova baixa os {n} comprovantes da baixa estornada"). They stay on the reversed baixa too. Hidden when another company's account pays. If linking fails, the baixa is kept and a toast says "A baixa foi registrada, mas o comprovante anterior não foi anexado a ela. Anexe na conta."

## Other states

| State | What the user sees |
|---|---|
| The baixa was already reversed | toast "Essa baixa não existe mais."; no second dialog |
| `?baixa=` names a baixa not in the conta | toast "Essa baixa não está nesta conta." (one that cannot be corrected: no toast, no dialog) |
| The second dialog is closed without registering | the conta shows the parcela in aberto, with "Dar baixa" |

Focus: "Cancelar" in the first dialog returns to "Corrigir"; the second dialog, saved or not, returns to the heading "Parcelas".
