# Um documento emitido (the detail of an issued document, and where an issue ends)

**Route:** `/formularios/emitidos/{id}` (`?emitida=1` right after issuing) · the same route as `issued-form.md`: the issued record's kind (`document`) decides which of the two screens renders · **Layout:** App, Detail template (3.5) · **Users:** whoever issued it, the clerk who matches the signed paper, the owner · **Permission to open:** `printable_form:read` (AC-67: reading an issued document needs nothing more), or `printable_form:issue` for the documents the member issued himself (`index.md`, "Issue without read") · **Actions:** none that write; "Emitir outro documento" needs `printable_form:issue` · **Company kinds:** both · **Phone:** yes (360 px) · **Slice 1**

Rules: `docs/product/features/printable-forms.md` v6: AC-31, AC-32, AC-62, AC-63, AC-66, AC-67, AC-69, M-8, M-10. Patterns: `issued-form.md` (**the model; this file lists what differs**), `index.md` (PDF, rule 2), `design-system.md` 3.5, 6.8, 7.2, 7.4, 10.

## Purpose

Show an issued document as it was printed (read-only), reprint the very same paper, and, right after issuing, hand the person the print. The document is immutable (M-8, AC-32): nothing here edits, cancels, or deletes it, and it **never changes when the contract, the partner or the company change**.

## Layout

```
+---------------------------------------------------------------------------------+
| Fichas e formulários / Formulários emitidos / Nº 0001                           |
| Contrato de compra de grãos · Nº 0001      [ Imprimir ] [ Baixar PDF ]          |
| [Documento] [Versão 2]                                                          |
|                                                                                 |
| [ok] Documento Nº 0001 emitido.   (only right after issuing)                    |
|      Imprima agora ou baixe o PDF. O número já é deste documento.               |
|      Emitir outro documento · Ver todos os documentos                           |
|                                                                                 |
| Emissão                                                                         |
|   Modelo         Contrato de compra de grãos (nome na emissão)                  |
|   Versão         2                                                              |
|   Emitido em     21/12/2026 14:30                                               |
|   Emitido por    Maria Souza                                                    |
|   Arquivo        PDF, 3 páginas, 84 KB                                          |
|                                                                                 |
| Dados do documento                                                              |
|   Origem         Contrato de compra                                             |
|   Registro       Contrato 004/2026 · João da Silva                              |
|                                                                                 |
| Valores impressos                                                               |
|   Contrato › Número                       004/2026                              |
|   Vendedor › Nome                         João da Silva                         |
|   Vendedor › CPF/CNPJ                     529.982.247-25                        |
|   Vendedor › Inscrição estadual           em branco no cadastro                 |
|   ...                                                                           |
| Campos livres                                                                   |
|   Local de entrega                        Armazém 3, Rio Verde                  |
|   Observações                             —                                     |
|                                                                                 |
| Documentos emitidos não mudam. Se o contrato ou o cadastro mudar, emita de      |
| novo para imprimir os dados novos.                                              |
+---------------------------------------------------------------------------------+
```

`max-w-3xl`. Phone: "Imprimir" (primary, full width, 44 px), then "Baixar PDF" under it; the `dl`s are one column; the "Valores impressos" list is a single column of label above value. **The page does not draw the pages** (the stored PDF is the proof; "Imprimir" and "Baixar PDF" open it), as `issued-form.md`; no inline PDF in slice 1 (ruling of 2026-12-21; the API serves only the attachment).

## What is shown

**Header:** title "{template_name} · Nº 0001" (the name kept at issue, AC-50); badges `outline` "Documento" (`FileText`) and "Versão {n}". There is **no** "Duplicado da Nº {n}" and no "Duplicar" (fichas only; "Emitir de novo" comes in slice 2).

**Emissão** (`LabeledValue`s): Modelo (the name at issue), Versão, Emitido em (`dd/MM/yyyy HH:mm`, Brasília, 7.4), Emitido por ("—" when null), Arquivo ("PDF, {n} páginas, {tamanho}", `FileSize`).

**Dados do documento:**

| Row | Content |
|---|---|
| Origem | the data source by its name: "Nenhum registro", "Um parceiro (Produtor)" with the role, "Contrato de compra", "Contrato de venda" |
| Registro | **as kept at issue**: "Contrato 004/2026 · João da Silva" or "Contrato sem número · João da Silva" or the partner's name; with `contract:read` (or `partner:read`) and the record still existing, the text is followed by the link "Abrir o contrato" / "Abrir o parceiro" (`link` button, new tab). Without the permission or when the record is gone it is plain text. The link opens the **current** register, which may differ from the paper; the line under it says so: "O cadastro pode ter mudado depois da emissão." (`text-muted-foreground`) |

