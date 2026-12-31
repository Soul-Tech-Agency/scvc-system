# Patterns: step-by-step forms (section 6.20)

### 6.20 Step-by-step forms (`StepForm`)

A form that registers a new record and asks many questions is split into **etapas**: one topic per screen, a plain "Etapa 2 de 4", the same two buttons every time, and a last look before saving. It exists because the team came from a tool they found very confusing and could not adapt to (Q108), and because employees will use the system on their phones. Every choice below trades fewer clicks for fewer decisions per screen. Created for the registration forms; the inventory and fiscal forms are converted (the movement and the received note are built in steps), the other modules follow in their own tasks, the fiscal rule waits for Pending 1 of `fiscal`, and 6.20 ends with the list of what each existing form should do.

**The pattern in seven rules** (the rest of the section is detail):

1. A new record with **6 or more questions** is a step form. With 5 or fewer it is one page (6.3).
2. A step is **one topic**, at most 5 questions, named in two or three words.
3. The screen always says **"Etapa {n} de {total}" in words**. A bar or dots alone is never the indicator.
4. At the bottom there are **two buttons: `Voltar` and `Continuar`**; on the last step the second one is the verb that saves. `Cancelar` is always in the same place, at the top.
5. `Continuar` checks **only this step** and shows the errors on this step. A step the person has not reached shows no error.
6. **Going back loses nothing.** Nothing is saved on the server until the last button, and what was typed is kept as a draft in this browser tab, so even a reload does not lose it. Only `Cancelar` discards it.
7. It is **the same on a phone and on a desktop**; only the layout changes. **Editing is one page with sections**, never steps.

#### When a form uses steps

Count the questions of the **new record**, in its largest regular branch (the longest kind the person chooses in normal work, not an edge case):

| What | Counts |
|---|---|
| A field, a group of options (radios or checkboxes), a picker | 1 each |
| A field with its companion ("Saldo negativo" with the value, "Isento" with the inscrição estadual) | 1 together |
| A closed `Collapsible` of optional fields | 1 |
| A big block: `PermissionsField`, a list of items, `InstallmentsField`, `AddressFields` | 4 |
| A field the link already fills (`?produto=`, `?tipo=`) | 1, as if empty |

| Count | The form |
|---|---|
| 5 or fewer | one page with sections (6.3) |
| 6 or more | steps, when the questions divide into at least two steps by the rules below; otherwise one page with `h2` sections |

