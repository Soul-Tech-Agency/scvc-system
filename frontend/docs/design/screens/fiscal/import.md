# Importar notas

**Routes:** `/fiscal/importar` (start, and the open batches) and `/fiscal/importar/{id}` (one batch; also the page the assistant links to) · **Layout:** App · **Users:** the financial clerk (loads the accountant's month), the owner · **Permission to open:** owner or `invoice:create`; without it the screen is not offered and the page shows `ForbiddenState` · **Company kinds:** farm and grain merchant · Desktop first, works at 320 px, dark

Rules: `docs/product/features/invoice-import.md` (AC-1 to AC-39; `build/po-invoice-import` @ 6c34482c), `docs/adr/0018-invoice-import.md` (Decisions 2 policy, 3, 5, 6, 7, 9, 11, 12, "API sketch", Amendment 1 M1 M3 M8 L5 L6, Amendment 2 M2 M3 M9, Errata 1 and 3). Where the spec and a later ADR amendment disagree, this spec follows the amendment and says so. **The API is a sketch:** the frontend mocks it with MSW and section 13 lists what it does not say yet. Patterns: `design-system.md` 6.4, 6.5, 6.6, 6.8, 6.9, 6.13, 6.17, 6.18, 6.20, 7.1, 7.5, 7.6, 7.11, 9; `screens/finance/document-attachments.md` (`build/design-attachments`: signature wording, upload states, retry, short windows); `screens/fiscal/invoice-attach-form.md` (typed fields); `screens/party/partner-form.md` (the partner form).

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
|  12 arquivos · enviado hoje às 09:14 · fica aberto até 07/11, 09:14 [Abrir]|
+----------------------------------------------------------------------------+
```

`max-w-5xl` here; the batch page uses the full content width for its table. "Lotes em aberto" lists the member's own open batches from `GET /invoice-imports?status=open` (an owner's answer also holds other members' batches, which are left out, see Q-A3). Hidden when there are none. A line of the list: count, when it was created, `expires_at`, "Abrir".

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
| The batch's 100 files (loose files plus what is already in it) | the first files that fit are kept and an `Alert` (`warning`) says "Só cabem 100 arquivos em um lote. {n} ficaram de fora: envie em outro lote." with the names in a `Collapsible` |
| The same bytes twice | not checked here: the API answers 200 with the existing row; a polite status says "{nome} já estava no lote." and no second row is drawn (AC-4) |

Local rows do not exist on the server, so they are **not in the CSV**; the result says so (section 8).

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
|                                                                [ Sair ]  [ Importar 33 notas ]|
+----------------------------------------------------------------------------------------------+
```

Below 1024 px each row is a **card** (section 9). `FormActions` is the sticky bottom bar on phones, as in 6.3.

**Components:** `PageHeader` with `Breadcrumb`, the drop zone, `Progress`, `ToggleGroup` (the filter), `Table` / a card list, `Badge` (6.9), `Checkbox`, `Button`, `Dialog` (PDF, confirm), `Alert`, `Skeleton`, `Spinner`, `Tooltip` (never the only place for a fact), and from section 5.3 the fields `Input`, `AccessKeyInput`, `DocumentInput`, `DateInput`, `MoneyInput`. Feature-local in `features/fiscal/import/`: `ImportDropZone`, `ImportQueue`, `ImportRow`, `PdfFieldsDialog`, `ImportConfirmDialog`, `ImportSummary`.

### 4.1 Columns

| Column | Content | API field |
|---|---|---|
| Arquivo | the original name (truncated, one line, full name in `title` **and** in the row's accessible name) and the size. An entry of a zip is indented with "de {zip}" as hidden text | `original_name`, `size_bytes`, `parent_file_id` |
| Nota | "{número} · série {s}"; "—" until read | `note.number`, `note.series` |
| Parceiro | the partner's name (a link with `partner:read`); "Parceiro removido" (`removed`); or the draft's name with the badge "Novo" and "Cadastrar parceiro" (5.6). Below, the mark "Emitida por esta empresa" when `company_role = issuer` (AC-23), and the signature and protocol lines (5.5) | `partner`, `partner_draft`, `note.company_role`, `signature`, `protocol` |
| Data | `dd/MM/yyyy` | `note.issued_on` |
| Total | `Money`, right aligned, `tabular-nums` | `note.total` |
| Resultado | the badge of 4.2, a line of explanation, and the link suggestion (5.7) | `status`, `result_code`, `message`, `existing`, `attached_to`, `link_suggestion` |

A row that needs a decision draws it on a **full-width second line under the row** (`colSpan`, as the Baixas line of `document-attachments.md` 4.1), so no ninth column squeezes the table. The table scrolls sideways only as a last resort, in a focusable region named "Arquivos do lote".

### 4.2 Row results before confirming

A word and an icon always; the colour is the second signal. Where the ADR gives a text it is used as written.

| Case | API | Badge | Line under it | Actions in the row | Sent at confirm |
|---|---|---|---|---|---|
| Waiting in the queue | local | `outline` "Na fila" | — | "Cancelar" | — |
| Sending | local | `Spinner` "Enviando… 40%" | — | "Cancelar" (aborts; "Envio cancelado.") | — |
| Sending failed | local (network, 5xx) | `destructive` "Não enviado" | "Não conseguimos enviar este arquivo." | "Tentar de novo" (same `Idempotency-Key`) · "Tirar da lista" | — |
| Refused on the device, or 422 `invalid` on `file` | local | `destructive` "Não enviado" | the message of 3.2, or the API's | "Tirar da lista" | — |
| Reading | `expanding`, or awaiting analysis | `Spinner` "Lendo…" | zip: "Abrindo o .zip…" | — | — |
| New note | `analysed`, no code | `success` "Nova" | — | "Não importar" | `import` |
| Own note issued elsewhere | `company_role = issuer` | `success` "Nova" + mark "Emitida por esta empresa" | — | "Não importar" | `import` |
| Key only on a finance attachment | `analysed`, `attached_to[]` | `success` "Nova" | "Já é anexo da conta {descrição}" (link); several: "Já é anexo de {n} contas" and the list, each a link; a member who may not see them: "Já é anexo de uma conta", with no description, count or link (AC-33, Amendment 1 M3). It stays one record (AC-19) | "Não importar" | `import` |
| Same key earlier in the batch | `duplicate_in_batch` | `secondary` "Repetida no lote" | "Mesma nota de {arquivo}." | — | `skip` |
| Live note with this key | `existing` not removed | `secondary` "Já importada" | "Ver a nota" (link, AC-4) | — | `skip` |
| A note the system issued | `already_imported`, system issued | `secondary` "Já cadastrada" | "Esta nota foi emitida pelo sistema." "Ver a nota" (AC-37: it was never imported) | — | `skip` |
| Removed note | `existing.removed` | `warning` "Precisa de você" | "Esta nota foi removida." | checkbox "Restaurar a nota removida" (5.4) · "Não importar" | `import` + `restore: true` when checked |
| Stronger XML for a weaker record | `upgrade_available` | `warning` "Precisa de você" | "Este XML confirma a nota já cadastrada." "Ver a nota" | checkbox "Usar este XML na nota" (5.4) · "Não importar" | `import` + `upgrade: true` when checked |
| Different XML for the same key | `conflicting_content` | `destructive` "Recusado" | "Conteúdo diferente da nota já cadastrada." "Ver a nota" | — | `skip` |
| Signature does not verify | `signature_not_verified` (`invalid`, `absent`, `valid_unchained`) | `warning` "Precisa de você" | the verdict's text, 5.5 (AC-35) | checkbox of 5.5 · "Não importar" | `import` + `keep_unverified_signature: true` when checked |
| PDF to check | `pdf_pending` | `warning` "Precisa de você" | "PDF: confira os dados." | "Conferir os dados" (5.3) · "Não importar" | `import` only after the fields are saved |
| PDF checked | `source = pdf_typed`, fields saved | `success` "Nova" + mark "Sem XML" | "Dados digitados." | "Editar os dados" · "Não importar" | `import` |
| PDF of an XML in this batch | key equal to an XML row | `secondary` "Vai com o XML" | "PDF da nota de {arquivo}." One note, two files (Decision 5) | — | see Q-A5 |
| Not this company | `not_this_company` | `destructive` "Recusado" | "Esta nota não é desta empresa." (AC-3, AC-23) | — | `skip` |
| Homologation | `invalid` | `destructive` "Recusado" | "Esta nota é de homologação e não tem valor fiscal." | — | `skip` |
| Model or CT-e | `invalid` | `destructive` "Recusado" | "Importe aqui só NF-e (modelo 55). CT-e continua pela tela da nota." | — | `skip` |
| Other refusal | `refused` | `destructive` "Recusado" | the API's `message` | — | `skip` |
| Skipped by the member | local choice | `outline` "Não importar" | — | "Desfazer" | `skip` |

A refused row stays visible and never stops the others (AC-1). **There is no remove on a stored row** (the API has none): "Não importar" is how a member leaves it out.

**Decisions live in the page's memory until "Importar".** A reload loses the checkboxes and "Não importar", and the rows go back to "Precisa de você". This is deliberately the safe direction: nothing is imported that was not confirmed in that view. PDF fields are saved on the server (PATCH) and survive.

### 4.3 The filter

`ToggleGroup` with counts: **Todos**, **Precisam de você**, **Novas**, **Já cadastradas** (already imported, repeated, attached without a new record), **Recusados**. It filters on the client from the loaded rows and does not change what will be imported; "Importar {n} notas" counts the whole batch. It opens on "Todos" and moves to nothing by itself. A count of 0 keeps the option, disabled. Counts come from `counts`; a zip entry counts as its own file, the zip's own row only appears in "Todos". Rows load all pages of `GET /invoice-imports/{id}` (at most 100 files plus their zips). Below 640 px it is a `Select` "Mostrar: Todos (40)".

### 4.4 Progress

- **`Progress` with words:** "{analisados} de {total} arquivos analisados" from `progress`, plus "Enviando {n} arquivos…" while the queue is running. It disappears when all is read, leaving the counts.
- **Queue:** at most **2 uploads at a time** (the server allows 2 per caller), one request per file with its own `Idempotency-Key`. Percent is written at most every 10 %, in the row only.
- **Zip:** the answer is 202 with `expanding`. The page asks `GET /invoice-imports/{id}` every 3 seconds while a row is `expanding` (6.13), paused while the tab is hidden. After 2 minutes: "O .zip está demorando mais que o normal." and "Atualizar". Entries appear under their zip, whose line becomes "Expandido: {n} arquivos".
- **Announced politely,** never per file: "{n} de {total} arquivos analisados." at each quarter, then "Análise concluída: {n} novas, {m} precisam de você, {k} recusados."

**"Sair"** goes to `/fiscal/notas`; the batch stays open until it expires (section 6). **"Importar" is disabled while anything is sending or being read**, with the visible line "Aguarde o fim da leitura para importar.", because a new row changes `analysis_sha256`.

## 5. Decisions on a row

### 5.1 "Não importar" and "Desfazer"

A `ghost` button named "Não importar {arquivo}". It marks the row and turns into "Desfazer"; a polite status says it. Focus stays on the same position (the button that replaced it).

### 5.2 The primary button

"Importar {n} notas" (`default`; "Importar 1 nota") counts the rows that will be sent as `import`. With 0: disabled, with the line "Nenhuma nota pronta para importar." See section 7.

### 5.3 PDF (DANFE): read the key, confirm the fields (`PdfFieldsDialog`)

**Reading happens in the browser** (Decision 5, `pdfjs-dist`, first two pages, text only). For a loose PDF it starts on choosing the file; for a zip entry or after a reload the page first downloads it through `/files/{file_id}/content` when the member opens the dialog. The row shows `Spinner` "Procurando a chave…" (never a percent). The read has a 10-second limit, and any failure goes to the "no key" path with no error tone: a PDF that could not be read is a normal case.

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
| Key found, partner known | "Achamos a chave de acesso neste PDF. Os dados que vêm dela estão preenchidos. Confira e complete o resto." | key, number, series, issuer document from the key; name from the partner match; date and total empty |
| Key found, partner unknown | same | name empty, and after saving the row offers "Cadastrar parceiro" only if the API returns a draft |
| No key (scanned, image only, read failed) | "Não achamos a chave de acesso neste PDF. Digite os dados. O PDF fica guardado como está." | everything empty; the key is optional (the note is kept as kind `other`, Decision 5; Q-A9) |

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

**Saving:** `PATCH /invoice-imports/{id}/files/{file_id}` `{ fields }`. Pending "Salvando…", button disabled. Success: closes, the row becomes "Nova" + "Sem XML" + "Dados digitados.", polite status "Dados do PDF salvos.", focus back on the row's "Editar os dados". Errors: `invalid` with `field` under that field, focus on the first; `invoice_import_closed` is the state of 8.4; 5xx or network: `Alert` in the dialog with "Tentar de novo", what was typed is kept. If the key saved turns out to exist, the row's result is whatever the API answers (`already_imported`, or the XML of this batch). "Cancelar" with typed data asks "Descartar os dados digitados?" (6.5); saved data is untouched.

**Download of a zip entry failing:** the dialog opens with the "no key" line and the same fields, plus "Não foi possível abrir o PDF para procurar a chave."

### 5.4 Restore and upgrade (a checkbox in the row)

| Case | Checkbox | Help under it |
|---|---|---|
| Removed note (AC-4) | "Restaurar a nota removida" | "A nota volta para a lista com os arquivos que tinha, sem o vínculo." (AC-36) |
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
| `partner_draft`, may create | name, badge "Novo", `outline` `sm` "Cadastrar parceiro" | `partner:create` or owner |
| `partner_draft`, may not | name, badge "Novo", and "Quem pode cadastrar parceiros fará isso depois." | |

The partner **never blocks the import** (Decision 3, "enrichment never blocks"), and confirming a batch never creates a partner.

**Hand-off.** The button goes to `/parceiros/novo?lote={id}&arquivo={file_id}&retorno=/fiscal/importar/{id}`:

- **The draft is not in the URL.** Document, address and phone must not reach browser history and logs. The form reads `partner_draft` with `GET /invoice-imports/{id}` when it sees `lote` and `arquivo`. The behaviour is in `partner-form.md`, "What the link can preset".
- **Pre-filled and editable:** name (the suggested form of Decision 6 and Errata 1), CPF or CNPJ, types, state registration, address, phone. A line on top: "Dados da nota. O nome foi ajustado para maiúsculas e minúsculas: confira." Saved through the normal `POST /partners`; all party rules apply (AC-6, AC-28). The form's own draft in `sessionStorage` is ignored when `lote` is present.
- **Each CNPJ is its own partner:** no suggestion of the head office for a branch. The form's 409 `partner_document_in_use` shows as today, under the field.
- **Coming back.** Save adds `parceiro={id}` to `retorno`. The batch page refetches and clears the parameter (`replace`), and says politely "Parceiro cadastrado." Every row with the same document must now show the name (Q-A4). "Cancelar" returns with nothing created. The queue in memory is empty on return, so the button is **disabled while the queue is running**, with the title "Aguarde o fim do envio."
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
| Forbidden (403) | `ForbiddenState` (AC-13) |
| Not found (404: other member's, other company's, deleted batch) | Not found (6.7): "Lote não encontrado", "Este lote não existe, é de outra pessoa ou já foi apagado.", button "Importar notas" (goes to `/fiscal/importar`). Nothing says which |
| No session (401) | `/entrar?retorno=/fiscal/importar/{id}&motivo=sessao` (section 9 of the system) |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| Network drop while sending | the row's "Não enviado" with "Tentar de novo"; the other uploads continue |
| Leaving while sending | `beforeunload`, and in-app "Sair agora?" (`simple`): "Os arquivos que ainda não foram enviados ficam de fora. Os enviados ficam no lote até {data, hora}." |
| Leaving with decisions | "Sair" with checked boxes asks "Sair sem importar?": "Os arquivos ficam no lote até {data, hora}. As escolhas feitas aqui são perdidas." |

### 6.1 Batch limit

`invoice_import_limit` (422) on `POST /invoice-imports` (3 open per member, 10 per company): `Alert` (`warning`) over the zone with the API's message, and "Lotes em aberto" under it. **The member can only open or wait: the sketch has no way to discard a batch** (Q-A1). The file that triggered it stays out; nothing is queued.

The same code on `POST .../files` (200 MB stored, 5 zips waiting) becomes a row "Não enviado" with the API's message, and the queue stops sending further files of that kind with one `Alert` over the rows.

### 6.2 Zip errors

The zip's row shows the result; the entries that were accepted stay in the batch. Where the ADR names no text the API's `message` is shown and these are the expected meanings for the mock:

| Case | Code | Row |
|---|---|---|
| Too many entries, batch over 100 files, declared size over 50 MB, encrypted, unsupported compression, central directory too large | `refused`, batch-level; no entries added | `destructive` "Recusado", API message (mock examples: "Este .zip passa de 100 arquivos.", "Este .zip tem senha.") |
| An entry over its limit or ratio | `zip_entry_too_large`, on the entry | entry row "Recusado", API message |
| A zip inside the zip | `zip_nested`, on the entry | entry row "Recusado", API message |
| Timed out | `zip_timeout` | "Recusado", API message, plus the line "Tente enviar os arquivos soltos ou em um .zip menor." |
| Not an NF-e | `invalid`, on the entry | as 4.2 |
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

Sections appear only when non-empty. The batch closes on confirm (`invoice_import_closed`), so leaving a pending row out is not recoverable in this batch and must be said. Pending and skipped rows go as `action: "skip"`.

**The request:** `POST /invoice-imports/{id}/confirm` `{ analysis_sha256, items }`. Buttons disabled from the first press; "Importando…" with `Spinner`; the zone and every row action are disabled; polite status "Importando as notas…". Esc, `X` and outside clicks do nothing while it runs (as `document-attachments.md` 5).

| Answer | What happens |
|---|---|
| 200 | the page turns into section 8; focus on the result heading |
| 409 `invoice_import_changed` | nothing was written. `Alert` over the rows: "O lote mudou desde a última leitura. Confira as linhas e importe de novo." The rows reload; decisions on rows whose content did not change stay; focus on the alert |
| 409 `invoice_import_in_progress` | "A importação deste lote já está em andamento." The page polls until `confirmed`, then shows section 8 |
| 422 `invoice_import_closed`, batch expired | section 8.4 |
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
| |   Sugestão: Compra de insumos, 10/10/2026, R$ 21.960,00            [ Vincular ]  | |
| | nf-4830.xml | 4830 | Transp. Xavier|  3.400,00| [Importada] [Assinatura não ver.]| |
| | foto.xml    | —    | —             | —        | [Recusado] Este arquivo não é... | |
+------------------------------------------------------------------------------------+
```

### 8.1 What each row says

| API | Badge | Line |
|---|---|---|
| `imported` | `success` "Importada" | "Ver a nota"; marks "Sem XML" or "Assinatura não verificada" when they apply; the suggestion of 8.2 |
| `imported`, key was an attachment (`already_attached`, `attached_to`) | `success` "Importada" | "Importada; já era anexo da conta {descrição}" (link); several: "Importada; já era anexo de {n} contas" and the list; a member who may not see them: "Importada; já era anexo de uma conta", with no description, count or link (AC-33) |
| `restored` | `success` "Restaurada" | "Ver a nota"; "A nota voltou sem o vínculo." (AC-36). No suggestion is assumed: the member links it again |
| `upgraded` | `success` "Confirmada pelo XML" | "Ver a nota" |
| `already_imported` | `secondary` "Já importada" | "Ver a nota" |
| `already_imported`, a note the system issued | `secondary` "Já cadastrada" | "Esta nota foi emitida pelo sistema." "Ver a nota" (AC-37) |
| `refused` | `destructive` "Recusado" | the API's message, the same at confirm or analysis (the server re-checks) |
| `skipped` | `outline` "Não importada" | — |

A file can change result at confirm (the authoritative re-check): the result is what is true. When a new-looking row ends `already_imported` or `refused`, nothing explains it beyond its own line; the counts and the CSV follow the answer.

### 8.2 Link from the result

Rows with `invoice_id` and `link_suggestion`, for a member with `invoice:update` or the owner: the line "Sugestão: {rótulo}, {data}, {total}" and an `outline` `sm` **"Vincular"**, named "Vincular a nota {número} a {rótulo}". The press is the confirmation (AC-7, AC-27): `PATCH /invoices/{id}` `{ operation, operation_id }`, "Vinculando…", then "Vinculada a {rótulo}" as a link, with a polite status. Errors as in section 11. **No bulk link:** each one is a person's confirmation. Linking moves no stock (AC-34). Without the permission the line stays with no button.

### 8.3 Downloads and exits

- **"Baixar resumo (CSV)":** `GET /invoice-imports/{id}/summary.csv` (6.18, first case; "Baixando…", "Arquivo baixado."). The line under it, when there were local rows: "{n} arquivos não foram enviados e não aparecem no CSV." Available while the batch exists (it is deleted 7 days after confirmation; then the page is Not found).
- **"Ver notas sem operação":** `/fiscal/notas?operacao=none&periodo=todos`. Shown with `invoice:read`.
- **"Importar mais notas":** `/fiscal/importar`.
- Polite status on arrival: "Importação concluída: {n} importadas, {m} recusadas."

### 8.4 Expired

`status = expired`, or `invoice_import_closed` on an expired batch: `Alert` (`warning`) "Este lote expirou em {data, hora} e os arquivos foram apagados. Nada foi importado." The rows are read only; button "Importar notas". The header's "Lote aberto até" reads "Lote expirado". When the page is open past `expires_at` the button is disabled by the next refetch or the answer, whichever comes first.

### 8.5 The assistant's batch

The same page (Decision 11). A line on top when the batch came from the assistant (Q-A2): "Lote criado pelo assistente. Os arquivos não passam pela conversa. Importe aqui ou volte à conversa e peça para importar." Checked PDF fields are visible to the assistant's preview; **checkboxes on this page are not** (they are only sent at confirm), and the assistant may keep an unverified signature only for items named in the chat. When the batch is confirmed in the chat, the page's next refetch shows the result; the toast is not repeated.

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
| Owner | the same, with every permission; other members' batches are not offered until Q-A3 is settled |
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
| Marks in the row | "Sem XML" (`outline`, `FileQuestion`) and "Assinatura não verificada" (`warning`, as `document-attachments.md` 2.1) beside the direction badge | Q-A7 |
| Remove text | replaced, see 11.5 | |

Payroll notes are hidden for callers without Folha, while counts stay computed over all notes (Decision 12, AC-21).

## 11. `/fiscal/notas/{id}`

### 11.1 Status line and marks

The plain line of a received note stays first. New `LabeledValue`s in "A nota", after "Total":

| Label | Text | API (Q-A7) |
|---|---|---|
| Origem dos dados | "Lidos do XML" · "Digitados: sem XML". With the badge "Sem XML" in the header for the second. Never "lidos" for typed data (AC-9) | `source` |
| Assinatura digital | "Verificada" · "Verificada (cadeia ICP-Brasil antiga)" · "Não verificada: mantida por {nome} em {data}" (`warning`) · "Não conferida" for an older note (`not_checked`, no badge). A note with only a PDF has no such line: "Sem XML" says it | `signature`, `signature_kept_by`, `signature_kept_at` |
| Protocolo no arquivo | "Protocolo informado no arquivo (não consultado na SEFAZ): {número}" · "Sem protocolo no arquivo" | `protocol` |
| Quem é a empresa | shown only for an own note issued elsewhere: "Emitida por esta empresa" | `company_role` |

Header badge "Assinatura não verificada" when it applies, a word with an icon. The Vínculo pair reads the "Sem operação" badge when empty.

### 11.2 Link suggestion

An `Alert` (`info`, `Link2`), after the status line, only on a note with `link_suggestion` and for owner or `invoice:update`:

> **Sugestão de vínculo**
> {rótulo} · {data} · {valor}: mesmo parceiro e mesmo valor.
> [ Vincular ] [ Escolher outro ]

- **"Vincular"** (`outline`): `PATCH /invoices/{id}` `{ operation, operation_id }`, "Vinculando…". Success: toast "Nota vinculada." and the alert disappears; focus on the "Vínculo" value. The press is the confirmation (AC-27); never applied alone.
- **"Escolher outro":** `/fiscal/notas/{id}/editar` at the link. `OperationPicker` gains "Conta" for `operation = title` (a conta a pagar on a received note, a receber on an own note).
- The alert has no dismiss: with no storage for it, a dismissal would be a lie on reload. It goes away when the note is linked.
- A link to a title goes to `/financeiro/contas-a-pagar/{id}` or `/financeiro/contas-a-receber/{id}` by `company_role`. The label "Conta" is added to `invoices.md`'s Vínculo values.

| Error | Treatment |
|---|---|
| `invoice_has_title` (422) | `Alert` destructive inside: "Esta nota já gerou uma conta. Remova a conta para ligar a nota a outra operação.", with "Ver a conta" |
| 409 `conflict` | `Alert` with "Atualizar" |
| Network, 5xx | toast with the API's message; the alert stays |

Linking moves no stock (AC-34) and changes no amount (AC-18); the alert does not need to say it.

### 11.3 "Criar conta a pagar a partir das duplicatas" (AC-25)

**Where:** a button in a new section **"Duplicatas"** after "A nota", plus the same item in "Mais ações". The name follows the kind: "Criar conta a receber a partir das duplicatas" on an own note (`kind = receivable`, AC-25).

| State (Q-A7) | The section |
|---|---|
| No duplicatas | no section, no menu item (AC-25) |
| Unreadable | the line "As duplicatas desta nota não puderam ser lidas." and no action |
| Has duplicatas, may create | the installments' count and sum, and the action |
| Has duplicatas, no permission | the count and sum, no action |
| A conta already exists | "Esta nota gerou a conta {descrição}" (link). No action |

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
| Cria só a conta, com estas parcelas. O estoque não muda.       |
|                       [ Cancelar ] [ Criar conta a pagar ]     |
+----------------------------------------------------------------+
```

`sm:max-w-lg`, `grid-cols-[minmax(0,1fr)]`, full screen below 640 px; the table has `caption` "Parcelas das duplicatas" and scrolls inside the form with up to 120 rows, the totals in `tfoot`. The note's marks ("Assinatura não verificada", "Sem XML") sit next to the title (Amendment 1 L6).

| Label | Type | Required | Default | Validation | API field |
|---|---|---|---|---|---|
| Categoria | `CategorySelect` of the kind (despesa for a pagar, receita for a receber) | yes | empty | "Escolha a categoria." · API `category_kind_mismatch` | `category_id` |
| Descrição (opcional) | text | no | "NF-e {número} – {parceiro}" | the API's messages | `description` |

| Draft or answer | Treatment |
|---|---|
| `total_differs` | `Alert` `warning`, as drawn: **a warning, not a stop** (AC-25) |
| `past_due { count }` | `Alert` `warning`: "{n} parcelas têm vencimento no passado." |
| `partner_missing`, or 422 `partner_missing` | `Alert` `warning`: "Cadastre o parceiro da nota antes de criar a conta." with "Cadastrar parceiro" (Q-A8); confirm disabled |
| `existing_title` | no form: "Esta nota já gerou a conta {descrição}." and "Ver a conta" |
| Submit | disabled from the first press, "Criando…"; Esc and `X` blocked |
| 201 | closes; toast "Conta criada." with "Ver a conta"; the section reloads; focus on the conta's link |
| 200 `created: false` | closes; toast "Esta nota já tinha uma conta." with "Ver a conta". Never a duplicate |
| 409 `fiscal_note_draft_changed` | the draft reloads; `Alert`: "A nota mudou. Confira as parcelas e confirme de novo." Category and description stay |
| 422 `invoice_operation_has_title` | `Alert`: "Esta nota está ligada a uma compra/venda/frete que já gera a conta." |
| 422 `invoice_linked_to_title` | `Alert` with the API's message and "Ver a conta" |
| 422 `fiscal_note_without_duplicatas` | `Alert` with the API's message and "Atualizar" |
| Network, 5xx | `Alert`: "Não sabemos se a conta foi criada." with "Conferir" (reloads the draft, which shows `existing_title` if it was); a second confirm is safe |

### 11.5 Remove: retention (AC-22, user decision 1a)

`simple` confirmation (AC-36), title "Remover a nota {número}?", buttons "Cancelar" and "Remover". {data} is the note's retention end, sent by the API (Q-A7).

| The note | Text |
|---|---|
| Period still running | "Ela sai da lista e perde o vínculo. Os arquivos ficam guardados até {data}. Até lá, importar ou anexar a nota de novo a traz de volta com os arquivos que já tinha, sem o vínculo." |
| Period already over (an old note) | "Ela sai da lista e perde o vínculo. O prazo de guarda desta nota terminou em {data}: os arquivos serão apagados em definitivo em até um dia. Esta ação não pode ser desfeita." |

A restored note comes back with no link. There is no purge action on these screens, so `invoice_retained` ("Esta nota fica guardada até {data} (prazo de guarda). Ela já está removida das telas.") is not expected here; if it comes, it is an `Alert` with the API's message. The words "prazo legal" are not used (U-1).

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

## 13. API: what the screen needs and the sketch does not say

Used: all routes of the ADR's "API sketch". The sketch wins over any name here. Section 14 lists each gap as a question, with the behaviour designed until it is answered. Mock these with MSW as stated.

## 14. Open questions

**For the PO (do not block; designed with the ADR's words until answered):**

- **Q-P1 to Q-P6 are answered** (`build/po-invoice-import` @ 6c34482c: AC-33, AC-35 to AC-39) and are in the sections above.
- **Still with the user, none blocks a slice:** U-1 (how the 5 years are counted) can change the {data} of 11.5, and the words "prazo legal" stay out until the accountant confirms; U-2 (a note removed after its period ended) would change the second text of 11.5; U-3 (replacing or adding a PDF on a kept note) has no path here (AC-38).

**For the Architect or Forja (fiscal backend):**

- **Q-A1. No way to discard a batch.** With 3 open per member and a 24-hour life, a member who abandons three batches cannot import for a day, and the sketch has no `DELETE /invoice-imports/{id}`. Also no way to remove one stored row. Designed: "Não importar" and the limit `Alert`; a "Descartar lote" action is ready to add if the route exists.
- **Q-A2. Who confirms a batch from the assistant, and how the page knows.** Decision 11 runs "the same UI" on the page and confirms in the chat; the batch answer has no `source` (`assistant_connection_id` is a column only). Decisions made on the page's checkboxes are not stored, so the chat cannot see them. Designed: the page can confirm too, and a second confirm is harmless. Needs `source` on the batch.
- **Q-A3. Owner on another member's batch.** Decision 11: only the creator sees the page, others 404. Decision 12: the owner reads any batch. Designed, the stricter reading: only the creator's batches are listed and opened, and another member's batch is **Not found**, even for the owner. The list needs `created_by` or a `mine` filter to do this, because the owner's `GET /invoice-imports` answers every batch of the company.
- **Q-A4. Rows after a partner is created.** `partner` and `partner_draft` are written at analysis. After `POST /partners`, does `GET` re-evaluate them for every row with that document, and does that change `analysis_sha256` (a 409 on the next confirm)? It should not. Designed: refetch and expect the new partner; a 409 is handled, but it would be a needless stop.
- **Q-A5. A PDF with a key already in the batch or the company.** The browser reads the key; `PATCH` requires number, issuer, date and total. What does a key-only PATCH do, and which `result_code` and item action do these rows have? Designed: row "Vai com o XML", no form.
- **Q-A6. Row vocabulary.** The sketch's `counts` has no `upgrade_available` or `conflicting_content`, and the confirm item has no `upgrade`, though Amendment 1 M8 adds them. There is no named code for a PDF awaiting fields (`counts.pdf_pending` only), nor for `valid_legacy_chain` in the row's `signature` list. And is `invalid` on `file` an HTTP 422 with no row (then not in the CSV) or a stored row (`refused`)? Decision 3 and the sketch read differently. Designed: both are handled; the text of zip-level refusals is the API's `message`.
- **Q-A7. What `GET /invoices` and `GET /invoices/{id}` add.** The note needs `source`, `signature`, `signature_kept_by` with a name, `signature_kept_at`, `protocol`, `company_role`, `link_suggestion`, and a duplicatas state (none, readable with count and sum, unreadable), plus the existing title, and the retention end with whether it has passed (11.5). The list needs `source` and `signature` for the row marks, and the retention end for the Remover text. None is in the sketch.
- **Q-A8. Partner draft from the note.** `title-draft` answers `partner_missing` with no draft, and the batch may be gone. Designed: "Cadastrar parceiro" opens the plain form with `retorno`, pre-filling only what the page has (`nome`, and the document must not go in the URL). Is a `partner_draft` on the note or on `title-draft` wanted?
- **Q-A9. `fields` has no `kind`.** A typed no-key PDF is kind `other`; does a member who types a key get `nfe`? Inferred: yes, by the key.
- **Q-A10. A hand attach that restores.** AC-38 has a message for it (`invoice-attach-form.md`), but `POST /invoices` as sketched says nothing. It needs a way to tell a restore from a new note, such as `restored: true` with the 201.

**For the frontend:** `AccessKeyInput` must accept letters in `features/fiscal` as it does in the attachments (Amendment 2 M9, AC-39).

**For Forja:** the `invoice_read_from_xml` message in the backend (`usecases/invoice/update.rs`, `docs/invoices.md`) changes to the text of AC-38.

**For the Maestro:** `system/inputs-documents-contacts.md` (7.11) and `system/patterns-form-steps.md` still describe the key as "44 digits". They were not in this delta's list; their wording should follow AC-39.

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
| 22, 36 | 5.4, 8.1, 11.5 |
| 33, 37 | 4.2, 8.1 |
| 35 | 5.5 |
| 38 | 4.2 (upgrade and refused content); `invoice.md`, `invoice-attach-form.md` |
| 39 | 5.3; `invoice.md`, `invoice-attach-form.md` |
| 25 | 11.3, 11.4 |
| 32 | both kinds; the screen has no variation |

## 16. Implementation handoff

**Responsible:** `frontend-dev` (`Owns: fiscal`) implements S6 (sections 2 to 9) and S7 (10 to 12), against the sketch with MSW. `frontend-qa` verifies: axe; keyboard; 320 × 800, 320 × 256, 768, 1440, dark; the overflow matrix of 9.2; every row of 4.2 and 6.2; both confirm paths and their errors. QA [Security] gates `pdfjs-dist` on S6 (ADR, Amendment 1 L3): extracted text only ever as React text, never `innerHTML`.

**Build order, so a slice can land alone:** the page with XML only (3, 4, 7, 8) · zip (4.4, 6.2) · PDF (5.3) · partner hand-off (5.6) · S7.

**No user validation was done.** This spec has not been run against any implementation; the API is a sketch.
