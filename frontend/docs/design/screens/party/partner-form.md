# Cadastrar ou editar parceiro

**Routes:** `/parceiros/novo` (register) and `/parceiros/{id}` (edit; also the read-only view) · **Layout:** App · **Users:** the office clerk and the owner · **Permission to open:** `partner:create` (new), `partner:read` (view), `partner:update` (edit), `partner:delete` (remove)

Rules: `backend/crates/party/docs/partners.md` (Partner entity, Partner usecases), `backend/crates/shared_kernel/docs/value-objects.md` (Document, Phone, Address, PartnerType). Patterns: `design-system.md` 6.3, 6.5, 7.6 to 7.8, 9.

**Delta #79 (partner without CPF/CNPJ):** `partner-incomplete.md` replaces the CPF/CNPJ requirement and adds the person type, the duplicate-name warning, the incomplete notice and the banner "Faltam: …".

## Purpose

Register a partner with what is needed to do business and, optionally, what is needed to issue notes to them (the inscrição estadual and the address). Speed matters: a clerk registers many partners in a row, so the form is short, ordered by what the clerk has in hand, and offers "Salvar e cadastrar outro".

## Layout

```
+------------------------------------------------------------------+
| Parceiros / Novo parceiro                                        |
|                                                                  |
| Novo parceiro                         [ Remover parceiro ] (edit)|
|                                                                  |
| Nome                                                             |
| [____________________________________________]                   |
| CPF ou CNPJ                                                      |
| [_____________________]                                          |
|                                                                  |
| Telefones                                                        |
| [(14) 99999-1111____]  (o) Principal  [ Remover ]                |
| [(14) 3333-2222_____]  ( ) Principal  [ Remover ]                |
| [ + Adicionar telefone ]                                         |
| Tipo de parceiro                                                 |
| [ ] Cliente  [ ] Produtor  [ ] Transportadora                    |
| [ ] Cerealista  [ ] Motorista  [ ] Corretor                      |
| [ ] Fornecedor  [ ] Funcionário                                  |
| Escolha pelo menos um.                                           |
|                                                                  |
| Inscrição estadual (opcional)                                    |
| [_____________________]  [ ] Isento                              |
| Necessária nas notas emitidas para este parceiro, quando ele tem.|
|                                                                  |
| > Endereço (opcional)                                            |
|   Necessário para emitir notas para este parceiro.               |
|   CEP            Rua                                             |
|   [_________]    [____________________________]                  |
|   Número   Complemento (opcional)   Bairro                       |
|   [______] [_____________________] [_______________]             |
|   UF       Município                                             |
|   [__ v]   [____________________________ v]                     |
|   Digitar o município e o código                                 |
|                                      [ Limpar endereço ]         |
|                                                                  |
|       [ Cancelar ] [ Salvar e cadastrar outro ] [ Cadastrar parceiro ] |
+------------------------------------------------------------------+
```

