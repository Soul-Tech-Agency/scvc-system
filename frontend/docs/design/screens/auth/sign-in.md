# Entrar

**Route:** `/entrar` · **Layout:** Public · **Users:** everyone with an account · **Permission:** none

Rules: `backend/crates/auth/CLAUDE.md` (How login works, Security rules). Patterns: `design-system.md` 3.6, 6.3, 7.8, 9.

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
|        [M] Management          |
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
| E-mail ou celular | `ContactInput` (7.8): text that behaves as a phone when it starts with a digit, `(`, or `+` | phone: `(00) 00000-0000`; e-mail: none | yes | empty; autofocus | empty: "Informe seu e-mail ou celular."; bad e-mail: "Confira o e-mail. Exemplo: nome@empresa.com.br."; bad phone: "Informe o celular com DDD. Exemplo: (14) 99999-9999." | `contact` (assumed name; the e-mail lowercased, or the phone as `+55…`) |

- `autocomplete="username"`. The placeholder is "nome@empresa.com.br ou (14) 99999-9999".
- The helper under the field changes with what is typed: "O código será enviado por e-mail." (an e-mail) or "O código será enviado por WhatsApp." (a phone). Empty: "Enviamos um código de acesso. Não precisa de senha."
- The text never says whether the contact has an account.

## Actions

| Action | What it does | Call |
|---|---|---|
| Receber código (submit; Enter) | validates, sends the contact; on 202 goes to `/confirmar` with the contact, `purpose: login`, and `retorno` kept in the URL; the contact travels in memory (the `(public)` layout's flow state), never in the URL | `POST /auth/codes` → 202 (the same body whether the contact exists or not) |
| Criar conta | goes to `/cadastro`, keeping `retorno` | none |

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
| 422 `invalid` on `contact` | `FieldError` with the API's message |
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

None (no feature spec). Derived from auth: the answer to `POST /auth/codes` is always 202 with the same body, so the screen reveals nothing about who has an account; the rate limit of 20 requests per minute on `/auth/*` is shown as received.

## Open points

- The name of the request field (`contact`) is assumed from the other auth routes; confirm in `openapi.json`.
- Account recovery for a person who lost both contacts is Pending in `auth/CLAUDE.md`; the screen has no link for it. See Q12 in `design-system.md`, section 14, about the support contact.
