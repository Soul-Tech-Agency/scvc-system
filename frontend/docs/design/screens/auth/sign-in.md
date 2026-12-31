# Entrar

**Route:** `/entrar` · **Layout:** Public · **Users:** everyone with an account · **Permission:** none

Rules: `backend/crates/auth/docs/login-and-sessions.md` (How login works), `backend/crates/auth/docs/codes-and-security.md` (Security rules). Patterns: `design-system.md` 3.6, 6.3, 7.8, 9.

## Purpose

Ask for the access code. There is no password: the person types an e-mail or a cell phone, and the system sends a 6-digit code to it (by e-mail when they typed an e-mail, by WhatsApp when they typed a phone). The next step is `/confirmar`.

One job, one primary action: "Receber código".

## Flow

```mermaid
flowchart LR
    A["/entrar<br/>e-mail ou celular"] -->|"POST /auth/codes (202)"| B["/confirmar<br/>código de 6 dígitos"]
    B -->|"POST /auth/sessions"| C{"GET /companies"}
    C -->|"1 companhia"| D["/ (ou retorno)"]
    C -->|"0 ou mais de 1"| E["/companhias"]
    A -->|"Criar conta"| F["/cadastro"]
    F -->|"POST /users (201)"| B
```

## Layout

```
+--------------------------------+
|        [S] SCVC Sistemas       |
|                                |
|  +--------------------------+  |
|  | Entrar                   |  |
|  | Informe seu e-mail ou    |  |
|  | celular. Enviamos um     |  |
|  | código de acesso, sem    |  |
|  | senha.                   |  |
|  |                          |  |
|  | [Alert: motivo, if any]  |  |
|  |                          |  |
|  | E-mail ou celular        |  |
|  | [______________________] |  |
|  | O código será enviado    |  |
|  | por e-mail.              |  |
|  |                          |  |
|  | [    Receber código    ] |  |
|  +--------------------------+  |
|   Ainda não tem conta?         |
|   Criar conta                  |
+--------------------------------+
```

The same at 360 px: no card border, content at the top, 16 px padding, `lg` button full width.

## Components

`Card` (`CardHeader`: `CardTitle`, `CardDescription`; `CardContent`), `FieldGroup`, `Field`, `FieldLabel`, `FieldDescription`, `FieldError`, `ContactInput`, `Button` (size `lg`, full width), `Alert`, `Spinner`, `Link`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| E-mail ou celular | `ContactInput` (7.8): a value with "@" is an e-mail, anything else a phone (the backend's rule, Q62) | phone: `(00) 00000-0000`, only while the text has no "@" and no letters; e-mail: none | yes | empty; autofocus | empty: "Informe seu e-mail ou celular."; with "@" and not an e-mail: "Confira o e-mail. Exemplo: nome@empresa.com.br."; without "@" and with no digits or too few ("+" alone included): "Informe o celular com DDD. Exemplo: (14) 99999-9999."; without "@" and anything else that is not a phone (7.7 and 7.8): "Confira o celular. Exemplo: (14) 99999-9999." | `contact` (`RegisterLoginCodeBody`; the e-mail lowercased, or the phone as `+55…`; the API accepts a masked phone too) |

- `autocomplete="username"`. The placeholder is "nome@empresa.com.br ou (14) 99999-9999".
- **Keyboard:** the field always opens the e-mail keyboard on a phone (`inputMode="email"`); it does not switch to the phone keypad when the person starts typing a number (7.8). The digits are on that keyboard, one tap away.
- The helper under the field changes with what is typed: "O código será enviado por e-mail." (the text has "@") or "O código será enviado por WhatsApp." (the text is only phone characters). Empty: "Enviamos um código de acesso, sem senha. Se você não tem e-mail, digite só o celular." (a person without e-mail logs in with the celular alone, and the code goes by WhatsApp: `accounts-without-email.md`, AC-4). Letters with no "@" yet: **no helper**, because the field does not know yet whether it is an e-mail or a phone (7.8); the neutral line comes back only when the field is empty.
- The text never says whether the contact has an account. A person without e-mail who types an e-mail by mistake gets the same 202 as always and nothing is sent (AC-4); `/confirmar` then gives him the way back (the line "Cadastrou só com o celular?" in `confirm.md`).

## Actions

| Action | What it does | Call |
|---|---|---|
| Receber código (submit; Enter) | validates, sends the contact; on 202 goes to `/confirmar` with the contact, `purpose: login`, and `retorno` kept in the URL; the contact travels in memory (the `(public)` layout's flow state), never in the URL | `POST /auth/codes` `{ contact }` (`auth_login_code_register`) → 202 `{ data: { status: "accepted" } }`, the same body whether the contact exists or not |
| Criar conta | goes to `/cadastro`, keeping `retorno`; the form opens empty, also when somebody left a sign-up halfway on this tab | none |

If the person already has a valid session (`GET /me` answers 200), the page redirects to `/companhias` (or to `retorno`).

## States and texts

| State | What the user sees |
|---|---|
| Default | as in the layout |
| Submitting | button "Enviando código…" with `Spinner`, field and button disabled |
| After a 401 (`motivo=sessao`) | `Alert` info above the field: "Sua sessão terminou. Entre de novo para continuar." |
| After removing the account (`motivo=conta-removida`) | `Alert` success: "Sua conta foi removida." |
| 429 `too_many_requests` | `Alert` destructive (`role="alert"`) under the title: the API's "Muitas tentativas. Aguarde um minuto."; the button stays enabled |
| Network failure | `Alert` destructive: "Sem conexão com o servidor. Confira a internet e tente de novo." |
| 422 `invalid` on `contact` | `FieldError` with the API's message ("Informe um e-mail ou telefone válido."); the form validates first, so this is the fallback |
| Other errors | `Alert` destructive with the API's message |
| No permission, empty, loading | not applicable (no data is loaded) |

The page is rendered by the server; there is no skeleton. The only wait is the session check (`GET /me`); while it runs, the form is already visible (a logged-in visitor is redirected after the answer).

## Responsive

360 px: single column, `lg` button full width, content starts at the top; the on-screen keyboard never hides the button because the page scrolls. 768 px and up: card centered horizontally; from 1024 px also vertically.

## Accessibility

- `h1` is "Entrar"; the `title` is "Entrar · {APP_NAME}".
- The label is visible and tied to the input. The helper and the error are tied with `aria-describedby`.
- The motivo `Alert` is `role="status"`; the error `Alert` is `role="alert"` and receives focus only when the submit fails without a field error.
- No placeholder-only labels; paste and password-manager autofill work.

## Acceptance criteria covered

From `docs/product/features/accounts-without-email.md`: **AC-4** (José, an account without e-mail, types his phone and the code goes by WhatsApp; an e-mail nobody has answers the same 202 and sends nothing): the field already takes a celular (the neutral helper now says it), and the answer is the same either way. Derived from auth: the answer to `POST /auth/codes` is always 202 with the same body, so the screen reveals nothing about who has an account; the rate limit of 20 requests per minute on `/auth/*` is shown as received.

## Open points

- On a phone the e-mail keyboard stays even when the person types a number (Q62). If field work shows this slows the scale operators, the answer is a separate screen or a choice before the field, not a keyboard that guesses.
- Account recovery for a person who lost both contacts is Pending in `auth/CLAUDE.md`; the screen has no link for it. See Q12 in `design-system.md`, section 14, about the support contact.
