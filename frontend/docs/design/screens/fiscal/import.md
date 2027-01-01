# Importar notas

**Routes:** `/fiscal/importar` (start, and the open batches) and `/fiscal/importar/{id}` (one batch; also the page the assistant links to) · **Layout:** App · **Users:** the financial clerk (loads the accountant's month), the owner · **Permission to open:** owner or `invoice:create`; without it the screen is not offered and the page shows `ForbiddenState` · **Company kinds:** farm and grain merchant · Desktop first, works at 320 px, dark

Rules: `docs/product/features/invoice-import.md` (AC-1 to AC-40; `build/po-invoice-import` @ 1a887e73), `docs/adr/0018-invoice-import.md` (Decisions 2 policy, 3, 5, 6, 7, 9, 11, 12, "API sketch", Amendment 1 M1 M3 M8 L5 L6, Amendment 2 M2 M3 M9, Errata 1 and 3, **Amendment 3 and additions 1 to 4 @ `build/arch-invoice-import` b7fbff71**). Where the spec and a later ADR amendment disagree, this spec follows the amendment and says so. **The contract is Amendment 3's API sketch delta,** which wins over any name here; the frontend mocks it with MSW. See section 13. Patterns: `design-system.md` 6.4, 6.5, 6.6, 6.8, 6.9, 6.13, 6.17, 6.18, 6.20, 7.1, 7.5, 7.6, 7.11, 9; `screens/finance/document-attachments.md` (`build/design-attachments`: signature wording, upload states, retry, short windows); `screens/fiscal/invoice-attach-form.md` (typed fields); `screens/party/partner-form.md` (the partner form).

**Part B of this document (sections 10 to 12) is the note-detail delta** on `invoices.md` and `invoice.md` (slice S7).

## 1. Purpose

Send one XML, forty, or the accountant's `.zip`, see what each file is, decide only what needs a person, and then import. **The import creates only the note record** (AC-24): no stock, no contract, no conta (AC-8, AC-34). The screen says so before the member confirms.

The flow has three moments on **one page**: send, review, result. Nothing is kept until "Importar" is pressed (ADR stage, analyse, confirm).

```mermaid
flowchart TD
    A["/fiscal/importar: escolher ou soltar arquivos"] --> B["Cria o lote e vai para /fiscal/importar/{id}"]
    B --> C["Envio: uma linha por arquivo"]
    C --> D["Análise: XML na hora, .zip em segundo plano"]
    D --> E{"Precisa de alguém?"}
    E -->|"PDF, assinatura, nota removida, XML mais forte"| F["Decisão na própria linha"]
    E -->|"parceiro desconhecido, opcional"| G["Cadastrar parceiro e voltar"]
    E -->|"não"| H["Pronta para importar"]
    F --> H
    G --> H
    H --> I["Importar {n} notas"]
    I --> J["Resultado por arquivo, Baixar resumo (CSV), Vincular"]
```

## 2. Entry points

| From | What | Permission |
|---|---|---|
| `/fiscal/notas` header | **"Importar notas"** (`default`, `Upload`); "Anexar nota recebida" becomes `outline` beside it. The import is now the common path; the attach form stays for one note with a typed link (section 10) | owner or `invoice:create` |
| `/fiscal/notas` empty state | "Importar notas" added beside "Anexar nota recebida" | same |
| The assistant | the link `/fiscal/importar/{id}` (Decision 11): login first when there is no session (`/entrar?retorno=`) | the batch's creator, same company; anyone else gets the page's Not found state |

Breadcrumb: "Notas / Importar notas" (below 640 px the single link "Notas"). No new sidebar item: the group's "Notas" stays highlighted.

## 3. `/fiscal/importar`: start

```
+----------------------------------------------------------------------------+
| Notas / Importar notas                                                     |
| Importar notas                                                             |
| Envie os XML, os PDF (DANFE) ou um .zip. Você confere tudo antes de        |
| importar. A importação guarda só a nota: nada muda no estoque, nos         |
| contratos ou nas contas.                                                   |
|                                                                            |
| +- - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - -+  |
| |          (upload)  Solte os arquivos aqui                              |  |
| |                    [ Escolher arquivos ]                               |  |
| |  XML até 1 MB · PDF até 5 MB · .zip até 50 MB · até 100 arquivos       |  |
| +- - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - -+  |
|                                                                            |
| Lotes em aberto                                                            |
|  12 arquivos · hoje às 09:14 · aberto até 07/11, 09:14 [Abrir] [Descartar]|
+----------------------------------------------------------------------------+
```

`max-w-5xl` here; the batch page uses the full content width for its table. "Lotes em aberto" lists `GET /invoice-imports?status=open`, which answers only the caller's own batches, the owner's included (Amendment 3, A3). Hidden when there are none. A line of the list: count, `created_at`, `expires_at`, "Abrir", and "Descartar" (8.6).

**The batch is created on the first file**, not on opening the page: `POST /invoice-imports` `{}`, then `router.replace("/fiscal/importar/{id}")` with the queue kept in memory. An abandoned visit leaves no batch behind.

### 3.1 The drop zone

The **batch variant of 6.17**; this is its first use, because the use case is many files from a folder.

- **The button is the path.** A real `<input type="file" multiple accept=".xml,.pdf,.zip">`, visually hidden, in the tab order, with the `outline` `Button` "Escolher arquivos" as its label. The zone around it is plain `div`, with no role and no focus stop; dropping is only a shortcut.
- **Drag over:** a `border-dashed` border in `primary` and a `bg-accent` fill; the text becomes "Solte para enviar". The state uses words as well as colour. Dropping elsewhere on the page does nothing (the page calls `preventDefault` on `dragover` and `drop`, so a missed drop never navigates away from the batch).
- **Coarse pointer (phone, tablet):** no "Solte os arquivos aqui"; the zone is only the button, full width at 44 px below 640 px, and the limits line.
- **A dropped folder is not read:** "Pastas não são enviadas. Abra a pasta e escolha os arquivos, ou envie um .zip." No camera, no capture.
- **Announced:** "{n} arquivos adicionados." (polite, once per choice).

On the batch page the zone stays above the rows, compact (one line: "Solte mais arquivos aqui ou [ Escolher arquivos ]"), until the batch is confirmed or expired.

### 3.2 Checks on the device (the API stays the authority)

Each file is checked before it is queued, in this order. A refused file becomes a **local row** (status "Não enviado"), and the others go on (AC-1).

| Check | Message |
|---|---|
| Extension is `.xml`, `.pdf` or `.zip` | "Envie arquivos XML, PDF ou .zip." |
| Empty | "O arquivo está vazio." |
| Size: XML 1 MB, PDF 5 MB, zip 50 MB | "O XML passa de 1 MB." · "O PDF passa de 5 MB." · "O .zip passa de 50 MB." |
| The batch's 100 files (loose files plus what is already in it) | the first files that fit are kept and an `Alert` (`warning`) says "Só cabem 100 arquivos em um lote. {n} ficaram de fora: envie em outro lote." (for 1, "1 ficou de fora") with the names in a `Collapsible` |
| The same bytes twice | not checked here: the API answers 200 with the existing row; a polite status says "{nome} já estava no lote." and no second row is drawn (AC-4). A file taken out of the batch can be sent again |

Local rows, and a file the API refuses **before storing it** (422 `invalid` on `file`, or `invoice_import_limit`), do not exist on the server, so they are **not in the CSV**; the result says so (section 8). A file stored and then refused by the analysis is a `refused` row and is in the CSV (A6).

## 4. `/fiscal/importar/{id}`: send and review

Desktop (≥ 1024 px), review with a mix of results:

```
+----------------------------------------------------------------------------------------------+
| Notas / Importar notas                                                                       |
| Importar notas                                          Lote aberto até 07/11/2026, 09:14    |
|                                                                                              |
| Solte mais arquivos aqui ou [ Escolher arquivos ]   40 de 100 arquivos                       |
|                                                                                              |
| [====================----------] 28 de 40 arquivos analisados                                |
|                                                                                              |
| [Todos 40] [Precisam de você 3] [Novas 31] [Já cadastradas 4] [Recusados 2]                  |
| +------------------------------------------------------------------------------------------+ |
| | Arquivo            | Nota         | Parceiro             | Data       | Total   | Resultado | |
| |--------------------|--------------|----------------------|------------|---------|-----------| |
| | nf-4821.xml        | 4821 · sér.1 | Agro Insumos Ltda    | 14/10/2026 | 21.960,00 | [Nova]  | |
| | 310 KB             |              | [Assinatura verif.]  |            |         | Sugestão: Compra de insumos, 10/10 | |
| | nf-4822.xml        | 4822 · sér.1 | Comércio de Peças    | 15/10/2026 |  1.250,00 | [Nova]  | |
| |                    |              | Novo · [Cadastrar parceiro]     |         |           | |
| | nf-4830.xml        | 4830 · sér.1 | Transp. Xavier       | 16/10/2026 |  3.400,00 | [Precisa de você] | |
| |  (!) Não reconhecemos o certificado que assinou esta nota.                                | |
| |      [ ] Manter esta nota marcada como "Assinatura não verificada"     [Não importar]    | |
| | danfe-77.pdf       | —            | —                    | —          | —       | [Precisa de você] | |
| |  PDF: confira os dados.                                [Conferir os dados] [Não importar] | |
| | contas-set.zip     | Expandido: 38 arquivos                                               | |
| |   nf-5001.xml      | 5001 · sér.2 | CPFL                 | 02/10/2026 | 840,00  | [Já importada] Ver a nota | |
| | foto.xml           | —            | —                    | —          | —       | [Recusado] Este arquivo não é uma NF-e. | |
| +------------------------------------------------------------------------------------------+ |
|                                                                                              |
| Nada muda no estoque, nos contratos ou nas contas.                                           |
| [ Descartar lote ]                                             [ Sair ]  [ Importar 33 notas ]|
+----------------------------------------------------------------------------------------------+
```

Below 1024 px each row is a **card** (section 9). `FormActions` is the sticky bottom bar on phones, as in 6.3.

**Components:** `PageHeader` with `Breadcrumb`, the drop zone, `Progress`, `ToggleGroup` (the filter), `Table` / a card list, `Badge` (6.9), `Checkbox`, `Button`, `Dialog` (PDF, confirm), `ConfirmDialog` (discard), `Alert`, `Skeleton`, `Spinner`, `Tooltip` (never the only place for a fact), and from section 5.3 the fields `Input`, `AccessKeyInput`, `DocumentInput`, `DateInput`, `MoneyInput`. Feature-local in `features/fiscal/import/`: `ImportDropZone`, `ImportQueue`, `ImportRow`, `PdfFieldsDialog`, `ImportConfirmDialog`, `ImportSummary`.

### 4.1 Columns

| Column | Content | API field |
|---|---|---|
| Arquivo | the original name (truncated, one line, full name in `title` **and** in the row's accessible name) and the size. An entry of a zip is indented with "de {zip}" as hidden text | `original_name`, `size_bytes`, `parent_file_id` |
| Nota | "{número} · série {s}"; "—" until read | `note.number`, `note.series` |
| Parceiro | the partner's name (a link with `partner:read`); "Parceiro removido" (`removed`); or the draft's name with the badge "Novo" and "Cadastrar parceiro" (5.6); a draft from a PDF's key alone has no name, so the cell shows the masked document in its place. Below, the mark "Emitida por esta empresa" when `company_role = issuer` (AC-23), and the signature and protocol lines (5.5) | `partner`, `partner_draft`, `note.company_role`, `signature`, `protocol` |
| Data | `dd/MM/yyyy` | `note.issued_on` |
| Total | `Money`, right aligned, `tabular-nums` | `note.total` |
| Resultado | the badge of 4.2, a line of explanation, and the link suggestion (5.7) | `status`, `result_code`, `message`, `existing`, `attached_to`, `link_suggestion` |

A row that needs a decision draws it on a **full-width second line under the row** (`colSpan`, as the Baixas line of `document-attachments.md` 4.1), so no ninth column squeezes the table. The table scrolls sideways only as a last resort, in a focusable region named "Arquivos do lote".

### 4.2 Row results before confirming

A word and an icon always; the colour is the second signal. Where the ADR gives a text it is used as written.

The API column is `result_code`, with `status` where it says more (Amendment 3, A6). Every row carries `message`, the API's text for its code; the texts below are for the mock and the API's wins.

| Case | API | Badge | Line under it | Actions in the row | Sent at confirm |
|---|---|---|---|---|---|
| Waiting in the queue | local | `outline` "Na fila" | — | "Cancelar" | — |
| Sending | local | `Spinner` "Enviando… 40%" | — | "Cancelar" (aborts; "Envio cancelado.") | — |
| Sending failed | local (network, 5xx) | `destructive` "Não enviado" | network or a cut: "O envio foi interrompido. Verifique a conexão e envie o arquivo de novo." (T42 of [chunked-upload](../upload/chunked-upload.md)); 5xx: "Não conseguimos enviar este arquivo." | "Tentar de novo" (same `Idempotency-Key`) · "Tirar da lista" | — |
| Refused before being stored | local: the device's check (3.2), or 422 `invalid` on `file`; **no row on the server** | `destructive` "Não enviado" | the message of 3.2, or the API's | "Tirar da lista" | — |
| Reading | `status = expanding` | `Spinner` "Lendo…" | zip: "Abrindo o .zip…" | "Tirar do lote" | — |
| Looking for a PDF's key | local, on a row still without a key | `Spinner` "Procurando a chave…" | — | "Tirar do lote" | — |
| New note | `new` | `success` "Nova" | — | "Não importar" · "Tirar do lote" | `import` |
| Own note issued elsewhere | `new`, `company_role = issuer` | `success` "Nova" + mark "Emitida por esta empresa" | — | "Não importar" · "Tirar do lote" | `import` |
| Key only on a finance attachment | `new_attached`, `attached_to[]` | `success` "Nova" | "Já é anexo da conta {descrição}" (link); several: "Já é anexo de {n} contas" and the list, each a link; a member who may not see them: "Já é anexo de uma conta", with no description, count or link (AC-33, Amendment 1 M3). It stays one record (AC-19) | "Não importar" · "Tirar do lote" | `import` |
| Same key earlier in the batch | `duplicate_in_batch` | `secondary` "Repetida no lote" | "Mesma nota de {arquivo}." (`duplicate_of`) | "Tirar do lote" | `skip` |
| Live note with this key | `already_imported` | `secondary` "Já importada" | "Ver a nota" (AC-4); the API's `message` when it adds something ("Esta nota já foi atualizada por um XML e não aceita outra troca.") | "Tirar do lote" | `skip` |
| A note the system issued | `already_imported`, `existing.issued_by_system` | `secondary` "Já cadastrada" | "Esta nota foi emitida pelo sistema." "Ver a nota" (AC-37: it was never imported) | "Tirar do lote" | `skip` |
| Removed note | `removed` | `warning` "Precisa de você" | "Esta nota foi removida." | checkbox "Restaurar a nota removida" (5.4) · "Não importar" · "Tirar do lote" | `import` + `restore: true` when checked |
| Stronger XML for a weaker record | `upgrade_available` | `warning` "Precisa de você" | "Este XML confirma a nota já cadastrada." "Ver a nota" | checkbox "Usar este XML na nota" (5.4) · "Não importar" · "Tirar do lote" | `import` + `upgrade: true` when checked |
| Different XML for the same key | `refused`, `conflicting_content` | `destructive` "Recusado" | "Conteúdo diferente da nota já cadastrada." "Ver a nota" | "Tirar do lote" | `skip` |
| Signature does not verify | `signature_not_verified` | `warning` "Precisa de você" | the verdict's text, 5.5 (AC-35) | checkbox of 5.5 · "Não importar" · "Tirar do lote" | `import` + `keep_unverified_signature: true` when checked |
| PDF to check | `pdf_pending` | `warning` "Precisa de você" | "PDF: confira os dados." | "Conferir os dados" (5.3) · "Não importar" · "Tirar do lote" | `skip` until the fields are saved |
| PDF checked | `pdf_ready` | `success` "Nova" + mark "Sem XML" | "Dados digitados." | "Editar os dados" · "Não importar" · "Tirar do lote" | `import` |
| PDF of an XML in this batch | `pdf_with_xml`, `paired_with` | `secondary` "Vai com o XML" | "PDF da nota de {arquivo}." One note, two files (Decision 5) | "Não importar" · "Tirar do lote" | `import` (after its XML) |
| Not this company | `refused`, `not_this_company` | `destructive` "Recusado" | "Esta nota não é desta empresa." (AC-3, AC-23) | "Tirar do lote" | `skip` |
| Homologation | `refused`, `homologation` | `destructive` "Recusado" | "Esta nota é de homologação e não tem valor fiscal." | "Tirar do lote" | `skip` |
| Model or CT-e | `refused`, `not_model_55` | `destructive` "Recusado" | "Importe aqui só NF-e (modelo 55). CT-e continua pela tela da nota." | "Tirar do lote" | `skip` |
| Stored, not a readable NF-e | `refused`, `invalid_file` | `destructive` "Recusado" | the API's `message` | "Tirar do lote" | `skip` |
| Other refusal | `refused`, any other code | `destructive` "Recusado" | the API's `message` | "Tirar do lote" | `skip` |
| Skipped by the member | local choice | `outline` "Não importar" | — | "Desfazer" · "Tirar do lote" | `skip` |

**The signature is a separate fact from the code.** `signature` comes on every XML row, so a `removed` or `new_attached` row whose signature is not `valid` or `valid_legacy_chain` needs **both** decisions: it shows its own checkbox and the one of 5.5, and it is imported only with both checked. A refused row stays visible and never stops the others (AC-1).

**Decisions live in the page's memory until "Importar".** A reload loses the checkboxes and "Não importar", and the rows go back to "Precisa de você". This is deliberately the safe direction: nothing is imported that was not confirmed in that view. PDF fields and a row taken out of the batch are on the server and survive.

### 4.3 The filter

`ToggleGroup` with counts: **Todos**, **Precisam de você** (`needs_decision`), **Novas** (`new`, `new_attached`, `pdf_ready`, `pdf_with_xml`), **Já cadastradas** (`already_imported`, `duplicate_in_batch`), **Recusados** (`refused`). It filters on the client from the loaded rows and does not change what will be imported; "Importar {n} notas" counts the whole batch. It opens on "Todos" and moves to nothing by itself. A count of 0 keeps the option, disabled. Counts come from `counts`; a zip entry counts as its own file, the zip's own row only appears in "Todos". Rows load all pages of `GET /invoice-imports/{id}` (at most 100 files plus their zips). Below 640 px it is a `Select` "Mostrar: Todos (40)".

### 4.4 Progress

- **`Progress` with words:** "{analisados} de {total} arquivos analisados", plus "Enviando {n} arquivos…" while the queue is running (for 1, "0 de 1 arquivo analisado" and "Enviando 1 arquivo…"). The numbers move with each file: they come from the rows and the queue, and {total} counts the files still being sent (`progress` is only read again when the queue ends). It disappears when all is read, leaving the counts.
- **Queue:** at most **2 uploads at a time** (the server allows 2 per caller), one request per file with its own `Idempotency-Key`. Percent is written at most every 10 %, in the row only.
- **Zip:** the answer is 202 with `expanding`. The page asks `GET /invoice-imports/{id}` every 3 seconds while a row is `expanding` (6.13), paused while the tab is hidden. After 2 minutes: "O .zip está demorando mais que o normal." and "Atualizar". Entries appear under their zip, whose line becomes "Expandido: {n} arquivos".
- **Announced politely,** never per file: "{n} de {total} arquivos analisados." at each quarter, then "Análise concluída: {n} novas, {m} precisam de você, {k} recusados." (for 1, "1 nova", "1 precisa de você", "1 recusado"), with the numbers of the filters. The last one waits for the queue, the zips, the PDFs' key search, and the reading of the batch that follows. A batch that opens already read says nothing.

**"Sair"** goes to `/fiscal/notas`; the batch stays open until it expires (section 6). **"Importar" is disabled while anything is sending or being read, a PDF's key search included,** with the visible line "Aguarde o fim da leitura para importar.", because a new row or a saved key changes `analysis_sha256`.

## 5. Decisions on a row

### 5.1 "Não importar", "Desfazer" and "Tirar do lote"

**"Não importar"** is the reversible choice: a `ghost` button named "Não importar {arquivo}". It marks the row and turns into "Desfazer"; a polite status says it. Focus stays on the same position (the button that replaced it). The file stays in the batch and in the result and the CSV as "Não importada".

**"Tirar do lote"** takes the file out: a `ghost` icon button `X` at the row's end (44 px on phones, as "Remover o arquivo" in 6.17), named "Tirar {arquivo} do lote", with a tooltip. `DELETE /invoice-imports/{id}/files/{file_id}`. The row disappears from the list, the counts, the 100-file limit and the CSV, and the file can be sent again. No confirmation when all it costs is one re-send; a polite status says "{arquivo} saiu do lote." and focus goes to the next row's "X", or to "Escolher arquivos" on the last. The audit keeps the action (AC-14, AC-40).

**It asks first when more than a re-send is lost** (`simple`, title "Tirar {arquivo} do lote?", buttons "Voltar" and "Tirar do lote"):

| The row | Text |
|---|---|
| A zip with one entry | "O arquivo que veio dele também sai." |
| A zip with several | "Os {n} arquivos que vieram dele também saem." |
| A zip still being opened (`expanding`) | "Nada dele será importado." |
| A PDF with saved data (`pdf_ready`). A PDF with only its key saved does not ask: nothing was typed | "Os dados digitados neste PDF também saem." |

**What else can change** (no question; the status is written after the refetch, from what it shows):

- **A first row that others repeat** (Amendment 3, addition 2): the first remaining repeat takes its place and is **analysed again**, so it gets its own result, which may be a different XML of the same key and may need a decision. It is not always "Nova". The other repeats now point at it. The status adds "{arquivo} passa a valer no lugar dele." Any choice made on that row in this page is cleared, because the result it answered has changed.
- **An XML with a PDF paired to it:** the PDF moves to the promoted XML when there is one that was not refused, and nothing is said. Otherwise the status adds "{pdf} volta a pedir os dados.", and the PDF row shows "PDF: confira os dados.", with the key kept.

A failure is a toast with the API's message and the row stays. `invoice_import_changed` (the rows changed at the same moment) is the `Alert` and reload of section 7; `invoice_import_in_progress` and `invoice_import_closed` follow 8.7.

### 5.2 The primary button

"Importar {n} notas" (`default`; "Importar 1 nota") counts the **notes**: the rows that will be sent as `import`, except `pdf_with_xml`, which goes with its XML's note. With 0: disabled, with the line "Nenhuma nota pronta para importar." See section 7.

### 5.3 PDF (DANFE): read the key, confirm the fields (`PdfFieldsDialog`)

**Reading happens in the browser, and the server says what the key means** (Decision 5, `pdfjs-dist`, first two pages, text only; Amendment 3, A5). It starts by itself, because a PDF paired with its XML should need no action from the member:

- **A loose PDF** is read on choosing the file, **a zip entry, or a row with no key after a reload,** from `/files/{file_id}/content`, at most 2 at a time and only while the tab is visible. The row shows "Procurando a chave…" (never a percent). The read has a 10-second limit; any failure goes to the "no key" path with no error tone, because a PDF that could not be read is a normal case. **Every read ends with a key saved or on that path,** so "Importar" never waits forever (S6 tests: a stuck worker gives "no key" after 10 seconds; a hidden tab pauses and resumes the queue; a reload resumes only the rows with no key saved).
- **Key found:** `PATCH .../files/{file_id}` `{ fields: { access_key } }`, and the row takes the answer:

| The answer | The row | Form? |
|---|---|---|
| `pdf_with_xml` | "Vai com o XML" with the file name, so a DANFE of another note can be seen and left out (accepted risk, addition 1) | no |
| `duplicate_in_batch` | "Repetida no lote" | no |
| `already_imported` | "Já importada" | no |
| `removed` | "Precisa de você", restore checkbox; restoring also adds the PDF if the note has none | no |
| `pdf_pending`, key saved | "PDF: confira os dados." | yes, with the key's data |

- **No key:** `pdf_pending` stays and the form opens empty when the member asks.
- **A confirm made before the fields are saved leaves the row out.** At confirm, a paired PDF is added after its XML. If the XML ended any other way, or the note already has a PDF, the result is "Não importada" with "Este PDF não foi adicionado: o XML dele não foi importado, ou a nota já tem um PDF." (`pdf_not_attached`). Taking the paired XML out of the batch returns the PDF to `pdf_pending`, key kept, and the refetch shows it.

```
+----------------------------------------------------------------+
| Conferir os dados do PDF                                  [x]  |
| danfe-77.pdf · 412 KB                                          |
|                                                                |
| (i) Achamos a chave de acesso neste PDF. Os dados que vêm      |
|     dela estão preenchidos. Confira e complete o resto.        |
|                                                                |
| Chave de acesso                                                |
| [3526 1012 3456 7800 0190 5500 1000 0048 2110 0004 8210]       |
| Número                         Série (opcional)                |
| [4821]  Da chave               [1]  Da chave                   |
| CPF ou CNPJ de quem emitiu                                     |
| [12.345.678/0001-90]  Da chave                                 |
| Nome de quem emitiu                                            |
| [Agro Insumos Ltda]  Do cadastro de parceiros                  |
| CPF ou CNPJ do destinatário (opcional)                         |
| [__________________]                                           |
| Data da nota                   Valor total                     |
| [__/__/____]                   [R$ _______]                    |
|                                                                |
| Sem o XML, estes dados ficam como digitados e a nota é         |
| marcada "Sem XML".                                             |
|                          [ Cancelar ] [ Salvar os dados ]      |
+----------------------------------------------------------------+
```

`Dialog`, `sm:max-w-lg` with **`grid-cols-[minmax(0,1fr)]`** (see 9.2); full screen below 640 px, the short-window rule of `document-attachments.md` section 3 applies.

| Result of the read | Top line (`Alert`, `info`) | Fields |
|---|---|---|
| Key saved, partner known (the row's `partner`) | "Achamos a chave de acesso neste PDF. Os dados que vêm dela estão preenchidos. Confira e complete o resto." | key, number, series, issuer document from the key; name from the partner match; date and total empty |
| Key saved, partner unknown | same | name empty: the PDF's text never goes to the server, so there is no name to suggest. The row offers "Cadastrar parceiro" from its `partner_draft`, with the document and types filled and the name typed there. A note the company issued has no draft until the recipient's document is saved |
| No key (scanned, image only, read failed) | "Não achamos a chave de acesso neste PDF. Digite os dados. O PDF fica guardado como está." | everything empty; the key is optional. The note's kind is derived: with a key, read or typed, it is `nfe`; with none, `other`. `fields` never carries a kind (A9) |

| Label | Type | Required | Validation message | API field |
|---|---|---|---|---|
| Chave de acesso | `AccessKeyInput`, **accepting letters** (Amendment 2 M9: `[0-9]{6}[0-9A-Z]{12}[0-9]{26}`); "(opcional)" when none was found | when one was found | "A chave de acesso tem 44 caracteres." · "Chave de acesso inválida. Confira os caracteres." | `fields.access_key` |
| Número | text, `inputMode="numeric"` | yes | "Informe o número da nota." | `fields.number` |
| Série (opcional) | text, `max-w-32` | no | — | `fields.series` |
| Nome de quem emitiu | text | yes | "Informe o nome de quem emitiu a nota." | `fields.issuer_name` |
| CPF ou CNPJ de quem emitiu | `DocumentInput` (7.6) | yes | the messages of 7.6 | `fields.issuer_document` |
| CPF ou CNPJ do destinatário (opcional) | `DocumentInput` | no | the messages of 7.6 | `fields.recipient_document` |
| Data da nota | `DateInput` (7.5); the month and year of the key are a hint only: "A chave indica 10/2026." | yes | "Informe uma data." · "Data inválida. Use dd/mm/aaaa." | `fields.issued_on` |
| Valor total | `MoneyInput` (7.1) | yes | "Informe o valor total." · "Informe um valor maior que zero." | `fields.total` |

**Every field stays editable** (AC-9, AC-26). A pre-filled field has a muted line "Da chave" or "Do cadastro de parceiros" tied by `aria-describedby`; none of them ever says "do XML". The first empty field takes the focus on opening.

**Saving:** `PATCH /invoice-imports/{id}/files/{file_id}` `{ fields }`. Pending "Salvando…", button disabled. Success: closes, the row becomes "Nova" + "Sem XML" + "Dados digitados.", polite status "Dados do PDF salvos.", focus back on the row's "Editar os dados". Errors: `invalid` with `field` under that field, focus on the first; `invoice_import_closed` is the state of 8.4; 5xx or network: `Alert` in the dialog with "Tentar de novo", what was typed is kept. **A key typed here that matches another row or note:** the key decides and what was typed is not stored (A5); the dialog closes and the row shows the answer, with a polite status saying it. "Cancelar" with typed data asks "Descartar os dados digitados?" (6.5); saved data is untouched.

**Download of a zip entry failing:** the row stays `pdf_pending`; the dialog opens with the "no key" line and the same fields, plus "Não foi possível abrir o PDF para procurar a chave."

### 5.4 Restore and upgrade (a checkbox in the row)

| Case | Checkbox | Help under it |
|---|---|---|
| Removed note (AC-4) | "Restaurar a nota removida" | "A nota volta para a lista com os arquivos que tinha. Se tinha uma compra de grão que ainda vale, ou uma compra de insumos registrada a partir dela, volta ligada a essa compra. Outro vínculo não volta." (AC-36, and AC-47 of `docs/product/features/note-to-purchase.md`) |
| Stronger XML (Amendment 1 M8) | "Usar este XML na nota" | "Os dados passam a vir do XML e não mudam mais. O arquivo antigo fica guardado." |

Both start unchecked. Unchecked means "not imported", so the button's count only rises when a person checks it.

### 5.5 Signature and protocol

Every XML row states both facts, in the Parceiro cell (below the name) on desktop and at the end of the card on a phone:

| API | Text | Treatment |
|---|---|---|
| `valid` | "Assinatura verificada" | `ShieldCheck`, muted |
| `valid_legacy_chain` | "Assinatura verificada (cadeia ICP-Brasil antiga)" | `ShieldCheck`, muted |
| `invalid`, `absent`, `valid_unchained` | one text per verdict, in the table below (AC-35) | `warning`, decision line |
| protocol shown by the API (status 100, key and digest match) | "Protocolo informado no arquivo (não consultado na SEFAZ)" | muted; never "autorizada" (Amendment 1 M1) |
| otherwise | "Sem protocolo no arquivo" | muted |

| `signature_problem` or verdict | Text in the row (AC-35) |
|---|---|
| `digest_mismatch`, `bad_signature`, `reference_mismatch`, `malformed` | "A assinatura digital desta nota não confere. O arquivo pode ter sido alterado depois de assinado." |
| `signer_not_issuer` | "Esta nota foi assinada por um certificado que não é do emitente." |
| `certificate_not_valid_at_issue` | "O certificado que assinou esta nota não era válido na data de emissão." |
| `absent` | "Este XML não tem assinatura digital." |
| `untrusted_chain`, `valid_unchained` | "Não reconhecemos o certificado que assinou esta nota." |
| `unsupported_algorithm` | "Esta nota usa um tipo de assinatura que o sistema não consegue conferir." |
| any other code | "Não foi possível verificar a assinatura digital desta nota." |

The behaviour is the same in every case.

**Confirmation:** a `Checkbox` per file, because the ADR requires a per-file decision and there is **no "confirm all"**: "Manter esta nota marcada como "Assinatura não verificada"". Help: "Só importe se você conhece quem enviou o arquivo." Unchecked is the default and is not imported. The final dialog lists the checked ones (section 7).

### 5.6 Unknown partner: hand-off to the partner form

| Row | Shows | Needs |
|---|---|---|
| `partner` | the name (link with `partner:read`) | |
| `partner.removed` | "Parceiro removido": nothing is created (Decision 6) | |
| `partner_draft`, may create | name, or the masked document when the draft has none; badge "Novo", `outline` `sm` "Cadastrar parceiro" | `partner:create` or owner |
| `partner_draft`, may not | name or masked document; badge "Novo", and "Quem pode cadastrar parceiros fará isso depois." | |

The partner **never blocks the import** (Decision 3, "enrichment never blocks"), and confirming a batch never creates a partner.

**Hand-off.** The button goes to `/parceiros/novo?lote={id}&arquivo={file_id}&retorno=/fiscal/importar/{id}`:

- **The draft is not in the URL.** Document, address and phone must not reach browser history and logs. The form reads `partner_draft` with `GET /invoice-imports/{id}` when it sees `lote` and `arquivo`. The behaviour is in `partner-form.md`, "What the link can preset".
- **Pre-filled and editable:** name (the suggested form of Decision 6 and Errata 1), CPF or CNPJ, types, state registration, address, phone. A line on top: "Dados da nota. O nome foi ajustado para maiúsculas e minúsculas: confira." Saved through the normal `POST /partners`; all party rules apply (AC-6, AC-28). The form's own draft in `sessionStorage` is ignored when `lote` is present.
- **Each CNPJ is its own partner:** no suggestion of the head office for a branch. The form's 409 `partner_document_in_use` shows as today, under the field, with the way back with that partner chosen.
- **Coming back.** Save adds `parceiro={id}` to `retorno`. When it comes, the batch page refetches, clears the parameter (`replace`), and says politely "Parceiro cadastrado." The partner is matched at read time, so every row with that document now shows the name, and this never causes a 409 (A4). "Cancelar" returns without it: nothing created, nothing said, the decisions kept. The queue in memory is empty on return, so the button is **disabled while the queue is running**, with the title "Aguarde o fim do envio."
- **Decisions kept across the hand-off:** decisions live in memory (4.2), so this navigation would lose them. They are written to `sessionStorage` under the 6.20 draft key (user, company, batch) only for this hand-off, and read and erased on return. They hold row ids and booleans, no file content and no typed data.

### 5.7 Link suggestion in the review

`link_suggestion` is **shown, not applied, and not part of confirm** (the API links after the note exists): under the result, muted, "Sugestão: {rótulo}, {data} (mesmo parceiro e mesmo valor)." The action is in the result (8.2) and on the note (section 11). When the caller may not see the match the API gives none (Amendment 1 M3).

## 6. Page states

| State | What the user sees |
|---|---|
| Loading a batch | header at once, `Skeleton` for the zone and 8 rows (5 cards on a phone) |
| Start, no open batches | the zone alone |
| Empty batch (created, all rows removed from the local list) | the zone and "Nenhum arquivo neste lote ainda." |
| Partial failure | refused and failed rows stay; the rest goes on (AC-1); no page-level error |
| All refused | the table, the filter on "Recusados" is available, the button disabled, "Nenhuma nota pronta para importar." |
| Forbidden (403), also a creator who lost `invoice:create` | `ForbiddenState` (AC-13) |
| Not found (404: another member's, the owner included; another company's; a deleted batch) | Not found (6.7): "Lote não encontrado", "Este lote não existe, é de outra pessoa ou já foi apagado.", button "Importar notas" (goes to `/fiscal/importar`). Nothing says which |
| No session (401) | `/entrar?retorno=/fiscal/importar/{id}&motivo=sessao` (section 9 of the system); the files not sent yet stay as "Não enviado" with "Tentar de novo" (same `Idempotency-Key`) for when the same person signs in again |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| Network drop while sending | the row's "Não enviado" with "Tentar de novo"; the other uploads continue |
| Leaving while sending | `beforeunload`, and in-app "Sair agora?" (`simple`): "Os arquivos que ainda não foram enviados ficam de fora. Os enviados ficam no lote até {data, hora}." |
| Leaving with decisions | "Sair" with checked boxes asks "Sair sem importar?": "Os arquivos ficam no lote até {data, hora}. As escolhas feitas aqui são perdidas." |

### 6.1 Batch limit

`invoice_import_limit` (422) on `POST /invoice-imports` (3 open per member, 10 per company): `Alert` (`warning`) over the zone with the API's message and one sentence (AC-40). **The member has open batches of their own:** "Abra ou descarte um dos lotes em aberto.", with "Lotes em aberto" under it; a discarded batch stops counting (A1), so "Descartar" there frees the way. **None of their own (the company's limit):** "Os lotes abertos por outras pessoas expiram em até 24 horas. Tente de novo mais tarde.", and no list. The screen tells them apart by its own list; nobody, the owner included, can free another member's batch. The file that triggered it stays out; nothing is queued.

The same code on `POST .../files` (200 MB stored, 5 zips waiting) becomes a row "Não enviado" with the API's message, and the queue stops sending further files of that kind with one `Alert` over the rows.

### 6.2 Zip errors

The zip's row shows the result; the entries that were accepted stay in the batch. The text is the API's `message`; these are the codes (A6) and examples for the mock:

| Case | Code | Row |
|---|---|---|
| Too many entries or files, too large, encrypted, unsupported compression, not a readable zip | `refused`, `zip_too_many_entries`, `zip_too_large`, `zip_encrypted`, `zip_method`, `zip_invalid`; no entries added | `destructive` "Recusado", API message (mock examples: "Este .zip passa de 100 arquivos.", "Este .zip tem senha.") |
| An entry over its limit or ratio | `zip_entry_too_large`, on the entry | entry row "Recusado", API message |
| A zip inside the zip | `zip_nested`, on the entry | entry row "Recusado", API message |
| Timed out | `zip_timeout` | "Recusado", API message, plus the line "Tente enviar os arquivos soltos ou em um .zip menor." |
| An entry that is not XML or PDF | `unsupported_media`, on the entry | entry row "Recusado", API message |
| Not an NF-e | `invalid_file`, on the entry | as 4.2 |
| Hidden and system entries (`__MACOSX/`, `Thumbs.db`) | skipped by the server | no row |

A zip entry's name is displayed through the normal row (real text, never HTML).

## 7. Confirm (`ImportConfirmDialog`)

**One press with nothing pending and no sensitive choice** goes straight on, because the page has already shown everything. A `Dialog` opens only when there is something to say:

```
+----------------------------------------------------------------+
| Importar 33 notas?                                        [x]  |
|                                                                |
| Serão importadas 33 notas. Nada muda no estoque, nos contratos |
| ou nas contas.                                                 |
|                                                                |
| Com sua confirmação (3)                                        |
|  · nf-4830.xml, nota 4830: mantida com "Assinatura não         |
|    verificada"                                                 |
|  · nf-4100.xml, nota 4100: restaurada                          |
|  · nf-4200.xml, nota 4200: dados vindos deste XML              |
|                                                                |
| (!) 2 arquivos ainda esperam sua decisão e ficam de fora       |
|  · danfe-77.pdf · nf-4831.xml                                  |
|  Depois de importar, este lote fecha. Para trazê-los, envie    |
|  de novo em outro lote.                                        |
|                                                                |
|                          [ Voltar ] [ Importar 33 notas ]      |
+----------------------------------------------------------------+
```

Sections appear only when non-empty. The batch closes on confirm (`invoice_import_closed`), so leaving a pending row out is not recoverable in this batch and must be said. Pending and skipped rows go as `action: "skip"`. Rows that cannot be imported never fail the request: each gets its authoritative result (A6).

**The request:** `POST /invoice-imports/{id}/confirm` `{ analysis_sha256, items }`. Buttons disabled from the first press; "Importando…" with `Spinner`; the zone and every row action are disabled; polite status "Importando as notas…". Esc, `X` and outside clicks do nothing while it runs (as `document-attachments.md` 5).

| Answer | What happens |
|---|---|
| 200 | the page turns into section 8; focus on the result heading |
| 409 `invoice_import_changed` | nothing was written. `Alert` over the rows: "O lote mudou desde a última leitura. Confira as linhas e importe de novo." The rows reload; decisions on rows whose content did not change stay; focus on the alert |
| 409 `invoice_import_in_progress` | the dialog closes; the notice of 8.7. The page polls until `confirmed`, then shows section 8 |
| 422 `invoice_import_closed`, batch expired or discarded | section 8.4 or 8.6 |
| 422 `invalid` on `items` (a row no longer in the batch) | nothing was written. The same `Alert` and reload as `invoice_import_changed` |
| 422 `invoice_import_closed`, batch confirmed | section 8 with the stored summary |
| Network or 5xx | `Alert`: "Não sabemos se a importação terminou." with "Conferir" (`GET` the batch: `confirmed` shows section 8; `confirming` polls; `open` offers "Tentar de novo"). A second confirm is safe: it answers with the same summary |

## 8. Result

```
+------------------------------------------------------------------------------------+
| Importar notas                                                                     |
| (v) Importação concluída                                                           |
|     31 importadas · 1 restaurada · 4 já importadas · 2 recusadas · 2 não importadas|
|     Nada mudou no estoque, nos contratos ou nas contas.                            |
|                                                                                    |
|  [ Baixar resumo (CSV) ]  [ Ver notas sem operação ]  [ Importar mais notas ]      |
|                                                                                    |
| [Todos 40] [Importadas 32] [Já cadastradas 4] [Recusados 2] [Não importadas 2]     |
| | Arquivo     | Nota | Parceiro      | Total    | Resultado                        | |
| | nf-4821.xml | 4821 | Agro Insumos  | 21.960,00| [Importada] Ver a nota           | |
| |   Sugestão: Compra de insumos, 10/10/2026                          [ Vincular ]  | |
| | nf-4830.xml | 4830 | Transp. Xavier|  3.400,00| [Importada] [Assinatura não ver.]| |
| | foto.xml    | —    | —             | —        | [Recusado] Este arquivo não é... | |
+------------------------------------------------------------------------------------+
```

### 8.1 What each row says

| API | Badge | Line |
|---|---|---|
| `imported` | `success` "Importada" | "Ver a nota"; marks "Sem XML" or "Assinatura não verificada" when they apply; the suggestion of 8.2 |
| `imported`, `attached_to` not empty | `success` "Importada" | "Importada; já era anexo da conta {descrição}" (link); several: "Importada; já era anexo de {n} contas" and the list; a member who may not see them: "Importada; já era anexo de uma conta", with no description, count or link (AC-33) |
| `restored` | `success` "Restaurada" | "Ver a nota"; "Se tinha uma compra de grão que ainda vale, ou uma compra de insumos registrada a partir dela, voltou ligada a essa compra. Outro vínculo não volta." (AC-36, AC-38). No suggestion is assumed: the member links it again |
| `upgraded` | `success` "Confirmada pelo XML" | "Ver a nota" |
| `already_imported` | `secondary` "Já importada" | "Ver a nota" |
| `already_imported`, a note the system issued | `secondary` "Já cadastrada" | "Esta nota foi emitida pelo sistema." "Ver a nota" (AC-37) |
| `refused` | `destructive` "Recusado" | the API's message, the same at confirm or analysis (the server re-checks) |
| `skipped` | `outline` "Não importada" | `pdf_not_attached`: "Este PDF não foi adicionado: o XML dele não foi importado, ou a nota já tem um PDF." · `pdf_fields_missing`: "Este PDF não foi importado porque faltaram os dados." (AC-40) |

A file can change result at confirm (the authoritative re-check): the result is what is true. When a new-looking row ends `already_imported` or `refused`, nothing explains it beyond its own line; the counts and the CSV follow the answer.

### 8.2 Link from the result

Rows with `invoice_id` and `link_suggestion`, for a member with `invoice:update` or the owner: the line "Sugestão: {rótulo}, {data}" and an `outline` `sm` **"Vincular"**, named "Vincular a nota {número} a {rótulo}". The press is the confirmation (AC-7, AC-27): `PATCH /invoices/{id}` `{ operation, operation_id, expected_operation_id: null }`, "Vinculando…", then "Vinculada a {rótulo}" as a link, with a polite status. Errors as in section 11; a 409 shows in the place of the line, and its "Atualizar" reads the batch again and leaves the focus on the row. **No bulk link:** each one is a person's confirmation. Linking moves no stock (AC-34). Without the permission the line stays with no button.

Two equal notes come with the same suggestion, and the API accepts both. So the press takes it from the other rows at once, and the batch is read again when the answer comes, also after "Vincular" on the note's page (11.2). A refused link gives the suggestion back.

### 8.3 Downloads and exits

- **"Baixar resumo (CSV)":** `GET /invoice-imports/{id}/summary.csv` (6.18, first case; "Baixando…", "Arquivo baixado."). The line under it, when there were local rows: "{n} arquivos não foram enviados e não aparecem no CSV." Available while the batch exists (it is deleted 7 days after confirmation; then the page is Not found).
- **"Ver notas sem operação":** `/fiscal/notas?operacao=none&periodo=todos`. Shown with `invoice:read`.
- **"Importar mais notas":** `/fiscal/importar`.
- Polite status on arrival: "Importação concluída: {n} importadas, {m} recusadas." (for 1, "1 importada" and "1 recusada")

### 8.4 Expired

`status = expired`, or `invoice_import_closed` on an expired batch: `Alert` (`warning`) "Este lote expirou em {data, hora} e os arquivos foram apagados. Nada foi importado." The rows are read only; button "Importar notas". The header's "Lote aberto até" reads "Lote expirado". When the page is open past `expires_at` the button is disabled by the next refetch or the answer, whichever comes first.

### 8.5 The assistant's batch

The same page (Decision 11). A line on top when `source = assistant` (A2): "Lote criado pelo assistente. Os arquivos não passam pela conversa. Importe aqui ou volte à conversa e peça para importar." **Either may confirm, and the first one wins:** the other gets `invoice_import_in_progress` or the stored summary, both handled in section 7. PDF fields saved here reach the assistant's preview; **the checkboxes, "Não importar" and anything else undecided do not** (they are only sent at confirm), so the line under them says: "As escolhas marcadas aqui valem só se você importar por esta página." Shown only with `source = assistant` and at least one choice made. When the batch is confirmed in the chat, the page's next refetch or return to the tab shows the result; the toast is not repeated.

### 8.6 Discarding a batch

**"Descartar lote"** (`ghost`, `text-destructive`, at the left of the action bar) and "Descartar" in "Lotes em aberto". Open batches only; disabled while confirming. `simple` confirmation, with `destructive` confirm: title "Descartar este lote?", "O arquivo enviado é apagado e nada é importado." or "Os {n} arquivos enviados são apagados e nada é importado.", "Voltar" and "Descartar lote"; a running queue is aborted when confirmed. Pending "Descartando…". `DELETE /invoice-imports/{id}` (204, repeating is harmless).

| Answer | What happens |
|---|---|
| 204 | toast "Lote descartado."; from the batch page, back to `/fiscal/importar` with focus on the page heading; from the list, the line leaves and focus goes to the next line's "Abrir", or to "Escolher arquivos" |
| 409 `invoice_import_in_progress` | the dialog closes; the notice of 8.7 |
| 422 `invoice_import_closed` | the dialog closes and the page refetches: section 8 or 8.4 |

Opening a batch with `status = discarded`, before it is deleted 7 days later: `Alert` (`warning`) "Este lote foi descartado. Nada foi importado." and "Importar notas", with no rows.

### 8.7 An answer that ends the dialog is said on the page

**An error is never shown inside a dialog that closes in the same step:** it would disappear before anyone read it. A dialog keeps an `Alert` only for what the member can fix there and retry, such as a field or a network failure. When the answer means the dialog no longer applies, the dialog closes and the page says why.

`invoice_import_in_progress`, from "Importar", "Descartar lote", "Descartar" or "Tirar do lote": the dialog closes and an `Alert` (`info`, `role="alert"`) over the rows says "A importação deste lote já está em andamento.", and takes the focus (`tabindex="-1"`). Row actions and the action bar are disabled. On the batch page it polls until `confirmed` and then shows section 8, with focus on the result heading. From "Lotes em aberto" it stands over the list, which reloads, with no polling; the batch's "Abrir" is the way to follow it.

## 9. Responsive, keyboard, accessibility

### 9.1 Widths

| Width | Zone | Rows | Actions |
|---|---|---|---|
| ≥ 1024 | full panel | table; decision on a second row | right aligned, inline |
| 640–1023 (tablet, sidebar open or not) | full panel, no drop text on coarse pointer | cards, two columns of facts inside (Nota, Data, Total on one line) | `sm` buttons |
| < 640 | the button, full width, 44 px | cards, stacked | sticky bar: "Importar {n} notas" full width, "Sair" `ghost` above it; **all targets 44 px** |
| 320 | as above | see the card below; the access key wraps at group spaces | the sticky bar is **not** sticky under 480 px of height (below) |

Card at 320 px:

```
+------------------------------+
| nf-4830-fornecedor-transp... |
| 412 KB                       |
| Nota 4830 · série 1          |
| Transportes Irmãos Xavier    |
| 16/10/2026 · R$ 3.400,00     |
| [Precisa de você]            |
| Não reconhecemos o           |
| certificado que assinou esta |
| nota.                        |
| [ ] Manter esta nota marcada |
|     como "Assinatura não     |
|     verificada"              |
| Só importe se você conhece   |
| quem enviou o arquivo.       |
| [ Não importar             ] |
+------------------------------+
```

**Short windows** (under 480 px of height, 400 % zoom, phone sideways): no sticky bar; dialogs scroll as a whole (as `document-attachments.md` section 10). Acceptance at 320 × 256: the zone, every row action and "Importar" can be reached by keyboard and by scrolling, with no horizontal scroll.

**Dark:** semantic tokens only; the zone's drag state uses `accent` and `primary` tokens; badges follow 6.9 in dark. The status of a row is never only colour.

### 9.2 No sideways overflow (acceptance)

Measured problem from the check of `fe-attachments` at 72e703ab: a `DialogContent` is a `grid` with an implicit `auto` column, so long content widens the whole dialog. **Every dialog here sets `grid-cols-[minmax(0,1fr)]`**; every flex child with a name has `min-w-0`; names truncate with `truncate`; a long value in a `Select` trigger wraps below 640 px. **Test at 320, 768 and 1440 with:** a 93-character file name, a 200-character partner name, a 56-character account or label, and a 44-character key: `scrollWidth` ≤ `clientWidth` for the page and each dialog.

### 9.3 Keyboard and focus

- Tab order: "Escolher arquivos", the filter (arrow keys inside `ToggleGroup`), the rows in order (links, checkbox, buttons), "Sair", "Importar". Rows are not focus stops themselves.
- **Focus never jumps while rows arrive.** Rows are added without moving focus or scrolling; a row whose action just disappeared passes focus to the next control in that row, or to the row's name (`tabindex="-1"`).
- Dialogs return focus to the control that opened them; when it is gone (a PDF now saved), to the same row's new action.
- Error on any dialog: the first invalid field takes focus (as `document-attachments.md` 3, finding fixed there).

### 9.4 Screen readers (WCAG 2.2 AA)

- `h1` "Importar notas" (`<title>` "Importar notas · {APP_NAME}"); "Lotes em aberto" and the result are `h2`. Table `caption` "Arquivos do lote"; on a phone a `ul`.
- Every row control carries the file name: "Não importar nf-4830.xml", "Conferir os dados de danfe-77.pdf", "Cadastrar parceiro da nota 4822", "Manter nf-4830.xml marcada como Assinatura não verificada" (each contains the visible text, 2.5.3).
- Hidden names for what is visual: "Arquivo do .zip contas-set.zip" on entries; a truncated name has its full text in the accessible name.
- One polite live region for the page: the announcements listed in 3.1, 4.4, 5.3 and 8.3, never one per row and never each percent. Failures that block (`invoice_import_changed`) are `role="alert"`.
- `Progress` has `aria-label="Arquivos analisados"` and `aria-valuetext` "28 de 40". **Reduced motion:** no animated bar, spinner stays static; the drag state has no transition.
- Contrast: badge text follows 6.9; a drag border is 3:1 against the background (1.4.11).

### 9.5 Permissions

| The member | Sees |
|---|---|
| No `invoice:create`, not owner | no button in Notas; `ForbiddenState` on the routes (AC-13) |
| `invoice:create` | own batches; row actions. "Cadastrar parceiro" only with `partner:create`; "Vincular" only with `invoice:update`; links only with the matching read permission, plain text otherwise |
| Owner | the same, with every permission; only their own batches. Another member's batch is Not found (A3): what the company keeps is on the notes and the audit |
| Without `title:read` or Folha | `attached_to` and suggestions are generic or absent, as the API sends (AC-21, Amendment 1 M3) |

---

## Part B: note detail (S7)

Changes to `screens/fiscal/invoices.md` and `screens/fiscal/invoice.md`, which point here. Described in one place because the slice owns them together; rules not listed here stay as those specs say.

## 10. `/fiscal/notas`

| Change | Detail | API |
|---|---|---|
| Header | "Importar notas" (`default`) with "Anexar nota recebida" (`outline`), section 2 | |
| **Filter "Vínculo"** (AC-8) | a main `Select`, "Vínculo: Todos" · "Sem operação". URL `operacao=none`. It uses the existing `operacao` parameter, so the chip of "Só desta venda" and this filter are one control's values: choosing it clears `operacao_id` | `GET /invoices?operation=none` |
| Mark in the row | the Vínculo column reads the `outline` badge **"Sem operação"** instead of "—" on a note with no operation. Below 1024 px, where the column is hidden, the badge joins the row's badges so a phone sees it too. Not a warning: an old note with no operation is a normal state | `operation = null` |
| Marks in the row | "Sem XML" (`outline`, `FileQuestion`) when `source = pdf_typed`; "Assinatura não verificada" (`warning`, as `document-attachments.md` 2.1) when `source = xml` and `signature` is `invalid`, `absent` or `valid_unchained`. **A `pdf_typed` note also has `signature = absent` and must not show the second mark:** "Sem XML" is its own mark. Beside the direction badge | `source`, `signature` (A7) |
| Remove text | replaced, see 11.5 | |

Payroll notes are hidden for callers without Folha, while counts stay computed over all notes (Decision 12, AC-21).

## 11. `/fiscal/notas/{id}`

### 11.1 Status line and marks

The plain line of a received note stays first. New `LabeledValue`s in "A nota", after "Total":

| Label | Text | API (A7) |
|---|---|---|
| Origem dos dados | "Lidos do XML" · "Digitados: sem XML". With the badge "Sem XML" in the header for the second. Never "lidos" for typed data (AC-9). No line when `source` is null (an older note) | `source` |
| Assinatura digital | "Verificada" · "Verificada (cadeia ICP-Brasil antiga)" · "Não verificada: mantida por {nome} em {data}" (`warning`; with `signature_kept_by_name` null, a member no longer in the company, {nome} is "um membro"), with the verdict's text of 5.5 under it · "Não conferida" for an older note (`not_checked`, no badge). A note with only a PDF (`source = pdf_typed`) has no such line: "Sem XML" says it | `signature`, `signature_problem`, `signature_kept_by_name`, `signature_kept_at` |
| Protocolo no arquivo | "Protocolo informado no arquivo (não consultado na SEFAZ): {número}" · with `protocol` null, "Sem protocolo no arquivo". Only when `source = xml` | `protocol` |
| Quem é a empresa | shown only for an own note issued elsewhere: "Emitida por esta empresa" | `company_role` |

Header badge "Assinatura não verificada" when it applies, a word with an icon. The Vínculo pair reads the "Sem operação" badge when empty.

### 11.2 Link suggestion

An `Alert` (`info`, `Link2`), after the status line, only on a note with `link_suggestion` (the API sends it only with no operation, and for owner or `invoice:update`):

> **Sugestão de vínculo**
> {rótulo} · {data}: mesmo parceiro e mesmo valor.
> [ Vincular ] [ Escolher outro ]

- **"Vincular"** (`outline`): `PATCH /invoices/{id}` `{ operation, operation_id, expected_operation_id: null }`, "Vinculando…". Success: toast "Nota vinculada." and the alert disappears; focus on the "Vínculo" value (the link; plain text gets `tabIndex=-1` and takes the focus), not on the "A nota" heading. The press is the confirmation (AC-27); never applied alone.
- **The note of a delivery** (a sale for future delivery, #109): the purchase of its sale takes the place of the one by value, with its own sentence (`invoice.md`, "A sale for future delivery"). The one by value waits for that answer, so that one never takes the place of the other under the finger.
- **"Escolher outro":** `/fiscal/notas/{id}/editar` at the link. `OperationPicker` gains "Conta" for `operation = title` (a conta a pagar on a received note, a receber on an own note).
- The alert has no dismiss: with no storage for it, a dismissal would be a lie on reload. It goes away when the note is linked.
- A link to a title goes to `/financeiro/contas-a-pagar/{id}` or `/financeiro/contas-a-receber/{id}` by `company_role`. The label "Conta" is added to `invoices.md`'s Vínculo values.

| Error | Treatment |
|---|---|
| `invoice_has_title` (422) | `Alert` destructive inside: "Esta nota já gerou uma conta. Remova a conta para ligar a nota a outra operação.", with "Ver a conta" |
| 409 `conflict` (somebody else linked the note first) | `Alert` with the API's message and "Atualizar", which reads the note again and puts the focus on the "Vínculo" value |
| Network, 5xx | toast with the API's message; the alert stays |

Linking moves no stock (AC-34) and changes no amount (AC-18); the alert does not need to say it.

### 11.3 "Criar conta a pagar a partir das duplicatas" (AC-25)

**Where:** a button in a new section **"Duplicatas"** after "A nota", plus the same item in "Mais ações". On a free note the button is in "O que fazer com esta nota" instead, and a note with a purchase has no action (`invoice.md`). The name follows the kind: "Criar conta a receber a partir das duplicatas" on an own note (`kind = receivable`, AC-25).

| `duplicatas.state`, `title` (A7) | The section |
|---|---|
| `none`, or `not_checked` (an older note) | no section, no menu item (AC-25) |
| `unreadable` | the line "As duplicatas desta nota não puderam ser lidas." and no action |
| `read`, may create | `count` and `total`, and the action |
| `read`, no permission, or an entry note (`is_entry: true`), its issuer's purchase or return | `count` and `total`, no action |
| `title` set | "Esta nota gerou a conta {descrição}" (link), with `title.kind` choosing the route. No action |
| `title.hidden` | "Esta nota gerou uma conta." No description, no link (Amendment 1 M3). No action |

Permission: owner, or `title:create` and `invoice:read` (user decision 3a, AC-25).

### 11.4 Dialog: the preview

Opening: `GET /fiscal-notes/{invoice_id}/title-draft`, `Skeleton`; nothing is created until the confirm.

```
+----------------------------------------------------------------+
| Criar conta a pagar a partir das duplicatas               [x]  |
| Nota 4821 · Agro Insumos Ltda   [Sem XML]                      |
|                                                                |
| (!) A soma das parcelas (R$ 21.000,00) é diferente do total    |
|     da nota (R$ 21.960,00).                                    |
| (!) 2 parcelas têm vencimento no passado.                      |
|                                                                |
| Parcela   Vencimento    Valor                                  |
| 1         14/11/2026    R$ 10.500,00                           |
| 2         14/12/2026    R$ 10.500,00                           |
| Total                   R$ 21.000,00                           |
| Total da nota           R$ 21.960,00                           |
|                                                                |
| Categoria                                                      |
| [ Escolha a categoria                                       v] |
| Descrição (opcional)                                           |
| [NF-e 4821 – Agro Insumos Ltda                              ]  |
|                                                                |
| Cria só a conta, com estas parcelas. O estoque não muda. Se o  |
| item entra no estoque, registre antes em Compras de insumos e  |
| ligue a nota; não crie a conta aqui.                           |
|                       [ Cancelar ] [ Criar conta a pagar ]     |
+----------------------------------------------------------------+
```

The sentence of the stock ("Se o item entra no estoque…") shows only on a conta a pagar: the purchase of supplies makes its own conta, and a second one would be paid twice. Without `input_purchase:create` it reads "Se o item entra no estoque, não crie a conta aqui: peça a quem pode registrar em Compras de insumos e ligar a nota." With `from_producer` it doesn't show: the warning above already says where the purchase is registered.

`sm:max-w-lg`, `grid-cols-[minmax(0,1fr)]`, full screen below 640 px; the table has `caption` "Parcelas das duplicatas" and scrolls inside the form with up to 120 rows, the totals in `tfoot`. The buttons are always in sight: the footer sticks to the bottom of the window, with `border-t`, and the rest scrolls behind it. The note's marks ("Assinatura não verificada", "Sem XML") sit next to the title (Amendment 1 L6).

| Label | Type | Required | Default | Validation | API field |
|---|---|---|---|---|---|
| Categoria | `CategorySelect` of the kind (despesa for a pagar, receita for a receber) | yes | empty | "Escolha a categoria." · API `category_kind_mismatch` | `category_id` |
| Descrição (opcional) | text | no | "NF-e {número} – {parceiro}" | the API's messages | `description` |

| Draft or answer | Treatment |
|---|---|
| `total_differs` | `Alert` `warning`, as drawn: **a warning, not a stop** (AC-25) |
| `past_due { count }` | `Alert` `warning`: "{n} parcelas têm vencimento no passado." |
| `registered` | `Alert` `warning`, above the others: "Este parceiro já tem registro com este valor:", one line per item ("Compra de 10/11/2026: R$ 21.960,00"; an account also ", lançada em 12/11/2026"; one the member may not read, of any kind, "Um registro que você não pode ver: R$ 21.000,00, de 12/11/2026"), and "Se for o mesmo negócio, não crie outra conta. Para ligar a nota a uma compra, venda ou frete, use Editar." |
| `from_producer` | `Alert` `warning`: "Nota de produtor: esta conta sai sem o desconto do Funrural. Compra de grão se registra em Compras." |
| `file_unread` | `Alert` `warning`: "Não foi possível ler o arquivo guardado desta nota. Confira no DANFE se ela não é uma nota de entrada antes de criar a conta." |
| `partner_missing`, or 422 `partner_missing` | `Alert` `warning`: "Cadastre o parceiro da nota antes de criar a conta." with "Cadastrar parceiro", to `/parceiros/novo?nota={invoice_id}&retorno=/fiscal/notas/{invoice_id}` (`partner-form.md`, A8; with `partner:create` or owner); confirm disabled. On return with `parceiro` the note clears the parameter (`replace`), reads itself again and says politely "Parceiro cadastrado.", and the member opens the action again; "Cancelar" returns and says nothing |
| `existing_title` | no form: "Esta nota já gerou a conta {descrição}." and "Ver a conta" |
| Submit | disabled from the first press, "Criando…"; Esc and `X` blocked |
| 201 | closes; toast "Conta criada." (no action: `notify` has none, and the focus already lands on the conta's link in "Duplicatas"; accepted deviation, S7 9e7918d3); the section reloads; focus on the conta's link |
| 200 `created: false` | closes; toast "Esta nota já tinha uma conta." (no action, as above); focus on the conta's link. Never a duplicate |
| 409 `fiscal_note_draft_changed` | the draft reloads; `Alert`: "A nota mudou. Confira as parcelas e confirme de novo." Category and description stay |
| 409 `possible_duplicate_title` | the dialog "Esta conta parece repetida" of `finance/title-form.md`, over this one; "Salvar assim mesmo" creates the conta, "Voltar" keeps what was typed |
| 409 `possible_duplicate_title` without `duplicates`, or `fiscal_note_unread` | the same dialog as "Confira antes de criar a conta", with the API's message |
| 422 `fiscal_note_is_entry` | the API's message, in place of the preview |
| 422 `fiscal_note_future_delivery` | the API's message, in place of the preview |
| 422 `invoice_operation_has_title` | `Alert`: "Esta nota já tem uma compra, uma venda ou um frete, que já gerou a conta.", and the page behind reads the note again, so its "Vínculo" is no longer "Sem operação" |
| 422 `invoice_linked_to_title` | `Alert` with the API's message and "Ver a conta" |
| 422 `fiscal_note_without_duplicatas` | `Alert` with the API's message and "Atualizar" |
| Network, 5xx | `Alert`: "Não sabemos se a conta foi criada." with "Conferir" (reloads the draft, which shows `existing_title` if it was); a second confirm is safe |

### 11.5 Remove: retention (AC-22, user decision 1a)

`simple` confirmation (AC-36), title "Remover a nota {número}?", buttons "Cancelar" and "Remover". {data} is `retained_until` and the row is chosen by `retention_ended`, both from the API, in the list and on the note (A7); the screen never computes the period. `purge_on_removal` says whether the files are erased and comes only on the note, so the list reads it first (`invoices.md`). It is false while the automatic deletion is off (ADR 0018), as it is today.

| The note | Text |
|---|---|
| Period still running | "Ela sai da lista e fica sem vínculo. Os arquivos ficam guardados até {data}. Até lá, importar ou anexar a nota de novo a traz de volta com os arquivos que já tinha, sem vínculo." |
| Period still running, with a purchase that isn't canceled (AC-47) | "Ela sai da lista. Os arquivos ficam guardados até {data}. Até lá, importar ou anexar a nota de novo a traz de volta com os arquivos que já tinha, ligada à compra, se a compra ainda valer." |
| Period still running, with a purchase of supplies linked by hand (#184, AC-17) | the first text: the note comes back without it. When the purchase comes as `hidden`, or the note couldn't be read, the page can't tell how it was linked: the text above, ending "…ligada à compra, se ela foi registrada a partir desta nota e não for cancelada." (*proposed*) |
| Period still running, with a purchase left `reverted` (undone with a payment on its bill) | the text with a purchase, ending "…ligada à compra, se a conta dela ainda tiver baixa." (*proposed*). Of supplies and linked by hand, the first text |
| Period still running, not an NF-e, with an `access_key` (a CT-e, which the import refuses) | the texts above with "Até lá, anexar a nota de novo a traz de volta…" |
| Period still running, `access_key` null (kind "Outra") | "Ela sai da lista e fica sem vínculo. Os arquivos ficam guardados até {data}. Esta nota não tem chave de acesso: se for anexada de novo, entra como outra nota, sem os arquivos de hoje. Se ainda precisa deles, baixe-os antes." |
| Period already over, `purge_on_removal` true | "Ela sai da lista e fica sem vínculo. O prazo de guarda desta nota terminou em {data}: os arquivos serão apagados em definitivo em até um dia. Esta ação não pode ser desfeita." |
| Period already over, `purge_on_removal` false | "Ela sai da lista e fica sem vínculo. O prazo de guarda desta nota terminou em {data}; os arquivos continuam guardados." |
| Period already over, `purge_on_removal` false, `access_key` null | the text above, followed by "Esta nota não tem chave de acesso: se for anexada de novo, entra como outra nota, sem os arquivos de hoje. Se ainda precisa deles, baixe-os antes." |
| Period already over, the note couldn't be read | "Ela sai da lista e fica sem vínculo. O prazo de guarda desta nota terminou em {data}. Se ainda precisa dos arquivos, baixe-os antes." |
| `retained_until` null | "Ela sai da lista e fica sem vínculo." |

With a purchase that isn't canceled, every text starts with only "Ela sai da lista.", since the link stays. A restored note comes back with no link, except the one to a purchase not canceled. There is no purge action on these screens, so `invoice_retained` ("Esta nota fica guardada até {data} (prazo de guarda). Ela já está removida das telas.") is not expected here; if it comes, it is an `Alert` with the API's message. The words "prazo legal" are not used (U-1).

## 12. Part B states

| State | What the user sees |
|---|---|
| Suggestion loading | part of the note's own load; no separate skeleton |
| No suggestion (zero, or two or more matches) | nothing is drawn (AC-27): the member links through "Editar" |
| Filter "Sem operação" empty | "Nada encontrado", as the filtered empty state |
| Read-only member (`invoice:read`) | the marks, no "Vincular", no "Editar" |
| 320 px | the alert's buttons stack full width, 44 px; the marks wrap; the duplicatas dialog is full screen with the action bar at the bottom, under the 480 px rule when short |
| Dark | as section 9.1 |

---

## 13. API

Amendment 3's "API sketch delta" and its additions 1 to 4, over the ADR's "API sketch": mock them as written. **Accepted** by the Architect at `build/arch-invoice-import` b7fbff71, after the fiscal backend's feasibility check. Behaviour that depends only on it is marked with A1 to A10 in the text.

## 14. Open questions

**For the PO (do not block; designed with the ADR's words until answered):**

- **Q-P1 to Q-P6 are answered, and the PO reviewed the texts for discarding and restoring** (`build/po-invoice-import` @ 31ecbddb: AC-33, AC-35 to AC-40). All are in the sections above.
- **Still with the user, none blocks a slice:** U-1 (how the 5 years are counted) can change the {data} of 11.5, and the words "prazo legal" stay out until the accountant confirms; U-2 (a note removed after its period ended) would change the second text of 11.5; U-3 (replacing or adding a PDF on a kept note) has no path here (AC-38).

**For the Architect or Forja:**

- **Q-A1 to Q-A12 are answered** by Amendment 3 and its additions 1 to 4, and are in the sections above.

**For the frontend:** `AccessKeyInput` must accept letters in `features/fiscal` as it does in the attachments (Amendment 2 M9, AC-39).

**For Forja:** the `invoice_read_from_xml` message in the backend (`usecases/invoice/update.rs`, `docs/invoices.md`) changes to the text of AC-38.

## 15. Acceptance criteria covered

| AC | Where |
|---|---|
| 1, 12, 30 | 3, 4, 6.2, 8 (per-file result, 100 files, zip, progress, CSV) |
| 2, 5 | 4.2 (fields read, not editable; XML limits and refusals by the API) |
| 3, 23 | 4.2 (refused, no third-party confirmation; own note marked) |
| 4, 19 | 4.2, 5.4, 8.1 (already imported, removed, attachment as one record, same file once) |
| 6, 28 | 5.6 |
| 7, 27 | 5.7, 8.2, 11.2 |
| 8, 24, 18, 34 | 1, 4, 7, 8, 10 (only the note; said on screen; "Sem operação" mark and filter) |
| 9, 10, 26 | 5.3, 11.1 (never as read from the XML; scanned kept; no OCR) |
| 11, 29 | 5.5, 11.1 |
| 13, 21 | 6, 9.5, 10 |
| 14, 16, 20 | no screen: backend, export, derived "Sem nota fiscal" |
| 15, 31 | 2, 8.5; the chat's preview belongs to the assistant |
| 17 | 11.2 (no suggestion, stays "Sem operação") |
| 40 | 5.1, 6.1, 8.1, 8.6, 8.7 |
| 22, 36 | 5.4, 8.1, 11.5 |
| 33, 37 | 4.2, 8.1 |
| 35 | 5.5 |
| 38 | 4.2 (upgrade and refused content); `invoice.md`, `invoice-attach-form.md` ("A removed key") |
| 39 | 5.3; `invoice.md`, `invoice-attach-form.md` |
| 25 | 11.3, 11.4 |
| 32 | both kinds; the screen has no variation |

## 16. Implementation handoff

**Responsible:** `frontend-dev` (`Owns: fiscal`) implements S6 (sections 2 to 9) and S7 (10 to 12), against Amendment 3's sketch with MSW. `frontend-qa` verifies: axe; keyboard; 320 × 800, 320 × 256, 768, 1440, dark; the overflow matrix of 9.2; every row of 4.2 and 6.2; both confirm paths and their errors. QA [Security] gates `pdfjs-dist` on S6 (ADR, Amendment 1 L3): extracted text only ever as React text, never `innerHTML`.

**Build order, so a slice can land alone:** the page with XML only (3, 4, 5.1, 7, 8, including 8.6) · zip (4.4, 6.2) · PDF (5.3) · partner hand-off (5.6) · S7.

**No user validation was done.** This spec has not been run against any implementation; the API is a sketch.
