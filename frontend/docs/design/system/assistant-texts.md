# Texts of the assistant (section 15)

## 15. Texts of the assistant (MCP)

The assistant (`docs/product/features/mcp-assistant.md`) has no screen of this app: what the member reads comes from three places, and their wording is decided here, as any other text the user reads (voice and glossary of `voice-tone.md`, section 11).

| Where | Who reads it | Language | Lives in the code |
|---|---|---|---|
| The tool's guidance: the operation's description and the description of its fields in `backend/openapi.json` (the MCP catalog reads them, `backend/mcp/src/catalog.rs`) | the model, which then tells the member | English (API docs), plus the pt-BR sentence the model must say, quoted | the route and body docs of the module's `infra/http` |
| The preview's lines (`lines` of the preview) | the member, before confirming | pt-BR | `backend/mcp/src/enrichers.rs` |
| The preview's labels (the names of the `detail` fields when the assistant shows them) | the member | pt-BR | the label table of each tool below; the keys stay in English |

Rules: the preview names things with the screen's words (glossary, 11); money and dates follow 7.1 and 7.4 ("R$ 48.000,00", "03/10/2026"); a before → after is written "{antes} → {depois}"; a field that did not change is not listed; the API's error messages are passed on as they come.

### 15.1 Baixas and lançamentos: dar baixa, editar a baixa, corrigir um lançamento (AC-32 of `finance-entry-correction.md`)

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
  Id da conta a pagar/receber: 3f2a9c1e-7b4d-4e8a-9a51-0c6d2e8f1b47
```

Each block ends with one technical line that ties the item to its conta (the title), so the member and the model can tell which one was corrected: "Id da conta a pagar/receber: {uuid}", the same label for both kinds (the first line already says the parcela and the partner; one fixed label is what the MCP reads back from the confirmed summary, ADR 0022 Delta 5.1, so it is not translated by kind). It never says "Conta: …" alone, which is the bank account. The uuid is shown whole, not formatted.

**A batch** (S4, AC-28; up to 100 per preview, AC-29) starts with "Corrige {n} baixas" ("Dá baixa em {n} parcelas" for a register), then one line per account whose balance changes ("Sicredi PJ: o saldo sobe R$ 1.440.000,00", "Banco do Brasil PF: o saldo cai R$ 1.440.000,00"), then the blocks above. After the batch, the answer lists "Corrigidas: {n}", "Não corrigidas: {n}", and "Sem confirmação: {n}" (each line only when n > 0); each refused one with its parcela and the API's message (AC-30); the unconfirmed ones (network, 5xx) with their parcela and "Não consegui confirmar estas; vou conferir." (left out when every one of them already says to send the whole batch again) and the assistant reads them before saying whether they were corrected.

**The balance lines** (one block or a batch, baixas and lançamentos alike): one line per account whose balance today changes, "{conta}: o saldo sobe {valor}" / "{conta}: o saldo cai {valor}", after the first line. Only the account and the money move a balance: a correction of the date, the description, the category, or the talhão has no balance line, and instead says once, after the first line, "O saldo da conta não muda." ("Os saldos das contas não mudam." for a transfer or a batch). The date moves the lançamento in the extrato, not today's balance.

**The due-date check** (decision Q-2 (a), 2026-11-09; the assistant only, not the screens): when `settled_on` is the installment's due date, the preview adds, under that settlement's line or block, one line that does not block the confirmation:

```
Atenção: a data do pagamento é igual ao vencimento da parcela (30/09/2026). Confira no extrato do banco se o dinheiro entrou ou saiu nesse dia.
```

It applies to dar baixa and to editar a baixa, one or in a batch (in a batch it stays per settlement, and the batch's first line adds " · {n} com a data igual ao vencimento" when n > 0: "Corrige 30 baixas · 3 com a data igual ao vencimento"; like the other preview lines, no final period). The note's issue date is not checked: the preview does not read the note.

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

**Preview of corrigir um lançamento** (S1, a manual entrada or saída; `transaction-edit.md`). The first line names the lançamento by its saved values, in the shape of the baixa's block; then the balance lines; then only the fields that change, "{antes} → {depois}":

```
Corrige a saída de R$ 580,00 de 12/10/2026 na conta Caixa (Conserto do secador)
Caixa: o saldo cai R$ 270,00
  Valor: R$ 580,00 → R$ 850,00
  Data: 12/10/2026 → 14/10/2026
  Categoria: Manutenção → Combustível
