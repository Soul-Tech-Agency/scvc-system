# Uma nota

**Route:** `/fiscal/notas/{id}` · **Layout:** App · **Users:** the office clerk (checks what SEFAZ answered, sends a rejected note again, downloads the XML and the DANFE), the owner or manager (cancels a note) · **Permission to open:** owner or `invoice:read`; the actions need `invoice:create` (send again), `invoice:update` (cancel; edit a received note; link it to a ticket's sale; tie it to an entry ticket), `purchase:create` (register the purchase of a received note), and `invoice:delete` (remove a received note) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/fiscal/docs/invoices.md` (Invoice, IssueData, Keeping a note issued elsewhere, Usecases: invoice get / retry / cancel / download / update / remove; Routes; Errors), `backend/crates/fiscal/docs/issuing.md` (Issuing a note for a sale including retry, the 5-minute check, and cancel). Contract: `src/infra/http/invoice.rs` (`fiscal_invoice_get`, `fiscal_invoice_retry`, `fiscal_invoice_cancel`, `fiscal_invoice_remove`, `fiscal_invoice_download`, `fiscal_invoice_download_pdf`). Patterns: `design-system.md` 3.5 (Detail), 6.5, 6.7, 6.9 (fiscal), 6.13, 6.15 (the status block), 6.18, 7.1, 7.4, 7.11, 8, 9. **Invoice import** (ADR 0018) adds marks, a link suggestion and the duplicatas action to a received note: `import.md` section 11, the source for those parts.

## Purpose

Show one note completely, and say in one block at the top where it stands at SEFAZ and what to do. An issued note is born from a sale and is never edited: it was signed. What a person does here is one of four things: read what SEFAZ answered, download the files, **send a rejected note again** after fixing what SEFAZ pointed out, or **cancel** an authorized one. A received note is a record the company keeps: its files, its data, the operation it belongs to.

It follows the anatomy of 6.15 (header, status block first, the record, files, how to fix).

```mermaid
stateDiagram-v2
    [*] --> Processando : emitida e enviada
    Processando --> Autorizada : SEFAZ autoriza
    Processando --> Rejeitada : SEFAZ rejeita
    Processando --> Denegada : SEFAZ denega
    Rejeitada --> Processando : Reenviar nota (mesmo número)
    Autorizada --> Cancelada : Cancelar nota (SEFAZ aceita)
    Autorizada --> Autorizada : Cancelar nota (SEFAZ recusa)
    Denegada --> [*]
    Cancelada --> [*]
```

## Layout

Desktop, an issued note, authorized, in homologation:

```
+------------------------------------------------------------------------------+
| Notas / Nota 12                                                              |
|                                                                              |
| Nota 12 · série 1  [Emitida] [Autorizada] [Homologação]                      |
| Empresa B · 14/10/2026          [ Baixar DANFE (PDF) ]  [ Mais ações v ]     |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | (v) Autorizada                                                           | |
| |     A SEFAZ autorizou a nota em 14/10/2026 14:31. Protocolo 135260000123.| |
| | (!) Nota de teste: foi emitida em homologação e não tem valor fiscal.    | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| A nota                                                                       |
|   Chave de acesso  3526 1012 3456 7800 0195 5500 1000 0000 1210 0000 0121    |
|                    [ Copiar ]                                                |
|   Espécie          NF-e (modelo 55)                                          |
|   Número e série   12 · série 1                                              |
|   Data             14/10/2026                                                |
|   Emitente         Cerealista Boa Safra Ltda · 12.345.678/0001-95            |
|   Destinatário     12.345.678/0001-95                                        |
|   Total            R$ 78.000,00                                              |
|   Ambiente         Homologação                                               |
|   Regra fiscal     Venda a empresa contribuinte do ICMS dentro do estado     |
|   Venda            Venda de Soja                                             |
|                                                                              |
| Respostas da SEFAZ                                                           |
| +--------------------------------------------------------------------------+ |
| | Quando               Etapa      Resultado        Código  Mensagem   Prot. | |
| | 14/10/2026 14:31:07  Envio      [Processando]    103     Lote recebido…  | |
| | 14/10/2026 14:31:09  Consulta   [Autorizada]     100     Autorizado…     | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| Arquivos                                                                     |
|   XML da nota autorizada      [ Baixar XML ]                                 |
|   DANFE                       [ Baixar DANFE (PDF) ]                         |
|                                                                              |
| Como corrigir                                                                |
|   Uma nota autorizada não muda. Se estiver errada, cancele-a ...             |
|                                                                              |
| Ver o histórico desta nota                                                   |
+------------------------------------------------------------------------------+
```

`max-w-3xl`; the answers table may use the full width. Phone (360 px): the status block comes first and is the largest thing on the page; the pairs stack; the access key wraps on groups of four and "Copiar" is full width; "Respostas da SEFAZ" becomes one block per answer (when and step on the first line, the result badge, then the code, the message, and the reference). The title is "Nota {número}" with "série {s}" in the description when there is one.

## Components

`PageHeader` with `Breadcrumb`, `Alert` (the status block, with `AlertTitle` as an `h2`), `Badge` (6.9, fiscal), `LabeledValue` (`dl`), `AccessKey` (7.11), `Table`, `Money`, `DateTime`, `Document`, `Button`, `DropdownMenu`, `Dialog` (cancel the note), `ConfirmDialog` (`simple`: remove a received note), `Skeleton`, `Spinner`, `RequirePermission`.

## Header

| Part | Content |
|---|---|
| Breadcrumb | "Notas / Nota {número}"; below 640 px a single link "Notas" |
| Title | "Nota {número}" |
| Badges | the direction (Emitida, Recebida), the situation (an issued note), "Homologação" when it applies, and on a received note "Sem XML" and "Assinatura não verificada" when they apply |
| Description | "{cliente ou fornecedor} · {data}", and "Série {s}" first when there is one |
| Primary button | by situation: **Reenviar nota** (`default`) on a Rejeitada note, owner or `invoice:create`; **Baixar DANFE (PDF)** (`default`) on an Autorizada one; **Atualizar** (`outline`) while Processando; nothing on a Denegada or Cancelada note. On a received note: **Baixar XML** or **Baixar PDF** (`outline`). "Reenviar nota" and "Atualizar" are also in the status block, next to the words that explain them, and the header shows them only on phones (as in `screens/finance/sale.md`) |
| Menu "Mais ações" | on a free received note, "Registrar compra de grão a partir da nota" and "Registrar compra de insumos a partir da nota" ("O que fazer com esta nota", below); "Baixar XML" and "Baixar DANFE (PDF)" (when the primary is something else); "Ver a venda" (or "a compra…", when the member may read it); "Ver histórico" (owner or `change_record:read`); a `Separator`; for an issued Autorizada note, "Cancelar nota" (owner or `invoice:update`, `text-destructive`); for a received note, "Criar conta a pagar a partir das duplicatas" ("a receber" on an own note; `import.md` 11.3, before the `Separator`), "Editar" (owner or `invoice:update`) and "Remover nota" (owner or `invoice:delete`, `text-destructive`) |

## The status block (issued notes)

One block, always first. Its title is the situation's word with the hidden prefix "Situação: ". The variant follows 6.15.

| Situation | Variant | Sentence | Buttons and links |
|---|---|---|---|
| Processando | `info` | "A nota foi enviada e a SEFAZ ainda não respondeu. O sistema consulta a SEFAZ sozinho a cada 5 minutos." | "Atualizar" (`outline`) |
| Autorizada | `success` | "A SEFAZ autorizou a nota em {dd/mm/aaaa HH:mm}. Protocolo {protocolo}." | "Baixar DANFE (PDF)", "Baixar XML" |
| Autorizada, with a refused cancellation (the latest answer is a cancellation that was rejected) | `success`, plus a second `Alert` `warning` below | "A SEFAZ não aceitou o cancelamento em {dd/mm/aaaa HH:mm}: {mensagem}. A nota continua autorizada." | none |
| Rejeitada | `destructive` | "A SEFAZ recusou a nota: {código} · {mensagem}." then "O número {n} continua reservado para esta nota. Corrija o que a SEFAZ apontou e reenvie." and the list "Onde corrigir:" with the links the member may open: "Cadastro do cliente" (`/parceiros/{id}`, `partner:read`), "Regras fiscais" (`/fiscal/regras`, `tax_rule:read`), "Dados fiscais dos produtos" (`/fiscal/produtos`, `product_tax:read`), "Perfil fiscal" (`/fiscal/perfil`, owner) | "Reenviar nota" (`default`, `invoice:create`) |
| Denegada | `destructive` | "A SEFAZ denegou a nota: {código} · {mensagem}. Esta nota não pode ser enviada de novo, e o número {n} não volta. Fale com o seu contador." | none |
| Autorizada, with a cancellation sent and never answered (the note's mark, backlog #94; decided 2026-12-16, decision 19) | `success`, plus the `warning` `Badge` "cancelamento enviado sem resposta" in the title row next to the situation badge (6.9, fiscal), with a hidden prefix "Situação: "; the mark clears when the module learns the result | the badge's text is the only new text (approved); no button: the module queries the note's status at SEFAZ before any new cancellation and every 5 minutes, so the screen needs no action from the user | none |
| Cancelada | neutral (`Alert` default) | "A nota foi cancelada em {dd/mm/aaaa HH:mm}. Motivo: {motivo}. Protocolo do cancelamento {protocolo}." | none |
| Inutilizada | neutral (`Alert` default, `CircleSlash`) | "O número {n} foi inutilizado na SEFAZ. Esta nota não pode mais ser reenviada." | the link "Ver as inutilizações" (`voidings.md`) |

When the note was sent to the test environment, a second `Alert` (`warning`, icon `FlaskConical`) follows the block: "Nota de teste: foi emitida em homologação e não tem valor fiscal." It never replaces the situation.

**Waiting** (6.13): while the note is Processando the page asks for it every 3 seconds, up to 40 times, paused while the tab is hidden. When the situation changes a polite status says it ("Situação da nota: Autorizada."), without a second toast. After 2 minutes: "A SEFAZ ainda não respondeu. Isso pode levar alguns minutos." and the `outline` `sm` button "Atualizar". The 5-minute check keeps going in the background.

The protocol shown is the `reference` of the latest answer that authorized or canceled the note. The text of a refusal is SEFAZ's own message, shown as it came.

## The status line (received notes)

A received note has no situation at SEFAZ for the company. The block is replaced by a plain line under the header: "Nota recebida: a companhia guarda os arquivos e os dados." Only what is below and the "Sugestão de vínculo" `Alert` (`import.md` 11.2) may follow it, in this order: the line of the sale, the warning, the suggestion.

### A sale for future delivery (received notes)

Spec: `docs/product/features/future-delivery-note.md` (#109), AC-9, AC-11 and AC-12. The page asks `GET /invoices/{id}/future-delivery` each time it opens, on a received note only.

| The answer | What the page shows |
|---|---|
| `kind: "invoice"` (the note of the whole value) | the line "Venda para entrega futura: a mercadoria vem em outras notas."; when the company is who sells, "Venda para entrega futura: a mercadoria sai em outras notas."; when it is neither, or the answer doesn't say, "Venda para entrega futura: a mercadoria é entregue em outras notas." The side is the `company_role` of this answer (`recipient`, `issuer`, `null`), read from the note's file: the note's own is `null` when it was attached by hand |
| `kind: "trip"` (a delivery), `invoice_note.id` | the line "Entrega da nota 1234", with "nota 1234" as the link to `/fiscal/notas/{id}` |
| `kind: "trip"`, `invoice_note.id` null | "Entrega da nota 1234, que não está no sistema." (it never came in, or was removed) |
| `kind: "trip"`, `invoice_note` null | "Entrega de uma venda para entrega futura." |
| `another_input_purchase` | `Alert` `warning` (`role="status"`): "A nota 1234, desta mesma venda, está em outra compra de insumos. Confira se a compra não foi registrada duas vezes." |
| `link_suggestion`, on a note without a link | the `Alert` "Sugestão de vínculo" with "A nota 1234, desta mesma venda, já está em uma compra. Vincule esta nota à mesma compra.", in place of the one by value, with the same buttons, request and errors. The page reads that purchase first (`GET /purchases/{id}` or `GET /input-purchases/{id}`): one canceled or undone, or that can't be read, isn't offered, and the one by value shows, if there is one. The line of the sale doesn't wait for this second reading |
| All empty, still loading, or any error | nothing, and no message: the page is the one of any other note |

## Content below the block

### A nota

| Label | Content | API field |
|---|---|---|
| Chave de acesso | `AccessKey` (7.11): 44 characters, which may include letters (AC-39), in groups of four, `font-mono`, selectable, with the button "Copiar" (`outline`, `sm`; "Copiado" for 3 seconds; polite status "Chave de acesso copiada."); "—" for a note without one | `access_key` |
| Espécie | "NF-e (modelo 55)", "CT-e", or "Outra" | `kind` |
| Número e série | "{número} · série {s}" | `number`, `series` |
| Data | `issued_on` | `issued_on` |
| Emitente | the name and the masked document | `issuer_name`, `issuer_document` |
| Destinatário | for an issued note, the buyer's name and masked document; for a received one, the document when there is one | `recipient_name`, `recipient_document` |
| Total | `Money` | `total` |
| Ambiente | "Homologação" or "Produção" (issued only) | `issue.environment` |
| Regra fiscal | the rule's name as a link to `/fiscal/regras/{tax_rule_id}` (with `tax_rule:read`); issued only; a rule removed since (`tax_rule_name` is `null`) reads "Regra removida" | `issue.tax_rule_id`, `issue.tax_rule_name` |
| Vínculo | the operation as a link to its page (with the permission to read it; plain text without): "Venda", "Compra de grão", "Compra de insumos", "Frete", "Conta"; the `outline` badge "Sem operação" when none (the API gives the kind and the id, no label). The label is always "Vínculo", the same word as the column of `invoices.md`. On an own note issued elsewhere with no operation, the row has the button "Ligar a um ticket" (its section below). A note with a grain purchase shows it as "O que fazer com esta nota" says | `operation`, `operation_id`, `purchase` |
| Ticket | the entry ticket this received note is tied to: "Ticket {código} · {dia} · {peso final}", a link to its page, as the scale has it now; "sem peso final" while it has none. One corrected to an exit after it was tied (`ticket.inbound` is `false`) keeps all that, with the badge "Agora é de saída" (`warning`); `true` and `null` say nothing. A removed ticket keeps its code, with the badge "Removido" (`warning`) and no day, weight, or link. With no ticket, "—" and the button "Ligar a um ticket" for who may tie it (its section below), and no row for anybody else. Never on a farm, nor without `ticket:read` | `ticket` |
| Origem dos dados · Assinatura digital · Protocolo no arquivo · Quem é a empresa | received notes only, texts in `import.md` 11.1 | `source`, `signature`, `signature_problem`, `signature_kept_by_name`, `signature_kept_at`, `protocol`, `company_role` (ADR 0018 Amendment 3, A7) |

### O que fazer com esta nota (received notes)

Spec: `docs/product/features/note-to-purchase.md` (#154), AC-6, AC-7, AC-42, AC-43 and AC-46. Between "A nota" and "Duplicatas". All of it waits for the field `purchase` of `GET /invoices/{id}` (`null` when the note has none): while the server doesn't send the field, the page has none of this.

**A free note** made no bill and has no link, or only the one to its canceled purchase (`purchase` is `null` then for who has no `purchase:read`); it isn't a CT-e, nor issued by the company. Grain merchant only. Each button only with its permission, and no section without any; on a phone they stack, full width:

| Button | Permission | What it does |
|---|---|---|
| "Registrar compra de grão a partir da nota" (`default`; also the first item of "Mais ações") | `purchase:create` | goes to `/comercial/compras/nova?nota={id}`, where the form reads the note itself |
| "Criar conta a pagar a partir das duplicatas" (`outline`) | as in `import.md` 11.3 | its window; "Duplicatas" keeps the count and has no button |
| "Ligar a uma compra já registrada" (`outline`) | `invoice:update` and `purchase:read` | goes to `/fiscal/notas/{id}/editar?operacao=purchase` |

**A note with a purchase**, opened from it or linked by hand, has neither the section nor an action for the bill, until that purchase is canceled. The row "Vínculo" says:

| The purchase | The row |
|---|---|
| linked | "Compra de 28/10/2026" and "Ver a compra", which is also in "Mais ações"; "· Desfeita" after the day when it was undone with a payment still on its bill |
| seen without `purchase:read` | "Esta nota já tem uma compra." |
| registered from the note, with the link on its way | the same as above and "Ligando a nota…" (`role="status"`), while the page asks for the note again every 3 seconds, up to 40 times. Then "A nota ainda não está ligada à compra. Para ligar agora, use Editar." (the second sentence with `invoice:update` and `purchase:read`: without the second, "Editar" has no purchase to choose) and "Atualizar". When the link arrives, "Nota ligada à compra." is announced politely |
| canceled | "Compra de 28/10/2026 · Cancelada" and "Ver a compra"; the note is free again |
| canceled, without `purchase:read` | the badge "Sem operação" ("—" in the read-only "Editar"), never "Compra de grão": the note is free, and the page doesn't say that there was a purchase |

Texts that the drawing doesn't have, **proposed**: "Esta nota já tem uma compra.", "· Desfeita" and "· Cancelada" (as in the picker of "Editar"), and the ones of the link on its way.

### The contract and the supplies, from the note (#184)

Spec: `docs/product/features/note-to-stock-and-contracts.md`, AC-1, AC-12, AC-14, AC-16, AC-17, AC-19, AC-21 and AC-24. It adds to "O que fazer com esta nota", with the same meaning of a free note and the same place.

**Slice 1: the contract.** On a free note for future delivery (`kind: "invoice"` of `GET /invoices/{id}/future-delivery`) that the company didn't issue, in a grain merchant, for who has `contract:create`, `purchase:create` and `invoice:read`:

| Button | What it does |
|---|---|
| "Abrir contrato com os dados da nota" (`outline`, the last of the section; also in "Mais ações", after the purchase) | goes to `/comercial/contratos/novo?nota={id}` (`finance/contract-form.md`) |

Above the buttons, only while this one shows: "Se for grão, confira se esta venda ainda não tem contrato e crie um novo agora. Registre a compra de cada carga quando ela chegar." The button and the sentence wait for that answer and, being the last, move no other button when they come; while it is read, or when it fails, neither shows and nothing is said. They don't show on a farm, an ordinary note, the note of a trip, or a used note. The page can't tell grain from supplies here, so a supplier's note for future delivery has the button too.

**Slice 6: the supplies.** "Registrar compra de insumos a partir da nota" (also in "Mais ações", after the grain's) goes to `/financeiro/compras-de-insumos/nova?nota={id}` (`finance/input-purchase-form.md`), for who has `input_purchase:create` and `invoice:read`, on a free note that isn't a CT-e or issued by the company. It isn't shown while the note is tied to a ticket, nor on an entry its issuer issued (`is_entry: true`), which also hides the grain's button, "Abrir contrato com os dados da nota" and "Criar conta a pagar a partir das duplicatas": the server refuses all of them (`fiscal_note_is_entry`). "Ligar a uma compra já registrada" stays, and "Duplicatas" keeps the count. With a ticket, the other buttons stay. When the page doesn't know (`is_entry` `null`, or a ticket that who has no `ticket:read` isn't told about), the button shows, and the form says why it doesn't open, as to who arrives by the address.

| Company | The section |
|---|---|
| Grain merchant | the button (`outline`) right after the grain's. So that the two aren't taken for each other, the grain's reads "Registrar compra de grão a partir da nota" from this slice on, also in "Mais ações" |
| Farm | the section starts to exist, with this button (`default`) and, after it, "Criar conta a pagar a partir das duplicatas", which leaves "Duplicatas" as in a grain merchant. No grain purchase, no "Ligar a uma compra já registrada" ("Editar" links it), no contract |

On a phone the buttons stack, full width, in the same order, which is also the order of Tab. With the supplies' button, the sentence of slice 1 goes on: "Se for insumo, registre a compra de insumos."

**A note with a purchase of supplies** has neither the section nor the action for the bill, until that purchase is canceled. The row "Vínculo" is the grain's, with these words:

| The purchase | The row |
|---|---|
| linked | "Compra de insumos de 12/11/2026" and "Ver a compra" (`input_purchase:read`), also in "Mais ações"; "· Desfeita" when undone with a payment on its bill |
| without `input_purchase:read` | "Esta nota já tem uma compra." |
| the link on its way | the same and "Ligando a nota…", with the wait, the end of the wait and "Atualizar" of the grain's |
| canceled | "Compra de insumos de 12/11/2026 · Cancelada" and "Ver a compra"; the note is free again. Without the permission, "Sem operação" |

- **"Editar"** (AC-16): while the purchase opened from the note is in force, its link is text, as in `invoice-attach-form.md`, "A note with a purchase opened from it", with "Compra de insumos de 12/11/2026". Who can't undo it (`input_purchase:read`, `movement:read` and `movement:create`) reads "Para usar a nota de novo, peça a quem pode estornar a compra." One linked by hand stays editable.
- **The ticket** (AC-12): with a purchase of supplies in force the row "Ticket" has no "Ligar a um ticket", and "Mais ações" no "Trocar ticket"; "Desligar do ticket" stays. The same when the purchase comes as `hidden`, whose state the page can't know. One left `reverted` puts nothing in the stock, so both are back. From the ticket's page, or when the purchase was registered meanwhile, the window's `Alert` shows the API's "Esta nota já tem uma compra de insumos, que dá entrada no estoque.", with "Ver a compra" for who may read it, and nothing is tied. When "Vincular" is refused because the note is tied to a ticket, the API's text stays on the page.
- **"Remover nota"** (AC-17): the question adds "A compra desta nota continua valendo: o estoque e a conta não mudam. Se ela não vale mais, estorne a compra." and "Ver a compra" (`input_purchase:read`). Who can't undo it reads "peça a quem pode estornar a compra" in the place of "estorne a compra". With a purchase left `reverted`, of supplies or of grain, the question says instead "A compra desta nota já foi desfeita, mas a conta dela ainda tem baixa. Remover a nota não muda o estoque nem a conta.", with the same link (*proposed*). The focus starts on "Cancelar".
- **API field:** `input_purchase` of `GET /invoices/{id}`, the twin of `purchase`. While it isn't sent, nothing of slice 6 shows.

**Proposed texts:** the two sentences above the buttons, "Registrar compra de grão a partir da nota", and "Compra de insumos de {dia}".

### Duplicatas (received notes)

After "A nota", when the XML has duplicatas: `import.md` 11.3 and 11.4 (the section, "Criar conta a pagar a partir das duplicatas" or, on an own note, "Criar conta a receber a partir das duplicatas", and its preview). When the preview says that the partner is missing, its "Cadastrar parceiro" opens the partner form filled from this note and comes back here (11.4; `party/partner-form.md`, "What the link can preset").

### Respostas da SEFAZ (issued notes)

A table in the order SEFAZ answered, with a hidden `caption` "Respostas da SEFAZ".

| Column | Content | Alignment | API field |
|---|---|---|---|
| Quando | `answered_at` with seconds, `dd/MM/yyyy HH:mm:ss` | left, `tabular-nums` | `issue.answers[].answered_at` |
| Etapa | "Envio" (`transmission`), "Consulta" (`query`), "Cancelamento" (`cancellation`) | left | `step` |
| Resultado | the situation badge: Processando, Autorizada, Rejeitada, Denegada, Cancelada | left | `result` |
| Código | the cStat | right, `tabular-nums` | `code` |
| Mensagem | the xMotivo, as SEFAZ wrote it | left | `message` |
| Protocolo ou recibo | `reference`; "—" when none | left, `tabular-nums` | `reference` |

### Arquivos

| Row | Shown when | Button |
|---|---|---|
| "XML da nota autorizada" | an issued note that is Autorizada or Cancelada | "Baixar XML" |
| "DANFE" | the same | "Baixar DANFE (PDF)" |
| "XML recebido" with its size | a received note with an XML | "Baixar XML" |
| "PDF recebido" with its size | a received note with a PDF | "Baixar PDF" |

Before authorization, an issued note has no files to download: the section says "Os arquivos ficam disponíveis quando a SEFAZ autorizar a nota." (the response's `files` has only `signed_xml`, which has no download). The XML of a cancellation (`cancellation_xml` in `files`) is kept by the module and goes in the company's data export, but the API's `GET /invoices/{id}/xml` returns the authorized one and there is no route for the cancellation's: this page has no button for it (Q50 stays open). A 404 on a download means the note has no such file yet; a 502 on the DANFE means it could not be rendered (toast with the API's message). A line under "Arquivos" says: "A lei pede que a empresa guarde o XML de cada nota por 5 anos. Baixe e guarde os arquivos."

### Como corrigir

| The note | Text | Action |
|---|---|---|
| Processando | "Aguarde a resposta da SEFAZ. Se demorar, use Atualizar." | "Atualizar" |
| Autorizada, issued | "Uma nota autorizada não muda. Se os dados estão errados, cancele a nota e emita outra pela venda. A SEFAZ só aceita o cancelamento dentro do prazo dela." | "Cancelar nota" |
| Rejeitada | "Corrija o que a SEFAZ apontou, onde estiver o erro, e reenvie. A nota sai com o mesmo número, e a regra fiscal é escolhida de novo." | "Reenviar nota"; and, owner or `invoice:update`, "Se esta nota não vai mais ser enviada, inutilize o número dela na SEFAZ." with "Inutilizar este número" (`voidings.md`); in a company with a CPF, "A SEFAZ só aceita inutilizar números de companhia com CNPJ, e esta companhia tem CPF." in place of both |
| Denegada | "Uma nota denegada não pode ser corrigida nem reenviada. Fale com o seu contador antes de emitir outra." | none |
| Cancelada | "Nada a corrigir. A venda pode receber uma nova nota." | the link "Ver a venda" |
| Inutilizada | "Nada a corrigir. O número não pode mais ser usado, e a venda pode receber uma nova nota." | the link "Ver a venda" |
| Received | "Para mudar o vínculo ou os dados digitados, use Editar. Os arquivos não mudam. Para incluir ou confirmar o XML, use Importar notas. Se é a nota errada, remova-a e anexe a certa." (AC-38; "Importar notas" is a link to `/fiscal/importar`, and its sentence shows only on an NF-e, the one kind the import takes, and to who may import: the owner, `invoice:create`, or `invoice_import:create`) | "Editar", "Remover nota" |

An issued note is never removed while the company exists: the text for it says only what the table says.

## Dialog: Cancelar a nota

```
+--------------------------------------------------------------+
| Cancelar a nota 12?                                     [x]  |
| A SEFAZ só aceita o cancelamento dentro do prazo dela. Depois|
| de cancelada, a venda pode receber uma nova nota.            |
|                                                              |
| Motivo do cancelamento                                       |
| [__________________________________________________]        |
| [__________________________________________________]        |
| 0 de 255 caracteres. Escreva pelo menos 15.                  |
|                                                              |
|                          [ Voltar ] [ Cancelar nota ]        |
+--------------------------------------------------------------+
```

`sm:max-w-lg`; a `Dialog` and not an `AlertDialog`, because it has a field (6.5, as the estorno). Because the action is named "Cancelar nota", the dismiss button is "Voltar".

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Motivo do cancelamento | `Textarea`, 3 rows, autofocus, a counter | yes | empty | "Informe o motivo do cancelamento." · "Escreva pelo menos 15 caracteres." · "O motivo pode ter no máximo 255 caracteres." | `reason` |

The confirm button is `destructive`; pending "Cancelando…" with `Spinner`, both buttons disabled. **Success:** the dialog closes, toast "Nota cancelada.", the page asks for the note again and the situation becomes Cancelada. **`cancel_rejected`** (422; its message is SEFAZ's): the dialog stays open with an `Alert` (destructive) "A SEFAZ não aceitou o cancelamento: {mensagem}. A nota continua autorizada.", and the page behind asks for the note again, so the answers table shows the refusal. **`invalid`** on `reason` (outside 15 to 255 characters) goes under the field. **`invoice_not_authorized`** ("Só uma nota autorizada pela SEFAZ pode ser cancelada.") and **`fiscal_profile_incomplete`** (no valid certificate: for an owner the link "Abrir o perfil fiscal") are `Alert`s inside the dialog; the first adds "Atualizar". **502 `gateway_error`** (SEFAZ could not be reached): `Alert` "Não conseguimos falar com a SEFAZ. Tente de novo em alguns minutos." (the screen's words; the API's message is shown under it), and the note is unchanged. Other errors follow section 9. The dialog never promises how long the deadline is; the module does not say.

## Dialog: Ligar a um ticket

Spec: `docs/product/features/note-on-ticket.md` (#176), AC-9, AC-10, AC-12. Grain merchant only. It links the note of a sale, issued in another system and imported here, to the sale of the exit ticket that a person chooses.

**Where:** the button "Ligar a um ticket" (`outline`, `sm`; full width on a phone) in the row "Vínculo", on a received note with `company_role = issuer` and no operation, for the owner or `invoice:update`, with `ticket:read` and `sale:read`. It is one more way into the link the page already has, by the same call: the "Sugestão de vínculo" (`import.md` 11.2) stays for the match the system found, and "Editar" for the other operations, such as a sale without a ticket.

```
+--------------------------------------------------------------+
| Ligar a um ticket                                       [x]  |
| Nota 1203 · 30/10/2026 · R$ 30.000,00                        |
| [ Buscar por placa ou código                             ]   |
| ( ) Ticket 48301 · 30/10/2026                                |
|     Comprador Exemplo · 30.000 kg                            |
| ( ) Ticket 48310 · 31/10/2026                                |
|     Maria Exemplo · 28.500 kg                                |
| [ Carregar mais ]                                            |
| De qual safra?                                               |
| ( ) Milho 2025, 300,00 sc                                    |
| ( ) Milho 2026, 200,00 sc                                    |
|                              [ Cancelar ] [ Ligar a nota ]   |
+--------------------------------------------------------------+
```

| Part | Rule |
|---|---|
| List | a `RadioGroup` with the exit tickets (`GET /tickets?direction=outbound`), none chosen. First the ones of the note's buyer (`partner_id` and `partner_type=customer`), then the rest without repeating them, newest first in each part. 20 at a time, then "Carregar mais" ("Carregando…"), which moves the focus to the first new ticket, unless the person already went to the search |
| The buyer | the partner with the note's recipient document (`GET /partners?search=`). Without `partner:read`, without a document, or when nobody has it: only the list by date |
| A ticket | "Ticket {código} · {dia}" and "{comprador} · {peso final}"; "Sem comprador" when the exit has none |
| Search | "Buscar por placa ou código" (`search`), on the server. `Enter` only searches. Another search drops the choice, so nothing out of sight is linked |
| The sale | read when a ticket is chosen (`GET /sales?ticket_id=`), without the canceled and undone ones. One: used as it is. Two or more: "De qual safra?" with "{safra}, {sacas}" ("Sem safra" when it has none) |
| No sale | "Ligar a nota" is disabled and the window says why: "Este ticket não tem venda: a carga é de {produtor}."; "Este ticket ainda não tem venda: falta lançar o ticket no estoque." (waiting for links, being posted, or refused by the stock); "Este ticket ainda não tem venda: falta aprovar o ticket manual." (typed by hand, waiting for the approval or refused in it); "Este ticket não tem venda." |
| Nothing chosen | "Escolha um ticket." or "Escolha a safra.", when "Ligar a nota" is pressed |
| Save | "Ligando…", `PATCH /invoices/{id}` `{ operation: "sale", operation_id, expected_operation_id: null }`: when somebody else already linked it, the server keeps that link and the window says "Esta nota já foi ligada. Atualize para ver.", with "Atualizar". Success: the window closes, toast "Nota {número} ligada à venda do ticket {código}.", and the row shows "Venda" |
| Empty | "Nenhum ticket de saída encontrado." |
| Read failure | the API's message with "Tentar de novo", in the place of what couldn't be read |
| Refusals (403, 404, 409, 422: the note's month closed, a note that already made a bill, a note issued here) | the API's message in an `Alert` inside the window; "Ligar a nota" waits for another choice. On a 404 the note is read again first: when it is the note that is gone, "Esta nota não existe mais.", and the page behind shows its `Not found` state once the window closes. A 409 adds "Atualizar", which closes the window and reads the note again. A network failure keeps the button, to try again |

Texts that the drawing doesn't have, **proposed**: the line under the title, "Sem comprador", "Sem safra", "Escolha a safra.", and the two sentences for a ticket with no sale that isn't a producer's.

**Phone, keyboard, screen reader:** the window comes from the bottom; the list scrolls and the search, the second question and the stacked footer stay in sight; rows of 44 px. It opens on the search, and on a touch screen on the window itself, so the keyboard doesn't cover the list. The arrows move through the tickets. The number of tickets, the reason of a ticket with no sale and the second question are announced politely. Closing gives the focus back to the button, or to the row "Vínculo" when the button is gone.

### The entry ticket of a received note

Spec: `docs/product/features/note-to-purchase.md` (#154), AC-21 to AC-24 and AC-27; `note-on-ticket.md` (#176), AC-6. Grain merchant only, on a received note that is neither a CT-e nor issued by the company, for the owner or `invoice:update`, with `ticket:read`. The note doesn't say whether its issuer is a producer, so a supplier's note has the row too. No stock, purchase, or account changes.

It is the window above, without the sale and its harvest:

| Part | Rule |
|---|---|
| Where | the button in the row "Ticket"; once tied, "Trocar ticket" and "Desligar do ticket" in "Mais ações", after "Editar" |
| Under the title | the note, its day and total and, when it has a ticket, "ligada ao ticket {código}" |
| List | the entry tickets (`GET /tickets?direction=inbound`), first the ones of the note's issuer (`partner_type=producer`, found by `issuer_document`); "{produtor} · {peso final}", "Estoque da companhia" for a load of the company's own, "Sem produtor" for none |
| The note already has a purchase | `Alert info` (`role="status"`), above the buttons: "Esta nota já está ligada a uma compra: Compra de {produto} · {produtor} · {dia}. Confira se o ticket é da mesma carga.", the purchase a link; without `purchase:read`, the sentence alone. It never blocks. A purchase keeps no ticket, so the window can't say which one it is of |
| Save | `PUT /invoices/{id}/ticket` `{ ticket_id }`. Success: toast "Nota ligada ao ticket {código}.", the row shows it and has the focus |
| `ticket_has_invoice` | the API's message and the link "Ver a nota {número}" (`GET /invoices?ticket_id=`) |
| 404 | the note is read again first. Gone: "Esta nota não existe mais.", and the page's `Not found` state once the window closes. Still there: "Escolha um ticket de entrada.", and the list is read again |
| 409 | the API's message and "Atualizar", which closes the window, reads the note again, and leaves the focus on the row |
| Other refusals | as above: the month of the note closed, a ticket corrected to an exit |
| Desligar do ticket | `ConfirmDialog` "Desligar a nota do ticket {código}?" · "Nenhuma compra, estoque ou conta muda." · "Desligar do ticket" ("Desligando…"), `DELETE /invoices/{id}/ticket`. Success: toast "Nota desligada do ticket.". A closed month shows the API's message and only "Fechar"; a 409 adds "Atualizar" |

Texts that the drawing doesn't have, **proposed**: "ligada ao ticket {código}", "sem peso final", "Sem produtor", "Ver a nota {número}", "Desligando…", and the sentence about the purchase.

**From the ticket's page** (`TieNoteDialog`): on an entry ticket without a note, for who sees the row above and has `invoice:read`, the same window chooses the note. Title "Ligar a uma nota", under it "Ticket {código}". What differs:

| Part | Rule |
|---|---|
| List | the received notes (`GET /invoices?direction=received`), first the ones of the ticket's producer (`document`; without `partner:read` or a registered producer, all in the server's order), without CT-es and the company's own notes: "Nota {número} · {dia}", "{emitente} · {total}". No search: `GET /invoices` has none by number or name |
| The chosen note | is read before "Ligar a nota" can be pressed. Tied to another ticket: `Alert warning` (`role="status"`) "Esta nota já está ligada ao ticket {código}. Se ligar aqui, ela passa para o ticket {código deste}.", with the link to that ticket unless it was removed. Not read: the API's message and "Tentar de novo" |
| Save | success: toast "Nota {número} ligada ao ticket {código}.", the page's line shows the note and has the focus |
| 404 | the note is gone: "Esta nota não existe mais. Escolha outra.", and it leaves the list. The ticket was removed or is now an exit: "Este ticket não é mais um ticket de entrada. Feche esta janela e atualize a página." |
| 409 | the API's message and "Atualizar", which reads the note again and keeps the window open |

All its texts are **proposed**.

## The correction letter

Rules: `backend/crates/fiscal/docs/issuing.md` (The correction letter), spec `docs/product/features/nfe-correction-letter.md`. Offered on an issued Autorizada note, owner or `invoice:update`: "Enviar carta de correção" in "Mais ações" (before "Cancelar nota") and in "Como corrigir", which adds "Para um erro que não muda valores nem quem é o emitente ou o destinatário, envie uma carta de correção."

**The dialog** (`sm:max-w-lg`, title "Carta de correção da nota {número}") shows, before sending, what a letter can't correct (AC-6) and the environment line. With a letter in force the field starts with its text and the dialog says "Esta carta substitui as anteriores. Mantenha no texto todas as correções que ainda valem." The field "Texto da correção" is a `Textarea` of 5 rows with a counter; its messages are "A correção precisa ter de 15 a 1.000 caracteres, em uma só linha." and "A correção tem um caractere que a SEFAZ não aceita: {caractere}. Troque ou apague." Curly quotes, long dashes, and the ellipsis become `"`, `'`, `-`, and `...` in the field as they are typed or pasted, so the user reads what goes to SEFAZ. On a note of more than 30 days it adds "Esta nota tem mais de 30 dias. A SEFAZ pode recusar a carta; se recusar, o motivo aparece aqui." (**proposed**) and still lets the user send. Buttons: "Voltar" and "Enviar carta de correção" (`default`; pending "Enviando à SEFAZ…").

- **Success:** the dialog closes, toast "Carta de correção registrada.", and the page asks for the note again.
- **Refusals** are an `Alert` inside the dialog, the typed text stays, and the page asks for the note again: `correction_rejected` ("A SEFAZ recusou a carta de correção: {mensagem}"), `correction_pending`, `correction_limit_reached`, `invoice_not_correctable`, and `fiscal_profile_incomplete` (the API's message; an owner gets "Abrir o perfil fiscal").
- **`correction_preview_changed`:** "As cartas desta nota mudaram enquanto você escrevia. Confira o texto e envie de novo.", with "Carta em vigor agora: {texto}" when it is another one.
- **502 `gateway_error`:** "A SEFAZ ainda não respondeu. O sistema continua consultando sozinho. Não é preciso enviar de novo."

**On the page:** the `outline` badge "Com carta de correção" in the header while a letter is in force, and the section "Cartas de correção" after "Respostas da SEFAZ" (hidden without letters), newest first: "Carta {n}", the state ("Enviando à SEFAZ", "Registrada", "Recusada pela SEFAZ"), "em vigor" or "substituída" on a registered one, the text, who sent it and when, the protocol, on a sending one the sentence of the 502 above (after an hour, `late`: "A SEFAZ ainda não confirmou esta carta. O sistema continua consultando. Confira a nota no portal da SEFAZ."), SEFAZ's code and message on a refused one, and "Baixar XML da carta {n}" on a registered one.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the note with its answers and cancellation | `GET /invoices/{id}` (`fiscal_invoice_get`; a 502 `gateway_error` means `finance` or `party` could not be read: the page's error state) |
| Reenviar nota | sends the note again with the same number and chooses its rule again. While it runs the button shows "Reenviando…". The answer is 200 with the note: on `authorized`: toast "Nota autorizada."; on `processing`: toast "Nota reenviada. Aguardando a SEFAZ."; on `rejected` or `denied`: no toast, the status block changes and a polite status says "A SEFAZ recusou a nota de novo." with focus on the block's heading. The request has no body (only `{ confirm_second_note: true }` after "Emitir outra nota", below): the text of "Informações adicionais" kept with the note is used again (the API accepts a new text but does not return the current one, so the page does not offer to change it) | `POST /invoices/{id}/retry` (`fiscal_invoice_retry`) |
| Enviar carta de correção | the dialog of The correction letter | `POST /invoices/{id}/corrections` `{ text, expected_sequence }` (`fiscal_invoice_correct`) |
| Cancelar nota | the dialog above | `POST /invoices/{id}/cancel` `{ reason }` (`fiscal_invoice_cancel`) |
| Atualizar | asks for the note again | `GET /invoices/{id}` |
| Baixar … | downloads the file (6.18), named after the access key | `GET /invoices/{id}/xml`, `GET /invoices/{id}/pdf` |
| Editar (received) | goes to `/fiscal/notas/{id}/editar` | none |
| Ligar a um ticket (own note issued elsewhere) | the dialog above | `PATCH /invoices/{id}` (`fiscal_invoice_update`) |
| Ligar a um ticket, Trocar ticket (note received from somebody else) | the dialog above, with the entry tickets | `PUT /invoices/{id}/ticket` (`fiscal_invoice_ticket_set`) |
| Desligar do ticket | asks first, then unties | `DELETE /invoices/{id}/ticket` (`fiscal_invoice_ticket_remove`) |
| Remover nota (received) | the `simple` `ConfirmDialog` of `invoices.md`, with the title "Remover a nota {número}?" and its text about the files (AC-36, the table of `import.md` 11.5). A CT-e comes back only by attaching it. A note without an access key doesn't come back, and the text says so: "Esta nota não tem chave de acesso: se for anexada de novo, entra como outra nota, sem os arquivos de hoje. Se ainda precisa deles, baixe-os antes." While the note has a purchase that isn't canceled, the question adds "A compra desta nota continua valendo: o grão e a conta não mudam. Se ela não vale mais, estorne a compra." and "Ver a compra" (with `purchase:read`). Success: toast "Nota removida." and back to `/fiscal/notas` | `DELETE /invoices/{id}` (`fiscal_invoice_remove`) |

**Where the resend goes (#139, slice 4; AC-9).** On a Rejeitada note that went to a named branch of the customer (`recipient_unit_name`), for who may resend, the status block says "Para: Filial Sul · 11.222.333/0003-43" above "Reenviar nota", and asks nothing. The CNPJ is the one the API would send to now, read with `POST /invoices/{id}/retry/preview`: the corrected one, when the branch's CNPJ was corrected after the rejection. When it goes to another branch (the note's was removed, and only one CNPJ is left), a sentence above it says so: "A nota rejeitada era para Filial Sul. O reenvio vai para outro CNPJ do cliente." No line when the customer's only CNPJ is the note's, even with a unit name (`GET /invoices/issue/recipients` tells). No line, and no request, for a customer without branches or a member without `partner:read` (the API doesn't give them the branch); no line either after the refusal `recipient_document_removed` of "Reenviar nota" ("O CNPJ desta nota mudou no cadastro do cliente. Emita uma nota nova e escolha o CNPJ."); the other refusals keep it.

**Refusals of "Reenviar nota"** (all 422, no number is lost: the note keeps its own). They are shown as an `Alert` (destructive, `role="alert"`) inside the status block, under the sentence, with the API's message and the same fix links as the issue (`issue-invoice-dialog.md`, "Refusals before a number is taken"): `fiscal_profile_incomplete`, `sale_not_priced`, `sale_already_invoiced`, `recipient_incomplete`, `product_without_ncm`, `tax_rule_missing`, `nfe_data_pending` (one sentence per missing item, with the approved wording of `issue-invoice-dialog.md`; none of them says "definir com o contador" any more), `nfe_not_buildable`. Plus `invoice_not_rejected` ("Só uma nota rejeitada pela SEFAZ pode ser enviada de novo. Uma nota denegada mantém o número e não é reenviada."), which means the note changed since the page loaded: the `Alert` has "Atualizar". `sale_has_outside_note` (a note issued outside the system is linked to the sale) shows the API's message with "Emitir outra nota", which sends the note again with the yes: the alert leaves and the focus goes to the block's heading. The page asks each time, because the yes isn't kept with the note. A 404 (the sale, the product, or the profile no longer exists) is the same `Alert` with the API's message; a 502 `gateway_error` is the network-failure case of the states table.
| Copiar | copies the access key | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title area at once; then the skeleton of the status block, of a `dl`, and of the table |
| Loaded | as in the layout |
| Waiting for SEFAZ | the block with the live refetch; after 2 minutes the line and "Atualizar" |
| Not found | `Not found` state (6.7): "Registro não encontrado", button "Voltar para notas" |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A name the member may not open | plain text instead of the link |
| Sending again, canceling | the pending labels above; the page does not move |
| 409 `conflict` | `Alert` destructive with the API's message and "Atualizar" |
| Network failure on "Reenviar nota" | `Alert` (destructive) on the page: "Não sabemos se a nota foi enviada. Atualize a página antes de tentar de novo." with "Atualizar" |
| Success | the toasts above |

## Responsive

360 px as above. Dialogs are full width at the bottom, with rounded top corners and a stacked footer (6.4). The menu opens as a normal dropdown with items at least 44 px high. The primary button of the situation is full width under the title.

## Accessibility

- `h1` "Nota 12" (`<title>` "Nota 12 · {APP_NAME}"); the status block title and the sections are `h2`; the pairs are `dl`; the answers table has a hidden `caption` "Respostas da SEFAZ".
- The situation is a word with an icon in the header and in the block; the variant is a second signal. When the situation changes after a wait or an action, a polite status says it.
- The access key is real selectable text (not an image) labelled "Chave de acesso"; "Copiar" is named "Copiar chave de acesso" (and "Copiado chave de acesso" for the 3 seconds it reads "Copiado"; both contain the visible word, 2.5.3). The icon changes from `Copy` to `Check`, so the state is not only a word change. The polite status "Chave de acesso copiada." is part of the component (7.11); `AccessKey` as built does not announce it yet (a code gap listed in the report).
- Dialogs return focus to the button that opened them, or to the status block's heading when that button is gone.

## Acceptance criteria covered

#109 AC-9, AC-11 and AC-12 (`docs/product/features/future-delivery-note.md`); #176 AC-6 (the note's half), AC-9, AC-10 and AC-12 (`docs/product/features/note-on-ticket.md`); #154 AC-6, AC-7, AC-21 to AC-24, AC-27, AC-42, AC-43 and AC-46 (`docs/product/features/note-to-purchase.md`). The rest has no feature spec and derives from the module: an issued note keeps every answer of SEFAZ in order; a Rejeitada note is sent again with the same number and chooses its rule again; a Denegada note keeps its number and is not sent again; a Processando note is resolved by the 5-minute check; cancel needs a reason of 15 to 255 characters, and a refusal leaves the note Autorizada with `cancel_rejected` and SEFAZ's message; a received note is edited only in its link and typed fields, and removed softly.

## Open points

- The XML of a cancellation cannot be downloaded here: the module's download routes name only `/xml` and `/pdf` (Q50).
- Names and links (Q49) and the routes and bodies of retry and cancel are the API's as built. The list of "Onde corrigir" links depends on what SEFAZ's code means: the page offers every place where the data lives and lets the person choose.
- A note that stays Processando for hours is only resolved by the module's check; the page has no manual "consultar agora" action, because the module does not offer one.

## Warnings before saving (AV-11)

Inline, warning color with the `TriangleAlert` icon and text (`components/shared/warning-note.tsx`); never blocks saving and takes no focus.

- "Cancelar a nota", only for a note of a sale: "Cancelar a nota não desfaz a venda, o estoque nem a conta a receber." and the link "Ver venda" (without `sale:read` the text stays and there is no link), part of the dialog's description.
