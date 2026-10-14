# Confirmar o código

**Route:** `/confirmar` · **Layout:** Public · **Users:** a person finishing a sign-up or a login · **Permission:** none

Rules: `backend/crates/auth/CLAUDE.md` (How login works, Sign-up, Security rules, Session register). Patterns: `design-system.md` 3.6, 7.9, 9.

## Purpose

Type the 6-digit code that was sent. One screen serves both flows: the code of a new account (`SignUp`) and the code of a login (`Login`) are confirmed with the same call, so the screen does not need to know which one it is, except to choose its title.

On success the person is logged in and goes to their company, or to the picker.

## Flow

```mermaid
flowchart TD
    A["/confirmar"] --> B{"o contato está na memória?"}
    B -->|"sim"| C["mostra o campo do código"]
    B -->|"não (recarregou a página)"| D["pede o contato e o código"]
    C --> E["POST /auth/sessions"]
    D --> E
    E -->|"200, cookie definido"| F["GET /me e GET /companies"]
    E -->|"422 invalid_code"| G["limpa o código, mostra o erro"]
    G --> C
    E -->|"429"| H["mostra o aviso"]
    F --> I{"companhias"}
    I -->|"a guardada ainda existe, ou só 1"| J["define a companhia ativa; vai para retorno ou /"]
    I -->|"0 ou mais de 1"| K["/companhias"]
    C -->|"Pedir novo código"| L["POST /auth/codes (202)"]
    L --> C
```

## Layout

```
+--------------------------------+
|        [M] Management          |
|  +--------------------------+  |
|  | Confirme seu cadastro    |  |   or "Digite o código"
|  | Enviamos um código de 6  |  |
|  | dígitos para             |  |
|  | ana@fazenda.com.br.      |  |
|  | O código vale por        |  |
|  | 10 minutos.              |  |
|  |                          |  |
|  | Código de 6 dígitos      |  |
|  | [ ][ ][ ][ ][ ][ ]       |  |
|  | Ao digitar o último      |  |
|  | número, entramos sozinhos|  |
|  | (error text replaces it) |  |
|  |                          |  |
|  | [        Entrar        ] |  |
|  |                          |  |
|  | Pedir novo código em 0:45|  |
|  | Receber por WhatsApp     |  |   sign-up flow only
|  | Usar outro contato       |  |   sign-in flow only
|  +--------------------------+  |
+--------------------------------+
```

When the contact is not in memory (the page was reloaded or opened directly), a `ContactInput` "E-mail ou celular" appears above the code field, and the title is "Digite o código".

## Components

`Card`, `Field`, `FieldLabel`, `FieldDescription`, `FieldError`, `ContactInput` (only when the contact is unknown), `CodeConfirmation` (6.11: the code field, its errors, the resend countdown, and the hourly-limit helper after a resend; the behavior below is the one it implements), `CodeInput` (`InputOTP`, 7.9), `Button` (`lg`), `Button` variant `link` for the secondary actions, `Alert`, `Spinner`.

## State carried between screens

The `(public)` layout keeps a small in-memory flow state (a React context, lost on reload, never in the URL or in `localStorage`): `contact`, `purpose` (`sign_up` or `login`), and, for sign-up, `alternate` (the other contact the person gave, with its channel). `retorno` stays in the URL because it is a relative path.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| E-mail ou celular (only without a contact in memory) | `ContactInput` | as in sign-in | yes | empty | as in sign-in | `contact` (assumed) |
| Código de 6 dígitos | `CodeInput` | 6 digits, no separators | yes | empty; autofocus | incomplete on submit: "Digite os 6 números do código."; wrong, expired, or unknown contact (all the same answer): the API's message, with the fallback "Código incorreto ou vencido. Confira os números ou peça um novo código." | `code` (assumed) |

## Actions