Why 6: a phone shows 4 to 5 fields (about 88 px each) between the header and the sticky bar. Up to 5 questions the person sees almost the whole form and knows how much is left. From 6 something is always below the screen and there is no way to tell how much, so the step count ("Etapa 1 de 3") does what the scroll bar cannot. Under 6, steps cost a tap and give nothing back. A count (not a judgment about the screen's importance) decides, so two authors reach the same answer.

**The number is a trial (Q109, decided).** The user chose 6 and wants to see whether it works well, so it is revisited after the converted forms have been in use: if pages of 4 or 5 questions feel long on a phone, or steps feel heavy on the short forms, the number moves. It is one constant of the count, so changing it changes no other rule of this section.

The cost falls on the clerk's high-volume forms (they are in steps like the others, Q110), so they are protected: `Enter` continues, the form opens on the first step that still has something to fill, and "cadastrar outro" returns there, so a repeated entry walks only the steps that are empty (see "What is kept and where it opens").

#### Grouping and naming the steps

- **By topic, in the order the person has the information in hand:** what or who first, then how much, how it is paid, and the optional extras last. The question that changes the rest of the form (the kind of movement, the kind of contract) opens step 1.
- **2 to 5 questions per step.** Two exceptions: a step whose single question decides the rest of the form (the kind), and a big block (matrix, items, parcelas, address), which sits alone or with one short question beside it.
- **2 to 5 steps in all**, the review included. A form that needs a sixth step is two forms, or asks too much.
- **Optional-only topics go in the last data step**, and its name ends with " (opcional)" (the same marking as a field, 6.3). Nothing in it is required, so `Continuar` works with it empty, and the line under its title says so.
- **A name is what the person is dealing with:** a noun phrase of one to three words, in the business's words, and the same text in the progress, in the `h2` of the step, and in the review: "O parceiro", "Produto e quantidade", "O preço", "O pagamento", "Dados para nota (opcional)". Never a verb, "Informações gerais", "Dados básicos", "Outros", or "Mais".
- **A step that does not apply is removed** (the permissions of an owner; the payment of a purchase left "Definir depois"). It happens only because of an answer given before it. The progress recounts at once and a hidden polite text says "Agora são {n} etapas." (one left: "Agora é uma etapa só."). With one step left the progress goes away and its button becomes the saving verb.
- A step never depends on a later one. The steps are shown in the same order for everyone.

#### Layout

Regions, top to bottom: the `PageHeader` (`h1` = "Novo parceiro", "Registrar compra de insumos"; the breadcrumb from 640 px, and no breadcrumb below it, because `Cancelar` is the way out); the **step header** (the line "Etapa 2 de 4" at the left and `Cancelar` at the right, then the progress, then the step's `h2`, and under it, when the title is not enough, one line of `text-muted-foreground`); the **step body** (fields as in 6.3: one column, `gap-4`, `max-w-2xl`, `max-w-3xl` for an address or a matrix); and the **actions bar**.

Desktop, step 1 of 4 (a purchase of supplies):

```
+------------------------------------------------------------------+
| Compras de insumos / Registrar compra                            |
|                                                                  |
| Registrar compra de insumos                                      |
|                                                                  |
|  (1) A compra --- ( 2 ) Itens --- ( 3 ) O pagamento --- ( 4 ) Conferir |
|                                                                  |
| Etapa 1 de 4                                      [ X Cancelar ] |
| A compra                                                         |
|                                                                  |
| Fornecedor                           Data da compra              |
| [ Posto Boa Estrada        v ]       [ 14/10/2026 ] [cal]        |
| Nota (opcional)                      Categoria                   |
| [ 123456 ]                           [ Combustível           v ] |
|                                                                  |
|                                                  [ Continuar ]   |
+------------------------------------------------------------------+
```

Phone, 360 px, step 2 of 4:

```
+------------------------------+
| (=)  SCVC Sistemas           |  shell header
|------------------------------|
| Registrar compra de insumos  |  h1
| Etapa 2 de 4    [ X Cancelar]|
| [██████████░░░░░░░░░░]       |  Progress, aria-hidden
| Itens                        |  h2
|                              |
| Item 1                       |
| Produto                      |
| [ Diesel S10            v ]  |
| Quantidade                   |
| [ 2.000 ] [ L ]              |
| ...                          |
|------------------------------|
| [  Voltar  ] [ Continuar  ]  |  sticky, h-11
+------------------------------+
```

The review (step 4), desktop:

```
| Etapa 4 de 4                                      [ X Cancelar ] |
| Conferir                                                         |
| Confira os dados. Ainda não foi salvo nada.                      |
|                                                                  |
| A compra                                              [ Editar ] |
|   Fornecedor     Posto Boa Estrada                               |
|   Data           14/10/2026                                      |
|   Nota           123456                                          |
|   Categoria      Combustível                                     |
| Itens                                                 [ Editar ] |
|   Diesel S10     2.000 L              R$ 12.000,00               |
| O pagamento                                           [ Editar ] |
|   A pagar        1 parcela, vence em 14/11/2026                  |
|                                                                  |
| (i) Ao registrar, 2.000 L de Diesel S10 entram no estoque e a    |
|     conta a pagar de R$ 12.000,00 é criada.                      |
|                                                                  |
|   [ Voltar ] [ Registrar e adicionar outra ] [ Registrar compra de insumos ] |
```

The flow:

```mermaid
flowchart TD
    A["Abre o formulário"] --> B["Primeira etapa com campo obrigatório vazio"]
    B -->|"Continuar"| C{"Campos da etapa válidos?"}
    C -->|"não"| D["Fica na etapa, erros nos campos, foco no primeiro"]
    D --> B
    C -->|"sim, há outra etapa"| E["Etapa seguinte"]
    E --> B
    C -->|"sim, a próxima é Conferir"| F["Conferir: valida todas as etapas"]
    F -->|"alguma etapa inválida"| G["Volta à primeira etapa com erro"]
    B -->|"Voltar"| H["Etapa anterior, sem validar, nada se perde"]
    F -->|"Editar"| I["A etapa, com o botão Voltar à conferência"]
    I -->|"Voltar à conferência"| F
    F -->|"botão que salva"| J["POST"]
    J -->|"201"| K["toast e o destino da tela"]
    J -->|"422 com campo"| L["Volta à etapa do campo, erro no campo"]
    J -->|"outro erro"| M["Fica onde está: Alert ou toast (seção 9)"]
```

#### The progress

Always the text first; the graphics repeat it.

- **Every width:** the line "Etapa {n} de {total}" (`text-sm`, `text-muted-foreground`) above the step's `h2`. The step's number and total are the real information.
- **Below 768 px:** under that line, a `Progress` bar filled to `n / total` (`h-1.5`, `aria-hidden`: decoration, as in 5.1). No other control: on a phone the person moves with `Voltar` and `Continuar` only, so there is nothing to choose between.
- **From 768 px:** a horizontal list of the steps under the `h1`, in a `nav` named "Etapas": an `ol`, one `li` per step, each with a circle (`size-7`) and the step's name (`text-sm`), joined by a line. Four looks, and each has a second signal besides color:

  | State | Circle | Name |
  |---|---|---|
  | Current | filled `primary`, the number | `font-semibold`; `aria-current="step"` |
  | Done (valid and passed, or filled by the link) | outline `primary` with the `Check` icon | normal weight |
  | With an error | `destructive` outline with the `AlertCircle` icon | normal weight, hidden text "com erro" |
  | Not reached yet | `border-input`, the number | `text-muted-foreground` |

  A done step is a `Button` (`ghost`, `sm`, at least 32 px high) that goes back to it. A step not reached yet is plain text: the way forward is `Continuar`, which is what checks the step. "Você pode voltar a qualquer etapa já preenchida. Para ir adiante, use Continuar." is the whole rule, and it is not written on the screen.
- A step marked "com erro" loses the mark as soon as its fields are valid again.

#### Buttons and moving between steps

| Step | Left | Right |
|---|---|---|
| The first | none | `Continuar` (`default`) |
| A middle one | `Voltar` (`outline`) | `Continuar` |
| The last, with no review | `Voltar` | the saving verb, `default` ("Cadastrar parceiro") |
| `Conferir` | `Voltar` | the saving verb, `default` |
| A step opened by "Editar" in `Conferir` | none | `Voltar à conferência` (`default`) |

- `Cancelar` (`ghost`, with `X`) is in the step header, on every step and every width. The bar never has more than two buttons, so the person never meets three choices at the place where they act. On the last step of a form that registers many records at a time the third button of 6.3 comes back: `secondary`, between the two, on a desktop; on a phone an `outline` button, full width and 44 px, as the last element of the step's content, above the bar.
- Phone: the bar is sticky and built as in 6.3 (`sticky bottom-0`, `border-t`, `p-4` plus the safe-area inset); two buttons are `flex-1 h-11`, the first step's `Continuar` is full width. On desktop the bar is at the end of the step, right-aligned.
- `Continuar` is the form's `type="submit"` button, so **Enter does what the primary button does** (not inside a `Textarea`, not while a list of a combobox is open, and not in a row of a list of items, where it goes to the next item: `ChecklistItemsField`, `screens/tasks/routine-form.md`). Enter in the first of three fields therefore checks the step: the empty fields show their messages and focus goes to the first of them, which works like "next field". `Voltar` never checks anything and never asks.
- While the last button runs: every control of the step is `disabled` (the `fieldset` of 6.3), `Voltar` and `Cancelar` too, the done steps of the list are not clickable, and the button shows `Spinner` and the pending label ("Cadastrando…"). It never sends twice.
- Text fields have `enterkeyhint="next"` on every step but the last and `enterkeyhint="done"` on the last, so the phone's keyboard key says what Enter will do; a field where Enter does something else keeps its own with `data-enter-hint`.
- **The browser's history:** each step is pushed with `?etapa={n}` (a plain number, nothing typed), so the **Back** gesture of a phone goes to the previous step instead of leaving the form. A number higher than the furthest step reached (in memory, or in the draft after a reload) is brought down to it, so a link or a reload never skips ahead.

#### Validation and errors

- **Per field**, as in 6.3: `mode: 'onTouched'`, the message under the control, the control `aria-invalid`.
- **On `Continuar`:** only this step's fields are checked. With errors the person stays, every error shows under its field, focus goes to the first invalid control, and a hidden polite status says "Corrija 1 campo para continuar." or "Corrija {n} campos para continuar." No top `Alert`: a step has at most 5 questions and all of them are in sight (the rule of 8 fields in 6.3 does not apply).
- **No error in a step that was not reached.** The progress marks a step "com erro" only after the person was in it.
- **On `Conferir`:** entering it checks **every** step. If one fails (a later step became invalid because of a change made earlier, like a harvest cleared by a new product), the person is taken to the first step with an error and a polite status says "Voltamos para a etapa {n}, {nome}: corrija {o campo marcado | os campos marcados}."
- **API errors on the saving button:** each spec maps every API field to its step. A 422 `invalid` (or a business code that has a field, such as `harvest_overlap` or `product_name_in_use`) takes the person to that step, shows the message under the field, focuses it, marks the step, and says the same polite status as above. A field that is in no step, and an error with no field, show where the person is: a destructive `Alert` at the top of the step (the business codes of a spec) or a toast (section 9), and the typed data stays. A network failure is the toast of section 9, and the person stays on the last step with everything typed.
- Presets and rules of the spec that fill or clear a field (a product that clears its harvest) are announced where they happen, as in 6.3.

#### The review step (`Conferir`)

A review is a step of its own when **the form has 3 or more data steps and works out something from answers in more than one of them** (a value, a price, a due date, the effect on the stock or on money) that the person should check against the paper before saving. It is the "checked" way of meeting WCAG 3.3.4 for a financial submission, and it replaces an "Are you sure?" dialog. A form with 2 data steps has no review: its last step already holds what it works out, in its own words (the "Disponível" and "Custo estimado" lines of a movement, the sum line of the parcelas, the balance under a lançamento's value). A fact that cannot be changed later (the unit of a product, the opening balance of an account) is said in a line in the step itself, above the buttons, as `product-form.md` does. Exception: the manual ticket keeps the review with two data steps, because the duplicate warning and the closed-harvest answer are on it (`screens/weighing/ticket-manual-form.md`).

| Review | Forms |
|---|---|
| Yes | a purchase of grain, a purchase of supplies |
| No | member, partner, movement, lançamento, conta, conta bancária, freight, fiscal rule, received note, payment account, and the contract (its review would be a sixth step, see below) |

**A review never makes a sixth step.** The limit of 5 steps counts the review. When a form would need it as the sixth, the form has **no review**, and the consequence line stays in the step where it is decided (the contract: the payment sentence closes "Pagamento", and the commission's sentence closes "Corretor"). The topic steps are never merged to make room for it, because two hard decisions on one screen is what steps are there to avoid.

What it holds, in this order:

1. The `h2` "Conferir" and one line: "Confira os dados. Ainda não foi salvo nada."
2. **One group per data step**, in order: an `h3` with the step's name, a `link` `Button` "Editar" at the right (named "Editar etapa {nome}"), and a `dl` of `LabeledValue`s (display components of 7.10: `Money`, `Quantity`, `DateTime`, `Document`). An empty optional value is "—" with the hidden text "não informado". A step that was dropped does not appear.
3. **The consequence**, one or two sentences in an `Alert` (`info`, `role="status"`), written by each spec ("Ao registrar, 2.000 L de Diesel S10 entram no estoque e a conta a pagar de R$ 12.000,00 é criada."). It reuses the sentence the form already shows (the "Resumo" of a purchase, the payment sentence of a contract).
4. The buttons, as in the table above.

There is no "I checked" checkbox and no confirmation dialog: the saving button is the confirmation. "Editar" opens that step; its only button is `Voltar à conferência` (so there are not two different "Voltar"), which checks the step and returns to `Conferir`.

#### What is kept and where it opens

- **One form, one state.** Every step shares one React Hook Form and one Zod schema (the form's, as in `frontend/CLAUDE.md`), with `shouldUnregister: false`. Only the current step is in the DOM, and the values of the others stay in the state. Going back and forward shows exactly what was typed.
- A value hidden by an answer (the matrix when the perfil is "Dono", the bank fields of a caixa) is **kept in the state and not sent**, as `member-form.md` already does. Only a rule written in the spec clears a value (a category of the other kind).
- **Where it opens:** a form that has a draft to restore opens on the step where the person was (see "The draft"). Otherwise, on the first step that still has a required question empty. The steps before it show as done and can be visited. A form opened by a link that answers a whole step (`?tipo=saida&usada_na_safra=…`) therefore opens on the step after it; if nothing is empty it opens on `Conferir`, or on the last step when there is no review. The person who came for two fields (the farm manager's "Registrar uso") finds two fields and one button, as before.
- **"Registrar e adicionar outro":** saves, shows the toast, keeps the values the spec says to keep, clears the rest, and opens on the first step with a required question empty, so an entry that repeats the kind, the account, and the date skips the first step. Focus follows the rule of "Keyboard and screen reader"; the polite status is the spec's sentence plus "Etapa {n} de {total}." ("Entrada registrada. Formulário limpo. Etapa 2 de 2.").
- **"Registrar outro"** (an earlier record found, `screens/finance/title-form.md`, "Sending again") keeps the choice of the button that found it: after "Registrar e adicionar outro" it clears the form. The choice is of that one send, so the main button used later leaves the form as always.
- **What is typed is also kept as a draft in the browser tab** (Q112, decided), so a reload, a tab the phone discarded in the background, or a Back from the first step does not lose it. Its rules, and what it never holds, are in "The draft".

#### The draft

Only a step form in `mode="steps"` has a draft: not an edit page (its data is on the server), and not a one-page form (6.3), which keeps the rules of 6.3 in this version.

| Rule | What it says |
|---|---|
| Where | `sessionStorage`, **never `localStorage`**, a cookie, the URL, the query cache, or a log. It belongs to the tab: a reload and a tab the browser restores keep it, closing the tab ends it. It is not encrypted (the key would sit beside it): what protects it is the list below, the expiry, the clearing, and the CSP of `next.config`. |
| One draft per | user, company, and form: the key is `rascunho:{user_id}:{company_id}:{form_id}`. The same form in the same tab has one draft, and a new entry replaces it. **A form that belongs to a record** (the payment account of one partner) puts that record's id in the `form_id` (`conta-para-pagamento:{partner_id}`), so a draft never crosses to another record. A parameter that identifies the record the form belongs to does not count as a preset: the finance forms opened from a purchase request (`?pedido={id}`, `screens/procurement/expense-from-request.md`) have a draft per request (`formId` `conta-a-pagar:pedido:{id}` and `compra-de-insumos:pedido:{id}`), like a payment account per partner, and the request's answers are the defaults that a restored draft replaces. The observation of `tasks` also puts its context in the `formId` (`observacao:{contexto}`) but counts `setor`, `tarefa`, `execucao`, and `situacao` as presets (`screens/tasks/observation-form.md`). |
| What it holds | the values of the fields (except the ones that stay out), the step the person was on, the furthest step reached, the time of the last change, and the form's draft version. Never the errors, the notices, or the link's presets. |
| When it is written | only while the form is dirty and not submitting: 1 second after a change, and at once when the page goes to the background (`visibilitychange` to hidden, `pagehide`), which is when a phone discards a tab. A write that fails (full, blocked) is silent, and the form works as before. |
| Expiry | 8 hours after the last change, a work shift: checked when the form opens, and the expired ones of the tab are deleted when the app starts. |
| Version | each form has a draft version that the build raises when its fields change; a draft with another version is deleted without a word. |

**What stays out of the draft.** A field the step definition marks `sensitive` is never written, and the person types it again. The line is "alone, it identifies a person to whoever reads it, or opens an account", and the list is a proposal for `security-qa`; a field is added to it by marking it, with no change to the pattern:

| Stays out | Why | Where today |
|---|---|---|
| CPF or CNPJ (`DocumentInput`, any) | the identifier of a person, and the key to fraud | the partner; the issuer and the recipient of a received note; the holder of a payment account |
| The access key of a nota fiscal (44 characters, `AccessKeyInput`) | positions 7 to 20 hold the CNPJ or CPF of whoever issued the note, so it carries a document inside it | the received note |
| A PIX key (of any type) | it sends money to whoever holds it, and the user named it as sensitive | the payment account of a partner |
| The bank's agência and número da conta | financial data that opens an account (the code of the bank is public and stays) | the conta bancária of the company; the payment account of a partner |
| Vehicle plates (tractor and trailer) | a plate identifies a vehicle, and so its owner, to whoever reads the tab's storage; typing it again is quick | the manual ticket (`screens/weighing/ticket-manual-form.md`) |
| A chosen file (`FileInput`) | the browser cannot keep a file | the XML and the PDF of a received note |
| A secret, a key, or a code | never part of a step form: the integration key and the 6-digit code are outside it; a spec that brings one marks it `sensitive` by default | none |

Everything else is kept: names, phones, e-mails, addresses, quantities, amounts, dates, the records chosen (their ids), notes and reasons.

**Cleared when:** the save succeeded (also with "adicionar outro": the next entry starts a draft when the person types); "Descartar" in the dialog of `Cancelar`; "Começar de novo" in the notice of a restored draft; "Sair", "Sair de todos os dispositivos", and "Remover minha conta" (every draft of the tab, and of the other open tabs), or another person signing in in another tab; the active company of the tab changes (the drafts of the company that was left; a change in another tab clears nothing here); the expiry; a version that no longer matches. **Not cleared when:** the person leaves by the breadcrumb, a link of the shell, or the browser's Back, or reloads; or the session ended by a 401 (the person signs in again and finds the draft, because the key holds the user and the company and the expiry is 8 hours; `security-qa` confirms this one).

**Restoring.** When the form opens for the same user, company, and form, with a draft that has not expired and whose version matches, **and the link carries no preset** (no parameter but `etapa`, and the one that identifies the record the form belongs to, such as `?pedido=`; see "One draft per"):

- The draft is applied without asking, the form opens on the step where the person was, the steps before it show as done by what is valid, and no error is shown. A restored form is dirty.
- **The person is told**, on screen and to a screen reader. A notice (`Alert` `info`, `role="status"`) sits above the step header of the step it opened on, and it goes away when the step changes:

  ```
  | (i) Recuperamos o que você digitou.                              |
  |     Guardado em 17/10/2026 às 14:32.                             |
  |     Por segurança, não guardamos: CPF ou CNPJ. Preencha de novo. |
  |                                            [ Começar de novo ]   |
  ```

  The third line names the fields that stay out and that had a value (their labels, never the values); with a file it reads "Por segurança, não guardamos os arquivos. Escolha de novo." It is absent when nothing stayed out. The hidden status says "Recuperamos o que você digitou. Etapa {n} de {total}: {nome}." Focus follows the rule of "Keyboard, focus, and screen reader". What is missing is caught by `Continuar`, and by `Conferir` (it checks every step).
- "Começar de novo" opens the `simple` `ConfirmDialog` ("Começar de novo?", "O que foi recuperado será perdido e o cadastro volta ao início.", "Continuar editando" / "Começar de novo"); confirming clears the draft and resets the form as a new one.
- **With a preset** (`?tipo=saida…`) the link's purpose wins: no draft is applied, and the old one is replaced when the person starts to type.
- Two tabs never share a draft (`sessionStorage` is per tab).
- When the company of the tab changes while a save still waits for the step to reach the address, the save is not sent, and an error toast says "Você mudou de companhia. O cadastro não foi salvo. Volte à companhia anterior e cadastre de novo."
- When the member leaves the form while a save is going and it is refused or gets no answer, an error toast tells it with the message the form would show. In another company by then, only a form that sends a retry key still tells it. After "Sair", nothing is told of any save sent before; after a session that ended by itself, it still is.
- A register already saved never comes back ready to be sent: Back opens its form empty, also when the answer came after the member left. When the member opened the form again before that answer, the form is emptied, with its draft, only while it still holds what was sent; once the member changed something in it, the text and the draft stay, and the next save is a new record. A field that the form fills by itself (`filledByForm`: the next number, a suggested harvest) counts only when the member changed it by hand; a form that sets a field in an effect lists it there.

**The rule `frontend/CLAUDE.md` needs before this is built.** Today its line on the active company says `localStorage` holds "`active_company_id`, the only thing stored there", and nothing allows other data in the browser. The change, to be made by an integration task and reviewed by `security-qa`, is two edits: (1) in "Active company", "the only thing stored in `localStorage`"; (2) a bullet in "Forms": "Step forms (design system 6.20) keep a draft of what was typed in `sessionStorage`, never in `localStorage`: one per user, company, and form, not encrypted, expiring 8 hours after the last change, cleared on save, on discard, on 'Sair', and when the company changes, and never holding a field marked `sensitive` (documents, PIX keys, the bank's branch and account number, files, secrets, codes). It is the only personal data the frontend writes to the browser."

#### Leaving with unsaved data

Because the draft keeps what was typed, the rule is short: **only `Cancelar` discards; every other way out keeps the draft.**

- The form is **dirty** when a value differs from the one it opened with (the defaults and the link's presets), and a restored draft is dirty. Putting a value back makes it clean again.
- **`Cancelar`, dirty:** the `ConfirmDialog` of 6.3, with its words ("Descartar as alterações?", "O que você digitou será perdido.", "Descartar" / "Continuar editando"); "Descartar" clears the draft and leaves. **Clean:** it leaves at once.
- **The breadcrumb, a "Voltar para…" link, a link of the shell (the sidebar, the header, the company switcher), the browser's Back, and a reload:** they leave without asking, and the draft stays. When the form is opened again the person finds it, with the notice of "The draft". A Back from step 2 on goes to the previous step (`?etapa`), and only a Back from the first step leaves the form. The shell needs no "dirty form" signal for this. The new observation of `tasks` is the exception: it asks first (`useLeaveGuard`, 6.3) when leaving loses files, or what was typed in a form that has no draft (`screens/tasks/observation-form.md`).
- **`Voltar` between steps never asks.**
- **Closing the tab, and a reload:** the browser's own warning while the form is dirty, switched off after the save. Closing the tab ends `sessionStorage`, so the warning is the last protection; it cannot tell a reload from a close, so a reload shows it too.
- A **one-page form** (6.3) has no draft and keeps 6.3's rules as they are: it asks on `Cancelar`, and the tab's own warning covers a close or a reload.

#### Editing an existing record

Editing is **one page with sections** (Q111, decided), with the 6.3 form and its `FormActions` ("Cancelar", "Salvar"); never steps, never a review, never a draft (the data is on the server).

- Why: the person comes to change one thing, so seeing the sections and going to it is faster than crossing steps; the API takes only the fields that changed; nothing is created, so there is no consequence to review, and a mistake is edited again.
- The sections are the steps of the new-record form, with the same names as `h2` and a `Separator` between them (6.3); "(opcional)" stays in the names. One definition of steps serves both: `StepForm` has `mode="steps"` (new) and `mode="page"` (edit).
- Locked parts stay `LabeledValue`s with their reason, as each spec says; the read-only mode of 6.3 does not change; "Remover…" stays in the `PageHeader`.

#### Dialogs and sheets

- A `Dialog` has at most 4 fields and never has steps (6.4). A form with more questions is a page, and from 6 questions a step page.
- The one flow with two steps inside a dialog is 6.4's code flow (type a new contact, then the code that arrived). It stays as it is, because the second step needs the answer of the first and both are short. It says "Passo" today and changes to "Etapa" in the conversion task, so one word names one thing (Q113, decided).
- A `Sheet` never holds steps. A step that has a picker uses the bottom sheet of 6.12, as a page does. A dialog may open from inside a step (the "Lançar lousa" of a purchase) because it opens from a page; it never opens another step form.

#### Keyboard, focus, and screen reader

- **Structure:** one `form` (`noValidate`). The step is a `section` named by its `h2` (`aria-labelledby`), and the page keeps one `h1` and no skipped level (`h1`, step `h2`, review group `h3`). The step's `h2` takes `tabindex="-1"` and `scroll-margin-top` for the 56 px header.
- **When the step changes** (`Continuar`, `Voltar`, "Editar", the list, `?etapa`): the page scrolls to the top of the step header, a hidden `role="status"` (`aria-live="polite"`) says "Etapa {n} de {total}: {nome}", and focus goes to **the first control of the step on a mouse or a keyboard (`pointer: fine`)** and to **the step's `h2` on a touch screen (`pointer: coarse`)**. The reason is the phone: focusing a text field opens the keyboard over the step before the person has seen its title. This replaces 6.3's autofocus in a step form (on opening too); the first Tab after the `h2` lands on the first control.
- **Order and traps:** the Tab order is the reading order (`Cancelar`, the list of steps, the step, the bar); there are no traps; a step is never hidden with `display: none` inside the page (it is out of the DOM). `Esc` does nothing; it is not a layer.
- **The list of steps** (desktop) is a `nav` named "Etapas"; each `li` reads "{nome}, etapa {n} de {total}, {concluída | atual | com erro | ainda não preenchida}". The current has `aria-current="step"`. A done step is a real button, so it is reached with Tab and used with Enter or Space.
- **Targets:** 44 px on phones (every button `h-11`, `Cancelar` 44 px high); 24 px at least everywhere, and the steps of the list 32 px.
- **Color:** the state of a step is never color alone: the number, `Check`, `AlertCircle`, the weight of the name, and the hidden words. Text and circles meet the contrast of 2.1.
- **Focus is never hidden** under the sticky bar (`scroll-margin-bottom` equal to its height, 2.4.11 of WCAG 2.2). 200% zoom and 320 px: the list of steps is not drawn below 768 px and the text and the bar remain, so nothing scrolls sideways.
- **No redundant entry** (3.3.7): nothing the person typed is asked again, and the review shows it instead. Nothing changes the step on its own (3.2.2): only a button does.
- **Motion:** none between steps. The content is swapped and the bar is redrawn; nothing slides, fades, or animates, with or without `prefers-reduced-motion`.

#### Texts

| Where | Text |
|---|---|
| Progress line | "Etapa {n} de {total}" |
| Spoken on each change | "Etapa {n} de {total}: {nome da etapa}" |
| Previous | "Voltar" |
| Next | "Continuar" |
| Last step and review | the verb and the object of 6.3 ("Cadastrar parceiro", "Registrar compra", "Criar chave"); pending "Cadastrando…", "Registrando…", "Criando…" |
| Save and add another | the spec's own ("Salvar e cadastrar outro", "Registrar e adicionar outra") |
| Cancel | "Cancelar" |
| From "Editar" in the review | "Voltar à conferência" |
| Review title and line | "Conferir" · "Confira os dados. Ainda não foi salvo nada." |
| Review group action | "Editar" (name "Editar etapa {nome}") |
| Optional step, under its title | "Estes dados são opcionais. Continue se não tiver agora." |
| The list of steps (`nav`) | "Etapas" |
| Errors in the step (hidden status) | "Corrija 1 campo para continuar." · "Corrija {n} campos para continuar." |
| Taken back to a step | "Voltamos para a etapa {n}, {nome}: corrija o campo marcado." · "…corrija os campos marcados." |
| The number of steps changed (hidden status) | "Agora são {n} etapas." · "Agora é uma etapa só." |
| After "adicionar outro" (hidden status) | the spec's sentence + "Etapa {n} de {total}." |
| A restored draft, title and time | "Recuperamos o que você digitou." · "Guardado em {dd/MM/yyyy} às {HH:mm}." (Brasília time, 7.4) |
| A restored draft, what was not kept | "Por segurança, não guardamos: {rótulos}. Preencha de novo." · with a file: "Por segurança, não guardamos os arquivos. Escolha de novo." |
| A restored draft (hidden status) | "Recuperamos o que você digitou. Etapa {n} de {total}: {nome}." |
| Discarding a restored draft | button "Começar de novo" · dialog "Começar de novo?" · "O que foi recuperado será perdido e o cadastro volta ao início." · "Continuar editando" / "Começar de novo" |
| `Cancelar` of a dirty form | the words of 6.3, unchanged ("Descartar as alterações?") |

#### shadcn components and shared components

| Piece | Component |
|---|---|
| The form, the fields | `Field`, `FieldGroup`, `FieldSet`, and the controls of 6.3 and 5.1, unchanged |
| The progress bar (phone) | `Progress`, `aria-hidden` |
| The list of steps (desktop) | `nav` > `ol` > `li`; `Button` (`ghost`, `sm`) for a done step; `Check` and `AlertCircle` icons; a `Separator` or a border between items |
| Back, next, save | `Button` (`outline`, `default`, `secondary`), `Spinner` while it runs |
| Cancel | `Button` `ghost` with `X` |
| The review | `LabeledValue` in a `dl`, `Button` `link`, `Alert` (`info`) |
| Optional extras inside a step | `Collapsible` (6.3), one question toward the count |
| `Cancelar` of a dirty form, and "Começar de novo" | `ConfirmDialog` (`simple`) |
| The notice of a restored draft | `Alert` (`info`) with a `Button` (`outline`, `sm`) |
| Hidden status | a `p` with `role="status"` and `aria-live="polite"`, `sr-only` |

Not used for steps: `Tabs` (free access to any panel, which a sequence is not), `Accordion` (it hides the answers already given), `Drawer`, and `Dialog`.

Shared components (`components/shared`, listed in 5.2): `StepForm` (the shell: it takes the steps, the review, the saving verb and its pending label, `mode` `steps` or `page`, and the mapping from an API field to its step; it owns the single form state, the checks per step, the history, the focus, the polite statuses, the draft in `sessionStorage`, and the discard guard of `Cancelar`), `StepProgress` (the line, the bar, and the list), `StepActions` (the bar of 6.3 for steps), and `StepReview` (the groups of `Conferir`). The form takes also its `formId` and `draftVersion` (the draft's key and version). A step is a definition: `id`, `title`, `description?`, `optional?`, the names of its fields (what `Continuar` checks), which of them are `sensitive` (kept out of the draft), `appliesWhen?`, and what it renders. The same definition renders as a step (new) and as a section (edit).

#### Building a step form with `StepForm`

What `components/shared/step-form.tsx` does, so a conversion follows the spec without surprises. The component takes `form` (one React Hook Form), `steps` (`StepDefinition`: `id`, `title`, `description?`, `optional?`, `fields`, `sensitive?`, `appliesWhen?`, `render`, `review?`), `mode` (`"steps"` or `"page"`), `formId`, `draftVersion`, `submitLabel`, `pendingLabel`, `onSubmit`, `onCancel`, `review?`, `apiErrors?`, `another?`, and `hasPreset?`.

- **`title` never ends with "(opcional)"**: the component adds it when `optional` is true. The specs write "A que se refere (opcional)" for what the person reads, and `title: "A que se refere"` with `optional: true` in the code.
- **`fields` are the paths that `Continuar` checks**, and the component uses them for three more things: the step that holds an API error, the mark "com erro" in the progress, and the step the form opens on. List **every path the step renders**, nested ones included (`bank_account.branch`). A path in `fields` that the step does not draw can leave the person stuck on a step with no visible error, so when the content differs by branch, **write separate definitions with `appliesWhen`** (as the movement does) and not one step with a long list.
- **The form opens on the first step whose `fields` fail validation** (the schema is what makes a question required). A step whose fields can never fail (all optional) is therefore never the one the form opens on, and a link that answers a whole step opens the form on the step after it. The draft, when there is one and `hasPreset` is false, wins and opens on the step where the person was.
- **`appliesWhen(values)`** drops a step from the list, the progress recounts, and the component says "Agora são {n} etapas." Values typed in a dropped step stay in the form and are not sent.
- **`sensitive`** lists `{ name, label, file? }`: those values never go into the draft, and the notice of a restored draft names them by `label` ("Por segurança, não guardamos: …"), or says the files are not kept when `file` is true. The step's `render` receives the names of the ones the draft left out in `omitted`, to bring to sight a field inside a closed group (the trailer's plates of the manual ticket).
- **`apiErrors`** is the `{ fields, codes, fallback }` of `lib/form-errors.ts`: `fields` maps the API's `field` to a form path, `codes` maps a code to a path, `"alert"` (a destructive `Alert` at the top of the step where the person is), `"toast"`, or `"none"` (the screen handles it). A path sends the person back to the step whose `fields` hold it. **`"none"` and `"alert"` show on the step the person is on**, which is the last one (a save happens only there): a screen's own `Alert` with a link or a button belongs at the top of the last step of each branch.
- **`another`** (`label`, `pendingLabel?`, `announcement`) adds the "adicionar outro" button on the last step (secondary beside the saving button, `outline` full width in the content on a phone); the submit handler receives `{ another: true }` and resets the form to what the spec keeps, and the component reopens on the first step that fails.
- **`review`** (`consequence`) adds the "Conferir" step, built from each step's `review(values)`; a step without `review` is not in it. None of the forms converted so far outside finance has one.
- **`mode="page"`** is the edit page: the same definitions as sections with an `h2` and a `Separator`, the buttons of 6.3 (`submitLabel`, `pendingLabel`, `onCancel`), no progress, no review, no draft; `appliesWhen` still hides a section. A section that only shows locked values has `fields: []`.
- **Not in the component:** a way to disable the saving button (a form that cannot be saved yet, such as the fiscal rule while Pending 1 is open, waits or needs a `submitDisabled` prop), and the screen's own alerts with actions (the screen renders them inside the steps).

#### The conversion by module

Each form below has its step table in its own spec, under "When the form is converted to steps (6.20)". The ones marked **in progress** are being built by their module's frontend task, and their specs already have the table.

| Module | New forms in steps | Edit pages that become one page with sections (`mode="page"`) | Forms that stay one page |
|---|---|---|---|
| `party` | `/membros/novo` (`member-form.md`); **in progress:** `/parceiros/novo` (`partner-form.md`) and `/parceiros/{id}/contas-para-pagamento/nova` (`payment-account-form.md`) | `/membros/{id}`; **in progress:** `/parceiros/{id}`, `/parceiros/{id}/contas-para-pagamento/{conta_id}` | sign-up, `/companhias/nova`, and the settings pages |
| `inventory` | `/estoque/movimentos/novo` (`movement-form.md`) | none: a movement is never edited | `/estoque/produtos/novo` and `/{id}`, `/estoque/safras/nova` and `/{id}` (4 questions) |
| `fiscal` | `/fiscal/notas/anexar` (`invoice-attach-form.md`); `/fiscal/regras/nova` (`tax-rule-form.md`), with Pending 1 | `/fiscal/notas/{id}/editar`, `/fiscal/regras/{id}` | the profile and the dialogs |
| `weighing` | none | none | `/balanca/balancas/nova` and `/{id}` (2 questions); the ticket's correction is an edit of a record, not a registration |
| `auth` | none | none | `/chaves-de-integracao/nova` and `/{id}` (5 questions: a name and the matrix) |
| `finance` (**in progress**) | the contract, the purchase of grain, the purchase of supplies, the conta a pagar or a receber, the conta bancária or caixa, the lançamento, the freight, the payment of batch 1, the payment to an employee (`screens/finance/employee-payment-form.md`), as their specs say | the contract's edit, `/financeiro/{tipo}/{id}/editar`, `/financeiro/contas/{id}`, `/financeiro/fretes/{id}`; the purchase, the purchase of supplies, the lançamento, and the payment to an employee are never edited | the registries of batch 1 (the tax, the quality standard) |
| `staff` | `/funcionarios/novo` (`screens/staff/employee-form.md`) | `/funcionarios/{id}/editar` | none (the dialogs are not converted) |
| `tasks` | `/tarefas/nova` (`task-form.md`: 2 steps, no review), `/tarefas/observacoes/nova` (`observation-form.md`: 2 or 3 steps, no review, phone-first), `/tarefas/rotinas/nova` (`routine-form.md`: 3 steps, no review) | `/tarefas/{id}/editar`, `/tarefas/observacoes/{id}/editar`, `/tarefas/rotinas/{id}` | the sector (`sector-form.md`, 5 questions) and the dialog of an área |
| `procurement` | none | none | `/comercial/compras/pedidos/novo` and `/{id}/editar` (5 questions; the date and the notes sit in a closed «Mais detalhes (opcional)»); the settings page |
| `farming` | the application (`/lavoura/aplicacoes/nova`, `application-form.md`: 2 steps, no review, born in steps); the colheita (`/lavoura/colheitas/nova`, `harvest-record-form.md`: 2 steps, no review) | the colheita (`/lavoura/colheitas/{id}`); an application is never edited | the talhão (3 questions), the propriedade and the plantio (dialogs) |

#### How a screen spec describes a step form

Right after "Layout" the spec has a table of the steps, then the rest of section 13 as usual:

| # | Step | Questions (labels) | Shows when | API fields it holds |
|---|---|---|---|---|

And it says: whether there is a `Conferir` and its consequence sentence; which API error goes to which step; which values "adicionar outro" keeps and the step it reopens on; which link parameters answer which step; the form's `formId` and the fields marked `sensitive` (the draft's list); and the edit page's sections. Everything else (buttons, validation, focus, texts) is this section and is not repeated.

#### The existing forms: what each one should do

Proposal for the conversion task; each spec settles its own steps. Size is the count of 6.20 in the largest regular branch. "Borderline" means 6 or 7 questions, or a form the clerk fills many times a day: the ones to watch when the threshold of Q109 is revisited and when the clerks' speed is judged (Q110, decided: steps like the others).

| Form | Route | Size | Recommendation | Proposed steps |
|---|---|---|---|---|
| Criar conta | `/cadastro` | 5 | one page | none: the first contact, five short fields in a card, and the code is the next screen |
| Criar companhia | `/companhias/nova` | 3 | one page | none |
| Adicionar membro | `/membros/novo` | 6 | steps (2); edit is a page | 1 "A pessoa" (e-mail ou celular, perfil) · 2 "Permissões" (the matrix; dropped when the perfil is "Dono", and then the form is one step). Detailed in `screens/party/member-form.md` |
| Cadastrar parceiro | `/parceiros/novo` | 6 (borderline, high volume) | steps (2); edit is a page | 1 "O parceiro" (nome, CPF ou CNPJ, telefone, tipo) · 2 "Dados para nota (opcional)" (inscrição estadual with "Isento", and the address in its `Collapsible`) |
| Criar chave de integração | `/chaves-de-integracao/nova` | 5 | one page | none: a name and the matrix; the dialog with the key is not part of it |
| Cadastrar produto | `/estoque/produtos/novo` | 4 | one page | none (to revisit with the threshold of Q109 after use) |
| Cadastrar safra | `/estoque/safras/nova` | 5 (the type was added) | one page | none (to revisit with Q109) |
| Cadastrar balança | `/balanca/balancas/nova` | 2 | one page | none |
| Registrar movimento | `/estoque/movimentos/novo` | 6 to 9 | steps (2, and 3 for a transfer), no review | 1 "Tipo" (kind, type of transfer, direction of an adjustment) · 2 "Produto e quantidade" (product, owner, harvest, quantity, cost or "Usado na safra", the reason when required, "Mais detalhes" closed) · 3 "Para onde" (a transfer: the destination). The farm manager's link answers step 1 and opens on step 2, as today. Detailed in `screens/inventory/movement-form.md` (the steps are separate definitions chosen by `appliesWhen`) |
| Cadastrar contrato | `/comercial/contratos/novo` | 14 with the number, and with the broker and the standard 19 | steps (5), **no review** (a sixth step, see "The review step") | 1 "O contrato" (tipo, número, parceiro, produto, safra) · 2 "Quantidade e preço" · 3 "Pagamento" (with the sentence of the payment) · 4 "Entrega" (datas, observações) · 5 "Corretor e classificação (opcional)" ("Corretor (opcional)" for a purchase contract). Detailed in `screens/finance/contract-form.md` |
| Registrar compra de grão | `/comercial/compras/nova` | 13, and with the taxes 14 | steps (4), review | 1 "A compra" (produtor, produto, safra, quantidade, data, hora) · 2 "Preço e impostos" (lousa or contract, and the taxes withheld) · 3 "O pagamento" (one conta or parcelas; dropped for "Definir depois") · 4 "Conferir" (the "Resumo" with each tax and the net, the due line, the move of the stock). Detailed in `screens/finance/purchase-form.md` |
| Registrar compra de insumos | `/financeiro/compras-de-insumos/nova` | 13 | steps (4), review | 1 "A compra" (fornecedor, data, nota, categoria) · 2 "Itens" · 3 "O pagamento" (a pagar with parcelas, or já foi pago) · 4 "Conferir" |
| Registrar conta a pagar ou a receber | `/financeiro/{tipo}/nova` | 8 | steps (2), no review | 1 "A conta" (descrição, parceiro, categoria) · 2 "Valor e parcelas" (the total and `InstallmentsField`) |
| Cadastrar conta bancária ou caixa | `/financeiro/contas/nova` | 7 (borderline, rare) | steps (2), no review | 1 "A conta" (tipo, nome, and the bank's three fields) · 2 "Saldo inicial" (valor, "Saldo negativo", data, with the line about what locks after the first lançamento) |
| Novo lançamento | `/financeiro/lancamentos/novo` | 6 (borderline, high volume) | steps (2), no review | 1 "Tipo e conta" (tipo; conta, or origem and destino) · 2 "Valor e descrição" (valor, data, descrição, categoria). "Registrar e adicionar outro" keeps the first step's answers and reopens on step 2 |
| Registrar frete | `/financeiro/fretes/novo` | 8 | steps (2), no review | 1 "O frete" (ticket, transportadora, condição, who pays) · 2 "O pagamento" (forma, valor, medida, vencimento, or the carrier's informed value; the line "Valor do frete" is here) |
| Anexar nota recebida | `/fiscal/notas/anexar` | 3 to 12 | steps (2 with an XML, 4 without), no review | 1 "Arquivos" (XML, PDF) · 2 "A nota" (espécie, chave, número, série) · 3 "Emitente e valor" (quem emitiu, o documento, destinatário, data, valor); steps 2 and 3 only without an XML · last "A que se refere (opcional)". Detailed in `screens/fiscal/invoice-attach-form.md` |
| Cadastrar conta para pagamento de um parceiro (new in batch 1) | `/parceiros/{id}/contas-para-pagamento/nova` | 8 (a bank account) | steps (2), no review; **born in steps** | 1 "Forma de pagamento" (the way and its fields) · 2 "Titular e observações (opcional)" (who receives, notes, principal). Its draft keeps out the key, the agency, the account number, and the holder's document. Detailed in `screens/party/payment-account-form.md` |
| Cadastrar imposto retido (new in batch 1) | `/financeiro/impostos-retidos/impostos/novo` | 5 | one page | none: name, percentual, how new purchases start, who it is paid to, and the due day |
| Cadastrar regra fiscal | `/fiscal/regras/nova` | 8 and a block | one page today; steps (3), no review, if converted | 1 "A que se aplica" (operação, tipo de cliente, destino, NCM) · 2 "O que sai na nota" (nome, natureza, CFOP, texto legal) · 3 "Tributos". Starting from a cell of the grid opens on step 2. Detailed in `screens/fiscal/tax-rule-form.md` |
| Registrar tarefa (new in #35) | `/tarefas/nova` | 8 (plus the closed "Anotações") | steps (2), no review; **born in steps** | 1 "A tarefa" (tarefa, área, setor (opcional), descrição (opcional)) · 2 "Quem e quando" (responsáveis, prazo (opcional), prioridade, quem pediu, "Anotações (opcional)" in a closed `Collapsible`). "Registrar e adicionar outra" keeps Área and Quem pediu. Detailed in `screens/tasks/task-form.md` |
| Registrar observação (new in #35) | `/tarefas/observacoes/nova` | 10 | steps (2 or 3), no review; **born in steps, phone-first** | 1 "A observação" (setor, ponto (opcional), situação, o que você viu ou fez, "Foi em outro dia?") · "Tarefa para resolver" (a Grave situation) or "Tarefa (opcional)" (Leve or Média) · "Fotos e vídeos (opcional)". **The optional steps are always last,** even when there are two. No "adicionar outro": the photos go after saving. Detailed in `screens/tasks/observation-form.md` |
| Cadastrar rotina (new in #35) | `/tarefas/rotinas/nova` | 10 (the list of items counts 4) | steps (3), no review; **born in steps** | 1 "A rotina" (rotina, área, setor (opcional)) · 2 "Quem e quando" (responsáveis, repete, começa em) · 3 "Lista de itens (opcional)". Detailed in `screens/tasks/routine-form.md` |
| Cadastrar setor (new in #35) | `/tarefas/setores/novo` | 5 | one page | none |
| Cadastrar funcionário (new in #34) | `/funcionarios/novo` | 7 | steps (2), no review; **born in steps** | 1 "A pessoa" (CPF, nome, celular; the CPF finds an existing parceiro) · 2 "O trabalho" (tipo Registrado ou Diarista, função, admissão ou início, observações (opcional)). Detailed in `screens/staff/employee-form.md` |
| Registrar pagamento a funcionário (new in #37) | `/financeiro/pagamentos-a-funcionarios/novo` | 10 (a Diária, paid) | steps (2), no review; **born in steps** | 1 "O pagamento" (funcionário, tipo, dias pagos for a Diária, mês de referência, valor) · 2 "A conta" (como foi pago, vencimento or conta and data, categoria, observações (opcional)). "Registrar e adicionar outro" keeps the type, month, payment, and category. Detailed in `screens/finance/employee-payment-form.md` |
| Registrar pedido de compra (new in #40) | `/comercial/compras/pedidos/novo` | 5 (item, quantity with its unit, stock product, who asked, and the closed block of date and notes) | one page; if a sixth question is added it becomes two steps: 1 "O pedido" (item, quantity and unit, stock product) · 2 "Quem pediu" (solicitado por, date, notes), no review | none |
| Registrar aplicação (new in #39) | `/lavoura/aplicacoes/nova` | 11 (safra, talhão, início, the closed details, the unit of the doses, a list of products) | steps (2), **no review** (two data steps), **born in steps** | 1 "O talhão e a data" (safra, talhão, início, "Mais detalhes (opcional)": fim, área aplicada, operação, área por bomba, observações) · 2 "Produtos" (as doses são por, the list). A link with `?plantio=` opens on step 2. "Registrar e repetir em outro talhão" keeps the date, the details, and the products. Detailed in `screens/farming/application-form.md` |
| Registrar colheita (new in #39) | `/lavoura/colheitas/nova` | 8 (high volume) | steps (2), no review, **born in steps** | 1 "De onde e para onde" (safra, talhão, data, destino) · 2 "A carga" (código do ticket, peso líquido, peso final, observações). "Registrar e adicionar outra carga" keeps step 1 and reopens on step 2. Detailed in `screens/farming/harvest-record-form.md` |
| Cadastrar talhão (new in #39) | `/lavoura/talhoes/novo` | 3 | one page | none |

Edit pages (`/parceiros/{id}`, `/comercial/contratos/{id}/editar`, and the others) become one page with the sections above, or stay as they are when the form is already a page. They have no draft.

Fields that stay out of the draft (`sensitive`, see "The draft") in the forms above: the partner's "CPF ou CNPJ"; the conta bancária's "Agência" and "Número da conta"; the received note's XML and PDF and its "Chave de acesso" (it holds the issuer's CNPJ or CPF in positions 7 to 20), "CPF ou CNPJ de quem emitiu", and "CPF ou CNPJ do destinatário"; and, in the payment account of a partner, "Chave PIX", "Agência", "Número da conta", and "CPF ou CNPJ do titular"; the employee's "CPF" in `/funcionarios/novo` (his draft keeps the name and the celular); and the files of the observation (photos and videos). The other step forms have none. The one-page forms have no draft at all. The drafts of the two new forms of `farming` have `formId` `aplicacao` and `colheita`, and none has a `sensitive` field.

Not converted, on purpose: every `Dialog` (fixation, baixa, lousa, categories, tax profiles, certificate, issue note, link a code, third-party weighing, and the contact change: at most 4 fields, 6.4); the settings pages (`/companhia`, `/financeiro/configuracoes`, `/perfil`) and the fiscal profile `/fiscal/perfil`, which are edit pages with sections that each have their own button; and `/confirmar`, which is already the second screen of sign-up.

---