```

- An entrada: "Corrige a entrada de …". The description goes in parentheses, as the screen writes it.
- A change of account: "Conta: Caixa → Sicredi PJ" and two balance lines ("Caixa: o saldo sobe R$ 580,00", "Sicredi PJ: o saldo cai R$ 580,00"; an entrada the other way).
- The talhão: "Talhão: {talhão} ({safra}) → {talhão} ({safra})"; set: "Talhão: nenhum → …"; cleared: "Talhão: … → nenhum".
- Description: "Descrição: Conserto do secador → Conserto do secador de grãos".
- Only the date, description, category, or talhão: "O saldo da conta não muda." in place of the balance lines.

**Preview of corrigir uma transferência** (S1; both sides in one commit). The first line follows the register's "Transfere {valor} de {origem} para {destino} em {data}":

```
Corrige a transferência de R$ 4.500,00 de 11/10/2026, de Sicredi PJ para Caixa (Retirada)
Sicredi PJ: o saldo sobe R$ 4.500,00
Banco do Brasil PF: o saldo cai R$ 4.500,00
  Sai da conta: Sicredi PJ → Banco do Brasil PF
```

- The value: "Valor: R$ 4.500,00 → R$ 5.000,00", the origin "o saldo cai R$ 500,00", the destination "o saldo sobe R$ 500,00".
- Only the date or the description: "Os saldos das contas não mudam."

A removed account (Q-1): the item is refused with the API's message, as for a baixa. A baixa's lançamento: the API's `transaction_from_settlement` message, and the assistant offers the correction of the baixa.

**Labels** of the lançamento's and transfer's fields [keys are Cinzel's; the labels are these]:

| Field | Label |
|---|---|
| the kind | Entrada / Saída / Transferência (only in the first line, never changed) |
| the account (entrada, saída) | Conta |
| the transfer's origin / destination | Sai da conta / Entra na conta |
| the amount | Valor |
| `occurred_on` | Data |
| the description | Descrição |
| the category | Categoria |
| the planting | Talhão (the screen's word; not "Plantio") |

### 15.2 Anexar pelo link (`assistant-document-upload.md`, S1 and S2)

**Why:** the connector carries no file, so the assistant makes a link to the page `/anexar` (`screens/finance/assistant-attach.md`), where the member picks the files and taps "Anexar". The link tool writes nothing, so it has no preview and no confirmation of its own (AC-12): the page is the preview and "Anexar" the confirmation (Q-2).

**The tool's guidance** (the operation's description):

> Makes a link to the attach page for 1 to 50 targets of one kind in the active company: accounts (payable or receivable), settlements, or one purchase or sale contract (its signed copy). It stores nothing. Files never pass through the chat: never ask the member to send the file in the conversation and never try to send a file's content. Before making the link, name the target exactly; when the request matches more than one target, list the candidates and ask (never pick one). After the member says they are done, read the target's documents and say which files are there; never say a file was attached without that read. Suggest the document type when it is clear from the request ("comprovante do PIX" → `comprovante`); the member can change it on the page.

**The answer with the link** (AC-1), pt-BR, in this order:

```
Abra o link, escolha o arquivo e toque em Anexar. O arquivo não passa pelo chat.
{link}
Empresa: Fazenda Boa Vista
Onde fica: Baixa de R$ 50.000,00 de 03/10/2026 · parcela 2 · Venda soja RK · RK
Tipo sugerido: Comprovante de pagamento
```

- Several targets: "Onde fica: {n} baixas" followed by one line per target, the same text as the page ("Baixa de {valor efetivo} de {data} · parcela {n} · {conta} · {parceiro}"; "Conta a pagar {descrição} · {parceiro}"; "Contrato de venda {número} · {parceiro}"), and "Cada arquivo fica ligado às {n} baixas."
- The contract (S2): first line "Abra o link, escolha o PDF ou a foto do contrato assinado e toque em Anexar. O arquivo não passa pelo chat." and no "Tipo sugerido".
- When the member has put a file in the chat: before the link, "Não consigo guardar arquivos enviados pela conversa. Use o link abaixo para anexar."

**More than one candidate** (AC-2):

```
Encontrei 3 baixas que podem ser essa. Qual delas?
1. Baixa de R$ 50.000,00 de 03/10/2026 · parcela 2 · Venda soja RK · RK
2. Baixa de R$ 20.000,00 de 15/10/2026 · parcela 3 · Venda soja RK · RK
3. Baixa de R$ 8.000,00 de 03/10/2026 · parcela 1 · Venda milho RK · RK
Se forem várias, diga quais (por exemplo, "1 e 2").
```

**Refusals** (AC-4): the system's message as it comes, with no link, e.g. "Você não tem permissão para anexar arquivos nesta baixa."; a reversed baixa: the `settlement_reversed` message; not found (removed, another company's, an employee's when the employee rule applies, a payroll conta without "Folha"): "Não encontrei essa conta, baixa ou contrato nesta empresa." (the payroll case says nothing more, AC-51).

**After the member says it is done** (AC-9), from the read of the target's documents (metadata only):

- Found: "Conferi: a baixa de 03/10/2026 (parcela 2, RK) tem agora o comprovante pix-rk-0310.pdf (Comprovante de pagamento)." Several files: one line per file. A divergence the read shows: "O comprovante diz R$ 48.000,00; a baixa pagou R$ 50.000,00. Confira na tela da conta." (the screen's sentence, document-attachments 2.1).
- Not found: "Ainda não vejo o arquivo em {alvo}. Confira se a página mostrou «Pronto» ou se algum arquivo ficou como «Não enviado»; nesse caso, toque em «Tentar de novo» na página." Never "anexado" without the read (AC-13 included: while uploads fail, this is the answer).

**What the assistant does not offer** (AC-8, AC-10): opening, reading, or downloading a stored file ("Não consigo abrir o conteúdo dos arquivos guardados. Veja na tela da conta."); replacing, unlinking, linking an existing document, editing its fields, or removing it ("Isso é feito na tela da conta: {link da conta}.").

**Tool title** (`attachment_upload_link`, ADR 0023 Decision 4; it needs no `assistant-operations.txt` line): "Criar link para anexar documento".

### 15.3 Ligar um documento que já está no sistema (S3, Q-5 (a), ADR 0023 Decision 6)

The operation `finance_document_link` (a write, with preview and confirmation; one document per confirmation, up to 50 targets). **Label** (`assistant-operations.txt`): "Ligar documento a mais contas ou baixas". Unlink stays on the screens: "Para desligar um documento, use a tela da conta."

**Preview lines**, in this order:

```
Empresa: Fazenda Boa Vista
Documento: Comprovante de pagamento · comprovante-rk-2026-10-03.pdf · pix-rk-0310.pdf · 03/10/2026 · R$ 50.000,00
Baixa de R$ 10.000,00 de 03/10/2026 · parcela 1 · Venda soja RK · RK (já ligado; fica como está)
Baixa de R$ 10.000,00 de 03/10/2026 · parcela 2 · Venda soja RK · RK
Baixa de R$ 10.000,00 de 03/10/2026 · parcela 3 · Venda soja RK · RK
O mesmo arquivo fica ligado a 3 baixas (2 novas); nada é copiado.
```

- "Documento:" is "{Tipo} · {nome ao baixar} · {nome original} · {data}" plus the amount when its fields carry one; the original name is left out when it is the same as the download name. The date is the one its fields carry (issue or payment date), else the date it was sent.
- Each target with the page's text (15.2); a target already linked ends with "(já ligado; fica como está)".
- **The last line (decided): N counts every target the document will be on after the confirmation**, the ones already linked included, so the sentence "fica ligado a N" is true as read; the new ones go in parentheses: "O mesmo arquivo fica ligado a {N} {baixas|contas|contas e baixas} ({k} novas); nada é copiado." With no target already linked, the parentheses are left out. "contas e baixas" only for "Outro" linked to both kinds. Singular: "a 1 baixa", "(1 nova)". The targets are the ones the preview lists: links the document has elsewhere, not named in the request, are not counted.

**Refusals of the preview** (`ready: false`, no confirmation offered):

| Case | Text |
|---|---|
| The document not found (missing, purged, restricted without "Folha") | "Não encontrei esse documento nesta empresa." |
| A target not found, or an employee's | "Não encontrei essa conta, baixa ou contrato nesta empresa." |
| A target reversed or full | the API's message, as it comes |
| Type that only fits settlements, sent to a conta | "Um comprovante de pagamento só pode ficar em baixas." · "Um recibo só pode ficar em baixas." |
| Type that only fits contas, sent to a baixa | "Uma nota fiscal só pode ficar em contas." · "Um boleto só pode ficar em contas." · "Uma notinha ou cupom só pode ficar em contas." · "Um contrato só pode ficar em contas." · "Um pedido só pode ficar em contas." |
| A comprovante or recibo to a compensation baixa | the API's `offset_has_no_payment` message, as it comes |
| Every target already linked | "O documento já está em todas essas baixas." ("…contas.", "…contas e baixas.") |
| 403 | the API's message |

After the confirmation: "Pronto: o documento ficou ligado a mais {k} {baixas|contas|contas e baixas}." ("a mais 1 baixa") for `applied`; `failed` gives the API's message; `unconfirmed` (network, 5xx): "Não consegui confirmar se o documento foi ligado. Vou conferir." and the assistant reads the document's links before saying anything else.
