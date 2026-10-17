# Cadastrar ou editar parceiro

**Routes:** `/parceiros/novo` (register) and `/parceiros/{id}` (edit; also the read-only view) · **Layout:** App · **Users:** the office clerk and the owner · **Permission to open:** `partner:create` (new), `partner:read` (view), `partner:update` (edit), `partner:delete` (remove)

Rules: `backend/crates/party/docs/partners.md` (Partner entity, Partner usecases), `backend/crates/shared_kernel/docs/value-objects.md` (Document, Phone, Address, PartnerType). Patterns: `design-system.md` 6.3, 6.5, 7.6 to 7.8, 9.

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
| CPF ou CNPJ                       Telefone                       |
| [_____________________]           [_____________________]        |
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
|                                      [ Limpar endereço ]         |
|                                                                  |
|       [ Cancelar ] [ Salvar e cadastrar outro ] [ Cadastrar parceiro ] |
+------------------------------------------------------------------+
```

`max-w-3xl`. The first row of fields (CPF ou CNPJ, Telefone) shares a line from 768 px. The "Endereço" block is a `Collapsible`, closed on a new partner, and open on an existing one that has an address or when a field in it has an error. In edit mode the title is the partner's name and "Remover parceiro" is an `outline` destructive button in the `PageHeader` actions (owner or `partner:delete`); the third footer button does not exist.

## The partner's pages

In edit and view mode, the partner is a small group of sibling pages, reached with `SectionNav` (5.2) under the `PageHeader`, as Meu perfil and Minhas sessões are:

| Link | Route | Spec | Shown when |
|---|---|---|---|
| Dados | `/parceiros/{id}` | this one | always |
| Contas para pagamento | `/parceiros/{id}/contas-para-pagamento` | `payment-accounts.md` | owner or `partner_payment_account:read` |
| Impostos retidos | `/parceiros/{id}/impostos-retidos` | `producer-withholdings.md` | owner or `withholding_tax:read` |

The `SectionNav` is not drawn on `/parceiros/novo` (a partner that does not exist yet has no other page) and not when only "Dados" is visible. Each page keeps its own `h1` and `<title>` ("Dados" keeps the partner's name; the others say "Contas para pagamento de {nome}" and "Impostos retidos de {nome}"), and the breadcrumb is `Parceiros / {nome}` on all three. "Impostos retidos" shows for every partner and not only for producers: the module requires no type, and a partner who is a cerealista can sell grain too (Q31). The member who may not open a page does not see its link; a direct link shows `ForbiddenState`.

**A member who can register accounts but not read them (Q122).** A member with `partner_payment_account:create` and without `:read` has no "Contas para pagamento" link and cannot open the accounts list, which is where "Nova conta para pagamento" lives. So the header of "Dados" (edit and read-only views, never `/parceiros/novo`) gets the button **"Nova conta para pagamento"** (`outline`, icon `Plus`, a link to `/parceiros/{id}/contas-para-pagamento/nova`), beside "Remover parceiro" when that one shows. It is shown **only** when the member has `:create` and does not have `:read` (an owner has `:read`, so never to an owner): whoever reads the accounts uses the button of the list. It does not depend on `partner:update`. Below 640 px it is a full-width 44 px button under the title, above "Remover parceiro". It is a link like the ones of the `SectionNav`: it leaves the page without asking, as they do (6.3 asks only on `Cancelar`). The form it opens returns to this page (`payment-account-form.md`, "Where the page goes back to").

## Components

`PageHeader` (its actions: "Remover parceiro", "Nova conta para pagamento") with `Breadcrumb`, `SectionNav`, `FieldGroup`, `Field`, `Input`, `DocumentInput`, `PhoneInput`, `FieldSet` with a group of `Checkbox`, `Checkbox` ("Isento"), `Collapsible`, `CepInput`, `Select` (UF), a combobox (`Popover` + `Command`) for the município, `FormActions`, `ConfirmDialog` (`simple`), `Alert`, `Skeleton`, `Spinner`, `LabeledValue` (read-only mode).

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Nome | text | none | yes | empty; autofocus (new) | "Informe o nome." | `name` |
| CPF ou CNPJ | `DocumentInput` | CPF `000.000.000-00` or CNPJ `AA.AAA.AAA/AAAA-00` | yes | empty | "Informe um CPF ou CNPJ." · "CPF inválido. Confira os números." · "CNPJ inválido. Confira os caracteres." · "Documento incompleto. Um CPF tem 11 caracteres e um CNPJ tem 14." | `document` (no punctuation, uppercase) |
| Telefone | `PhoneInput` | `(00) 0000-0000` or `(00) 00000-0000` | yes | empty | "Informe o telefone com DDD." · "Confira o telefone. Exemplo: (14) 99999-9999." | `phone` (`+55…`) |
| Tipo de parceiro | group of `Checkbox`: Cliente (`customer`), Produtor (`producer`), Transportadora (`carrier`), Cerealista (`grain_merchant`), Motorista (`driver`), **Corretor** (`broker`: the person or company that earns a commission on a contract, `contract-form.md`), **Fornecedor** (`supplier`: a store or company the company buys from, `screens/procurement/`), **Funcionário** (`employee`: a person who works for the company; his work data is in `screens/staff/employee.md`, and a partner of this type can also be registered in one step from `screens/staff/employee-form.md`) | none | at least one | none checked; the URL's `tipo` (`broker`, `producer`, `supplier`, and the others' API values) checks that one when the form opens, which is how "Cadastrar corretor" leads here from a contract and "Cadastrar fornecedor" from a purchase request | "Escolha pelo menos um tipo." | `types` (no duplicates) |
| Inscrição estadual (opcional) | text; typing keeps only digits, at most 14 (the backend's limit: 1 to 14 digits), or the letters of the word ISENTO in uppercase | digits only | no | empty | "Use só números ou escreva ISENTO." (for example when only "ISE" was typed) | `state_registration` (`null` in the `PATCH` clears it) |
| Isento | `Checkbox` beside the field; checked sets the value to `ISENTO` and disables the text field; unchecked clears it | — | no | unchecked | — | `state_registration` (`ISENTO`) |
| CEP | `CepInput` | `00000-000` | when the address has any field | empty | "Informe o CEP." · "CEP inválido. Use 8 números." | `address.zip` (8 digits) |
| Rua | text, `autocomplete="address-line1"` | none | when the address has any field | empty | "Informe a rua." | `address.street` |
| Número | text, short | none | when the address has any field | empty | "Informe o número. Use S/N se não houver." | `address.number` |
| Complemento (opcional) | text | none | no | empty | — | `address.complement` |
| Bairro | text | none | when the address has any field | empty | "Informe o bairro." | `address.district` |
| UF | `Select` of the 27 states (two letters, name in the list: "SP · São Paulo") | none | when the address has any field | empty | "Escolha a UF." | `address.state` |
| Município | combobox, searchable, filtered by the UF; choosing one fills both the name and the IBGE code | none | when the address has any field | empty; disabled until a UF is chosen | "Escolha o município." | `address.city` and `address.city_code` (7 digits) |

**Address, all or nothing.** The address as a whole is optional, but it is stored as one group: if any field of it is filled, every field except the complemento is required, and the messages above appear when the form is submitted. "Limpar endereço" (ghost) empties the block and removes the requirement. The number accepts "S/N" as text.

**The municipality list.** The IBGE code is not something a clerk knows, and the frontend does not call outside services, so the combobox draws from a municipality list bundled with the app (`lib/`). Until that list exists, the block shows instead a field "Código IBGE do município" (`inputMode="numeric"`, 7 digits; empty: "Informe o código IBGE do município."; incomplete: "Código IBGE inválido. Use 7 números.") and a text field "Município" (empty: "Informe o município."). Both are required when the address is in use, like the combobox they replace. This is Q6 in `design-system.md`, section 14.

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
| `retorno` | a relative path (only a value that starts with a single `/`, as in 12's `retorno`): after a successful save the form goes there with `parceiro={id}` added, and "Cancelar" goes there too |

This is what lets the finance forms opened from a purchase request (`screens/procurement/expense-from-request.md`) send the clerk to register the supplier and bring him back with the new supplier chosen (`title-form.md` reads `parceiro` for "Pagar a"; `input-purchase-form.md` reads it for "Fornecedor" when it is opened with `pedido`). Without these parameters the link "Cadastrar fornecedor" still works (`/parceiros/novo?tipo=supplier`); the clerk returns to the request by hand.

## Read-only view

Who has `partner:read` but not `partner:update` sees the same page without a form: `Alert` info "Você pode ver estes dados, mas não pode alterá-los.", a `dl` of `LabeledValue`s, and the button "Voltar" (an `outline` link to `/parceiros`). The address is not folded into one line: each of its fields is its own labeled row, with the same labels as the form.

```
|   Nome                  João da Silva                            |
|   CPF ou CNPJ           123.456.789-09                           |
|   Telefone              (14) 99999-1111                          |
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

