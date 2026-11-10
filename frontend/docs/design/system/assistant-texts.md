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

**Operation label** (`backend/assistant-operations.txt`): "Criar link para anexar documento".
