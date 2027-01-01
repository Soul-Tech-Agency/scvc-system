# Documentos das contas (anexos em contas a pagar e a receber)

**Routes:** none of its own. A section **"Documentos"** on `/financeiro/contas-a-pagar/{id}` and `/financeiro/contas-a-receber/{id}` (`title.md`), a "Comprovante" part of the **Dar baixa** dialog (`settlement-dialog.md`), a column and three filters on `/financeiro/contas-a-pagar` and `/financeiro/contas-a-receber` (`titles.md`) · **Layout:** App · **Users:** the financial clerk (attaches the paperwork, the proof of each baixa), the owner (what is missing, what does not match) · **Permission:** see "Permissions" · **Company kinds:** farm and grain merchant · Desktop first, works at 360 px, dark

Feature: `docs/product/features/document-attachments.md` (AC-1 to AC-60; build/po-payment-receipts @ 97d7c914). Architecture: ADR 0016, accepted (`docs/adr/0016-document-attachments.md`, build/arch-attachments @ 50a7cbb3, through Amendment 6 and Erratum 1): its API sketch is the contract for every call below, and section 12 lists what is still missing. Patterns: `design-system.md` 6.2, 6.4, 6.5, 6.9, 6.12, 6.17 (`FileInput`, documents variant), 6.18 (viewing a file), 6.26/6.26a (filters), 7.1, 7.5, 7.6, 7.11 (`AccessKeyInput`), 9. Words: **conta** (account to pay or receive), **baixa** (settlement), **documento** (file + type + fields), **comprovante** (receipt of a baixa).

## Purpose

A conta can carry its paperwork (nota fiscal, boleto, notinha, contrato, pedido) and each baixa its proof (comprovante de pagamento, recibo). A document is **a file plus a type plus typed fields**, so the lists can answer "which paid contas have no comprovante?", "which comprovantes do not match what was paid?". One file may serve several contas or baixas (one PIX that paid five contas), stored once.

Nothing here blocks money: a conta is paid with or without documents (out of scope: mandatory attachment). Indicators are **derived** from the data, shown as words with an icon, never stored and never color alone.

```mermaid
flowchart TD
    A["Página da conta, seção Documentos"] -->|"Anexar documento"| D["Dialog: arquivo, tipo, campos, vínculos"]
    B["Linha da baixa: Anexar comprovante"] -->|"mesmo diálogo, tipos de comprovante"| D
    C["Dar baixa: parte Comprovante"] -->|"baixa salva, depois envia"| E["POST /settlements, depois POST /documents"]
    E -->|"envio falhou"| F["a baixa continua salva: Tentar enviar de novo"]
    D -->|"Anexar"| G["POST /documents (multipart)"]
    G -->|"201"| H["toast, a seção e a lista são lidas de novo"]
    G -->|"422 no campo"| D
```

## 1. Where it sits

- **Conta page (`title.md`):** the section **"Documentos"** goes **after "Baixas"** and before "Ver o histórico desta conta". Order: A conta, Como pagar, Parcelas, Baixas, **Documentos**, histórico.
- **Baixas table:** a second line under each baixa row, **"Comprovante"** (section 4.1).
- **Dar baixa dialog:** an optional collapsible "Comprovante (opcional)" (section 5).
- **Lists:** a marker column and three filters (section 6).

## 2. The "Documentos" section on the conta page

### 2.1 Layout (desktop, conta a pagar, one baixa, one invoice, one receipt)

```
Documentos (3)                                                   [ + Anexar documento ]
(!) Sem nota fiscal                      <- only when none: muted, with FileX icon

Nota fiscal
+--------------------------------------------------------------------------------------+
| nf-4821.xml · 310 KB · enviado em 05/11/2026                              [ Ver ] [...] |
| NF 4821, série 1 · Emitente 12.345.678/0001-90 · 14/10/2026 · R$ 21.960,00            |
| Chave 3524 1012 3456 …  [Copiar chave]                                                 |
| [Possível duplicidade]  Também anexado em: Compra de Soja de 14/10/2026 (link)         |
+--------------------------------------------------------------------------------------+

Boleto
+--------------------------------------------------------------------------------------+
| boleto-energia.pdf · 120 KB                                              [ Ver ] [...] |
| Vence 02/10/2026 · R$ 1.840,00 · Beneficiário CPFL                                     |
| Vinculado a 2 contas                                                                   |
+--------------------------------------------------------------------------------------+

Comprovante de pagamento
+--------------------------------------------------------------------------------------+
| pix-13-11.pdf · 88 KB                                                    [ Ver ] [...] |
| Baixa de 13/11/2026, parcela 1 · 13/11/2026 · R$ 10.980,00 · Sicredi · E2E D1234…      |
| [Divergência de valor]  O comprovante diz R$ 10.980,00; as baixas somam R$ 11.200,00.  |
| Vinculado a 3 baixas                                                                   |
+--------------------------------------------------------------------------------------+
```

- **Heading:** `h2` "Documentos" with the count of documents visible to the member; the **"Anexar documento"** `Button` (`outline`, `Paperclip`) only with permission (section 9). The conta's own documents and the documents of its baixas are in the same section (AC-4).
- **Groups:** one `h3` per type that has at least one document, in this order: Nota fiscal, Boleto, Notinha/cupom, Contrato, Pedido, Outro (account documents), then Comprovante de pagamento, Recibo, Outro (comprovantes, with the baixa named on each). Types without a document are **not** drawn (no empty groups). The two kinds of "Outro" are different groups; the second reads **"Outro (da baixa)"**.
- **One document = one `li`** in a `ul`, a bordered block (`rounded-lg border p-3`, `gap-2`), never a table (the fields differ per type):
  1. **Line 1:** the original file name (`font-medium`, wrapping inside its own column with `wrap-anywhere`, full name in `title`; "Ver" and the menu stay on this first line from 640 px up; **shown because for fiscal documents the name carries meaning**, an exception to the "never show the device name" note of the documents variant in 6.17, which stays for photos), size (`FileSize`, 7.11), "enviado em {data}", and "Foto tirada em {data}" when `captured_at` exists. Under it, `text-xs` muted, "Nome ao baixar: {file_name}" when that name differs from the original (AC-54). At the end: **"Ver"** (or **"Baixar"** for an XML or HEIC, 2.5) as `outline` `sm`, and the `MoreHorizontal` menu named "Ações do documento {tipo}, {nome do arquivo}".
  2. **Line 2, structured fields in one line** (`text-sm text-muted-foreground`, `tabular-nums` figures, only the filled ones, separated by " · "): per type, 3.3.
  3. **Indicators** (badges, 6.9, each with an icon and words): **"Possível duplicidade"** (`warning`, `Copy`), **"Divergência de valor"** (`warning`, `TriangleAlert`), **"Baixa estornada"** (`secondary`, `Undo2`), **"Assinatura não verificada"** (`warning`, `ShieldAlert`, the badge alone: its words are the explanation). Each of the first three is followed by one explaining sentence in `text-sm` (below), so the badge is never the only carrier.
  4. **Links:** "Vinculado a {n} contas", "Vinculado a {n} baixas", or both ("2 contas e 1 baixa"), as a `Popover` trigger (`ghost` `sm`, "Ver vínculos") listing each target with a link (a conta to its page; a baixa to the conta of the baixa with "Baixa de {data}"). A document linked only here shows no line.
  5. **Prior versions** (owner only, AC-28): a `Collapsible` "Versões anteriores ({n})" under the document, closed; each row is the file name, size, "substituído em {data} por {usuário}" and **"Baixar"**. Not drawn for anyone else.
