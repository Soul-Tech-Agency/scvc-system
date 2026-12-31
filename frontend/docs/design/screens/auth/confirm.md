# Confirmar o código

**Route:** `/confirmar` · **Layout:** Public · **Users:** a person finishing a sign-up or a login · **Permission:** none

Rules: `backend/crates/auth/docs/login-and-sessions.md` (How login works, Sign-up, Session register), `backend/crates/auth/docs/codes-and-security.md` (Security rules). Patterns: `design-system.md` 3.6, 7.9, 9.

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
    E -->|"201, cookie definido"| F["GET /me e GET /companies"]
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
|        [S] SCVC Sistemas       |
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
|  | Usar outro contato       |  |   "Corrigir os dados" in a sign-up
|  +--------------------------+  |
+--------------------------------+
```

When the contact is not in memory (the page was reloaded or opened directly), a `ContactInput` "E-mail ou celular" appears above the code field, and the title is "Digite o código". It behaves as in `sign-in.md` and 7.8: a value with "@" is an e-mail, anything else a phone, and the e-mail keyboard stays (Q62).

The code field is the shared `CodeInput` (7.9): six joined slots of 44 × 44 px, with a shared border and no gaps between them (Q63). The wireframe above draws them as `[ ][ ][ ]` only to count the digits.

## Components

`Card`, `Field`, `FieldLabel`, `FieldDescription`, `FieldError`, `ContactInput` (only when the contact is unknown), `CodeConfirmation` (6.11: the code field, its errors, the texts of a slow answer, the resend countdown, and the helper with the sending limits after a resend; the behavior below is the one it implements), `CodeInput` (`InputOTP`, 7.9), `Button` (`lg`), `Button` variant `link` for the secondary actions, `Alert`, `Spinner`.

## State carried between screens

The `(public)` layout keeps a small in-memory flow state (a React context, lost on reload, never in the URL or in `localStorage`): `contact`, `purpose` (`sign_up` or `login`), and, in a sign-up, what was typed in `/cadastro`, only to fill that form again; it is dropped as soon as the session exists, or 30 minutes after the code was asked for (`screens/party/sign-up.md`, "Coming back to correct"). There is no `alternate` contact: a sign-up is confirmed only through the channel it chose (`accounts-without-email.md`, AC-16), so the screen offers no other one. `retorno` stays in the URL because it is a relative path.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| E-mail ou celular (only without a contact in memory) | `ContactInput` | as in sign-in | yes | empty | as in sign-in | `contact` (`RegisterSessionBody`) |
| Código de 6 dígitos | `CodeInput` (joined slots, 7.9) | 6 digits, no separators | yes | empty; autofocus | incomplete on submit: "Digite os 6 números do código."; wrong, expired, used, replaced, or unknown contact (all the same answer, 422 `invalid_code`): the API's message ("Código incorreto ou vencido. Confira os números ou peça um novo código.") | `code` (`RegisterSessionBody`; a string, leading zeros kept) |

## Actions

| Action | What it does | Call |
|---|---|---|
| Entrar (submit; also automatic on the 6th digit) | sends the contact and the code. On 201 the API has set the `session` cookie (`HttpOnly`, 30 days) and the `device` one (`HttpOnly`, 60 days, sent only to `/auth`: it tells this browser apart and opens nothing) and answers the session: the client clears the query cache, loads `GET /me` and `GET /companies?per_page=100`, and decides where to go (below). A `SignUp` code also confirms the account in the same call | `POST /auth/sessions` `{ contact, code }` (`auth_session_register`) → 201 |
| Pedir novo código | asks for another code to the same contact, then starts a 60-second wait before it can be used again. A toast says "Pedimos um novo código. Ele pode levar alguns instantes para chegar." The screen can not tell whether a code was really sent (the API answers 202 even above its limits: 1 per minute and 5 per hour per contact, and 20 a day), so it never says "enviado". A new code makes the earlier unused ones stop working | `POST /auth/codes` `{ contact }` → 202 |
| Usar outro contato (sign-in flow) | goes back to `/entrar` | none |
| Corrigir os dados (sign-up flow) | goes to `/cadastro`, keeping `retorno`, with what was typed (`screens/party/sign-up.md`, "Coming back to correct"): the way out of a mistyped celular | none |

**Where to go after the session exists:**

1. The company id kept in `localStorage` is still in `GET /companies`: make it the active one and go to `retorno` or `/`.
2. Else, exactly one company: make it active and go to `retorno` or `/`.
3. Else (none, or more than one): go to `/companhias`, keeping `retorno`.

## States and texts

| State | What the user sees |
|---|---|
| Default | as in the layout; the 6 slots focused |
| Verifying | the slots disabled, the button "Entrando…" with `Spinner`. After 3 seconds without an answer, "Conferindo o código. Isso pode levar até 30 segundos." takes the helper's place. It goes by the request alone: while the account and the companies load after a right code, it is not shown |
| Wrong, expired, or unknown | the slots clear, focus goes back to the first slot, `FieldError` under them with the message above. After the third wrong attempt in a row, an extra line under the error: "Depois de 5 erros o código deixa de valer. Peça um novo código." When the refusal took 10 seconds or more, one more: "A resposta demora quando há muitas tentativas com código errado. Se o seu código está certo, espere 1 hora ou tente por outra internet, como a do celular." |
| 429 | `Alert` destructive: "Muitas tentativas. Aguarde um minuto." |
| Network failure | `Alert` destructive: "Sem conexão com o servidor. Confira a internet e tente de novo." The code stays typed |
| Waiting to resend | "Pedir novo código em 0:45" as plain text (not a link) during the 60 seconds; then the link "Pedir novo código" |
| Session created but `GET /companies` fails | goes to `/companhias`, whose own error state offers "Tentar de novo" |
| Empty, no permission | not applicable |

Texts by flow:

| Flow | Title | Description |
|---|---|---|
| Came from sign-up | "Confirme seu cadastro" | "Enviamos um código de 6 dígitos para {contato}. O código vale por 10 minutos." With no e-mail, {contato} is the celular as typed and the sentence says the channel: "Enviamos um código de 6 dígitos por WhatsApp para (14) 99999-9999. O código vale por 10 minutos." |
| Came from sign-in | "Digite o código" | "Se {contato} tiver uma conta, enviamos um código de 6 dígitos. O código vale por 10 minutos." When the contact is an e-mail, a line follows: "Cadastrou pelo WhatsApp ou ainda não confirmou seu e-mail? Use outro contato e digite o celular." (it reveals nothing about who has an account; it is the way back for a person without e-mail who typed an e-mail by mistake, and for a person whose e-mail is not confirmed yet, which does not log in, AC-12) |
| Contact unknown (reload) | "Digite o código" | "Use o código de 6 dígitos que enviamos. Ele vale por 10 minutos." |

The sign-in description is conditional on purpose: the screen never confirms that the contact has an account.

## Responsive

360 px: the six slots are joined, 44 px by 44 px each with no gap, 264 px in all (Q63); the whole row fits without scrolling, even at 320 px. Same layout as `/entrar` for the card.

## Accessibility

- The helper text under the code field says "Ao digitar o último número, entramos sozinhos." so the automatic submit is announced beforehand (WCAG 3.2.2).
- Label "Código de 6 dígitos" tied to the `InputOTP`; `autocomplete="one-time-code"`, `inputMode="numeric"`; paste works, as does the suggestion offered by phones and password managers.
- The error and its extra lines are tied with `aria-describedby`, so they are read when the focus returns to the code; the error is shown with an icon and text, and the group has `aria-invalid`.
- "Conferindo o código…" is a polite status that already exists, empty, when the wait starts.
- The countdown is visual (`aria-hidden`); a visually hidden status says "Você já pode pedir um novo código." when the wait ends.
- Focus after a wrong code returns to the first slot; after "Pedir novo código", it stays on the link.
- No time limit shorter than the code's own 10 minutes is imposed by the screen.

## Acceptance criteria covered

From `docs/product/features/accounts-without-email.md`: **AC-1** (the sign-up without e-mail: the code goes by WhatsApp and confirming it logs the person in) and **AC-4** (the login by phone): the texts above for the celular. **AC-16** (a sign-up is confirmed only through the channel it chose): no link to receive the code by the other contact; "Pedir novo código" asks it again at the same contact. **AC-12** (an unproven e-mail does not log in, with the same answers as an unknown contact): no change to the screen's answers, only the e-mail hint above. Derived from auth: the same answer for a wrong code, an expired code, and a contact that does not exist; five wrong attempts invalidate a code; a new code invalidates the previous; the 1-per-minute and 5-per-hour limits per contact; a `ContactChange` or `CompanyPurge` code never opens a session (they have no screen here).

## Open points

- A person who chose e-mail at sign-up and made a typo in it can no longer confirm by WhatsApp (AC-16): the code went to the wrong address, and their celular and CPF stay held by the pending sign-up until it is purged after 24 hours (a new sign-up with the same celular answers `phone_in_use`). See the question in the report of #46 slice 3; a person who chose WhatsApp fixes a wrong e-mail afterwards with the contact change (#2), in `screens/party/contact-change.md`, opened from Meu perfil.
- The request fields (`contact`, `code`) and the 201 are confirmed in `openapi.json` (`RegisterSessionBody`). A `ContactChange` or `CompanyPurge` code is answered by this call with `invalid_code`, so a person who pastes one here gets the ordinary message.
