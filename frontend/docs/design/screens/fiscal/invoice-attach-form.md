# Anexar ou editar nota recebida

**Route:** `/fiscal/notas/anexar` (attach) and `/fiscal/notas/{id}/editar` (edit); both take `operacao`, `operacao_id`, and `retorno` (a relative path to go back to) · **Layout:** App · **Users:** the office clerk, with the supplier's XML or PDF in hand; the owner · **Permission to open:** owner or `invoice:create` (attach) and `invoice:update` (edit); the operation picker needs the read permission of the operation it lists (`purchase:read`, `input_purchase:read`, `freight:read`, or `sale:read`) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/fiscal/docs/invoices.md` (Invoice, Keeping a note issued elsewhere, Usecases: invoice attach, invoice update, Routes, Errors). Contract: `src/infra/http/invoice.rs` (`fiscal_invoice_attach`, `fiscal_invoice_update`). Patterns: `design-system.md` 3.5 (Form), 6.3, 6.12 (fiscal pickers), 6.17 (`FileInput`), 7.1, 7.6, 7.11, 9.

## Purpose

Keep a note the company did not issue: the producer's note on a purchase, the supplier's NF-e of the diesel, the carrier's CT-e of a freight, or a paper note. The user sends the XML, the PDF, or both, and may say which purchase, sale, freight, or purchase of supplies it belongs to. The producer issues the note of what he sells, and not every purchase has one, so the link is optional.

One job: **get the note into the list with as little typing as possible.** With the XML, the system reads everything from it, and the form asks only for the link. With only a PDF, the clerk types the few data of the note.

```mermaid
flowchart TD
    A["Arquivos"] --> B{"Escolheu o XML?"}
    B -->|"sim"| C["O sistema lê os dados do XML"]
    B -->|"só o PDF"| D["Digita: espécie, chave, número, emitente, data, total"]
    C --> E["Vínculo (opcional)"]
    D --> E
    E --> F["POST /invoices (multipart)"]
    F -->|"201"| G["Volta para a lista ou para a operação"]
    F -->|"409 chave já anexada"| H["Mensagem; abre a nota que já existe"]
    F -->|"422 o XML não confere ou não abre"| A
```

## Layout

Attach, with only a PDF chosen (desktop):

```
+------------------------------------------------------------------+
| Notas / Anexar nota recebida                                     |
| Anexar nota recebida                                             |
|                                                                  |
| Arquivos                                                         |
| Envie o XML, o PDF ou os dois. Com o XML, lemos os dados da      |
| nota sozinhos; só com o PDF, você digita.                        |
| XML da nota (opcional)                                           |
| [ Escolher arquivo ]  Nenhum arquivo escolhido                   |
| PDF da nota (opcional)                                           |
| [ Escolher arquivo ]  nf-4821.pdf  (310 KB)               [x]    |
| ---------------------------------------------------------------- |
| Dados da nota                          (only without an XML)     |
| Espécie                                                          |
| (•) NF-e   ( ) CT-e   ( ) Outra                                  |
| Chave de acesso                                                  |
| [______________________________________________]                |
| Número                         Série (opcional)                  |
| [ 4821 ]                       [ 1 ]                             |
| Nome de quem emitiu                                              |
| [Agro Insumos Ltda_________________________________]            |
| CPF ou CNPJ de quem emitiu     CPF ou CNPJ do destinatário (opcional) |
| [98.765.432/0001-10]           [______________________]          |
| Data da nota                   Valor total                       |
| [14/10/2026]                   [R$ 21.960,00]                    |
| ---------------------------------------------------------------- |
| A que a nota se refere (opcional)                                |
| [ Compra de insumos v ]  [ Compra de Agro Insumos, 10/10 v ]     |
|                                                                  |
|                         [ Cancelar ] [ Anexar nota ]             |
+------------------------------------------------------------------+
```

