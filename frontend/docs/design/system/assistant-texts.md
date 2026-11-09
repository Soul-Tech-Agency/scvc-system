# Texts of the assistant (section 15)

## 15. Texts of the assistant (MCP)

The assistant (`docs/product/features/mcp-assistant.md`) has no screen of this app: what the member reads comes from three places, and their wording is decided here, as any other text the user reads (voice and glossary of `voice-tone.md`, section 11).

| Where | Who reads it | Language | Lives in the code |
|---|---|---|---|
| The tool's guidance: the operation's description and the description of its fields in `backend/openapi.json` (the MCP catalog reads them, `backend/mcp/src/catalog.rs`) | the model, which then tells the member | English (API docs), plus the pt-BR sentence the model must say, quoted | the route and body docs of the module's `infra/http` |
| The preview's lines (`lines` of the preview) | the member, before confirming | pt-BR | `backend/mcp/src/enrichers.rs` |
| The preview's labels (the names of the `detail` fields when the assistant shows them) | the member | pt-BR | the label table of each tool below; the keys stay in English |

Rules: the preview names things with the screen's words (glossary, 11); money and dates follow 7.1 and 7.4 ("R$ 48.000,00", "03/10/2026"); a before → after is written "{antes} → {depois}"; a field that did not change is not listed; the API's error messages are passed on as they come.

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
