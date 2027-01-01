# Cadastrar ou editar conta para pagamento

**Routes:** `/parceiros/{id}/contas-para-pagamento/nova` (register, in steps, 6.20) and `/parceiros/{id}/contas-para-pagamento/{conta_id}` (edit, one page; also the read-only view) · **Layout:** App · **Users:** the financial clerk, the owner · **Permission to open:** `partner_payment_account:create` (new); `partner_payment_account:read` (view); `partner_payment_account:update` (edit, which also needs `:read`, because the page loads the account with `party_partner_payment_account_get`, and that needs it); **and `partner:read` in every case**, because the title, the breadcrumb, and "O próprio {nome}" use the partner's name; without it the page is the `ForbiddenState` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/party/docs/payment-accounts.md` (PartnerPaymentAccount, The primary, The owners are told, Usecases, Routes, Errors), `docs/product/features/partner-payment-accounts.md` (AC-1 to AC-10). Patterns: `design-system.md` 6.3, 6.5, 6.20 (step forms and the draft), 7.6 to 7.8, 8, 9. The backend named the operations `party_partner_payment_account_{register,list,get,update,remove}`, and this spec uses them (`_register`, `_get`, `_update`; `_list` and `_remove` are in `payment-accounts.md`).

## Purpose

Register one way to pay a partner, with only what that way needs: a PIX key and its type, or a bank account for a TED, or nothing more for boleto, cheque, and dinheiro. Then, if it is useful, who receives it when it is not the partner, a note, and whether it is the principal.

A new account has up to 8 questions (a bank account: the way, the bank, the branch, the number, the kind, the holder, the notes, the principal), so it is a **step form** (6.20) of two steps. Editing one is a single page. The way of paying never changes after it is registered: another way is another account (AC-8).

**Money goes where this says, so the form says what happens:** every account added or changed makes the system tell the owners, by e-mail and WhatsApp, without the key or the account. The last step says it above the button.

## Flow (register)

```mermaid
flowchart TD
    A["/parceiros/{id}/contas-para-pagamento/nova"] --> B["Etapa 1: Forma de pagamento"]
    B -->|"PIX"| P["tipo da chave e chave"]
    B -->|"Conta bancária"| T["banco, agência, número, tipo de conta"]
    B -->|"Boleto, Cheque, Dinheiro"| N["nada mais nesta etapa"]
    P --> C["Etapa 2: Titular e observações (opcional)"]
    T --> C
    N --> C
    C -->|"POST /partners/{id}/payment-accounts"| D{"Resposta"}
    D -->|"201"| E["toast e volta para R (ver 'Para onde a página volta')"]
    D -->|"409 payment_account_exists"| F["volta à etapa 1, erro na chave ou no número"]
    D -->|"422 com campo"| G["volta à etapa do campo"]
```

## The steps

| # | Etapa | Questions (labels) | Shows when | API fields it holds |
|---|---|---|---|---|
| 1 | Forma de pagamento | "Forma de pagamento"; then, for PIX, "Tipo da chave" and "Chave PIX"; for Conta bancária, "Banco", "Agência", "Número da conta", and "Tipo de conta" | always | `method`, `pix.key_type`, `pix.key`, `bank_account.bank_code`, `bank_account.branch`, `bank_account.number`, `bank_account.kind` |
| 2 | Titular e observações (opcional) | "Quem recebe", and, for "Outra pessoa", "Nome do titular" and "CPF ou CNPJ do titular"; "Observações"; "Conta principal" | always | `holder`, `notes`, `primary` |

There is **no review** (two data steps, 6.20). Step 1 has at most 5 questions; for boleto, cheque, and dinheiro it has the one that decides the rest, as 6.20 allows. Step 2 is entirely optional: its line says "Estes dados são opcionais. Continue se não tiver agora."

**Opening:** step 1. **"Cadastrar e adicionar outra"** (the partner often has a PIX key and a bank account) saves, keeps nothing (the partner is the route), clears the form, and opens on step 1. **Where each API error goes:** `method`, `pix_key` or `pix.key_type`, and the bank's fields to step 1; `holder`, `notes`, and `primary` to step 2; the 409 `payment_account_exists` to step 1. **Link parameters:** none.