`max-w-2xl`. With an XML chosen, the section "Dados da nota" is replaced by the line "Vamos ler os dados da nota no XML. Se houver diferença com o que está no sistema, avisamos." — it shows no field. The attach route opened from an operation (the purchase's page, for example) starts with the link already chosen and shown as text ("Compra de Soja · Ana · 12/10/2026") with the link "Trocar".

Edit mode (`/fiscal/notas/{id}/editar`): the title is "Editar a nota {número}"; the files are listed read-only with their download buttons and the line "Os arquivos não mudam. Para incluir ou confirmar o XML, use Importar notas. Se é a nota errada, remova-a e anexe a certa." (AC-38; "Importar notas" is a link to `/fiscal/importar`, and its sentence shows only on an NF-e, the one kind the import takes, and to who may import: the owner, `invoice:create`, or `invoice_import:create`); the section "Dados da nota" appears only when the note has no XML (the module lets the typed fields change only then); the link is editable, except as said below. Opened with `operacao` and `operacao_id` (from the attach form, when the note is already in the system), a note without a link starts with that record chosen, as text with "Trocar", and the `Alert` info "Salve para ligar esta nota à compra." ("ao frete", "à venda") while it is the one chosen and was found; saving and canceling go to `retorno`. A note that has a link ignores the address. With `operacao` alone ("Ligar a uma compra já registrada", on the note's page) the form starts on that kind, with no record chosen, for who may read its records.

**A note with a purchase opened from it** (`docs/product/features/note-to-purchase.md`, AC-42 and AC-47) has its link fixed until that purchase is canceled. The section is "A que se refere": "Compra de 28/10/2026", "Ver a compra", and "Esta nota já tem uma compra. Para usar a nota de novo, estorne a compra." One of supplies (#184) reads "Compra de insumos de 12/11/2026", and who can't undo it reads "peça a quem pode estornar a compra" at the end. The address is ignored. When the note isn't linked to that purchase (the link didn't arrive), the `Alert` says "Salve para ligar esta nota à compra." and saving links it. The link to a purchase made by hand stays editable here, and the server decides.

Phone (360 px): one column, every field full width at 44 px; the pairs stack; `FormActions` is the sticky bottom bar.

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `FileInput` (6.17), `RadioGroup`, `Input`, `AccessKeyInput` (7.11), `DocumentInput`, `DateInput`, `MoneyInput`, `OperationPicker` (6.12, fiscal pickers), `FormActions`, `Alert`, `Skeleton`, `Spinner`, `ConfirmDialog` (`simple`, leaving a dirty form).

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| XML da nota (opcional) | `FileInput`, `accept=".xml"`, up to 1 MB | one of XML or PDF | empty | "Envie o XML, o PDF ou os dois." · "Use o arquivo XML da nota, com final .xml." · "O XML passa de 1 MB. Escolha um arquivo menor." | `xml` (multipart) |
| PDF da nota (opcional) | `FileInput`, `accept=".pdf"`, up to 5 MB | one of XML or PDF | empty | "Use o arquivo PDF da nota, com final .pdf." · "O PDF passa de 5 MB. Escolha um arquivo menor." | `pdf` (multipart) |
| Espécie | `RadioGroup`: NF-e (`nfe`), CT-e (`cte`), Outra (`other`); only without an XML | yes | NF-e | "Escolha a espécie da nota." | `kind` |
| Chave de acesso | `AccessKeyInput` (7.11): 44 characters, which may include letters, shown in groups of four; only without an XML; "(opcional)" when the species is Outra | yes for NF-e and CT-e | empty | "Informe a chave de acesso." · "A chave de acesso tem 44 caracteres." · "Chave de acesso inválida. Confira os caracteres." (the check digit of the module's rule) | `access_key` |
| Número | text, `inputMode="numeric"`; only without an XML | yes | empty | "Informe o número da nota." | `number` |
| Série (opcional) | text, `max-w-32`; only without an XML | no | empty | — | `series` |
| Nome de quem emitiu | text; only without an XML | yes | empty | "Informe o nome de quem emitiu a nota." | `issuer_name` |
| CPF ou CNPJ de quem emitiu | `DocumentInput` (7.6); only without an XML | yes | empty | the messages of 7.6 | `issuer_document` |
| CPF ou CNPJ do destinatário (opcional) | `DocumentInput` | no | empty | the messages of 7.6 | `recipient_document` |
| Data da nota | `DateInput` (7.5) | yes | empty | "Informe uma data." · "Data inválida. Use dd/mm/aaaa." | `issued_on` (`yyyy-MM-dd`; the API's own message for another format is "Data inválida. Use aaaa-mm-dd.", which the form never triggers) |
| Valor total | `MoneyInput` (7.1) | yes | empty | "Informe o valor total." · "Informe um valor maior que zero." | `total`: the cents as a whole number written as text, because the part is multipart (the API's own message for a non-integer is "Informe o valor total em centavos."; the form never sends one) |
| A que a nota se refere (opcional) | `OperationPicker`: a `Select` of the kind ("Sem vínculo", "Compra de grão", "Compra de insumos", "Frete", "Venda") and, after it, a combobox of the records of that kind | no | "Sem vínculo", or the operation of the URL | "Escolha a que a nota se refere, ou deixe sem vínculo." (when the kind is chosen and the record is not) | `operation` and `operation_id` |

- **With an XML,** none of the typed fields is sent. The module reads the note from the XML and, if the user also sent fields, they must match; the form sends no fields, so the XML is the only source. An XML the module cannot read (not an NF-e or CT-e, too deeply nested, with a document type declaration, or with open markup) comes back as a 422 `invalid` on `xml`, shown under the XML field.
- **The request** is `multipart/form-data` with only these parts, named as the API names them: `xml`, `pdf`, `kind`, `access_key`, `number`, `series`, `issuer_name`, `issuer_document`, `recipient_document`, `issued_on`, `total`, `operation`, and `operation_id`. A part that is empty is left out; any other part, or a malformed `operation_id`, is a 400. With only a PDF, `kind`, `number`, `issuer_name`, `issuer_document`, `issued_on`, and `total` are required, and `access_key` for an NF-e or a CT-e.
- **The access key is checked** with the module's rule (44 characters, `[0-9]{6}[0-9A-Z]{12}[0-9]{26}`; the last is a check digit, modulo 11 of the first 43, each valued at its ASCII code minus 48; ADR 0018 Amendment 2 M9), so a typo is found before sending. A paste with spaces or dots is accepted and cleaned, and lower case becomes upper case.
- **Dates and totals** of a typed note are the note's own, not today's.
- **The link** can point to a sale too, as the module allows; the picker lists the four kinds it accepts.

## A removed key (`POST /invoices`, ADR 0018 Amendment 3)

Attaching a key that belongs to a removed note **restores that note** (AC-38), in one transaction; there is no second record. The form looks the same until the answer.

| Sent in the form | The note has | What happens |
|---|---|---|
| XML | an XML with the same signed digest | the note keeps its file |
| XML | an XML with a different signed digest | 409 `conflicting_content`; nothing is restored (the error below) |
| XML | no XML | added; fields re-read from it and locked. A signature that does not verify needs the checkbox below, otherwise 422 `signature_not_verified` and nothing is restored |
| PDF | a PDF | the note keeps its PDF (U-3) |
| PDF | no PDF | added |
| Typed fields | any | ignored: changing them is "Editar" |
| The link | no purchase, or a canceled one: removal took any other link away | applied, with the checks of an edit (`invoice_has_title` and the rest show as in an edit). A refused link fails the request and nothing is restored |
| The link, or none | a purchase not canceled | the note comes back linked to that purchase; another link is refused (`invoice_has_purchase`) and nothing is restored |

**Success (200, `restored: true`): the notice stays until it is closed.** A toast would vanish with lines the member must read, and the destination may be any operation's page, so the form opens **`RestoredNoteDialog`** instead: a `Dialog` (`sm:max-w-lg`, `grid-cols-[minmax(0,1fr)]`) that the form owns. It is used for every restore, so there is one path.

- **Title:** "Nota restaurada". **Text:** the lines below, in this order, tied to the dialog with `aria-describedby`; opening it announces them.
- **Buttons:** "Ver a nota" (`default`), only with `invoice:read`. With `retorno`, "Voltar" (`outline`) comes before it and goes there. With neither, "Fechar" (`outline`). **Esc and `X` go where the form would have gone:** `retorno`, or the note. Without `invoice:read` and without `retorno`, every way of closing leaves the member on the form, already empty, with the focus on "XML da nota". A press outside does nothing. Focus starts on the first button.
- The note is already saved: the leave guard is off, the window covers the form, and pressing again is impossible. Who left the form before the answer sees only the first line, as a success toast.

| Line (AC-38) | Shown when |
|---|---|
| "A nota {número} estava removida e voltou para a lista com os arquivos que já tinha." | always, when no file was added |
| "A nota {número} estava removida e voltou para a lista." | always, when a file was added |
| "O PDF enviado foi adicionado à nota." | a PDF was sent and `pdf` is not in `ignored` |
| "O XML enviado foi adicionado à nota, e os dados agora vêm dele." | an XML was sent and `xml` is not in `ignored` |
| "O XML enviado tem o mesmo conteúdo do que a nota já tinha." | `xml` in `ignored` |
| "O PDF enviado não foi usado: a nota continua com o PDF que já tinha." | `pdf` in `ignored` |
| "Os dados digitados não foram usados. Para mudá-los, use Editar." | `fields` in `ignored`, and the note has no XML |
| "Os dados digitados não foram usados: os dados desta nota vêm do XML." | `fields` in `ignored`, and the note has an XML. The answer's `files` come empty, so the form reads the note before it opens the window |
| "Os dados digitados não foram usados." | `fields` in `ignored`, and the note couldn't be read, or the member can't read notes |
| "Ela voltou sem vínculo." | the note in the answer has no link, whether or not it ever had one |
| "Esta nota estava removida e voltou para a lista." | in place of the first line, when the answer has only the note's `id` (the member can't read notes, and what was sent differs from the note). Only the neutral line about typed data may follow it |

**A signature that does not verify** (422 `signature_not_verified` on `xml`): under the XML field, the verdict's text of AC-35, which is the error's `message` (`reason` carries the verdict's code; addition 4), then the checkbox "Manter esta nota marcada como “Assinatura não verificada”" with the help "Só anexe se você conhece quem enviou o arquivo." It goes as `keep_unverified_signature=true` on the next submit. Nothing is restored until then. The verdict's text and the checkbox stay while that file is the one chosen, also after "Continuar" and back; another file takes both away, and the choice never goes to the draft.

## The operation picker

`OperationPicker` (local to `features/fiscal`, 6.12) reads the operation lists through the API; it does not import the finance feature.

- The kind chooses the list: `GET /purchases`, `GET /input-purchases`, `GET /freights`, or `GET /sales`, newest first. The combobox loads the 50 newest and filters them on the screen by what the person types (the partner's name, the product); under the options, "Mostrando as 50 mais recentes. Digite para filtrar." The lists have no search (Q54).
- Each option shows the operation and its partner ("Compra de Soja · Ana"), and below, in `text-muted-foreground`, the date and the value ("12/10/2026 · R$ 21.960,00").
- A canceled or undone purchase, purchase of supplies or sale is not offered for a new link. The one a note is already linked to still shows, marked at the end ("Compra de Soja · Ana · Cancelada", or "· Desfeita"), so the person sees that the link has to change. A removed freight is in none of the server's answers.
- Nothing found: "Nenhum registro encontrado nas 50 mais recentes. Abra a compra e anexe a nota por lá." ("Abra o frete…", "Abra a venda…"). The page of a purchase, a purchase of supplies, a freight and a sale has the button "Anexar nota" (`issue-invoice-dialog.md`, the block "Notas fiscais"), which opens this form with the link already set.
- The group is a `fieldset` whose legend is "A que a nota se refere" (with "(opcional)" in the field table above); the kind `Select` starts on "Sem vínculo". The combobox of the records has the placeholder "Escolha a compra", "Escolha a compra de insumos", "Escolha o frete", or "Escolha a venda" (by the kind), the search label "Buscar registro" (hidden), and the count "1 registro" or "{n} registros", announced politely (6.12). A preset link shows as text with the button "Trocar"; when its record isn't found, the text says so (below).
- **A purchase that already has a received note** shows a `WarningNote` under the picker (`role="status"`), also when it came in the address: "Esta compra já tem a nota 4820. Se esta é de outra carga, pode ligar também." Two or three: "as notas 4820 e 4819"; more: "4 notas". It only warns: saving goes on, because a purchase delivered in loads has a note for each. From `GET /invoices?operation=purchase&operation_id=&direction=received`, only with `invoice:read`; nothing while it loads or fails, for the purchase the note is already linked to, or for another kind. It isn't read again while saving, so it never counts the note just saved.
- Without permission to read the list of that kind: "Você não tem permissão para ver {as compras / as compras de insumos / os fretes / as vendas}." and the kind stays on "Sem vínculo".

## Actions

| Action | What it does | Call |
|---|---|---|
| Anexar nota (submit; Enter) | sends the files and the fields as `multipart/form-data`. On 201 (`restored: false`): toast "Nota anexada.". On 200 (`restored: true`, a removed key): see "A removed key" above. Either way, after the notice when there is one, the user goes to `retorno` (the operation's page) or, without it, to the note (`/fiscal/notas/{id}`). **Who can't read notes** (only "Importar notas recebidas", for example) and has no `retorno` stays: the form empties and goes back to its first step, ready for the next note | `POST /invoices` (`fiscal_invoice_attach`) |
| Salvar (edit) | sends only what changed since the form was filled in, whatever was read behind it: the link (`operation` and `operation_id`; `null` for both unlinks it), with `expected_operation_id`, the link the form showed, and, without an XML, the typed fields (`kind`, `access_key`, `number`, `series`, `issuer_name`, `issuer_document`, `recipient_document`, `issued_on`, `total`). Toast "Alterações salvas." and back to the note | `PATCH /invoices/{id}` (`fiscal_invoice_update`); any other field is a 400 |
| Trocar (the preset link) | turns the text back into the picker | none |
| Cancelar | back to `retorno` or to the list (without `invoice:read`, to `/fiscal/importar`, and "Notas" in the breadcrumb isn't a link); a dirty form asks "Descartar as alterações?" (6.3) | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit, or an operation in the URL) | the real title; the form's skeleton blocks; the preset link shows a `Skeleton` |
| Submitting | "Anexando…" or "Salvando…" on the button, the form disabled (a 1 MB XML and a 5 MB PDF can take a few seconds) |
| 422 `invalid` | the API's message under the field in `field` (`xml`, `access_key`, `number`...); a field not in the form goes to an `Alert` at the top |
| 409 `conflict` (the access key is already attached, or on an edit the note changed at the same time) | the module answers the kernel's generic `conflict` here, with no specific code and without the id of the note that exists. On attaching, always the screen's text, never the API's general one, under "Chave de acesso" when typed, or in an `Alert` at the top of the last step when it came from the XML, while the file and the link are still the ones sent. With `invoice:read` the screen looks for the note (`GET /invoices?document=&from=&to=` with who issued it and its day, read from the XML or typed, and the one with the same key): "A nota 4821 já está no sistema, sem vínculo." with the link "Ligar à compra" ("Ligar ao frete", "Ligar à venda") to its edit form with that record chosen; ", ligada a esta compra." or ", ligada a outro registro." with "Abrir a nota 4821"; without a record chosen, or without `invoice:update` (plus "Peça a quem pode editar notas para ligar à compra."), also "Abrir a nota 4821". Not found, or without `invoice:read`: "Esta nota já está no sistema. Abra a nota na lista e use “Editar” para ligar à compra." ("a uma compra, venda ou frete" when none was chosen) with the link "Procurar na lista de notas" (`/fiscal/notas`), or, for who can't edit notes, "Esta nota já está no sistema. Peça a quem pode editar notas para ligar à compra.". On an edit, also when somebody else linked or unlinked the note ("Esta nota já foi ligada. Atualize para ver."), the `Alert` has the API's message, takes the focus and has "Atualizar", which fills the form in again |
| The record of the address isn't found (removed, of another company, or a wrong address) | in place of its text, "Não encontramos esta compra nesta companhia." ("este frete", "esta venda"), before anything is sent; "Trocar" opens the picker with no record chosen |
| 404 `not_found` (the operation was removed) | the API answers with no `field`: an `Alert` at the top with the API's message, and the picker is refreshed (section 9) |
| 409 `conflicting_content` on `xml` (a removed key whose XML differs) | under the XML field: "Conteúdo diferente da nota removida com esta chave. A nota não foi restaurada." (AC-38). The form stays |
| 422 `signature_not_verified` on `xml` | under the XML field: the verdict's text and the checkbox of "A removed key" above. Nothing is restored until it is checked and sent again |
| 422 `invoice_has_purchase` on attaching (a removed note whose purchase still stands, sent with another link) | `Alert` destructive at the top of the last step with the API's message; nothing is restored |
| 422 `invoice_has_purchase` on saving a change (somebody registered a purchase from the note meanwhile) | `Alert` destructive at the top with the API's message and "Atualizar", which reads the note again and shows that purchase |
| 422 `invoice_read_from_xml` ("Os dados desta nota vieram do XML e não mudam. Se é a nota errada, remova-a e anexe a certa.", AC-38) and `invoice_issued` | `Alert` destructive at the top with the API's message; not expected, since the form shows no typed field for a note with an XML and redirects an issued note |
| Lost answer (no response, a timeout, a 5xx, on attaching) | `Alert` destructive at the top of the last step, focused: "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; what was typed and the chosen files stay |
| Already attached (200 with `restored: false`), in the form that lost the answer | info toast "Este registro já tinha sido salvo. Nada foi duplicado.", then as a success |
| Already attached in any other case, 422 `idempotency_key_reused`, `idempotency_record_removed` | `Alert` destructive with "Este registro já tinha sido salvo. Nada foi duplicado." or the API's message; under it, the link "Ver notas", in another tab (only with `invoice:read`), and the button "Registrar outro"; what was typed stays |
| 502 `gateway_error` on saving a change | toast with the API's message; the person tries again |
| Not found (edit) | `Not found` state (6.7): "Voltar para notas" |
| Read-only (edit without `invoice:update`) | the files as fixed text, the fields as `LabeledValue`s (the link is labelled "A que a nota se refere"), the `Alert` info "Você pode ver estes dados, mas não pode alterá-los.", and one `outline` button "Voltar" (to the note; full width on a phone) in place of the form's buttons |
| An issued note in the edit route | the page redirects to the note: only a received note is edited |
| No permission | `ForbiddenState` |
| Network failure on saving a change | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays, and the chosen files too |
| Success | the toasts above; none when the company was changed while the note was being sent, since the form is then empty and of the other company |

## Responsive

360 px as above. The file buttons are full width at 44 px; the species options stack at 44 px; the picker's combobox opens as a bottom `Sheet` (6.12).

## Accessibility

- Every field has a visible label; the two file fields explain the "one of them" rule in the section's text, tied with `aria-describedby`. The chosen files are announced politely.
- When the XML is chosen or cleared, the section "Dados da nota" appears or goes away, and a polite status says "Campos da nota mostrados" or "Campos da nota ocultos".
- The access key's error names the digit count and is not color alone. Focus goes to the first invalid control on submit.

## Acceptance criteria covered

None (no feature spec). Derived from the module: the user uploads the XML, the PDF, or both (up to 1 MB and 5 MB); with an XML the fields are read from it, with only a PDF the user types them; a link to a purchase, a sale, a freight, or a purchase of supplies is optional and checked by the module; a repeated access key is a conflict; only a received note is updated, and only its link and, with no XML, its typed fields.

## When the form is converted to steps (6.20)

With only a PDF the form has 12 questions (the two files, nine typed fields, and the link), so **attaching a note is a step form** with `StepForm` (`components/shared/step-form.tsx`); with an XML it is 2 steps, because the module reads everything from it. Editing a received note stays one page with sections. The form values are those of `invoice-attach-schema.ts` (`xml`, `pdf`, `kind`, `access_key`, `number`, `series`, `issuer_name`, `issuer_document`, `recipient_document`, `issued_on`, `total`, `operation`, `operation_id`). A step's `title` is written **without** "(opcional)": the component adds it for `optional`.

| # | `id` | `title` | `fields` | `appliesWhen` | `optional` | `sensitive` | What the step shows |
|---|---|---|---|---|---|---|---|
| 1 | `arquivos` | Arquivos | `xml`, `pdf` | always | no | `xml` (`file`, "XML da nota"), `pdf` (`file`, "PDF da nota") | the two `FileInput`s and the line that explains them; the rule "one of the two" is the error of `xml` ("Envie o XML, o PDF ou os dois.") |
| 2 | `nota` | A nota | `kind`, `access_key`, `number`, `series` | no XML chosen: `!(xml is a File or an invalid file)` | no | `access_key` ("Chave de acesso": positions 7 to 20 hold the issuer's CNPJ or CPF) | "Espécie" (NF-e is the default), "Chave de acesso" ("(opcional)" when the species is Outra), "Número", "Série (opcional)" |
| 3 | `emitente` | Emitente e valor | `issuer_name`, `issuer_document`, `recipient_document`, `issued_on`, `total` | the same as step 2 | no | `issuer_document` ("CPF ou CNPJ de quem emitiu"), `recipient_document` ("CPF ou CNPJ do destinatário") | "Nome de quem emitiu", "CPF ou CNPJ de quem emitiu", "CPF ou CNPJ do destinatário (opcional)", "Data da nota", "Valor total" |
| 4 | `vinculo` | A que se refere | `operation`, `operation_id` | always | **yes** | none | the `OperationPicker` (6.12); a link that came with the URL is shown as text with "Trocar" |

- **An XML chosen or cleared in step 1 changes the list** (steps 2 and 3 appear or go away, and the component says "Agora são {n} etapas."), replacing the polite status "Campos da nota mostrados / ocultos" of the page version. An XML the browser cannot accept (wrong type, too large) is still an XML chosen: it drops steps 2 and 3 and shows its error under the file, as the schema already treats it.
- **Props.** `mode="steps"`, `formId="nota-recebida"`, `draftVersion=1`, `submitLabel="Anexar nota"`, `pendingLabel="Anexando…"`, no `review` (nothing is worked out from the answers), no `another`. `hasPreset` is true when the URL carries `operacao` or `operacao_id` (a link from a purchase, a sale, a freight, or a purchase of supplies); `retorno` is only where to go back to and does not count.
- **Opening.** The files are empty, so step 1 fails and the form opens on it, with or without a preset. A restored draft says "Por segurança, não guardamos os arquivos. Escolha de novo." (the component's text), and "Por segurança, não guardamos: Chave de acesso, CPF ou CNPJ de quem emitiu, CPF ou CNPJ do destinatário. Preencha de novo." when those had a value (only the ones that had one are named, in the order of the steps).
- **Sensitive:** the two files, the access key, and the two documents above. The access key is out of the draft because its positions 7 to 20 are the CNPJ or CPF of whoever issued the note; a restored draft asks for it again in step 2 (the `sensitive` entry is `{ name: "access_key", label: "Chave de acesso" }`). The number, the series, the name of the issuer, the date, the total, and the link are kept.
- **`apiErrors`.** A 422 `invalid` goes to the field the API names (`xml`, `access_key`, `number`, and the rest keep the names of the form), so the form goes back to its step. `conflict` (an access key already attached) goes to `access_key` when the note was typed (step 2), and to `"alert"` when it came from the XML, where the screen's own `Alert` with its link is rendered at the top of the last step (`vinculo`, or `arquivos` for who only imports and has no other); build the options from whether an XML is chosen, as the page does today. `conflicting_content` and `signature_not_verified` go to `xml` (step 1). `not_found` (the operation was removed; the picker is refreshed), `invoice_has_purchase`, `invoice_read_from_xml`, and `invoice_issued` are `"alert"`, and `REGISTER_KEY_ERRORS` says the rest (a 5xx on attaching is a lost answer). The screen's own top `Alert` (the duplicate, with its link or its "Atualizar") is rendered at the top of the last step, because a save happens only there.
- **Edit (`/fiscal/notas/{id}/editar`)**: `mode="page"` with sections "Arquivos" (read-only: the files listed with "Baixar XML" and "Baixar PDF" and the line of the edit mode above; `fields: []`), "A nota" and "Emitente e valor" (only when the note has no XML: `appliesWhen: !note.xml`, since the module lets the typed fields change only then), and "A que se refere (opcional)". The buttons are "Cancelar" and "Salvar", sending only what changed, as today. No draft in page mode. The redirect of an issued note and the read-only view do not change.

## Open points

- The finance lists have no search (confirmed by the API as built), so the picker filters the 50 newest on the screen (Q54, answered B).
- Reading the XML in the browser to show the data before sending would help the clerk check it, and it is left out on purpose: the module is the one that reads it.
