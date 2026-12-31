# Dar acesso a um funcionário

**Route:** none of its own: a `Dialog` opened from `/funcionarios/{id}` ("Dar acesso", "Trocar a conta", "Dar acesso de novo") and from the row menu of `/funcionarios` · **Layout:** App · **Users:** the owner and the manager (gestor) · **Permission:** owner or `employee:update` (link the account), `time_punch:update` (linking, changing, or clearing an employee's account also needs it: user decision 2026-10-25, security F1), and `member:create` (add the member); "Trocar a conta" needs the same three, because the new account may not be a member yet · **Company kinds:** farm and grain merchant

Rules: `backend/crates/party/docs/companies-and-members.md` (Member register, `user_not_found`, `member_already_exists`, rate limit), `backend/crates/party/docs/users.md` (Unconfirmed users, accounts without e-mail), `backend/crates/staff/docs/employees.md` (Employee `user_id`, Uniqueness, Errors). Features: `docs/product/features/employees.md` (AC-5, AC-6), `docs/product/features/accounts-without-email.md` (AC-6). Patterns: `design-system.md` 6.4, 7.7, 9.

## Purpose

Let an employee use the system on his phone. This dialog doesn't invite (that is [time-clock-invite.md](time-clock-invite.md)): the person signs up first (name, CPF, celular, and an e-mail only if he has one), and the manager then types the celular here. In one step the dialog adds him as a member of the company **without permissions** and links his account to the employee, so he sees only what is his (his punches and, later, his tasks).

One job, one field. The permissions are not chosen here (a matrix does not fit a dialog, 6.4): the dialog says he enters with none, and the page offers "Ver as permissões" afterwards.

## Flow

```mermaid
flowchart TD
    A["Dar acesso"] --> B["Celular da conta (já preenchido com o do cadastro)"]
    B -->|"Dar acesso"| C["POST /members (restricted, sem permissões)"]
    C -->|"201"| D["PATCH /employees/{id} com user_id"]
    D -->|"200"| E["fecha; toast; a página mostra Acesso pelo celular"]
    C -->|"422 user_not_found"| F["mensagem sob o campo + como a pessoa se cadastra"]
    F -->|"a pessoa se cadastrou"| B
    C -->|"409 member_already_exists"| G["acha o membro pelo celular e só vincula"]
    G --> D
    D -->|"422 not_a_member / 409 employee_account_in_use"| H["Alert com a mensagem da API"]
```

## Layout

```
+--------------------------------------------------+
| Dar acesso a José da Silva                  [x]  |
| Ele passa a abrir o sistema no celular dele e a  |
| ver só o que é dele.                             |
|                                                  |
| Celular da conta                                 |
| [ (14) 99999-9999                       ]        |
| A pessoa precisa ter criado a conta com este     |
| celular.                                         |
|                                                  |
| (i) Ele entra sem permissões. Para liberar mais, |
|     use Membros depois.                          |
|                                                  |
|                [ Cancelar ] [ Dar acesso ]       |
+--------------------------------------------------+
```

When the person has no account yet (`user_not_found`), the dialog keeps the field, shows the API's message under it, and adds the block below. It is the help the manager needs at that moment, in three short lines and two buttons:

```
| Celular da conta                                 |
| [ (14) 99999-9999                       ]        |
| (!) Nenhuma conta confirmada com este e-mail ou  |
|     telefone. Peça para a pessoa se cadastrar    |
|     primeiro.                                    |
|                                                  |
| Como a pessoa se cadastra                        |
|  1. Abre o endereço abaixo no celular e toca em  |
|     Criar conta.                                 |
|  2. Informa nome, CPF e celular. E-mail não é    |
|     obrigatório.                                 |
|  3. Digita o código que chega por WhatsApp.      |
|  https://app.exemplo.com.br/cadastro             |
|  [ Copiar endereço ] [ Enviar pelo WhatsApp ]    |
|  Depois, volte e toque em Dar acesso.            |
|                [ Cancelar ] [ Dar acesso ]       |
```

`sm:max-w-lg` (a dialog with a form, 2.3). Phone: full width at the bottom, with rounded top corners; the footer stacks with "Dar acesso" on top; the two helper buttons are full width at 44 px.

**Modes.** The dialog is the same for three entries, and only its texts change:

| Entry | Title | Description | Field's default | Button |
|---|---|---|---|---|
| "Dar acesso" | "Dar acesso a {nome}" | "Ele passa a abrir o sistema no celular dele e a ver só o que é dele." | the partner's celular (`GET /partners/{partner_id}`, needs `partner:read`); empty without it | "Dar acesso" |
| "Dar acesso de novo" (the account is no longer a member) | "Dar acesso de novo a {nome}" | "A conta dele saiu da companhia. Ao dar o acesso, ele volta como membro sem permissões." | the linked account's celular (`user_phone`) | "Dar acesso" |
| "Trocar a conta" | "Trocar a conta de {nome}" | "A conta ligada a ele muda. O acesso da conta antiga à companhia não é removido: faça isso em Membros." | empty | "Trocar a conta" |

## Components

`Dialog` (`EmployeeAccessDialog`, in `features/staff/components`), `Field`, `FieldLabel`, `FieldDescription`, `FieldError`, `PhoneInput`, `Alert`, `Button`, `Spinner`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Celular da conta | `PhoneInput` (7.7), `autocomplete="off"` | `(00) 00000-0000` | yes | by mode (table above); autofocus | "Informe o celular com DDD." · "Confira o telefone. Exemplo: (14) 99999-9999." · from the API: `user_not_found` | `contact` of `POST /members` (`+55…`) |

The field takes a celular, not "e-mail ou celular": every account has a phone, and the people of this feature may have no e-mail (`accounts-without-email.md`).

## Actions

| Action | What it does | Call |
|---|---|---|
| Dar acesso (submit; Enter) | adds the member, then links the account. On both successes: the dialog closes, toast "Acesso dado a {nome}.", and the page reads the employee again | `POST /members` `{ contact, role: "restricted", permissions: [] }` (`party_member_register`) → 201 with the member (`user_id`); then `PATCH /employees/{id}` `{ user_id, version }` (`staff_employee_update`) → 200. The system tells the person by WhatsApp (and by e-mail if he has one); the toast does not promise it |
| Trocar a conta | the same two calls; the member is added when the new account is not one yet | the same |
| Copiar endereço | copies `{origin}/cadastro`; the button reads "Copiar" then "Copiado" for 3 seconds (6.3) | none |
| Enviar pelo WhatsApp | opens WhatsApp with a message ready for the employee's celular, in a new tab (`rel="noopener noreferrer"`) | a link to `https://wa.me/55{DDD}{número}?text=…` |
| Cancelar, `X`, Esc | closes, with no question | none |

**When the member already exists** (409 `member_already_exists`, typical after a try that added the member and failed to link): the dialog finds the member by the celular in `GET /members?per_page=100` (needs `member:read`) and sends only the link. Without `member:read` the account's id is not known, so the API's message "Esta pessoa já é membro da companhia." shows under the field with the line "Peça a quem vê Membros para ligar a conta a este funcionário.", and nothing is linked.

**The message of WhatsApp** (the text of the link): "Olá, {primeiro nome}! Para usar o ponto da {companhia} no celular, abra {endereço}, toque em «Criar conta» e use este celular. O código chega por WhatsApp. Não passe o código a ninguém, nem a mim." The employee's celular is in the link: it goes to WhatsApp, where he already is, from the manager's own device. Flagged for `security-qa` (open points).

## States and texts

| State | What the user sees |
|---|---|
| Ready | as in the layout |
| Submitting | the button "Dando acesso…" (or "Trocando…") with `Spinner`; the field disabled |
| 422 `user_not_found` | under the field, with the focus on it: the API's message; below it the block "Como a pessoa se cadastra" |
| 409 `member_already_exists` | handled as above; if the link then fails, the lines below |
| 422 `not_a_member` | `Alert` destructive in the dialog: the API's message, "Esta conta não é membro da companhia." (it should not happen right after adding the member) |
| 409 `employee_account_in_use` | `Alert` destructive: the API's message, "Esta conta já está ligada a outro funcionário." |
| 404 `not_found` (the account id) | `Alert` destructive with the API's message |
| 403 `forbidden` | `Alert` destructive: the API's message; the dialog stays open |
| 429 `too_many_requests` | `Alert` destructive with the API's message ("Muitas tentativas. Tente novamente mais tarde.") |
| The member was added but the link failed | `Alert` warning: "{nome} entrou na companhia, mas a conta ainda não está ligada ao funcionário. Toque em Dar acesso de novo." The next press only links |
| 409 `conflict` (the employee changed) | `Alert` destructive with the API's message and "Atualizar" |
| Network failure | `Alert` destructive: "Sem conexão com o servidor. Confira a internet e tente de novo."; the number stays |
| Success | the toast above |

## Responsive

As in the layout. With the on-screen keyboard open the dialog scrolls inside itself and the focused field is never hidden.

## Accessibility

- `role="dialog"` named by its title; focus on the field when it opens, back to the opening button when it closes; after a `user_not_found` the focus goes to the field, and the block "Como a pessoa se cadastra" is a labelled region reached by Tab.
- The error is tied to the field (`aria-describedby`, `aria-invalid`) with an icon and text. The numbered steps are an `ol`.
- "Copiar" follows 6.3 (accessible name "Copiar endereço de cadastro", "Copiado endereço de cadastro", a polite status "Endereço copiado.").

## Acceptance criteria covered

| AC | Where |
|---|---|
| employees AC-5 (type the celular, no permission, becomes a `Restricted` member without permissions, linked, "Acesso pelo celular (14) 99999-9999"; no account: `user_not_found` and how to sign up) | the dialog, the block "Como a pessoa se cadastra", the page's section |
| AC-6 (`not_a_member`; `employee_account_in_use`) | the states |
| accounts-without-email AC-6 (adding by a phone) | the field takes a celular |

## Open points

- **Permissions.** "Chooses no permission" (AC-5) is read as: the dialog adds him with none and the page links to Membros to give more. If the manager should choose some permissions in the same step (for example, "Ver tarefas" when #35 exists), it needs a step page and not a dialog; deferred.
- **The WhatsApp link** puts the employee's celular in a URL that leaves the app. It is the manager's own action on his own device, and the number is the employee's WhatsApp. Decided: keep the link, with "Copiar endereço" beside it as the other way; `security-qa` will review it.
- The sign-up address is the app's own origin plus `/cadastro`.