**The draft (6.20):** `formId` is `conta-para-pagamento:{partner_id}`, so a draft belongs to one partner. `sensitive`, kept out of the draft: "Chave PIX", "Agência", "Número da conta", and "CPF ou CNPJ do titular". Kept: the way, the key type, "Banco", the type of account, who receives, the holder's name, the notes, and the principal. A restored draft says, for example, "Por segurança, não guardamos: Chave PIX, CPF ou CNPJ do titular. Preencha de novo." The notes are free text and the audit marks them personal; `security-qa` decides whether they stay in the draft.

## Layout

Step 1, a bank account, desktop:

```
+------------------------------------------------------------------+
| Parceiros / Pedro / Nova conta para pagamento                    |
|                                                                  |
| Nova conta para pagamento de Pedro                               |
|                                                                  |
|  (1) Forma de pagamento --- ( 2 ) Titular e observações (opcional)|
|                                                                  |
| Etapa 1 de 2                                      [ X Cancelar ] |
| Forma de pagamento                                               |
|                                                                  |
| Forma de pagamento                                               |
| ( ) PIX   (•) Conta bancária (TED)   ( ) Boleto                  |
| ( ) Cheque   ( ) Dinheiro                                        |
| Banco (código)        Agência           Número da conta          |
| [ 001 ]               [ 0101 ]          [ 12345-6 ]              |
| Tipo de conta                                                    |
| (•) Corrente   ( ) Poupança                                      |
|                                                  [ Continuar ]   |
+------------------------------------------------------------------+
```

Step 2, desktop:

```
| Etapa 2 de 2                                      [ X Cancelar ] |
| Titular e observações (opcional)                                 |
| Estes dados são opcionais. Continue se não tiver agora.          |
|                                                                  |
| Quem recebe                                                      |
| (•) O próprio Pedro      ( ) Outra pessoa                        |
| Observações (opcional)                                           |
| [____________________________________________]                   |
| [x] Conta principal                                              |
|                                                                  |
| Cadastrar ou mudar uma conta para pagamento gera um aviso aos    |
| donos da companhia, no sininho do sistema, sem a chave nem os    |
| dados da conta.                                                  |
|                                                                  |
|          [ Voltar ] [ Cadastrar e adicionar outra ] [ Cadastrar conta para pagamento ] |
```

`max-w-2xl`. The breadcrumb above is the one of a member who can read the accounts; without `partner_payment_account:read` it has no "Contas para pagamento" crumb (below, "Para onde a página volta"). Step 1's first question is five large bordered options (a `RadioGroup`, large rows from 768 px and a 2-column grid of 44 px options below, as the kind of movement is), each with its icon from 7.10; the fields of the chosen way appear under it and the change is announced to a screen reader (the polite status, below). For boleto, cheque, and dinheiro, a line under the options says what the way means: Boleto "Cada boleto vem junto com a cobrança. Use as observações para dizer como ele chega."; Cheque "O titular, se houver, é para quem o cheque é feito."; Dinheiro "O titular, se houver, é quem recebe o dinheiro."

