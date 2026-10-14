# Uma nota

**Route:** `/fiscal/notas/{id}` · **Layout:** App · **Users:** the office clerk (checks what SEFAZ answered, sends a rejected note again, downloads the XML and the DANFE), the owner or manager (cancels a note) · **Permission to open:** owner or `invoice:read`; the actions need `invoice:create` (send again), `invoice:update` (cancel; edit a received note), and `invoice:delete` (remove a received note) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/fiscal/CLAUDE.md` (Invoice, IssueData, Keeping a note issued elsewhere, Issuing a note for a sale including retry, the 5-minute check, and cancel; Usecases: invoice get / retry / cancel / download / update / remove). Patterns: `design-system.md` 3.5 (Detail), 6.5, 6.7, 6.9 (fiscal), 6.13, 6.15 (the status block), 6.18, 7.1, 7.4, 7.11, 8, 9.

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
| Badges | the direction (Emitida, Recebida), the situation (an issued note), and "Homologação" when it applies |
| Description | "{cliente ou fornecedor} · {data}", and "Série {s}" first when there is one |
| Primary button | by situation: **Reenviar nota** (`default`) on a Rejeitada note, owner or `invoice:create`; **Baixar DANFE (PDF)** (`default`) on an Autorizada one; **Atualizar** (`outline`) while Processando; nothing on a Denegada or Cancelada note. On a received note: **Baixar XML** or **Baixar PDF** (`outline`). "Reenviar nota" and "Atualizar" are also in the status block, next to the words that explain them, and the header shows them only on phones (as in `screens/finance/sale.md`) |
| Menu "Mais ações" | "Baixar XML" and "Baixar DANFE (PDF)" (when the primary is something else); "Ver a venda" (or "a compra…", when the member may read it); "Ver histórico" (owner or `change_record:read`); a `Separator`; for an issued Autorizada note, "Cancelar nota" (owner or `invoice:update`, `text-destructive`); for a received note, "Editar" (owner or `invoice:update`) and "Remover nota" (owner or `invoice:delete`, `text-destructive`) |

## The status block (issued notes)

One block, always first. Its title is the situation's word with the hidden prefix "Situação: ". The variant follows 6.15.

| Situation | Variant | Sentence | Buttons and links |
|---|---|---|---|
| Processando | `info` | "A nota foi enviada e a SEFAZ ainda não respondeu. O sistema consulta a SEFAZ sozinho a cada 5 minutos." | "Atualizar" (`outline`) |
| Autorizada | `success` | "A SEFAZ autorizou a nota em {dd/mm/aaaa HH:mm}. Protocolo {protocolo}." | "Baixar DANFE (PDF)", "Baixar XML" |
| Autorizada, with a refused cancellation (the latest answer is a cancellation that was rejected) | `success`, plus a second `Alert` `warning` below | "A SEFAZ não aceitou o cancelamento em {dd/mm/aaaa HH:mm}: {mensagem}. A nota continua autorizada." | none |
| Rejeitada | `destructive` | "A SEFAZ recusou a nota: {código} · {mensagem}." then "O número {n} continua reservado para esta nota. Corrija o que a SEFAZ apontou e reenvie." and the list "Onde corrigir:" with the links the member may open: "Cadastro do cliente" (`/parceiros/{id}`, `partner:read`), "Regras fiscais" (`/fiscal/regras`, `tax_rule:read`), "Dados fiscais dos produtos" (`/fiscal/produtos`, `product_tax:read`), "Perfil fiscal" (`/fiscal/perfil`, owner) | "Reenviar nota" (`default`, `invoice:create`) |
| Denegada | `destructive` | "A SEFAZ denegou a nota: {código} · {mensagem}. Esta nota não pode ser enviada de novo, e o número {n} não volta. Fale com o seu contador." | none |
| Cancelada | neutral (`Alert` default) | "A nota foi cancelada em {dd/mm/aaaa HH:mm}. Motivo: {motivo}. Protocolo do cancelamento {protocolo}." | none |

When the note was sent to the test environment, a second `Alert` (`warning`, icon `FlaskConical`) follows the block: "Nota de teste: foi emitida em homologação e não tem valor fiscal." It never replaces the situation.

**Waiting** (6.13): while the note is Processando the page asks for it every 3 seconds, up to 40 times, paused while the tab is hidden. When the situation changes a polite status says it ("Situação da nota: Autorizada."), without a second toast. After 2 minutes: "A SEFAZ ainda não respondeu. Isso pode levar alguns minutos." and the `outline` `sm` button "Atualizar". The 5-minute check keeps going in the background.

The protocol shown is the `reference` of the latest answer that authorized or canceled the note. The text of a refusal is SEFAZ's own message, shown as it came.

## The status line (received notes)

A received note has no situation at SEFAZ for the company. The block is replaced by a plain line under the header: "Nota recebida: a companhia guarda os arquivos e os dados." Nothing else.

## Content below the block

### A nota

| Label | Content | API field |
|---|---|---|
| Chave de acesso | `AccessKey` (7.11): 44 digits in groups of four, `font-mono`, selectable, with the button "Copiar" (`outline`, `sm`; "Copiado" for 3 seconds; polite status "Chave de acesso copiada."); "—" for a note without one | `access_key` |
| Espécie | "NF-e (modelo 55)", "CT-e", or "Outra" | `kind` |
| Número e série | "{número} · série {s}" | `number`, `series` |
| Data | `issued_on` | `issued_on` |
| Emitente | the name and the masked document | `issuer_name`, `issuer_document` |
| Destinatário | for an issued note, the buyer's name and masked document; for a received one, the document when there is one | `counterparty`, `recipient_document` |
| Total | `Money` | `total` |
| Ambiente | "Homologação" or "Produção" (issued only) | `issue.environment` |
| Regra fiscal | the rule's name as a link to `/fiscal/regras/{id}` (with `tax_rule:read`); issued only | `issue.tax_rule` |
| Venda, Compra, Frete… | the operation as a link to its page (with the permission to read it); "—" when none | `operation` |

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

Before authorization, an issued note has no files to download: the section says "Os arquivos ficam disponíveis quando a SEFAZ autorizar a nota." The XML of a cancellation is kept by the module and goes in the company's data export; this page has no button for it (Q50). A line under "Arquivos" says: "A lei pede que a empresa guarde o XML de cada nota por 5 anos. Baixe e guarde os arquivos."

### Como corrigir

| The note | Text | Action |
|---|---|---|
| Processando | "Aguarde a resposta da SEFAZ. Se demorar, use Atualizar." | "Atualizar" |
| Autorizada, issued | "Uma nota autorizada não muda. Se os dados estão errados, cancele a nota e emita outra pela venda. A SEFAZ só aceita o cancelamento dentro do prazo dela." | "Cancelar nota" |
| Rejeitada | "Corrija o que a SEFAZ apontou, onde estiver o erro, e reenvie. A nota sai com o mesmo número, e a regra fiscal é escolhida de novo." | "Reenviar nota" |
| Denegada | "Uma nota denegada não pode ser corrigida nem reenviada. Fale com o seu contador antes de emitir outra." | none |
| Cancelada | "Nada a corrigir. A venda pode receber uma nova nota." | the link "Ver a venda" |
| Received | "Para mudar o vínculo ou os dados digitados, use Editar. Os arquivos não mudam: para trocar um arquivo, remova a nota e anexe de novo." | "Editar", "Remover nota" |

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

The confirm button is `destructive`; pending "Cancelando…" with `Spinner`, both buttons disabled. **Success:** the dialog closes, toast "Nota cancelada.", the page asks for the note again and the situation becomes Cancelada. **`cancel_rejected`:** the dialog stays open with an `Alert` (destructive) "A SEFAZ não aceitou o cancelamento: {mensagem}. A nota continua autorizada.", and the page behind asks for the note again, so the answers table shows the refusal. Other errors follow section 9. The dialog never promises how long the deadline is; the module does not say.

## Actions

Routes follow the API's standard and are assumed until `openapi.json` has them.

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the note with its answers and cancellation | `GET /invoices/{id}` (fiscal, invoice get) |
| Reenviar nota | sends the note again with the same number and chooses its rule again. While it runs the button shows "Reenviando…". On `Authorized`: toast "Nota autorizada."; on `Processing`: toast "Nota reenviada. Aguardando a SEFAZ."; on `Rejected` or `Denied`: no toast, the status block changes and a polite status says "A SEFAZ recusou a nota de novo." with focus on the block's heading | `POST /invoices/{id}/retry` (fiscal, invoice retry) |
| Cancelar nota | the dialog above | `POST /invoices/{id}/cancel` `{ reason }` (fiscal, invoice cancel) |
| Atualizar | asks for the note again | `GET /invoices/{id}` |
| Baixar … | downloads the file (6.18) | `GET /invoices/{id}/xml`, `GET /invoices/{id}/pdf` |
| Editar (received) | goes to `/fiscal/notas/{id}/editar` | none |
| Remover nota (received) | the `simple` `ConfirmDialog` of `invoices.md`, with the title "Remover a nota {número}?"; success: toast "Nota removida." and back to `/fiscal/notas` | `DELETE /invoices/{id}` |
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

360 px as above. Dialogs are full width with 16 px margins and a stacked footer (6.4). The menu opens as a normal dropdown with items at least 44 px high. The primary button of the situation is full width under the title.

## Accessibility

- `h1` "Nota 12" (`<title>` "Nota 12 · {APP_NAME}"); the status block title and the sections are `h2`; the pairs are `dl`; the answers table has a hidden `caption` "Respostas da SEFAZ".
- The situation is a word with an icon in the header and in the block; the variant is a second signal. When the situation changes after a wait or an action, a polite status says it.
- The access key is real selectable text (not an image) labelled "Chave de acesso"; "Copiar" is named "Copiar a chave de acesso".
- Dialogs return focus to the button that opened them, or to the status block's heading when that button is gone.

## Acceptance criteria covered

None (no feature spec for the note). Derived from the module: an issued note keeps every answer of SEFAZ in order; a Rejeitada note is sent again with the same number and chooses its rule again; a Denegada note keeps its number and is not sent again; a Processando note is resolved by the 5-minute check; cancel needs a reason of 15 to 255 characters, and a refusal leaves the note Autorizada with `cancel_rejected` and SEFAZ's message; a received note is edited only in its link and typed fields, and removed softly.

## Open points

- The XML of a cancellation cannot be downloaded here: the module's download routes name only `/xml` and `/pdf` (Q50).
- Names and links (Q49), the routes and bodies of retry and cancel (assumed), and the list of "Onde corrigir" links, which depend on what SEFAZ's code means: the page offers every place where the data lives and lets the person choose.
- A note that stays Processando for hours is only resolved by the module's check; the page has no manual "consultar agora" action, because the module does not offer one.