| Action | What it does | Call |
|---|---|---|
| Entrar (submit; also automatic on the 6th digit) | sends the contact and the code. On 200 the API has set the `session` cookie: the client clears the query cache, loads `GET /me` and `GET /companies`, and decides where to go (below) | `POST /auth/sessions` |
| Pedir novo código | asks for another code to the same contact, then starts a 60-second wait before it can be used again. A toast says "Pedimos um novo código. Ele pode levar alguns instantes para chegar." The screen can not tell whether a code was really sent (the API answers 202 even above its limits of 1 per minute and 5 per hour per contact), so it never says "enviado" | `POST /auth/codes` → 202 |
| Receber por WhatsApp / Receber por e-mail (sign-up flow, when the other contact is in memory) | asks the code at the other contact the person gave, and switches the screen to it ("Enviamos um código de 6 dígitos para (14) 99999-9999.") | `POST /auth/codes` with the other contact |
| Usar outro contato (sign-in flow) | goes back to `/entrar` | none |

**Where to go after the session exists:**

1. The company id kept in `localStorage` is still in `GET /companies`: make it the active one and go to `retorno` or `/`.
2. Else, exactly one company: make it active and go to `retorno` or `/`.
3. Else (none, or more than one): go to `/companhias`, keeping `retorno`.

## States and texts

| State | What the user sees |
|---|---|
| Default | as in the layout; the 6 slots focused |
| Verifying | the slots disabled, the button "Entrando…" with `Spinner` |
| Wrong, expired, or unknown | the slots clear, focus goes back to the first slot, `FieldError` under them with the message above. After the third wrong attempt in a row, an extra line under the error: "Depois de 5 erros o código deixa de valer. Peça um novo código." |
| 429 | `Alert` destructive: "Muitas tentativas. Aguarde um minuto." |
| Network failure | `Alert` destructive: "Sem conexão com o servidor. Confira a internet e tente de novo." The code stays typed |
| Waiting to resend | "Pedir novo código em 0:45" as plain text (not a link) during the 60 seconds; then the link "Pedir novo código" |
| Session created but `GET /companies` fails | goes to `/companhias`, whose own error state offers "Tentar de novo" |
| Empty, no permission | not applicable |

Texts by flow:

| Flow | Title | Description |
|---|---|---|
| Came from sign-up | "Confirme seu cadastro" | "Enviamos um código de 6 dígitos para {contato}. O código vale por 10 minutos." |
| Came from sign-in | "Digite o código" | "Se {contato} tiver uma conta, enviamos um código de 6 dígitos. O código vale por 10 minutos." |
| Contact unknown (reload) | "Digite o código" | "Use o código de 6 dígitos que enviamos. Ele vale por 10 minutos." |

The sign-in description is conditional on purpose: the screen never confirms that the contact has an account.

## Responsive

360 px: each slot is 44 px by 44 px with 8 px between them (about 310 px in all); the whole row fits without scrolling. Same layout as `/entrar` for the card.

## Accessibility

- The helper text under the code field says "Ao digitar o último número, entramos sozinhos." so the automatic submit is announced beforehand (WCAG 3.2.2).
- Label "Código de 6 dígitos" tied to the `InputOTP`; `autocomplete="one-time-code"`, `inputMode="numeric"`; paste works, as does the suggestion offered by phones and password managers.
- The error is tied with `aria-describedby`, shown with an icon and text, and the group has `aria-invalid`.
- The countdown is visual (`aria-hidden`); a visually hidden status says "Você já pode pedir um novo código." when the wait ends.
- Focus after a wrong code returns to the first slot; after "Pedir novo código", it stays on the link.
- No time limit shorter than the code's own 10 minutes is imposed by the screen.

## Acceptance criteria covered

None (no feature spec). Derived from auth: the same answer for a wrong code, an expired code, and a contact that does not exist; five wrong attempts invalidate a code; a new code invalidates the previous; the 1-per-minute and 5-per-hour limits per contact; a `ContactChange` or `CompanyPurge` code never opens a session (they have no screen here).

## Open points

- A person who made a typo in the e-mail at sign-up can still confirm by the other contact ("Receber por WhatsApp"); fixing the wrong e-mail afterwards is the contact change (#2), in `screens/party/contact-change.md`, opened from Meu perfil.
- The names of the request fields (`contact`, `code`) are assumed; confirm in `openapi.json`.