Edit (one page, `max-w-2xl`; the title is "Conta para pagamento de Pedro · {resumo}", where `{resumo}` is the unique name of the account in the partner's list, built as in `payment-accounts.md` ("PIX (celular) de Maria Souza", "PIX (celular), cadastrada em 12/10/2026 às 14:32"). It needs the whole list, so the page also reads `GET /partners/{id}/payment-accounts`, and the `<title>` is "Conta para pagamento de Pedro · {resumo} · {APP_NAME}"):

```
| Forma de pagamento        PIX                                    |
| A forma de pagamento não muda. Para pagar de outro jeito,        |
| cadastre outra conta.                                            |
| Tipo da chave   [ Celular v ]                                    |
| Chave PIX       [ (14) 99999-1111 ]                              |
|                                                                  |
| Titular e observações                                            |
| ...as same fields as step 2...                                   |
| [ ] Tornar esta a conta principal   (or: "Esta é a conta        |
|     principal. Para trocar, torne outra conta a principal.")      |
|                                                                  |
|                         [ Cancelar ] [ Salvar ]                  |
```

Phone (360 px): one column, 44 px fields, the five ways in a 2-column grid; the sticky bar (6.20): step 1 `Continuar` full width, step 2 `Voltar` and the saving button; "Cadastrar e adicionar outra" is the `outline` button at the end of the content.

## Components

`StepForm` (`mode="steps"` for a new account, `mode="page"` for edit, 6.20), `PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `FieldSet` with `RadioGroup` (the way, the type of account, who receives), `Select` (key type), `DocumentInput`, `PhoneInput`, `Input`, `Textarea`, `Checkbox`, `Alert`, `ConfirmDialog` (`simple`), `Skeleton`, `Spinner`, `LabeledValue` (edit and read-only mode).

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Forma de pagamento | `RadioGroup`: "PIX" (`pix`), "Conta bancária (TED)" (`bank_account`), "Boleto" (`boleto`), "Cheque" (`check`), "Dinheiro" (`cash`) | none | yes | none (new); fixed text (edit) | "Escolha a forma de pagamento." | `method` |
| Tipo da chave (PIX) | `Select`: "CPF ou CNPJ" (`document`), "Celular" (`phone`), "E-mail" (`email`), "Aleatória" (`random`) | none | yes | none | "Escolha o tipo da chave." | `pix.key_type` |
| Chave PIX | by the type: **CPF ou CNPJ** is a `DocumentInput` (7.6: `inputMode="text"`, because a CNPJ can have letters; `autocapitalize="characters"`, `autocomplete="off"`); **Celular** a `PhoneInput` (7.7); **E-mail** an `Input type="email"` (7.8); **Aleatória** an `Input`, `autocomplete="off"`, `autocapitalize="none"`, `spellcheck="false"`, in `font-mono`. Changing the type clears the key, and a polite status says "Chave PIX limpa: o tipo mudou." | by type | yes (PIX) | empty | CPF ou CNPJ: the messages of 7.6 · Celular: those of 7.7 · E-mail: "Informe o e-mail." · "Confira o e-mail. Exemplo: nome@empresa.com.br." · Aleatória: "Informe a chave aleatória." · "Confira a chave aleatória. Ela tem letras e números separados por hífens." · from the API (422 `invalid` on `pix_key`): "A chave PIX não é válida para o tipo escolhido." | `pix.key` (a document without punctuation; a phone as `+55…`; an e-mail and a random key in lowercase) |
| Banco (código) | `Input`, text, `inputMode="numeric"`, `max-w-32`, placeholder "001"; no mask and no length rule, because the API takes any text up to 200 characters ("never stricter", 7) | none | yes (bank) | empty | "Informe o código do banco." | `bank_account.bank_code` |
| Agência | `Input`, text, `inputMode="text"` (letters and a dash are kept, and a numeric keypad would not let the person type them; Q123) | none | yes (bank) | empty | "Informe a agência." | `bank_account.branch` |
| Número da conta | `Input`, text, `inputMode="text"` (the check digit is typed with it, with a dash or a letter: "12345-6", "12345-X"; Q123) | none | yes (bank) | empty | "Informe o número da conta, com o dígito." | `bank_account.number` |
| Tipo de conta | `RadioGroup`: "Corrente" (`checking`), "Poupança" (`savings`) | none | yes (bank) | none | "Escolha o tipo de conta." | `bank_account.kind` |
| Quem recebe | `RadioGroup`: "O próprio {nome do parceiro}" (no holder) and "Outra pessoa" | none | yes | "O próprio {nome}" | none | `holder` (absent, or `null` on edit, for the partner himself) |
| Nome do titular | `Input`, text, `autocomplete="off"`, max 200 characters; only for "Outra pessoa" | none | yes (when "Outra pessoa") | empty | "Informe o nome do titular." · "Informe o nome e o CPF ou CNPJ do titular." (the API's, when it answers both missing) | `holder.name` |
| CPF ou CNPJ do titular | `DocumentInput` (7.6: `inputMode="text"`, `autocapitalize="characters"`, `autocomplete="off"`); only for "Outra pessoa" | CPF or CNPJ | yes (when "Outra pessoa") | empty | the messages of 7.6 | `holder.document` |
| Observações (opcional) | `Textarea`, 2 rows, no limit shown (10.000 at most); placeholder "Ex.: o boleto chega por e-mail" | none | no | empty | "Use no máximo 10.000 caracteres." | `notes` (`null` clears it on edit) |
| Conta principal | `Checkbox` "Conta principal". **With `partner_payment_account:read`** the screen reads the partner's list and knows: for the first account the checkbox is checked and disabled, with the line "A primeira conta é a principal."; otherwise it is unchecked, and checked it takes the place of the current principal, with the line "Passa a ser a conta usada nos próximos pagamentos." **Without `:read`** (a member with only `:create`) the list answers 403 and is not called, so the screen cannot know: the checkbox is unchecked and enabled, with the line "Se esta for a primeira conta de {nome}, ela vira a principal sozinha."; checked, it sends `primary: true`; unchecked, it sends nothing (the API makes the first account the principal by itself) | none | no | checked (the first, known), else unchecked | the API's 422 `invalid` on `primary` ("Escolha outra conta como principal.") never arises: the form sends `true` or nothing | `primary` (`true` only) |

**Helper under "Chave PIX"** (a `FieldDescription` tied to the input by `aria-describedby`). The field appears when a type is chosen; its helper names the type:

| Type | Helper | Hidden status when the type changes and the key is cleared |
|---|---|---|
| CPF ou CNPJ | "Digite o CPF ou CNPJ da chave." | "Chave PIX limpa: o tipo mudou." |
| Celular | "Digite o celular da chave." | the same |
| E-mail | "Digite o e-mail da chave." | the same |
| Aleatória | "Digite a chave aleatória." | the same |

The status is only said when the key had a value.

**Polite statuses of step 1** (one hidden `p` with `role="status"`, 6.20; each says only what changed, and none says a value):

| When | Text |
|---|---|
| The person chooses PIX | "Campos do PIX mostrados" |
| The person chooses Conta bancária | "Campos da conta bancária mostrados" |
| The person leaves PIX for Boleto, Cheque, or Dinheiro | "Campos do PIX ocultos" |
| The person leaves Conta bancária for Boleto, Cheque, or Dinheiro | "Campos da conta bancária ocultos" |
| PIX to Conta bancária, or the reverse | only the group that appears is said ("Campos da conta bancária mostrados", "Campos do PIX mostrados"), because the swap is one event |
| The key type changed and the key had a value | "Chave PIX limpa: o tipo mudou." |
| After "Cadastrar e adicionar outra" | "Conta para pagamento cadastrada. Formulário limpo. Etapa 1 de 2." |
| `Continuar` with errors | "Corrija 1 campo para continuar." · "Corrija {n} campos para continuar." (6.20) |

**Rules the screen shows** (the API enforces them):

- **Boleto, cheque, and dinheiro** keep nothing but the holder and the notes; each can exist once per partner (409 `payment_account_exists`).
- **The same PIX key, or the same bank, branch, and number, twice** for one partner is a 409 `payment_account_exists` too ("Esta conta já está cadastrada para este parceiro."), shown under the key (PIX), under "Número da conta" (bank), or, for the three plain ways, as an `Alert` at the top of step 1. The 409 has no `field`, so the screen puts it where the person can fix it.
- **A holder needs both fields.** "Outra pessoa" asks for the name and the document; leaving "O próprio {nome}" sends no holder.
- **A removed partner** answers 404 (the not-found state).
- The notice to the owners (above the button of step 2, and as the line under the title of the edit page): "Cadastrar ou mudar uma conta para pagamento gera um aviso aos donos da companhia, no sininho do sistema, sem a chave nem os dados da conta." It does not promise the delivery.

## Where the page goes back to

A member can hold `partner_payment_account:create` without `:read` (the matrix lets the permissions be granted one by one). The accounts list answers 403 to that member and shows the `ForbiddenState`, so the form must not send them there. The page has **one return destination R**, decided when it opens from the member's permissions:

| The member has | R | Name of R in texts |
|---|---|---|
| `partner_payment_account:read` (or is an owner) | `/parceiros/{id}/contas-para-pagamento` | "Contas para pagamento" |
| no `:read` (only `:create` on the new route) | `/parceiros/{id}` (the partner's data page; the form already needs `partner:read`) | the partner's name ("Pedro") |

R is used, with no exception, by:

- **Cancelar**, after "Descartar as alterações?" when the form is dirty (6.20, 6.3);
- **the save**: the saving button of step 2, and "Salvar" of the edit page, after their toast. "Cadastrar e adicionar outra" does not leave the page;
- **the breadcrumb**: with `:read` it is "Parceiros / Pedro / Contas para pagamento / {last}", and the crumb "Contas para pagamento" links to R; without `:read` the crumb does not exist and the trail is "Parceiros / Pedro / {last}" ("Pedro" links to `/parceiros/{id}`, which is R). `{last}` is "Nova conta para pagamento", "Editar conta para pagamento", or "Conta para pagamento" (read-only), and is not a link;
- **the back link below 640 px** (the breadcrumb's single `ghost` link with `ChevronLeft`, `app-shell.md`): its name is the name of R above ("Contas para pagamento" or "Pedro");
- **the "Voltar"** of the read-only view, and the button of the not-found state: "Voltar para as contas do parceiro" with `:read`, "Voltar para o parceiro" without. When the partner himself is the 404, the button goes to `/parceiros` ("Voltar para parceiros").

The member without `:read` sees the toast "Conta para pagamento cadastrada." on the partner's data page as the only proof: that is why the toast is not shortened, and the success text never says "na lista". That member opens the form from the header of the partner's data page, which has the button "Nova conta para pagamento" for exactly this case (`partner-form.md`, "The partner's pages"; Q122). R is that same page, so the round trip is short.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page (edit) | loads the account, the partner, and the partner's list (for `{resumo}`) | `GET /partners/{id}/payment-accounts/{conta_id}` (`party_partner_payment_account_get`); `GET /partners/{id}`; `GET /partners/{id}/payment-accounts`; 404 `not_found` also for a removed partner or an account of another partner |
| Open the page (new) | reads the partner and, with `partner_payment_account:read`, whether it has accounts (to know if this is the first). Without `:read` the list is not called | `GET /partners/{id}` (`party_partner_get`); `GET /partners/{id}/payment-accounts` (`party_partner_payment_account_list`), only with `:read` |
| Cadastrar conta para pagamento (the saving button of step 2; Enter) | on 201: toast "Conta para pagamento cadastrada.", then to R (above: the accounts list, or the partner's page without `:read`) | `POST /partners/{id}/payment-accounts` `{ method, pix?: { key_type, key }, bank_account?: { bank_code, branch, number, kind }, holder?: { name, document }, notes?, primary? }` (`party_partner_payment_account_register`) → 201 with the account; the method's object only for its own method |
| Cadastrar e adicionar outra | saves, shows the toast "Conta para pagamento cadastrada.", clears the form, opens on step 1, and says in the hidden status "Conta para pagamento cadastrada. Formulário limpo. Etapa 1 de 2." The account just saved counts as existing: the "Conta principal" checkbox is now unchecked and enabled (with `:read`, the list is read again) | the same call |
| Salvar (edit) | sends only what changed; toast "Alterações salvas."; then to R. `holder: null` and `notes: null` clear them; `primary: true` makes it the principal; only the object of the account's own method is ever sent. A save that changes nothing sends nothing and still shows the toast | `PATCH /partners/{id}/payment-accounts/{conta_id}` (`party_partner_payment_account_update`); `method`, or another method's object, is a 422 `invalid` on `method` ("A forma de pagamento não muda. Cadastre outra conta."): the form never sends them |
| Cancelar | to R; a new account asks "Descartar as alterações?" when dirty and discards the draft (6.20); an edit asks the same (6.3) | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | the real title area, then skeleton blocks for the fields |
| Submitting | "Cadastrando…" or "Salvando…" on the button; the form disabled |
| 422 `invalid` | the API's message under the field in `field` (`pix_key`, `holder`, `notes`, and the bank's fields), and the form goes to the step that has it (6.20) |
| 409 `payment_account_exists` | under the key or the number, or an `Alert` at the top of step 1 for boleto, cheque, and dinheiro, with the API's message "Esta conta já está cadastrada para este parceiro." |
| 404 `not_found` | the not-found state (6.7). The account is missing or is another partner's: "Voltar para as contas do parceiro" (to R; "Voltar para o parceiro" without `:read`). The partner is removed: "Voltar para parceiros" (`/parceiros`) |
| 409 `conflict` | `Alert` destructive at the top with the API's message and "Atualizar" (edit), which reads the account again |
| Read-only (edit without `partner_payment_account:update`) | the fields as `LabeledValue`s (a `PaymentAccountSummary`), `Alert` info "Você pode ver estes dados, mas não pode alterá-los.", and only "Voltar" |
| No permission | `ForbiddenState`: without the route's permission (`:create`, `:read`, or `:update` plus `:read`) or without `partner:read` |
| After "Cadastrar e adicionar outra" (hidden status) | "Conta para pagamento cadastrada. Formulário limpo. Etapa 1 de 2." |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| A restored draft | the notice of 6.20, above step 1 |
| Success | the toasts above |

## Responsive

360 px as above. The key, agency, and number fields are full width at 44 px; `inputMode` is `numeric` only for "Banco (código)"; `text` for "Agência" and "Número da conta" (a dash and letters must be typeable; Q123) and for the CPF ou CNPJ (the PIX key and the holder's document; 7.6, because a CNPJ can have letters, with `autocapitalize="characters"`); `tel` for the PIX phone; and `email` for the PIX e-mail.

## Accessibility

- The way, the type of account, and who receives are `fieldset`s with legends and real radios; the explanation of boleto, cheque, and dinheiro is tied by `aria-describedby`. The fields that appear or go away are announced politely, in the words of the table "Polite statuses of step 1" ("Campos do PIX mostrados", "Campos da conta bancária mostrados", "Campos do PIX ocultos", "Campos da conta bancária ocultos").
- The key's field is labelled "Chave PIX" and its helper names the type ("Digite o CPF ou CNPJ da chave.", "Digite o celular da chave.", "Digite o e-mail da chave.", "Digite a chave aleatória."), tied by `aria-describedby`. The `autocomplete` is `off` on the key, the agency, and the number: nothing here should be remembered by the browser.
- The disabled "Conta principal" of a first account keeps its reason as visible text. After a failed submit, focus goes to the first invalid field, on the step that has it.
- All of 6.20 for the steps, the focus, the statuses, and the draft; none of it is repeated here.

## Acceptance criteria covered

From `docs/product/features/partner-payment-accounts.md`:

| AC | Where |
|---|---|
| AC-1 (the first PIX key of type CPF is saved without punctuation and is the principal) | step 2's checked and disabled "Conta principal"; the key's value is sent without punctuation |
| AC-2 (a second account is not the principal; making it the principal moves it; `primary: false` is refused) | the unchecked checkbox; the form sends `true` or nothing |
| AC-3 (a key that does not match its type is `invalid` on `pix_key`; a phone in E.164, an e-mail and a random key in lowercase) | the field's behavior by type, the messages, and the API's message under it |
| AC-4 (a bank account without its bank, branch, number, or kind is `invalid` on the missing field) | the required fields of the bank and their messages |
| AC-5 (boleto, cheque, and dinheiro hold only the holder and the notes; a second one, or a repeated key or account, is 409 `payment_account_exists`) | the way's explanation lines and the 409's places |
| AC-6 (a holder needs the name and the document, and the document is checked) | "Nome do titular" and "CPF ou CNPJ do titular" |
| AC-8 (the way does not change) | the edit page's fixed "Forma de pagamento" and its sentence; the form never sends `method` |
| AC-10 (the owners are told) | the sentence above the saving button and under the edit page's title |

AC-7 is in `payment-accounts.md`; AC-9 is the permission of each route.

## Open points

- The key type "Celular" sends `+55…` as the partner's phone does (7.7); the API keeps it in E.164.
- Whether the draft may keep the notes is for `security-qa` (above).
- Decided: a member with `:create` and without `:read` opens this form from a button in the header of the partner's data page (Q122), and "Agência" and "Número da conta" use `inputMode="text"` while only "Banco (código)" is `numeric` (Q123).