- **Search:** from 4 documents in the section, a search field above the groups, placeholder **"Buscar por nome ou descrição"**, matching the original file name, the download name and the description (AC-53, AC-54). Nothing found: "Nenhum documento com esse nome."
- **Indicator texts:**
  - Duplicidade: "Este arquivo ou número de transação já está anexado em outra conta ou baixa da companhia." (one access key is one record, so it links or is refused rather than warns, 3.5) followed by up to 3 links ("Compra de Soja de 14/10/2026"), then "e mais {n}" as a `Popover`. The links depend on section 12, item 1. It is a warning: **nothing is blocked** (AC-21). A key already kept by "Importar notas" reads "Esta nota já foi importada em Notas fiscais." with the link to that note (AC-46: the same record).
  - Divergência: "O comprovante diz {valor}; as baixas ligadas a ele somam {soma}." (one baixa: "O comprovante diz {valor}; a baixa pagou {valor efetivo}."). The amount is **the effective one: valor + juros e multa − desconto** (AC-44), to the cent, no tolerance. It is a warning.
  - Baixa estornada: "A baixa foi estornada. O comprovante continua guardado." The document stays in its group, muted (`text-muted-foreground` on the fields), and **does not count** for "Sem comprovante" or "Divergência" (AC-25).
- **Indicators of the conta** under the heading, one line each, plain text with an icon (`text-sm`):
  - **"Sem nota fiscal"** (`FileX`, muted, **not** a warning): the conta has no Nota fiscal from **any source**: an attachment, a note issued by the system, or an imported note linked to the conta (AC-19/AC-47). When the note comes from one of the other two, the line reads instead "Nota fiscal: emitida pelo sistema" / "Nota fiscal: importada" with the link to the note (so the section never says "sem" while a note exists; the source and the link depend on section 12, item 2).
  - **"Sem comprovante em {n} baixa(s)"** (`AlertCircle`, `text-warning`-token text): the conta has at least one active baixa with no comprovante (AC-18). Also shown, per baixa, in the Baixas table.

### 2.2 Menu of a document (`DropdownMenu`)

| Item | Needs | Opens |
|---|---|---|
| Ver / Baixar | view | 2.5 |
| Editar campos | the owner or `settlement:create` (AC-26) | the dialog of section 3 in edit mode (file not changed) |
| Substituir arquivo | the owner or `settlement:create` (AC-26) | the dialog of section 3 with the file step only plus the fields, 3.6 |
| Ver vínculos | view | the popover of the links |
| Desvincular desta conta / desta baixa | the owner or `settlement:create` (AC-26) | the confirmation of 2.4 |

The menu item "Desvincular" is named with the target ("Desvincular desta conta" on a conta document, "Desvincular da baixa de 13/11/2026" on a comprovante). There is **no "Excluir"**: the only way to take a document off the screen is to unlink the last link (AC-7, AC-45).

### 2.3 States of the section

| State | What the user sees |
|---|---|
| Loading | the heading and 2 `Skeleton` blocks (a line of 60 % and a line of 40 %, 72 px high); the "Anexar documento" button is already enabled (attaching does not wait for the list) |
| Empty, no document | the heading with "Anexar documento" (if permitted) in its usual place, the indicator lines of 2.1 ("Sem nota fiscal"; "Sem comprovante em {n} baixa(s)" for a conta with baixas and no comprovante), then `text-muted-foreground`: "Nenhum documento nesta conta." |
| Error | `Alert` destructive inside the section "Não foi possível carregar os documentos." with "Tentar de novo" (reloads only the section); the rest of the page works |
| Success | the groups of 2.1; the list updates after an attach, replace, edit or unlink with the toast of that action; no live announcement of the list itself (the toast is the one announcement) |
| 10 documents already | "Anexar documento" is disabled with the visible line "Esta conta já tem 10 documentos." (AC-8; the limit is per conta and per baixa). A baixa at 10 disables "Anexar comprovante" the same way |
| Payroll conta without "Folha" | section 8 |

### 2.4 Unlink (`ConfirmDialog`, `simple`)

Not destructive in color (the file is kept, AC-31), but the confirm is a `Button` `default` named by the action. The text depends on what is left, which the API tells (`links_count`):

| Case | Title | Body | Confirm |
|---|---|---|---|
| The document has other links | "Desvincular o documento desta conta?" (or "…da baixa de 13/11/2026?") | "O arquivo continua nas outras {n} contas ou baixas." | "Desvincular" |
| This is the last link, type fiscal (Nota fiscal, Boleto, Notinha/cupom, Comprovante, Recibo, Contrato, Pedido) | "Remover o documento?" | "Este é o último vínculo. O documento sai da tela e fica guardado pelo prazo exigido por lei. A remoção fica no registro de alterações." | "Remover documento" |
| This is the last link, type Outro | "Remover o documento?" | "Este é o último vínculo. O arquivo será apagado e não poderá ser recuperado." | "Remover documento" (`destructive`) |

Pending: "Desvinculando…"/"Removendo…", both buttons disabled, the dialog stays until the API answers. Success: toast "Documento desvinculado." or "Documento removido."; focus goes to the **next document's** "Ver" button, else to the section heading (`tabIndex=-1`). 404 (already gone): toast "Esse documento não existe mais." and the section reloads. 403: `Alert` with the API's message.

### 2.5 Viewing and downloading (6.18, first case)

The route needs the session and `X-Company-Id`, so the file is fetched through the API client (never a plain link, never a public URL, AC-11).

- **JPG, PNG:** "Ver" opens a `Dialog` viewer (the `img` from a `blob:` URL, already allowed by the CSP of 6.18, the "Baixar" button inside, Esc closes, focus returns to the "Ver" that opened it); a `Skeleton` meanwhile; error: the dialog says "Não foi possível abrir o arquivo." with "Tentar de novo" and "Baixar".
- **PDF:** "Ver" opens it in a **new tab**: the tab is opened **synchronously on the click** and sent to the `blob:` URL when the fetch ends (so the pop-up blocker does not stop it); if the tab is blocked, a toast offers "Baixar". Frontend: confirm with the CSP (`frame-src`/`object-src` are not needed for a top-level tab).
- **HEIC and the NF-e XML:** a browser does not show them: the button is **"Baixar"** (`Download`), "Baixando…" with `Spinner`, the polite status "Arquivo baixado."; the file name comes from `Content-Disposition`.

## 3. Attach flow: `AttachDocumentDialog`