- **Inscrição estadual:** the digits as saved; "Isento" for `ISENTO`; "Sem inscrição" when the partner has none.
- **Address, when there is one:** eight rows in this order: "CEP" (masked), "Rua", "Número", "Complemento" (a "—" with the hidden text "não informado" when empty), "Bairro", "UF" ("SP · São Paulo"), "Município", "Código IBGE do município".
- **No address:** a single row, "Endereço", with the value "—" (hidden text "não informado"), so the screen says there is none instead of leaving a gap.
- The types are outline `Badge`s, as in the list. A member with `partner:delete` and without `partner:update` still gets "Remover parceiro" in the header of this view, as in the read-only views of products and harvests (`inventory/product-form.md`), and a member with `partner_payment_account:create` and without `:read` gets "Nova conta para pagamento" (see "The partner's pages").

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page (edit) | loads the partner | `GET /partners/{id}` (`party_partner_get`) → the same item as the list, `address` being `null` when there is none |
| Cadastrar parceiro (submit; Enter) | on 201: toast "Parceiro cadastrado.", back to `/parceiros` (or to `retorno`, with `parceiro={id}` added) | `POST /partners` `{ name, phone, document, types, state_registration?, address? }` (`party_partner_register`; `RegisterPartnerBody`) → 201 with the partner. `address` is `{ street, number, complement?, district, city, city_code, state, zip }` |
| Salvar e cadastrar outro (new only) | saves, toast "Parceiro cadastrado.", empties the form, focus on "Nome" | `POST /partners` |
| Salvar (edit) | sends only the changed fields. The address goes as a whole object when any of its fields changed, and as `address: null` when "Limpar endereço" emptied it; an inscrição estadual that was emptied goes as `state_registration: null`; a field that did not change is not sent. When nothing changed, no request is made at all, and the screen still shows the toast and goes back, as if it had saved. Toast "Alterações salvas."; back to `/parceiros` | `PATCH /partners/{id}` (`party_partner_update`; `UpdatePartnerBody` in `openapi.json`) → 200 with the partner. The document may be changed (same uniqueness rule); an unknown field is a 400 `bad_request` |
| Remover parceiro (edit) | `simple` `ConfirmDialog` as in `partners.md`; success toast "Parceiro removido." and back to the list | `DELETE /partners/{id}` (`party_partner_remove`) |
| Nova conta para pagamento (header, edit and read-only views; `partner_payment_account:create` without `:read`) | goes to `/parceiros/{id}/contas-para-pagamento/nova` (Q122) | none |
| Cancelar | back to `/parceiros` (or to `retorno`); with unsaved changes, asks "Descartar as alterações?" | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | the real title area, then skeleton blocks for the fields |
| Submitting | "Cadastrando…" or "Salvando…" on the button; the form disabled |
| 422 `invalid` | the API's message under the field in `field`; a field of the address opens the block; a field not in the form goes to an `Alert` at the top |
| 409 `partner_document_in_use` (on register and on update; the 409 has no `field`) | under "CPF ou CNPJ", with the focus on it: the API's message, "Já existe um parceiro com este CPF ou CNPJ nesta companhia." |
| 409 `conflict` (on update: the partner was changed at the same time) | `Alert` destructive at the top: the API's message with the button "Atualizar", which loads the partner again |
| Not found (edit) | the not-found state (6.7), "Voltar para parceiros" |
| Read-only (edit without `partner:update`) | the read-only view above: the fields as `LabeledValue`s, the address with one row per field, no buttons except "Voltar" (and "Remover parceiro" with `partner:delete`), and `Alert` info "Você pode ver estes dados, mas não pode alterá-los." |
| No permission | `ForbiddenState` |
| Error loading | `Alert` destructive with "Tentar de novo" |
| Success | the toasts above |

