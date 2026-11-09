# Texts of the assistant (section 15)

## 15. Texts of the assistant (MCP)

The assistant (`docs/product/features/mcp-assistant.md`) has no screen of this app: what the member reads comes from three places, and their wording is decided here, as any other text the user reads (voice and glossary of `voice-tone.md`, section 11).

| Where | Who reads it | Language | Lives in the code |
|---|---|---|---|
| The tool's guidance: the operation's description and the description of its fields in `backend/openapi.json` (the MCP catalog reads them, `backend/mcp/src/catalog.rs`) | the model, which then tells the member | English (API docs), plus the pt-BR sentence the model must say, quoted | the route and body docs of the module's `infra/http` |
| The preview's lines (`lines` of the preview) | the member, before confirming | pt-BR | `backend/mcp/src/enrichers.rs` |
| The preview's labels (the names of the `detail` fields when the assistant shows them) | the member | pt-BR | the label table of each tool below; the keys stay in English |

Rules: the preview names things with the screen's words (glossary, 11); money and dates follow 7.1 and 7.4 ("R$ 48.000,00", "03/10/2026"); a before → after is written "{antes} → {depois}"; a field that did not change is not listed; the API's error messages are passed on as they come.

### 15.1 Baixas: dar baixa and editar a baixa (AC-32 of `finance-entry-correction.md`)

**Why:** settlements were registered through the assistant with the note's issue date instead of the PIX date (real case 1). The date of a baixa is always the payment's. This applies to the existing tool `finance_settlement_register`, to the correction of S2, and to the batches of S4, one settlement or many.

**The tool's guidance** (the description of `settled_on`, in the register and in the correction):

> `settled_on` is the payment date: the day the money entered or left the account (PIX, bank transfer, boleto), as on the bank statement. It is never the invoice (NF-e) issue date nor the installment's due date. When the member has not given the payment date, ask for it; do not take it from a note. Tell the member, before the preview: "A data da baixa é a data do pagamento: o dia em que o dinheiro entrou ou saiu da conta (PIX, transferência, boleto), como no extrato do banco. Não é a data de emissão da nota nem o vencimento da parcela."

The operation's description (register and correction) adds one sentence: "The settlement date is the payment date (see `settled_on`)."

**Preview of dar baixa** (one line per settlement, replacing "Dá baixa de {valor} na parcela {n} de {parceiro} (em {data})"):

```
Dá baixa de R$ 48.000,00 na parcela 1 de RK · Data do pagamento: 03/10/2026 · Conta: Sicredi PJ
```

**Preview of editar a baixa** (S2; one block per settlement, only the fields that change):

```
Corrige a baixa da parcela 1 de RK (Venda soja RK)
  Data do pagamento: 25/09/2026 → 03/10/2026
  Conta: Banco do Brasil PF → Sicredi PJ
  Valor: R$ 48.000,00 → R$ 50.000,00
  Falta na parcela depois: R$ 0,00
```

**A batch** (S4, AC-28; up to 100 per preview, AC-29) starts with "Corrige {n} baixas" ("Dá baixa em {n} parcelas" for a register), then one line per account whose balance changes ("Sicredi PJ: o saldo sobe R$ 1.440.000,00", "Banco do Brasil PF: o saldo cai R$ 1.440.000,00"), then the blocks above. After the batch, the answer lists "Corrigidas: {n}" and "Não corrigidas: {n}", each refused one with its parcela and the API's message (AC-30).

**The due-date check** (decision Q-2 (a), 2026-11-09; the assistant only, not the screens): when `settled_on` is the installment's due date, the preview adds, under that settlement's line or block, one line that does not block the confirmation:

```
Atenção: a data do pagamento é igual ao vencimento da parcela (30/09/2026). Confira no extrato do banco se o dinheiro entrou ou saiu nesse dia.
```

It applies to dar baixa and to editar a baixa, one or in a batch (in a batch it stays per settlement, and the batch's first line adds "{n} com a data igual ao vencimento." when n > 0). The note's issue date is not checked: the preview does not read the note.

**A saved account removed** (decision Q-1 (a)): the correction of a settlement whose account was removed can change only the date, and juros and desconto when the total does not change; otherwise the item is refused with the API's message, "A conta {nome} foi removida. Para mudar o valor ou a conta, restaure a conta antes."

**Labels** of the preview's fields:

| Key | Label |
|---|---|
| `settled_on` | Data do pagamento |
| `account` | Conta |
| `partner` | Parceiro ("Sem favorecido" when none) |
| `title` | Conta a pagar / Conta a receber (the conta's kind) |
| `installment` | Parcela |
| `installment_open` | Faltava na parcela |
| `settled` | Valor |
| `interest` | Juros e multa |
| `discount` | Desconto |
| `net` | Sai da conta (a pagar) / Entra na conta (a receber) |
| `open_after` | Falta na parcela depois |

**"Data do pagamento" vs. "Data da baixa":** the screens keep "Data da baixa" (`settlement-dialog.md`, `settlement-edit-dialog.md`), where the date is typed beside the account and today is proposed; the assistant says "Data do pagamento" because it fills the date from documents and must not take it from a note. Both mean `settled_on`.

The estorno's preview ("Estorna a baixa de {valor} de {parceiro} (parcela {n}, {data})") is not changed by AC-32.