`max-w-3xl`. "CPF ou CNPJ" has its own line; the "Telefones" block is described in "Several phones" below (#65). The "Endereço" block is a `Collapsible`, closed on a new partner, and open on an existing one that has an address or when a field in it has an error. In edit mode the title is the partner's name and "Remover parceiro" is an `outline` destructive button in the `PageHeader` actions (owner or `partner:delete`); the third footer button does not exist.

## The partner's pages

In edit and view mode, the partner is a small group of sibling pages, reached with `SectionNav` (5.2) under the `PageHeader`, as Meu perfil and Minhas sessões are:

| Link | Route | Spec | Shown when |
|---|---|---|---|
| Dados | `/parceiros/{id}` | this one | always |
| Contas para pagamento | `/parceiros/{id}/contas-para-pagamento` | `payment-accounts.md` | owner or `partner_payment_account:read` |
| Impostos retidos | `/parceiros/{id}/impostos-retidos` | `producer-withholdings.md` | grain merchant only: owner or `withholding_tax:read` |

The `SectionNav` is not drawn on `/parceiros/novo` (a partner that does not exist yet has no other page) and not when only "Dados" is visible. Each page keeps its own `h1` and `<title>` ("Dados" keeps the partner's name; the others say "Contas para pagamento de {nome}" and "Impostos retidos de {nome}"), and the breadcrumb is `Parceiros / {nome}` on all three. "Impostos retidos" shows for every partner and not only for producers: the module requires no type, and a partner who is a cerealista can sell grain too (Q31). The member who may not open a page does not see its link; a direct link shows `ForbiddenState`. In a farm, which has no withheld taxes, "Impostos retidos" is not drawn and its address shows the not-found state.

**A member who can register accounts but not read them (Q122).** A member with `partner_payment_account:create` and without `:read` has no "Contas para pagamento" link and cannot open the accounts list, which is where "Nova conta para pagamento" lives. So the header of "Dados" (edit and read-only views, never `/parceiros/novo`) gets the button **"Nova conta para pagamento"** (`outline`, icon `Plus`, a link to `/parceiros/{id}/contas-para-pagamento/nova`), beside "Remover parceiro" when that one shows. It is shown **only** when the member has `:create` and does not have `:read` (an owner has `:read`, so never to an owner): whoever reads the accounts uses the button of the list. It does not depend on `partner:update`. Below 640 px it is a full-width 44 px button under the title, above "Remover parceiro". It is a link like the ones of the `SectionNav`: it leaves the page without asking, as they do (6.3 asks only on `Cancelar`). The form it opens returns to this page (`payment-account-form.md`, "Where the page goes back to").

## Components

`PageHeader` (its actions: "Remover parceiro", "Nova conta para pagamento") with `Breadcrumb`, `SectionNav`, `FieldGroup`, `Field`, `Input`, `DocumentInput`, `PhoneInput` (one per phone), `FieldSet` (Telefones), `RadioGroup` (the main phone), `Button` (Adicionar telefone, Remover), `FieldSet` with a group of `Checkbox`, `Checkbox` ("Isento"), `Collapsible`, `CepInput`, `Select` (UF), a combobox (`Popover` + `Command`) for the município, `FormActions`, `ConfirmDialog` (`simple`), `Alert`, `Skeleton`, `Spinner`, `LabeledValue` (read-only mode).

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Nome | text | none | yes | empty; autofocus (new) | "Informe o nome." | `name` |
| CPF ou CNPJ | `DocumentInput` | CPF `000.000.000-00` or CNPJ `AA.AAA.AAA/AAAA-00` | yes | empty | "Informe um CPF ou CNPJ." · "CPF inválido. Confira os números." · "CNPJ inválido. Confira os caracteres." · "Documento incompleto. Um CPF tem 11 caracteres e um CNPJ tem 14." | `document` (no punctuation, uppercase) |
| Telefones (1 to 5 rows) | `PhoneInput` per row, label "Telefone 1", "Telefone 2"... (one row: "Telefone") | `(00) 0000-0000` or `(00) 00000-0000` | the first row | one empty row, marked principal | "Informe o telefone com DDD." · "Confira o telefone. Exemplo: (14) 99999-9999." · "Este telefone já está na lista." (same number twice, shown on the second row) | `phones[].phone` (`+55…`) |
| Principal | `RadioGroup` over the rows, one choice; drawn from 2 rows | — | exactly one | the first row | "Escolha qual telefone é o principal." | `phones[].is_main` |
| Rótulo (opcional) | text, up to 30, `maxLength=30`; **hidden until Q6 is confirmed** (see "Several phones") | none | no | empty | "O rótulo do telefone deve ter no máximo 30 caracteres." | `phones[].label` (`null` when blank) |
| Tipo de parceiro | group of `Checkbox`: Cliente (`customer`), Produtor (`producer`), Transportadora (`carrier`), Cerealista (`grain_merchant`), Motorista (`driver`), **Corretor** (`broker`: the person or company that earns a commission on a contract, `contract-form.md`), **Fornecedor** (`supplier`: a store or company the company buys from, `screens/procurement/`), **Funcionário** (`employee`: a person who works for the company; his work data is in `screens/staff/employee.md`, and a partner of this type can also be registered in one step from `screens/staff/employee-form.md`) | none | at least one | none checked; the URL's `tipo` (`broker`, `producer`, `supplier`, and the others' API values) checks that one when the form opens, which is how "Cadastrar corretor" leads here from a contract and "Cadastrar fornecedor" from a purchase request | "Escolha pelo menos um tipo." | `types` (no duplicates) |
| Inscrição estadual (opcional) | text; typing keeps only digits, at most 14 (the backend's limit: 1 to 14 digits), or the letters of the word ISENTO in uppercase | digits only | no | empty | "Use só números ou escreva ISENTO." (for example when only "ISE" was typed) | `state_registration` (`null` in the `PATCH` clears it) |
| Isento | `Checkbox` beside the field; checked sets the value to `ISENTO` and disables the text field; unchecked clears it | — | no | unchecked | — | `state_registration` (`ISENTO`) |
| CEP | `CepInput` | `00000-000` | when the address has any field | empty | "Informe o CEP." · "CEP inválido. Use 8 números." | `address.zip` (8 digits) |
| Rua | text, `autocomplete="address-line1"` | none | when the address has any field | empty | "Informe a rua." | `address.street` |
| Número | text, short | none | when the address has any field | empty | "Informe o número. Use S/N se não houver." | `address.number` |
| Complemento (opcional) | text | none | no | empty | — | `address.complement` |
| Bairro | text | none | when the address has any field | empty | "Informe o bairro." | `address.district` |
| UF | `Select` of the 27 states (two letters, name in the list: "SP · São Paulo") | none | when the address has any field | empty | "Escolha a UF." | `address.state` |
| Município | combobox, searchable, filtered by the UF; choosing one fills both the name and the IBGE code | none | when the address has any field | empty; disabled until a UF is chosen ("Escolha a UF primeiro.") | "Escolha o município." | `address.city` and `address.city_code` (7 digits) |

**Address, all or nothing.** The address as a whole is optional, but it is stored as one group: if any field of it is filled, every field except the complemento is required, and the messages above appear when the form is submitted. "Limpar endereço" (ghost) empties the block and removes the requirement. The number accepts "S/N" as text.

**The municipality list.** The IBGE code is not something a clerk knows, and the frontend does not call outside services, so the combobox draws from a municipality list bundled with the app: `src/lib/ibge-cities.json`, the 5,571 cities of IBGE's API of localities, read on 2026-12-31 (about 48 KB compressed). It is a file of its own, downloaded only when the picker opens for the first time, never with a page. This is Q6 in `design-system.md`, section 14.

- The search ("Buscar município") ignores accents, capitals, spaces and hyphens, and shows first the names that start with what was typed. Each option is "Marília · SP"; 50 are drawn, then "Digite para encontrar outros.". None: "Nenhum município de SP · São Paulo com esse nome."
- **Typing never waits for the list.** Under the field, the link button "Digitar o município e o código" changes the combobox for the text field "Município" (empty: "Informe o município."), focused, and "Código IBGE do município" (`inputMode="numeric"`, 7 digits; empty: "Informe o código IBGE do município."; incomplete: "Código IBGE inválido. Use 7 números."). The button then reads "Escolher o município na lista" and goes back, keeping what is there. When the list doesn't download, the picker offers "Tentar de novo"; then, and when nothing is found, it says "Feche e use “Digitar o município e o código”."
- Another UF empties the city chosen from the list, never the one being typed.
- A saved city shows its name without the list, and one whose code isn't in it stays as it is until somebody chooses another. An API error on the name or on the code shows under the combobox.
- **To renew the list** (IBGE changes it about once a year): read `https://servicodados.ibge.gov.br/api/v1/localidades/municipios?view=nivelado` and write, per UF, `"{código} {nome}"` in alphabetical order without accents; `src/lib/cities.test.ts` checks the states, the codes and the count.

## Several phones (#65, D3)

Replaces the single "Telefone" field. A partner has 1 to 5 phones and exactly one is the **principal**: the one the list, the other screens, WhatsApp and the contract print use (AC-20). Rules and messages: the contract note at the top of `inbox/reports/be-partner-phones-r1.md`, AC-17 to AC-23.

**The block.** A `FieldSet` with the legend "Telefones" (like the type group), one row per phone, and the button "Adicionar telefone" (`outline`, icon `Plus`) under the rows. A new partner starts with one empty row; an existing one with the phones it has, the principal first (the order the API returns).

**A row** (desktop, one line: `phone | principal | remover`, with the label between phone and principal when Q6 is on):
- `PhoneInput`, visible label "Telefone 1", "Telefone 2"... (with one row only, "Telefone"). `autocomplete="tel-national"` on the first only.
- "Principal": a `RadioGroup` item with the visible label "Principal" and the accessible name "Principal, telefone 2" (the visible word is inside the name). **With one row the radio is not drawn** (the only phone is the principal; `is_main: true` is sent). From the second row on, every row has it; the group is a `fieldset` with the legend "Telefone principal" (`sr-only`).
- "Remover": ghost icon button (`Trash2`, 44 px target), `aria-label` "Remover telefone 2". On a single row it is not drawn (a partner needs a phone).

**Add.** "Adicionar telefone" appends an empty row, not principal, and moves the focus to its input. A polite status says "Telefone adicionado. 3 telefones." Nothing is saved until the form is.

**Maximum (5 rows).** The button is `disabled` and a line `text-sm text-muted-foreground` under it says "Limite de 5 telefones." (the button's `aria-describedby`; the line shows only at 5). Removing a row enables it again. The focus is never lost: adding the fifth row already moved it to the new input.

**Remove.** Removes the row at once, with no confirmation (nothing is lost before saving; the form's "Descartar as alterações?" still guards leaving). Focus goes to the input of the previous row (the first row's input if the first was removed); a polite status says "Telefone removido. 2 telefones." If the removed row was the **principal** and phones remain, **no radio is chosen**, "Escolha qual telefone é o principal." shows at once under the list (AC-20a), and the form does not save until one is chosen; no phone is promoted silently.

**Order.** Reordering is not offered. Rows keep their place when the principal changes (they do not jump); after saving the page shows the principal first, as the API returns.

**Validation placement.**
- Per row, under its `PhoneInput`, on blur and on submit: "Informe o telefone com DDD." (an empty row on submit, the extra ones too: the clerk fills it or removes it), "Confira o telefone. Exemplo: (14) 99999-9999.", and "Este telefone já está na lista." under the second of two equal numbers (compared after normalizing). On submit the first row with an error gets the focus.
- For the list as a whole, under the last row and above the button, in one `FieldError` tied to the `fieldset` by `aria-describedby`: "Escolha qual telefone é o principal.", "Um parceiro pode ter até 5 telefones." (the form prevents it; shown if the API still sends it), and any 422 on `phones`. **The API reports the field `phones` for the whole list, never a row**, so a 422 about a bad number or a duplicate is shown at the list with the API's message ("Telefone inválido." · "Este telefone já está na lista." · "Marque só um telefone como principal." · "Informe pelo menos um telefone." · "O rótulo do telefone ..."); the form's own checks catch these first, so this is the fallback. The focus goes to the first radio, or to the first input when no radio is drawn.
- A 422 on `phone` (path of old clients) cannot come from this form, which sends `phones`; if it does, it goes to the same list-level error.

**The label per phone (Q6, open).** The design has the field ready: "Rótulo (opcional)", text, up to 30 characters, placeholder "Celular, comercial...", between phone and "Principal" on desktop and under the phone on 360 px; the read-only view shows it beside the number. One constant controls it (`PHONE_LABEL_ENABLED`, false until the user answers Q6). **While it is off**: the field is not drawn, the list and the view show numbers only, and **the form still sends back the label each phone already has** (the `PATCH` replaces the whole set, so dropping the stored label would erase it); new phones go with `label: null`. The label is not exported (AC-22b).

**What is sent.** New: `POST /partners` with `phones: [{ phone, label?, is_main }]` (not the old `phone`). Edit: `phones` goes whole, and only when something in the list changed (a number, the principal, an added or removed row); otherwise it is not sent. This form never sends the old `phone`.

**Keyboard and screen reader.** Tab order per row: phone, label (when on), the radio group (one stop, on the chosen radio; arrow keys move between the rows' radios and choose), remover. "Adicionar telefone" comes after the last row. Every status above goes to one shared polite `role="status"`. The legend "Telefones" and the row labels name every control; an error is tied to its input or to the fieldset.

**360 px.** A row is a block: `PhoneInput` full width (44 px); the label (when on) full width under it; then a line with "Principal" at the start and "Remover" (44 px square) at the end. Rows are separated by `border-t` and `py-3`. "Adicionar telefone" is full width. No horizontal scroll.

**Other rules the screen follows:**

- The document must be unique within the company (the API refuses a duplicate).
- The partner has at least one type and no duplicates (the checkboxes make duplicates impossible).
- The state registration is 1 to 14 digits, or `ISENTO`. The field stops at 14 digits, so a longer number pasted is cut at the fourteenth; dots, dashes, slashes, and spaces typed or pasted are dropped (the API drops them too). Letters are accepted only as the start of the word ISENTO ("I", "IS", "ISE"...), in uppercase, and only while there are no digits.

## What the link can preset (`/parceiros/novo`)

The form reads these parameters when it opens:

| Parameter | Does |
|---|---|
| `tipo` | checks that type (the API's value: `broker`, `supplier`, `producer`, ...) |
| `nome` | fills "Nome" (trimmed, up to 200 characters); used when a purchase request sends the clerk to register a supplier whose name was already typed |
| `retorno` | a page of the app (only a path that starts with a single `/`, as in 12's `retorno`; the form rebuilds it from its path and parameters, without a `parceiro` already in it, and ignores anything else): after a successful save the form goes there with `parceiro={id}` added, and "Cancelar" goes there without it |
| `lote` and `arquivo` | ids of an import batch and one of its files, always both (`screens/fiscal/import.md` 5.6). The form reads the file's `partner_draft` through `GET /invoice-imports/{lote}` and pre-fills from it |
| `nota` | the id of a received note, when the conta from its duplicatas needs the partner (`screens/fiscal/import.md` 11.4). The form reads `GET /invoices/{nota}/partner-draft` and pre-fills from it. Ignored when `lote` is present |

This is what lets the finance forms opened from a purchase request (`screens/procurement/expense-from-request.md`) send the clerk to register the supplier and bring him back with the new supplier chosen (`title-form.md` reads `parceiro` for "Pagar a"; `input-purchase-form.md` reads it for "Fornecedor" when it is opened with `pedido`). Without these parameters the link "Cadastrar fornecedor" still works (`/parceiros/novo?tipo=supplier`); the clerk returns to the request by hand.

**Pre-fill from an imported note (`lote` and `arquivo`, or `nota`).** A CPF or CNPJ, an address and a phone never go in the URL, where browser history and logs would keep them: the URL carries only ids.

- **Filled, and all editable:** "Nome" (the suggested form of ADR 0018 Decision 6 and Erratum 1), "CPF ou CNPJ", the types, the inscrição estadual, the address, and the phone. A note with no XML gives only name, document and types, and a batch's PDF with only its key gives no name: the member types it, and the second sentence of the line below does not show. Nothing is saved until the member saves, through the normal `POST /partners` with all the rules of this page.
- **A line on top** (`Alert`, `info`): "Dados da nota. O nome foi ajustado para maiúsculas e minúsculas: confira." The second sentence shows only when the name differs from the note's.
- **What came from the note** is said under each field it filled, and read with it: "Da nota." while the value is the note's, "Na nota: {valor}" once the member changes it. Under the types: "Sugestão pela nota: {tipos}." The address has one mark, under its title, and the block opens filled.
- **A value the form would refuse** (a document or an inscrição estadual that fails the checks, a phone without DDD) arrives **empty with "Na nota: {valor}"** under the field, so it never blocks the form. The address is filled whole or not at all: with a part missing it stays closed and empty, with the note's text under the title.
- **While loading:** `Skeleton` on the fields. The form's own draft (6.20) is neither read nor written in this mode, because the batch or the note is the source.
- **Nothing is kept.** What came from the note lives only in the open page: leaving it, signing out or changing the company drops it, and a reload reads the note again. Without `partner:create` the note isn't read at all.
- **The partner already exists** (the answer's `partner` is set): no form; the line is "Já existe o parceiro {nome} com este documento." with "Voltar" to `retorno` with him chosen (`parceiro={id}`). For a removed one, "O parceiro {nome} com este documento foi removido." and the empty form.
- **Draft not available** (an id that is not the member's, a batch that expired, a file or note with no draft, 403 or 404, or 422 for an issued note): the form opens empty with the line "Não foi possível trazer os dados da nota. Preencha o cadastro."; `retorno` still works.
- **"Salvar e cadastrar outro" is not offered** in this mode: the member is on the way back to the batch.
- **A taken document:** 409 `partner_document_in_use` shows under the field, as anywhere on this page. When it is the note's own document (somebody registered it meanwhile), the form reads the note again and adds "É {nome}." and the link "Voltar com este parceiro", to `retorno` with him chosen: nobody is registered twice. Each CNPJ is its own partner: a branch never pre-selects its head office.

## Read-only view

Who has `partner:read` but not `partner:update` sees the same page without a form: `Alert` info "Você pode ver estes dados, mas não pode alterá-los.", a `dl` of `LabeledValue`s, and the button "Voltar" (an `outline` link to `/parceiros`). The address is not folded into one line: each of its fields is its own labeled row, with the same labels as the form.

```
|   Nome                  João da Silva                            |
|   CPF ou CNPJ           123.456.789-09                           |
|  Telefones             (14) 99999-1111  [Principal]             |
|                        (14) 3333-2222                           |
|   Tipo de parceiro      [Produtor] [Cliente]                     |
|   Inscrição estadual    Isento                                   |
|   CEP                   17500-000                                |
|   Rua                   Rua das Flores                           |
|   Número                120                                      |
|   Complemento           —                                        |
|   Bairro                Centro                                   |
|   UF                    SP · São Paulo                           |
|   Município             Marília                                  |
|   Código IBGE do município  3529005                              |
```

- **Telefones:** one row "Telefones" with a list (`ul`) of the numbers, the principal first with an outline `Badge` "Principal" after it (text, not only color); the label, when Q6 is on, in `text-muted-foreground` after the number ("(14) 3333-2222 · Comercial"). Every number is `Phone` (masked, `tabular-nums`).
- **Inscrição estadual:** the digits as saved; "Isento" for `ISENTO`; "Sem inscrição" when the partner has none.
- **Address, when there is one:** eight rows in this order: "CEP" (masked), "Rua", "Número", "Complemento" (a "—" with the hidden text "não informado" when empty), "Bairro", "UF" ("SP · São Paulo"), "Município", "Código IBGE do município".
- **No address:** a single row, "Endereço", with the value "—" (hidden text "não informado"), so the screen says there is none instead of leaving a gap.
- The types are outline `Badge`s, as in the list. A member with `partner:delete` and without `partner:update` still gets "Remover parceiro" in the header of this view, as in the read-only views of products and harvests (`inventory/product-form.md`), and a member with `partner_payment_account:create` and without `:read` gets "Nova conta para pagamento" (see "The partner's pages").

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page (edit) | loads the partner | `GET /partners/{id}` (`party_partner_get`) → the same item as the list, `address` being `null` when there is none |
| Cadastrar parceiro (submit; Enter) | on 201: toast "Parceiro cadastrado.", back to `/parceiros` (or to `retorno`, with `parceiro={id}` added) | `POST /partners` `{ name, phones, document, types, state_registration?, address? }` (`party_partner_register`; `RegisterPartnerBody`) → 201 with the partner. `address` is `{ street, number, complement?, district, city, city_code, state, zip }` |
| Salvar e cadastrar outro (new only; not from an imported note) | saves, toast "Parceiro cadastrado.", empties the form, focus on "Nome" | `POST /partners` |
| Salvar (edit) | sends only the changed fields. The address goes as a whole object when any of its fields changed, and as `address: null` when "Limpar endereço" emptied it; an inscrição estadual that was emptied goes as `state_registration: null`; a field that did not change is not sent. When nothing changed, no request is made at all, and the screen still shows the toast and goes back, as if it had saved. Toast "Alterações salvas."; back to `/parceiros` | `PATCH /partners/{id}` (`party_partner_update`; `UpdatePartnerBody` in `openapi.json`) → 200 with the partner. The document may be changed (same uniqueness rule); an unknown field is a 400 `bad_request` |
| Remover parceiro (edit) | the dialog of `partners.md`, with the warning of what he still has open; success toast "Parceiro removido." and back to the list | `DELETE /partners/{id}` (`party_partner_remove`) |
| Nova conta para pagamento (header, edit and read-only views; `partner_payment_account:create` without `:read`) | goes to `/parceiros/{id}/contas-para-pagamento/nova` (Q122) | none |
| Cancelar | back to `/parceiros` (or to `retorno`); with unsaved changes, asks "Descartar as alterações?"; a new one without `partner:read` goes to `/`, and the list in the breadcrumb is not a link | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | the real title area, then skeleton blocks for the fields |
| Submitting | "Cadastrando…" or "Salvando…" on the button; the form disabled |
| 422 `invalid` | the API's message under the field in `field`; a field of the address opens the block; a field not in the form goes to an `Alert` at the top |
| 409 `partner_document_in_use` (on register and on update; the 409 has no `field`) | under "CPF ou CNPJ", with the focus on it: the API's message, "Já existe um parceiro com este CPF ou CNPJ nesta companhia."; from an imported note, also the way back with him chosen ("What the link can preset") |
| 409 `conflict` (on update: the partner was changed at the same time) | `Alert` destructive at the top: the API's message with the button "Atualizar", which loads the partner again |
| Not found (edit) | the not-found state (6.7), "Voltar para parceiros" |
| Read-only (edit without `partner:update`) | the read-only view above: the fields as `LabeledValue`s, the address with one row per field, no buttons except "Voltar" (and "Remover parceiro" with `partner:delete`), and `Alert` info "Você pode ver estes dados, mas não pode alterá-los." |
| No permission | `ForbiddenState` |
| Error loading | `Alert` destructive with "Tentar de novo" |
| Lost answer on a register (no response, a timeout, a 5xx) | `Alert` destructive at the top of the form, focused: "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; what was typed stays (see "Sending again") |
| Already saved (200), in the form that lost the answer of the key's first request | info toast "Este registro já tinha sido salvo. Nada foi duplicado.", then as a success |
| Already saved (200) in any other case, 422 `idempotency_key_reused`, `idempotency_record_removed` | `Alert` destructive at the top of the form, focused, with "Este registro já tinha sido salvo. Nada foi duplicado." or the API's message; under it, the link "Ver parceiros", in another tab (only with `partner:read`), and the button "Registrar outro"; what was typed stays |
| Success | the toasts above |

## Sending again

The same rules as in `../finance/title-form.md`, "Sending again". What is particular here:

- The pending key is of the path `/partners`.
- The question about a partner with the same name isn't asked again when the same data is sent after a lost answer.
- "Registrar outro" after "Salvar e cadastrar outro" clears the form for another; otherwise it goes to the list.
- After a lost answer or an earlier record the partners are read again.
- Who can't read them gets no link, and goes to the home (`/`) instead of the list.

## Responsive

360 px: one column, every field full width at 44 px; document and phone stacked; the type checkboxes in one column of 44 px rows; `FormActions` is a sticky bottom bar with "Cancelar" and the primary button side by side; "Salvar e cadastrar outro" moves to an `outline` button under the title. The address block's pairs (número and complemento, UF and município) also stack. Opening the address block scrolls it into view.

## Accessibility

- Every field has a visible label; optional ones say "(opcional)". The type group is a `fieldset` with the legend "Tipo de parceiro" and its error is read with the group.
- The "Isento" checkbox is labelled "Isento de inscrição estadual" for screen readers.
- The `Collapsible` trigger is a button with `aria-expanded`; its title is "Endereço (opcional)".
- The municipality combobox is a `combobox` with a listbox, arrow keys, and type-ahead; the chosen value is read out.
- Tab order follows the visual order; after "Salvar e cadastrar outro" focus lands on "Nome" and a polite status says "Parceiro cadastrado. Formulário limpo."
- After a lost answer or an earlier record, focus goes to the `Alert`, and "Ver parceiros" says that it opens in another tab.

## Acceptance criteria covered

None (no feature spec). Derived: at least one type, no duplicates; unique document in the company; the state registration is digits or `ISENTO`; the address is optional and needed for the notes issued to the partner.

## Open points

- The municipality list is bundled with the app (Q6, decided; the API has no route for it). Clearing an address and clearing the inscrição estadual are `null` in the `PATCH` (`openapi.json`); they are no longer assumed.
- Whether a partner's phone can be a landline is assumed yes (10 or 11 digits).
- **Q6, the label per phone:** designed and switched off (`PHONE_LABEL_ENABLED`); turning it on is a one-line change plus the field's tests. Waiting for the user.
- Removing the principal leaves the choice to the clerk (AC-20a) instead of promoting the next phone; if the PO prefers an automatic promotion, say so.