## Responsive

360 px: one column, every field full width at 44 px; document and phone stacked; the type checkboxes in one column of 44 px rows; `FormActions` is a sticky bottom bar with "Cancelar" and the primary button side by side; "Salvar e cadastrar outro" moves to an `outline` button under the title. The address block's pairs (número and complemento, UF and município) also stack. Opening the address block scrolls it into view.

## Accessibility

- Every field has a visible label; optional ones say "(opcional)". The type group is a `fieldset` with the legend "Tipo de parceiro" and its error is read with the group.
- The "Isento" checkbox is labelled "Isento de inscrição estadual" for screen readers.
- The `Collapsible` trigger is a button with `aria-expanded`; its title is "Endereço (opcional)".
- The municipality combobox is a `combobox` with a listbox, arrow keys, and type-ahead; the chosen value is read out.
- Tab order follows the visual order; after "Salvar e cadastrar outro" focus lands on "Nome" and a polite status says "Parceiro cadastrado. Formulário limpo."

## Acceptance criteria covered

None (no feature spec). Derived: at least one type, no duplicates; unique document in the company; the state registration is digits or `ISENTO`; the address is optional and needed for the notes issued to the partner.

## Open points

- The municipality list is bundled with the app (Q6, decided; the API has no route for it). Clearing an address and clearing the inscrição estadual are `null` in the `PATCH` (`openapi.json`); they are no longer assumed.
- Whether a partner's phone can be a landline is assumed yes (10 or 11 digits).