One `Dialog` (`sm:max-w-2xl`, `sm:max-h-[90dvh]`; below 640 px **full screen**, 360 px reflow; **at every width the header and footer stay fixed and only the form between them scrolls**: the content is a flex column and the footer sits outside the scroll area, so it never covers a control. **Exception, windows under 480 px of height** (`max-height: 479px`; 400 % zoom, a phone held sideways): the header and footer are **not fixed** and the whole dialog scrolls as one, because the fixed parts would leave the form no room. At 320 × 256 in the check of ad887559 they left 48 px on opening and 0 px with a file chosen) with **one scrolling form in 4 blocks**, not a wizard: the clerk who has the paper in hand wants to see everything. Opened from "Anexar documento" (target: this conta) or "Anexar comprovante" (target: the baixa). The title says it: "Anexar documento a Energia de setembro" · "Anexar comprovante à baixa de 13/11/2026". `formId` `documento`; the typed fields are not kept in a draft (6.20), and **the file is never written to a draft**.

```
+--------------------------------------------------------------------------+
| Anexar documento a Energia de setembro                              [x]  |
| Conta a pagar · CPFL                                                     |
|                                                                          |
| 1. Arquivo                                                               |
| [ Escolher arquivo ]  PDF, JPG, PNG, HEIC ou XML da nota, até 20 MB      |
|                                                                          |
| 2. Tipo do documento                                                     |
| [ Nota fiscal  v ]                                                       |
|                                                                          |
| 3. Dados do documento (opcional)                                         |
|   (fields of the type, 4)                                                |
|                                                                          |
| 4. Vincular também a                                                     |
|   [ Buscar conta ou baixa...  v ]                                        |
|   Este documento fica ligado a: Energia de setembro [esta conta]         |
|                                                                          |
|                        [ Cancelar ] [ Anexar ] ( Anexar e continuar )    |
+--------------------------------------------------------------------------+
```

### 3.1 Block 1: the file (`FileInput`, 6.17 single variant)