**Valores impressos** (the snapshot, M-8): a `dl` of every variable the text used, grouped by its group with an `h3` ("Empresa", "Vendedor", "Contrato", "Data", "Documento"), the label as the picker shows it and the value **as printed** (money, quantities, dates as AC-60 formats them: the server's text, never reformatted by the screen). A value that printed a line to write on reads "em branco no cadastro" in `text-muted-foreground` with an icon `Minus` (not "—": a dash means "not applicable"); a variable that did not apply (no premium, no broker) is not listed. The list is `document_values.variables` (`{ key: { group, label, text } }`; `text: null` means it printed blank); free fields are `document_values.free_fields` (`{ id: { label, type, value, text } }`); the record is `document_values.record` (`{ source, id, label }`); the text clauses are not repeated (the PDF is the document). A document with no variable shows no such section.

**Campos livres:** each free field's label and the value as typed ("Valor em R$" "R$ 118,50", "Número" "350,5" with its decimals, "Data" `dd/MM/yyyy`, long text with line breaks kept); an empty one "—" with the hidden "não informado".

**The line at the end:** "Documentos emitidos não mudam. Se o contrato ou o cadastro mudar, emita de novo para imprimir os dados novos." (`text-sm text-muted-foreground`).

Personal data (the partner's name, CPF/CNPJ, IE, address, phone; the broker; every free field) appears **only here and in the PDF** (AC-69): never in a toast, the `<title>`'s dynamic part beyond the template's name and the number, or the URL.

## After "Emitir" (`?emitida=1`)

`Alert` `success` (`role="status"`, `CheckCircle2`): title "Documento Nº 0001 emitido.", text "Imprima agora ou baixe o PDF. O número já é deste documento.", the links "Emitir outro documento" (to `/formularios/modelos/{template_id}/emitir`, empty, with `printable_form:issue`; when the data source is a contract, **the same contract is not preselected**: the next paper is another contract) and "Ver todos os documentos" (to `/formularios/emitidos`). **"Imprimir" takes the focus**; the parameter is removed from the URL after the first render (`replace`). When the issue was started from a contract's "Imprimir contrato", one more link is offered: "Voltar ao contrato" (to `/comercial/contratos/{contract_id}`, with `contract:read`).

The print button is **"Imprimir"** right after issuing and **"Reimprimir"** on every later visit (as `issued-form.md` and AC-34); its description is "Imprime o mesmo arquivo da emissão." The fallback when the browser blocks printing is `index.md`'s rule 2, including the line "Na janela de impressão, escolha papel A4 e tamanho real (100%)." beside the button on desktop.

## Actions and calls

| Action | Call |
|---|---|
| Open | `GET /printable-forms/issued/{id}` (`printable_forms_issued_get`) with `document_values`; no call to the template's version is needed (the values are self-describing) |
| Imprimir / Reimprimir | `GET /printable-forms/issued/{id}/pdf` (the stored file, byte-identical, AC-63), "Preparando…" |
| Baixar PDF | the same, saves with the `Content-Disposition` name (`{nome-do-modelo}-0001.pdf`), "Baixando…", then "Arquivo baixado." |
| Emitir outro documento, Ver todos os documentos, Voltar ao contrato | navigate |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | `Skeleton` of the header and the sections |
| Loaded | as in the layout |
| The values don't load | `Alert` `warning` in "Valores impressos": "Não foi possível mostrar os valores. Você ainda pode imprimir e baixar o PDF." with "Tentar de novo" (the buttons work) |
| The PDF doesn't load | toast with the API's message; 404 "Este documento não existe mais." (ruling of 2026-12-21) |
| Another company's, unknown, or (without `printable_form:read`) issued by someone else | `Not found`, "Este documento não existe mais.", "Voltar para Formulários emitidos" |
| No permission | `ForbiddenState` |
| Template archived | "Imprimir" and "Baixar PDF" work (AC-4); "Emitir outro documento" is disabled with the visible reason "Este modelo está arquivado. Reative-o para emitir." (the API's text for documents) |
| Right after issuing | the success `Alert` |

## Responsive and accessibility

- Below 768 px: one column; below 360 px the buttons stack. The success `Alert` is the first thing on the screen.
- `h1` "{nome} · Nº 0001" (`<title>` the same plus " · {APP_NAME}"); "Emissão", "Dados do documento", "Valores impressos" and "Campos livres" are `h2`; the groups of values `h3`. The `dl`s are real description lists.
- The success `Alert` is `role="status"`; focus goes to "Imprimir", whose description includes the first sentence. "em branco no cadastro" is a word with an icon. Links that open another tab say so in their names ("Abrir o contrato (abre em outra aba)").
- Targets 44 px on phones; reduced motion: nothing animates.

## Acceptance criteria covered

AC-31 (reprint is the stored file), AC-32 (no edit, delete, cancel, no mark), AC-62 (the end of the issue: "Imprimir", "Baixar PDF"), AC-63 (frozen: the values and the PDF as printed), AC-66 (opening one: data source, the record as printed, the free fields, "Reimprimir", "Baixar PDF"), AC-67 (`printable_form:read` only), AC-69 (personal data only here and in the PDF), M-8, M-10.