- `accept` `.pdf,.jpg,.jpeg,.png,.heic,.heif,.xml`; `maxBytes` 20 MB (AC-8). The button "Escolher arquivo" (44 px on a phone, which opens the system picker; **no camera is requested**, a photo of a paper is chosen from the gallery or taken by the phone's own picker as the 6.17 documents variant does). After choosing: name (truncated, `title`), size, "Trocar arquivo", and an `X` named "Remover o arquivo".
- **Checks on the device** (the API stays the authority, AC-9): "Use um arquivo PDF, JPG, PNG, HEIC ou XML." · "O arquivo passa de 20 MB. Escolha um menor." · "O arquivo está vazio." A refused file is not kept. The API's check by the file's real bytes lands under the field ("O arquivo não é do tipo que parece. Envie um PDF, JPG, PNG, HEIC ou XML."). When the HEIC converter could not be downloaded: "A internet está fraca e a foto não foi preparada. Tente de novo. Se não der, recarregue a página." (choosing the photo again tries again).
- **The file is required to attach.** Without it the button "Anexar" is enabled and the message appears on submit: "Escolha o arquivo." (not disabled, so the reason is readable).
- **The XML.** On choosing an `.xml`, the screen sends it to the **preview** (`POST /documents/xml-preview`, XML only, nothing stored) and shows `Spinner` "Lendo a nota…". Success: the type becomes **Nota fiscal and is locked** (the select is disabled with the line "O tipo vem do arquivo."), the fields of 3.3.1 are **filled and read-only** under the line "Preenchido pela nota (XML). Confira antes de anexar." (`Info`), the polite status "Dados da nota preenchidos." Failure: 422 on `file`: "Este XML não é uma nota fiscal que o sistema consiga ler." with the file kept out; an invalid key: 422 on `access_key` shown in the review block with the API's message; **nothing is attached** and "Trocar arquivo" is the way out. A note issued by the SCVC itself is accepted (AC-16). **Signature (Amendment 4):** `valid` shows "Assinatura digital verificada." (`ShieldCheck`); any other verdict shows a `warning` "Assinatura não verificada", the line "A nota ficará marcada como “Assinatura não verificada”." and a required `Checkbox` "Anexar mesmo assim, com a assinatura não verificada" (error: "Confirme para anexar o XML sem a assinatura verificada."), sent as `confirm_unverified_signature=true`.
- **Duplicates, file level:** after choosing, the screen computes the file's SHA-256 in the browser (Web Crypto, no upload) and asks `GET /documents/duplicates?sha256=…`; a hit shows the **warning** of 3.5. If the browser cannot hash (old browser), the check happens on submit: the 409 `possible_duplicate` of 3.5.

### 3.2 Block 2: the type (`Select`)

Label "Tipo do documento", required, no default (the clerk chooses; after an XML it is Nota fiscal). Options by target:

| Target | Options (value → API `type`) |
|---|---|
| Conta | Nota fiscal (`nota_fiscal`) · Boleto (`boleto`) · Notinha/cupom (`cupom`) · Contrato (`contrato`) · Pedido (`pedido`) · Outro (`outro`) |
| Baixa | Comprovante de pagamento (`comprovante`) · Recibo (`recibo`) · Outro (`outro`) |

Error: "Escolha o tipo do documento." Changing the type **keeps** the fields that exist in both and clears the others after a polite status ("Tipo alterado. Os dados do tipo anterior foram limpos.") with no confirmation (the values are few and visible).

### 3.3 Block 3: structured fields

All are **optional** in phase 1 (AC-12 to AC-15); the type's fields appear under the select. The block is open for Nota fiscal, Boleto, Comprovante and Recibo, and a closed `Collapsible` "Dados do documento (opcional)" for Notinha, Contrato, Pedido and Outro, **opening by itself when it has a value or an error**. Each field is a `Field` with label, helper and error; messages are in pt-BR; the API's own message wins under the field it names (`fields` map) and any other goes to an `Alert` at the top of the dialog.

**3.3.1 Nota fiscal** (`nota_fiscal`)

| Label | Control | Validation message | API |
|---|---|---|---|
| Chave de acesso | 44 characters in 11 groups, **letters accepted** (`[0-9]{6}[0-9A-Z]{12}[0-9]{26}`, Amendment 6, alphanumeric CNPJ), upper-cased, mod-11 over ASCII−48, checked on blur. A feature-local input until the shared `AccessKeyInput` (7.11, digits only, owned by the fiscal slice) accepts letters | "A chave de acesso tem 44 caracteres." · "Chave de acesso inválida. Confira os caracteres." (AC-12) | `access_key` |
| Número | `Input` digits (`inputMode="numeric"`), up to 9 | "Use só números." | `number` |
| Série | `Input` digits, up to 3 | "Use só números." | `series` |
| CNPJ ou CPF de quem emitiu | `DocumentInput` (7.6) | the 7.6 messages | `issuer_document` |
| Nome de quem emitiu | `Input`, up to 200 | none | `issuer_name` |
| CNPJ ou CPF de quem recebeu | `DocumentInput` | the 7.6 messages | `recipient_document` |
| Data de emissão | `DateInput` | "Data inválida. Use dd/mm/aaaa." | `issued_on` |
| Valor total | `MoneyInput` | "Informe um valor maior que zero." | `total` |

The first line of the document card (2.1) summarizes: "NF {número}, série {série} · Emitente {documento} · {data} · {valor}". With an access key typed that already exists in "Importar notas" the dialog says (info `Alert`): "Esta nota já foi importada. O documento será ligado a ela." (AC-46).

**3.3.2 Boleto** (`boleto`)

| Label | Control | Validation message | API |
|---|---|---|---|
| Linha digitável | `Input` `font-mono`, digits only with spaces/dots accepted (47 or 48 digits shown in the bank's groups), mask by length | "A linha digitável tem 47 ou 48 números." · "Linha digitável inválida. Confira os números." (the check digits of the bank slip, AC-13) | `digitable_line` |
| Vencimento | `DateInput`; **read-only and filled when the line gives it** (47 digits: the due factor) | "Data inválida. Use dd/mm/aaaa." | `due_on` |
| Valor | `MoneyInput`; **read-only and filled when the line gives it** (the amount of the line) | "Informe um valor maior que zero." | `amount` |
| Beneficiário | `Input`, up to 200 | none | `beneficiary_name` |
| CNPJ ou CPF do beneficiário | `DocumentInput` | the 7.6 messages | `beneficiary_document` |

When the line is valid, due date and amount show as `LabeledValue` under "Calculado pela linha digitável" (`Info`), not as inputs; when the line has no due factor or no amount (a 48-digit utility slip often has neither), they become normal fields to type. The browser computes it **only to show it at once**; **the API derives and is the authority**.

**3.3.3 Comprovante de pagamento / Recibo** (`comprovante`, `recibo`)

| Label | Control | Validation message | API |
|---|---|---|---|
| Data do pagamento | `DateInput` | "Data inválida. Use dd/mm/aaaa." | `paid_on` |
| Valor | `MoneyInput`, **empty by default** (never prefilled with the baixa's value: that would hide a real divergence) | "Informe um valor maior que zero." | `amount` |
| Banco | `Input` | none | `bank` |
| Número da transação | `Input` `font-mono` (the PIX end-to-end ID or the TED code) | none | `transaction_id` |

**3.3.4 Notinha/cupom** (`cupom`): Data (`issued_on`), Valor (`amount`), Estabelecimento (`establishment_name`), CNPJ (`DocumentInput`, optional, `establishment_document`), Chave de acesso da NFC-e (the input of 3.3.1, optional, `nfce_access_key`). **Contrato, Pedido, Outro:** no typed fields in phase 1 beyond a free **"Descrição"** (`Input`, **up to 200**, `description`, optional, AC-53): shown on the document, searchable (2.1), never in log lines.

**Phase 2 (OCR) is designed for, not built:** each field in the dialog is a plain value today; the later "confirmed by" step is a small caption under a field ("Lido do documento, confirme"), which these fields leave room for (no layout change).

### 3.4 Block 4: link to more contas or baixas (many-to-many, AC-6)

- The document is **always linked to its origin** (the conta or the baixa the dialog came from), shown as a chip "Energia de setembro · esta conta" that **cannot be removed** from this dialog (the dialog's origin).
- **"Vincular também a"** is a `Collapsible`, closed ("Este documento vale para mais de uma conta ou baixa?"). Open: the `DocumentTargetPicker`.

```
Vincular também a
[ Buscar por descrição, parceiro ou valor...                 v ]
  Compra de Soja em 14/10/2026 · João da Silva · R$ 21.960,00        [Conta]
  Baixa de 13/11/2026 · Compra de Soja · R$ 10.980,00                [Baixa]
Ligado também a (2)
  Frete do ticket 48213 · Transp. Alfa        [Conta]   [ Remover ]
  Baixa de 13/11/2026 · Energia de outubro     [Baixa]   [ Remover ]
```

- **Which targets:** a document of a conta type links to **contas**; a comprovante or recibo links to **baixas**; "Outro" may link to either kind (choose by a `Tabs`-less two-option `RadioGroup` "Ligar a: Contas | Baixas", only for Outro). A conta document **cannot** be linked to a baixa and a receipt cannot be linked to a conta: the picker only offers its own kind.
- **Search:** an `AsyncCombobox` (6.12 async picker pattern) over the contas of the company, ranked by recent, debounced; for baixas it lists the baixas of the matching contas as rows "Baixa de {data} · {conta} · {valor efetivo}" with the **parcela and the situation** so two baixas of the same conta are told apart. Already linked or already selected rows are shown disabled with "Já ligada". A baixa **estornada** is listed muted and unselectable ("Baixa estornada").
- **Selected targets** are a plain list below with a `Remover` button each, named with the target ("Remover Frete do ticket 48213"); the count `h4` "Ligado também a (n)"; the polite status "Adicionada à lista." / "Removida da lista."
- **Limit:** 10 documents per conta and per baixa (AC-8): a target at 10 is shown disabled with "Já tem 10 documentos."; **there is no limit on the number of targets** of one document.
- **Both kinds** (a pagar and a receber) appear in the picker with the kind badge ("A pagar" / "A receber"), also on the selected list, so same-named contas can be told apart; one document may link both, each link its own record (AC-52). The search depends on section 12, item 3.
- **Permission:** a target the member may not attach to (no `settlement:create`/`title:update`, or a payroll conta without Folha) does not appear in the search; the 403 of an unexpected one lands as an `Alert` naming it. A **new** document needs the attach right on each target, not the link right, because the member supplies the file (AC-52). An upload whose key the company already holds follows 3.5 for the whole upload, also when it names several targets (AC-52, AC-60).
- **Phone:** the picker opens as the 6.12 bottom sheet; the rows are 44 px; "Remover" is full width in each list row.

### 3.5 Duplicate warning (non-blocking, AC-21, AC-37)

A `Alert` `warning` (`Copy`) **above block 3**, never disabling "Anexar": "Possível duplicidade. {motivo}" with the targets as links (a plain click leaves the dialog and the form's leave guard of 3.7 asks first when there is typed data or a file). Reasons: "Este arquivo já está anexado em …" · "A chave de acesso {…} já está anexada em …" · "O número de transação {…} já está anexado em …". The check runs on file choice (hash), on blur of the access key and of the transaction ID (`GET /documents/duplicates?sha256=&access_key=&transaction_id=`), results replace the previous ones, a polite status says "Possível duplicidade encontrada." once. After saving, the badge of 2.1 stays on the document until the cause is gone.

This warning does not change with the link right: it names only what the member may already read (`GET /documents/duplicates` counts the rest in `restricted_count`), and it offers no link.

**On submit (ADR 0016):** 409 `possible_duplicate` keeps the dialog open and the same `Alert` offers **"Vincular o mesmo documento"** (`POST /documents/{id}/links`, AC-6), drawn **only for a member with the link right**, and **"Anexar mesmo assim"** (resend with `confirm_duplicate=true`), drawn for everyone. A key held by a restricted document answers 409 `restricted_note` (AC-59) to every member without Folha, before anything below: the API's message as a destructive `Alert`, with no link and no refresh action.

**A nota whose access key the company already holds (AC-60, ADR 0016 Erratum 1).** The **link right** is the owner or `settlement:create`. A member with only `title:update` has the attach right and not the link right.

| What is sent | With the link right | Without the link right |
|---|---|---|
| The same content (same signed digest or same bytes) | 200 `linked_existing`: the dialog closes with the toast "Esta nota já estava anexada; vinculamos a mesma nota a esta conta." | the same |
| No proof: a typed key, or a photo or PDF of the DANFE | the same 200 and toast | 409 `note_already_attached`: "Esta nota já está anexada em outro registro. Nada foi guardado. Peça ao dono da empresa ou a quem registra baixas para ligá-la a esta conta." |
| A different XML | 409 `conflicting_content`: "O conteúdo deste XML é diferente da nota já cadastrada com esta chave." with **"Vincular a nota existente"** (resend with `link_existing=true`), then the same 200 and toast | 409 `conflicting_content`: "O conteúdo deste XML é diferente da nota já cadastrada com esta chave. Nada foi guardado. Se a nota é a mesma, peça ao dono da empresa ou a quem registra baixas para ligá-la a esta conta." **No button** |

**The two refusals in the right column:**

- **Look:** the place and style of `restricted_note`: a destructive `Alert` (`AlertCircle`) with `role="alert"`, above block 3, with **no action inside**. The text wraps at 320 px.
- **The form stays:** the dialog stays open with the file and the fields kept. "Anexar" is enabled again; sending the same thing gets the same answer. "Anexar e continuar" does not reopen the dialog.
- **The way out:** "Trocar arquivo", changing the key, or "Cancelar" (the leave guard of 3.7 applies). Changing the file or the key clears the `Alert`.
- **Nothing reloads:** nothing was kept, so the section does not change and the conta stays "Sem nota fiscal" until someone links the note (AC-47).
- **Nothing is named:** no account, partner, amount or document in the `Alert`.

**Which words, which button:** the screen shows the API's `message`, since `conflicting_content` is one code with two texts. It draws "Vincular a nota existente" and "Vincular o mesmo documento" from the member's own permissions (`useIsOwner()` or `useCan("settlement:create")`), never by reading the text. If the permission changed meanwhile, the 403 of 3.7 is the backstop: it refreshes the permissions, and the button goes away.

### 3.6 Edit, replace, attach and continue

- **Editar campos:** the same form with the file block read-only ("{nome} · {tamanho}", a `LabeledValue`), the type read-only (the type does not change after saving; to change it, unlink and attach again; the line says "O tipo não muda depois de salvo."), the fields editable, block 4 **hidden** (links are changed from each target by "Desvincular", and added by "Anexar" on the other target, whose duplicate warning offers "Vincular o mesmo documento" to a member with the link right, 3.5; phase 1 has no separate "Ligar a mais contas" action). The button is "Salvar alterações"; only the changed fields are sent with the document's `version` (409 `conflict`: `Alert` "Este documento foi alterado por outra pessoa." with "Atualizar", like `title-form.md`).
- **Substituir arquivo:** the dialog opens with block 1 only plus the fields (prefilled with the current values and editable, since a new file usually means new numbers) and the warning line: **"O arquivo anterior fica guardado como versão anterior. Só o dono vê as versões anteriores."** When the document has other links: an `Alert` info "Este documento está ligado a {n} contas ou baixas. A troca vale para todas." The button is "Substituir". A new XML runs the preview of 3.1 and replaces the filled fields.
- **Anexar e continuar:** the second button (`outline`) saves and **reopens the empty dialog** for the same target ("Documento anexado. Anexe o próximo."), focus on "Escolher arquivo"; hidden at 10 documents. On a phone it appears only once a file is chosen (section 10).

### 3.7 Submit, states and errors

| State | What the user sees |
|---|---|
| Ready | focus on "Escolher arquivo"; Enter inside a field does **not** submit (a file input in a form with many fields); the primary button is the submit |
| Uploading | "Enviando…" with `Spinner`, the percent written in words under the button at most every 10 % ("Enviando o arquivo: 40%.") and a polite status only at the end; every field and both buttons disabled; **Cancelar** stays enabled and aborts the request (`AbortController`): nothing is attached ("Envio cancelado.") |
| Duplicate submit | the button is disabled from the first click until the answer; the request carries an `Idempotency-Key` so a retry after a network failure cannot attach twice |
| 201 | the dialog closes, toast "Documento anexado.", the section and the conta's indicators reload, focus goes to the new document's "Ver" |
| 422 on a field | under the field in `fields` (`file`, `access_key`, `digitable_line`, `number`, …); the 11th file answers 422 on `file`: "Esta conta já tem 10 documentos." |
| 422 not on a field | `Alert` destructive at the top with the API's message |
| 413 or 422 size | under the file: "O arquivo passa de 20 MB. Escolha um menor." |
| 415 or 422 type by bytes | under the file (3.1) |
| 403 `forbidden` | `Alert` destructive "Você não tem permissão para anexar documentos nesta conta." and the member's permissions are refreshed |
| 404 (conta or baixa removed, or another company's) | the dialog closes with the toast "A conta não existe mais." and the page shows its not-found state (6.7) |
| 409 `conflict` | `Alert` with "Atualizar" (edit only) |
| 409 `note_already_attached`, or `conflicting_content` | 3.5 (AC-60): the file and the fields kept; the button to link only with the link right |
| Network failure | `Alert` destructive "Sem conexão com o servidor. Confira a internet e tente de novo." with the typed fields **and the file kept**; "Anexar" is enabled again |
| Leaving with typed data or a file | the form's leave guard `ConfirmDialog` "Descartar o documento?" (6.20), body "O arquivo e os dados digitados ainda não foram enviados." |

## 4. Settlement receipts on the Baixas table and the baixa's own actions

### 4.1 The "Comprovante" line (`title.md`, Baixas)

**Not a column.** The page is `max-w-3xl` (768 px) and the table already has eight columns: a ninth pushed "Comprovante" and "Estornar" out of view at 1440 and broke the account name mid-word (design check of 9deffff9). Each baixa is **two table rows**: its data row, unchanged (`border-b-0`), then a row with one cell (`colSpan` of all columns, `pt-0`), left aligned, `flex flex-wrap items-center gap-2 text-sm`, starting with the muted word **"Comprovante:"** because no column header names it:

```
| 13/11/2026  1  Sicredi Principal  R$ 10.980,00  R$ 0,00  R$ 0,00  R$ 10.980,00  [ Estornar ] |
| Comprovante:  [ Ver (2) ]  [Divergência de valor]                                            |
|----------------------------------------------------------------------------------------------|
| 20/11/2026  1  Sicredi Principal  R$ 840,00     R$ 0,00  R$ 0,00  R$ 840,00     [ Estornar ] |
| Comprovante:  (!) Sem comprovante  [ Anexar comprovante ]                                    |
```

| Case | Content after "Comprovante:" |
|---|---|
| The baixa has receipts | **"Ver ({n})"** (a `ghost` `sm` button that scrolls to and opens the group, or the viewer when n is 1) + a "Divergência de valor" badge when a receipt's `warnings.divergence.settlements` names this baixa (from `GET /titles/{id}/documents`; no badge while it loads) |
| No receipt, active baixa | "Sem comprovante" (`AlertCircle`, text, not color alone) and, with permission, a `ghost` `sm` **"Anexar comprovante"** (named "Anexar comprovante à baixa de 13/11/2026") |
| No receipt, member cannot attach | "Sem comprovante" only |
| Compensado na troca | **no line**: the row already says it, with its links, and it does not count as "sem comprovante" (AC-56) |
| Payroll conta without Folha | **no line** (section 8) |
| Estornada baixa | not listed in the table (`title.md`: removed baixas are not listed); its receipts are in the "Documentos" section with "Baixa estornada" |

**Width of the table:**
- The **Baixas table starts at 1280 px; below that each baixa is the block used on a phone** (the sidebar leaves less than 768 px under about 1100 px, and eight columns need all of it).
- The "Conta" cell wraps **only between words** (`min-w-24`, no `wrap-anywhere`).
- The scroll container stays as a fallback (long account names, large text) and is **always focusable**: `tabIndex={0}`, `role="region"`, `aria-label` "Baixas da conta", so a keyboard user can scroll it even with no button inside.
- **Cells and headers of this table use `px-2`**, not `px-3`. With `px-3` (check of ad887559) the content is 783 px in a 766 px container and "Estornar" is cut by 4 px; `px-2` frees about 64 px by arithmetic.
- **Acceptance, measured at 1280 and 1440 with a typical account name ("Sicredi Principal", values up to R$ 99.999,99):** the container's `scrollWidth` equals its `clientWidth`, and "Estornar" is entirely inside it. Very long values (R$ 1.234.567,89 and a long account name, 841 px with `px-3`) may still scroll, in the focusable container above.

On a phone, and in the blocks below 1280 px, each baixa block gets a **"Comprovante"** line with the same content, "Anexar comprovante" at 44 px full width. **The two "no line" cases above draw no line there either:** the `dt` and `dd` are not rendered at all, so there is no "Comprovante" label, no "—" and no screen-reader text such as "Sem informação de comprovante". The test is the same as in the table (`showsReceiptLine`), and it applies to every block below 1280 px, not only to phones.

### 4.2 Comprovantes of a baixa that was reversed (AC-25)

They stay in "Documentos", labeled "Baixa estornada" (2.1), do not count for "Sem comprovante" or "Divergência", and can still be viewed, edited and unlinked.

The "Comprovante da devolução" (`refund`) is named so in its item and its buttons, and after the estorno its menu has no "Editar campos", "Substituir arquivo" nor "Desvincular". It is sent by the estorno (`settlement-dialog.md`), never by "Anexar".

## 5. Settlement dialog: attach the comprovante while paying

In `settlement-dialog.md`, **after** the "Juros, multa ou desconto" collapsible and before the "Sai da conta" line, a new closed `Collapsible` **"Comprovante (opcional)"** (it opens by itself when it has a file or an error):

```
| > Comprovante (opcional)                                       |
|   [ Escolher arquivo ]  PDF, JPG, PNG ou HEIC, até 20 MB       |
|   Tipo [ Comprovante de pagamento v ]                          |
|   > Dados do comprovante                                       |
```

- Content: the `FileInput` (the same checks as 3.1 but **XML is not accepted here**: a comprovante is not a nota; the helper says "PDF, JPG, PNG ou HEIC"), the type (`Select`: Comprovante de pagamento by default, Recibo, Outro), and the fields of 3.3.3 inside a closed collapsible "Dados do comprovante" (all optional, **the amount is not prefilled**).
- A **second request**: `POST /settlements` first; on 201 the screen sends `POST /documents` with the new baixa as its target (AC-2, AC-3, ADR 0016), so the baixa never depends on the upload.
- **Submitting:** the label stays "Dar baixa"; while it runs "Dando baixa…" and, when the file goes, "Enviando o comprovante…"; both buttons and the part's controls disabled, and **Esc, `X` and a click outside do nothing until both requests end**, so a failure can never happen behind a closed dialog. The `Idempotency-Key` of the settlement is the existing one (the dialog never sends a baixa twice).
- **Upload succeeds:** the dialog closes; toast "Baixa registrada. Comprovante anexado."
- **Upload fails after the baixa was saved (AC-3, AC-38):** the dialog **stays open and changes into a result view** so no second baixa can be created:

```
+--------------------------------------------------------------+
| Baixa registrada                                        [x]  |
| (!) O comprovante não foi enviado.                           |
|     A baixa está salva. Você pode tentar enviar de novo      |
|     agora ou anexar depois, na conta.                        |
|     {mensagem da API, quando há}                             |
|                                                              |
|     [ Fechar sem o comprovante ] [ Tentar enviar de novo ]   |
+--------------------------------------------------------------+
```

  - The `Alert` is `warning` (`TriangleAlert`), `role="alert"`, focus goes to it; **the form is gone** (no "Dar baixa" button, no fields): only the two buttons remain.
  - **"Tentar enviar de novo"** resends the **same file kept in memory** (never a draft), "Enviando…", disabled; success closes with the toast of above; failure keeps the view and shows the new message. **"Fechar sem o comprovante"** closes with the toast "Baixa registrada. Sem comprovante." and the conta shows "Sem comprovante" with "Anexar comprovante" in the baixa's line (section 4.1) so nothing is lost. `Esc` and `X` do the same as "Fechar sem o comprovante", except while a resend runs, when they do nothing. The result view belongs to that one baixa: closing it ends it, and the next "Dar baixa", on this or any other conta, always opens the form.
  - A page reload loses the in-memory file: the fallback is always "Anexar comprovante" on the baixa.
  - **The refusals of AC-60 do not reach this part in normal use:** whoever gives a baixa has `settlement:create`, which is the link right. If `note_already_attached` still arrives (the permission changed meanwhile), it stops like `restricted_note`: the API's message and no "Tentar enviar de novo".
- **Without permission to attach** (`settlement:create` is what gives the baixa, so the part is shown to everyone who can give a baixa): the `Collapsible` appears for the owner and members with `settlement:create`; it does **not** appear for a payroll conta without "Folha" (section 8).
- **Phone:** the part is the same inside the full-width dialog; the file button is 44 px; the result view stacks its buttons with "Tentar enviar de novo" on top.

## 6. Lists: markers and filters (`titles.md`)

### 6.1 Markers in the rows

A new **"Documentos"** column (narrow, after "Situação") on desktop and a **third line** in the phone row, with words and icons, **only when something needs attention**:

| Marker | When | Style |
|---|---|---|
| "Sem comprovante" (`AlertCircle`) | the conta has an active baixa with no comprovante (AC-18) | text with the warning token, plus the word |
| "Divergência de valor" (`TriangleAlert`) | a comprovante does not match the baixas (AC-20) | `warning` badge |
| `Paperclip` + count | the conta has documents (muted, count and nothing else) | `text-muted-foreground`, accessible name "{n} documentos" |

**"Sem nota fiscal" is not drawn in the rows** (AC-50). Almost every generated and recurring conta (energy, taxes) has no nota, so a marker in every row would be noise; it is a **filter** and a line on the conta page (2.1). The count of a payroll conta without "Folha" is not shown (section 8).

### 6.2 Filters

Three new filters, all in **"Mais filtros"** (6.26/6.26a: the bar keeps its main ones; none of these is a main filter), as `FilterSelect`s:

| Control | Label of the closed control | Options | URL | API parameter |
|---|---|---|---|---|
| Comprovante | "Comprovante: Todos" | Todos · Sem comprovante · Com comprovante | `comprovante` = `sem` / `com` | `receipt` = `without` / `with` |
| Nota fiscal | "Nota fiscal: Todas" | Todas · Sem nota fiscal · Com nota fiscal | `nota` = `sem` / `com` | `invoice` = `without` / `with` |
| Divergência | "Divergência: Todas" | Todas · Com divergência de valor | `divergencia` = `com` | `mismatch` = `true` |

- Chips: "Comprovante: Sem comprovante", "Nota fiscal: Sem nota fiscal", "Divergência: Com divergência de valor" (6.26 chips; "Limpar filtros" clears them).
- **Combined** with the other filters (AC-22). Each is **derived on the server** and follows the data at once (AC-24).
- The default view stays "Em aberto"; a **pagas** view is where "Sem comprovante" is most useful, so choosing "Sem comprovante" does **not** change the Situação filter, but the empty text then says why: "Nenhuma conta sem comprovante com estes filtros." with "Limpar filtros".
- **Payroll contas are in these filters for everyone** (AC-51, AC-58): the indicators are computed over all documents, whoever is looking, so no note is needed under the filters.
- **"Com comprovante"** (AC-49) = the conta has baixas and **every active baixa has a comprovante**; the exact complement of "Sem comprovante" among contas with baixas. A conta with no baixa, or with only estornadas, is in neither; a compensation does not count.
- **Long option:** the closed control "Divergência: Com divergência de valor" spans the panel's two columns, so it is not cut.

## 7. Permissions

| Action | Who | What the others see |
|---|---|---|
| See the section, view and download | whoever can read the conta (`title:read`) or the baixa; **except** a payroll conta (section 8) | the section is there, read-only |
| Attach to a conta | the owner, `settlement:create`, and `title:update` (AC-26) | no "Anexar documento"; no dead control, no disabled-with-no-reason button |
| Edit fields, replace, unlink on a conta document | the owner and `settlement:create`. `title:update` attaches only (AC-26) | no "Editar campos", "Substituir arquivo" or "Desvincular": the menu has only "Ver"/"Baixar" and "Ver vínculos" |
| Attach a comprovante; edit, replace, unlink on a baixa | the owner and `settlement:create` | no "Anexar comprovante" in the baixa's line; "Sem comprovante" as plain text |
| Link an existing document or nota (the link right, AC-60) | the owner and `settlement:create`. The same content (same signed digest or same bytes) needs only the attach right | no "Vincular o mesmo documento" and no "Vincular a nota existente"; the refusals of 3.5 |
| Prior versions | the owner only (AC-28) | the "Versões anteriores" collapsible is not drawn |
| The filters | whoever sees the list | the same results for everyone, computed over all documents (AC-58) |

- Controls the member may not use are **not drawn** (AC-26); the one exception is a limit reached (10 documents), which is **disabled with its reason**.
- A 403 after a permission change: `Alert` destructive "Você não tem permissão para anexar documentos nesta conta." and the permissions are refreshed (as `settlement-dialog.md`).
- **The assistant** reads metadata only (AC-29); there is no screen for it here.
- **The company export** (AC-30) has no screen of its own here: the documents appear in the existing export (`company-data-export.md`); out of this spec.

## 8. Payroll-category contas (AC-48, AC-51, AC-58)

A conta whose category is the **payroll** one (guides, payslips) has its documents, receipts and fields under the member's **"Folha"** permission (`payroll:read`); the owner always sees them. The API tells with `documents_restricted` on the conta and the list rows; the document fields, `documents_count`, the per-baixa document block and `warnings.divergence` are then `null` or omitted, and `indicators` are still present and correct. **The PO's default is silent:** nothing says that documents exist or that they are restricted. **Without the permission:**

| Place | What the member sees |
|---|---|
| The conta page | **no section "Documentos"**: no heading, no list, no count, no "Anexar documento", no restricted line, no empty container. Only the **indicator lines** that apply, in the section's place: "Sem nota fiscal", "Sem comprovante…", "Divergência de valor nos comprovantes" (AC-58). The rest of the conta is as for any payable |
| The Baixas table and blocks | **no "Comprovante" line**, at any width: no label, no "—", no screen-reader text (4.1, AC-51) |
| The Dar baixa dialog | the "Comprovante (opcional)" part is **not drawn** |
| The list | "Sem comprovante" and "Divergência de valor" markers as for any conta; **no** `Paperclip` count. The conta **is** in the three filters, with correct results (AC-58) |
| The picker of 3.4 | those contas and baixas do not appear (section 12, item 4) |
| Attaching a nota whose key is in a restricted document | the `restricted_note` answer of 3.5 (AC-59, an accepted risk) |

The owner and Folha holders see the same indicators plus the section as in 2.

## 9. Keyboard, focus, accessibility

- **The section:** `section` with `aria-labelledby` its `h2`; group `h3`; each document an `li`; the count in the heading is text. Tab order inside a document: "Ver"/"Baixar", the menu, "Ver vínculos", "Versões anteriores", then the next document.
- **The menu** is a `DropdownMenu` with `aria-label` "Ações do documento {tipo}, {arquivo}"; opening it and Esc follow the pattern (focus returns to the trigger).
- **The dialog:** `role="dialog"`, name = its title, description = the line under it; first focus on "Escolher arquivo"; a Tab loop inside; Esc and `X` ask the leave guard only with typed data; focus returns to the button that opened it (or to the new document's "Ver" after success, or to the section heading if it is gone).
- **Fields:** every `Field` has a visible label, a helper tied by `aria-describedby`, an error tied by `aria-describedby` and `aria-invalid`; the first invalid field takes focus on submit; the filled-by-XML and "Calculado pela linha digitável" values are real text (`LabeledValue`), not disabled inputs, so a screen reader reads them.
- **Announcements (polite, one each):** "Arquivo escolhido: {nome}, {tamanho}." · "Lendo a nota…" then "Dados da nota preenchidos." · "Possível duplicidade encontrada." · "Adicionada à lista."/"Removida da lista." · "Envio cancelado." · the toasts of the actions. The upload percent is written, never announced at each step.
- **Indicators** are words with icons, **never color alone**; contrast 4.5:1 for text and 3:1 for icons in both themes (`tokens-color.md`); the warning color is the `warning` token.
- **Targets** 44 px on phones; the dialogs are full screen below 640 px; no horizontal scroll at 320 px and 400 % zoom (reflow); the document block wraps its fields line on a phone (the file name and the fields wrap to several lines).
- **Reduced motion:** the only motion is the `Collapsible` height and the progress bar, both off under `prefers-reduced-motion`.
- **Dark:** only semantic tokens; the viewer's image sits on `bg-muted`; badges follow 6.9 in dark.

## 10. Responsive

| Width | Section | Dialog | List |
|---|---|---|---|
| ≥ 1280 | document blocks full width of the page (`max-w-3xl` like `title.md`), fields on one line | `sm:max-w-2xl` | "Documentos" column |
| 768–1279 | same, the fields line wraps | `sm:max-w-2xl` | the column stays if there is room, else the third line |
| < 768 | the block stacks: name, fields (wrapping), indicators, links; the menu is a 44 px button; "Ver" is full width | full screen, fixed footer: **"Cancelar" and "Anexar" side by side**, half width each, 44 px; "Anexar e continuar" full width above them **only once a file is chosen** | third line of the row; the three filters in the "Filtros" sheet |

The **Baixas table** follows its own rule, not this table: table from 1280 px, blocks below (4.1). The phone footer is smaller so that the fields keep their room, also with the on-screen keyboard open.

**Short windows:** under 480 px of height, at any width, the dialog scrolls as a whole and its header and footer scroll with it (section 3). Acceptance at 320 × 256, with a file chosen and with "Nota fiscal" chosen: the type and every field can be reached and used by keyboard and by scrolling, "Anexar" is reached by scrolling, and there is no horizontal scroll. At 320 × 800 and taller, the fixed header and footer stay.

## 11. Components

**Existing:** `Dialog`, `ConfirmDialog` (`simple`), `Field`, `FieldDescription`, `FieldError`, `Select`, `Collapsible`, `DropdownMenu`, `Popover`, `Badge` (6.9), `Alert`, `Button`, `Skeleton`, `Spinner`, `FileInput` (6.17 single variant), `AccessKey` (display, must keep letters, Amendment 6), `DocumentInput` (7.6), `MoneyInput`, `DateInput`, `AsyncCombobox` (6.12), `FilterSelect`, `FileSize`, `LabeledValue`. **Icons:** `Paperclip`, `FileX`, `Copy`, `TriangleAlert`, `AlertCircle`, `Undo2`, `ShieldAlert`, `ShieldCheck`, `Download`, `Info`, `MoreHorizontal`.

**New, feature-local in `features/finance`:** `DocumentsSection`, `DocumentItem` (one document with its indicators and menu), `AttachDocumentDialog`, `DocumentFields` (the per-type fields, 3.3), `DocumentTargetPicker` (3.4), `DocumentViewer` (2.5), `ReceiptPart` (the settlement dialog's section, 5), `useDocumentUpload` (upload with abort and progress). **Shared candidates** (move to `components/shared/` when a second screen uses them): `DigitableLineInput` (47/48 digits, mask and check), `FileUploadProgress`. Shared note for `patterns-files.md`: the **documents variant may show the file's own name** when the screen says so (done below).

## 12. API: ADR 0016, and what is still missing

The contract is the ADR's API sketch (Amendments 1 to 6, Erratum 1), and it wins over any name here. Used by this screen: `POST /documents` (multipart, `Idempotency-Key`), `POST /documents/xml-preview`, `GET /documents/duplicates`, `GET /titles/{id}/documents`, `PATCH /documents/{id}`, `POST /documents/{id}/replace`, `POST /documents/{id}/links`, `DELETE /documents/{id}/links/{link_id}`, `GET /documents/{id}/file`, `/preview`, `/versions`; on `GET /titles` and `GET /titles/{id}`: `indicators`, `documents_count`, `documents_restricted`, `payroll`, and per baixa `documents_count`, `receipt_missing`; filters `receipt`, `invoice`, `mismatch`. The effective amount of a baixa is `net`, with "juros e multa" as one figure (AC-44).

**Missing, with the backend (through the Maestro):**
1. **Where a duplicate is.** `warnings.duplicates` on the document carries only `document_id` and `reason`; the links of 2.1 need the targets, as `GET /documents/duplicates` already answers. Until then the sentence shows without links.
2. **The source of a nota not attached here.** "Nota fiscal: emitida pelo sistema" / "importada" and the link need the source and the note's id when `missing_invoice` is false with no own nota. Until then: "Nota fiscal: registrada em Notas fiscais", linking to the notes list. A document's own `fiscal_invoice_id` gives the link of AC-46.
3. **A search on titles.** The picker of 3.4 searches by description, partner or value; `GET /titles` has no text parameter, and filtering the first 100 in the browser cannot find older contas.
4. **Which targets the member may link.** The picker must leave out payroll contas without Folha and targets the member cannot attach to; the row needs to tell. A 403 remains the backstop (3.4).
5. **The answers of AC-60.** `note_already_attached`, and the `message` of `conflicting_content` chosen by the member's link right, with the exact texts of 3.5. The screen shows that `message`, so it has to arrive as the PO worded it. Erratum 1 lists the code and its own suggested text, which AC-60 replaces.

## 13. Acceptance criteria covered

AC-1, AC-2 (3, 5), AC-3 and AC-38 (5), AC-4 (2.1), AC-5 (all kinds), AC-6 and AC-7 (3.4, 2.4), AC-8 (3.1, 2.3), AC-9 to AC-11 (3.1, 2.5), AC-12 to AC-16 (3.3, 3.1), AC-17 (3.3 note), AC-18 to AC-24 (2.1, 6), AC-25 (2.1, 4.2), AC-26 and AC-39 (2.2, 7), AC-28 (2.1, 3.6), AC-31/AC-32 (2.4 wording), AC-34 to AC-37 (3.1, 3.3, 3.4, 3.5), AC-43 to AC-48 (2.1, 2.4, 3.5, 8), AC-49 and AC-50 (6), AC-51 and AC-58 (8), AC-52 (3.4, 3.5, 7), AC-53 and AC-54 (2.1, 3.3.4), AC-56 (4.1, 2), AC-59 (3.5, 8), AC-60 (3.5, 3.7, 5, 7). Backend-only: AC-27, AC-29 (no screen), AC-30, AC-33, AC-40 to AC-42, AC-55, AC-57.

## 14. Open points

The PO's questions are closed: AC-49 ("Com comprovante"), AC-50 (no row marker), AC-51 (payroll is silent), AC-52 (both kinds; a new document needs the attach right on each target), AC-26 (`title:update` attaches only), AC-53 ("Descrição", 200 characters). AC-51 was flagged by the PO as touching the user's privacy decision (Q-6).

**For the backend:** the five items of section 12.

**For the frontend:** the menu of 2.2 follows AC-26, so `title:update` alone does not draw "Editar campos", "Substituir arquivo" or "Desvincular"; the PDF "Ver" in a new tab and the CSP (2.5); no sideways scroll in the Baixas table at 1280 and 1440 (4.1).

**Responsible:** `frontend-dev` (`Owns: finance`) implements; `frontend-qa` verifies (axe on the section, the dialog, the result view of 5; keyboard; 360 px; dark; the three filters). No user validation was done.
