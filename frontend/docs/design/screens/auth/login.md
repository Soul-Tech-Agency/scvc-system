# Login (entrar com código)

## Purpose, users, route

- **Purpose:** let a registered user enter with a one-time code sent to their e-mail or WhatsApp. There is no password.
- **Users:** everyone (owner, clerk, scale operator, farm manager). Scale operators and farm managers use it on a phone, so it is designed at 360 px first.
- **Route:** `/entrar` (group `(public)`, no shell). Query `voltar` holds the relative path to return to after login (only paths starting with `/` and not `//`; anything else is ignored). The code step is the second state of the same route; it is not a separate URL.
- **If already logged in:** `GET /me` answers 200, so the page redirects to `voltar` or `/` (no flash of the form: show the card skeleton while `GET /me` runs).
- **API:** `POST /auth/codes`, `POST /auth/sessions`, then `GET /me` and `GET /companies`.

## Flow

```mermaid
flowchart TD
  A[/entrar: contact/] -->|POST /auth/codes: 202 always| B[Code step]
  A -->|422 invalid| A
  A -->|429| A
  B -->|POST /auth/sessions: 201, cookie set| C{GET /companies}
  B -->|422 invalid_code| B
  B -->|Reenviar: POST /auth/codes| B
  B -->|Voltar| A
  C -->|0 companies| D[/empresas/nova/]
  C -->|1 company| E[select it, go to voltar or /]
  C -->|2 or more, none stored or stored one is gone| F[Escolha a empresa dialog]
  C -->|stored id still in list| E
  F --> E
```

An account that was never confirmed (it signed up and left) gets a sign-up code from the same request, and entering it confirms the account and logs in. The screen does not treat that case differently.

## Layout

```
Step 1: contact                         Step 2: code
+--------------------------------+      +--------------------------------+
|            [logo]              |      |            [logo]              |
|                                |      |                                |
|  Entrar                        |      |  Digite o código               |
|  Use seu e-mail ou celular.    |      |  Enviamos um código para       |
|                                |      |  a•••@gmail.com. Vale por 10   |
|  E-mail ou celular             |      |  minutos.                      |
|  [ ana@exemplo.com          ]  |      |                                |
|                                |      |  Código de 6 dígitos           |
|  [      Receber código      ]  |      |  [_][_][_] [_][_][_]           |
|                                |      |                                |
|  Ainda não tem conta?          |      |  Reenviar em 0:45              |
|  Cadastre-se                   |      |  < Usar outro e-mail ou celular|
+--------------------------------+      +--------------------------------+
```

## Components

`Card` (max `28rem`, `p-6`; on `base` full width with `p-4` and no shadow), `Field`/`Input`, `PhoneInput` (swapped in by the detector), `Button size="lg"`, `Alert`, `Skeleton`, `CodeStep` (design-system 13.2, `InputOTP`), `Link`, `sonner`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| E-mail ou celular | `Input`, `autocomplete="username"`, `inputmode="email"` (the keyboard still allows digits) | Detector: if the text contains `@` or a letter, it is an e-mail (trimmed, lowercased on blur); if it holds only digits and `() -+` it is a phone, masked `(00) 00000-0000` while typing, sent with `+55` | yes | empty (no storage of the last contact: frontend rules allow only `active_company_id` in `localStorage`) | empty: "Informe seu e-mail ou celular."; e-mail shape wrong: "Informe um e-mail válido."; phone with fewer than 10 digits: "Informe o celular com DDD." | `contact` of `POST /auth/codes` and `POST /auth/sessions` |
| Código de 6 dígitos | `InputOTP` | 6 digits | yes | empty | "Digite os 6 números do código." | `code` |

## Actions

| Action | What it does |
|---|---|
| Receber código (primary; Enter submits) | `POST /auth/codes { contact }`. 202: go to the code step, the contact kept in memory (design-system 13.3). The text never says the contact exists. |
| Digitar o 6.º dígito | `POST /auth/sessions { contact, code }`. 201: the cookie is set by the API; run `GET /companies` and apply the company rules below. |
| Reenviar código | `POST /auth/codes { contact }` again; 60 s countdown. |
| Usar outro e-mail ou celular | back to step 1 with the field filled and focused. |
| Cadastre-se | link to `/cadastro`. |

**After login, the company rules** (design-system 3.3): `GET /companies` (`per_page=100`).
- 0 companies: go to `/empresas/nova`.
- Stored `active_company_id` is in the list: keep it. Otherwise 1 company: store it. 2 or more: open the blocking "Escolha a empresa" dialog (spec `party/company-choose-create.md`).
- Then go to `voltar` if present and valid, else `/`. A `voltar` that needs a module the chosen company's kind doesn't serve ends in the "not available" state (6.6), which is correct.

## States

| State | What the user sees |
|---|---|
| Checking session | Card with `Skeleton` blocks, `aria-busy`. |
| Sending code | Button disabled, spinner, "Enviando..." |
| Confirming | Slots read-only, "Confirmando..." |
| 422 `invalid` on `contact` (the API's "E-mail ou telefone inválido") | under the field, API message. |
| 422 `invalid_code` | under the slots, API message, slots cleared and focused; help line "Confira o código ou peça um novo." |
| 429 `too_many_requests` | `Alert` destructive above the form: "Muitas tentativas. Aguarde um minuto." (API text), primary button disabled for 60 s with "Tentar de novo em 0:59". |
| 401 from `GET /companies` right after login | should not happen; go to `/entrar` without `voltar`. |
| Network/timeout | design-system 7.2 transport texts as `Alert`. |
| 5xx | toast "Erro interno. Tente novamente." |
| Success | no toast; the app opens. |

Texts: title "Entrar"; subtitle "Use seu e-mail ou celular. Enviamos um código para você entrar, sem senha."; button "Receber código"; step 2 title "Digite o código"; link "Ainda não tem conta? Cadastre-se".

## Responsive and accessibility

- 360 px: one column, `p-4`, inputs 48 px high, 16 px text (no iOS zoom), the primary button full width. On step 2 the numeric keyboard opens by itself (`inputmode="numeric"`, focus on the first slot after the step changes; the heading is announced first through `aria-live`).
- Focus moves to the first field on load and to the first slot on step 2. Moving between steps announces the new heading (`h1` receives focus with `tabindex="-1"`).
- WCAG 3.3.8: paste and password-manager/OTP autofill allowed; no cognitive test.
- The contact is never placed in the URL. A reload at step 2 returns to step 1.
- Error and countdown text never rely on color alone (icon + text).
- Skip link not needed (no shell); landmarks: `main`.

## Acceptance criteria covered

No feature spec; follows `backend/crates/auth/CLAUDE.md` (How login works, Security rules): same 202 for any contact, code valid 10 minutes, 1 per minute and 5 per hour (the UI shows only the 60 s countdown), `invalid_code` the same for wrong, expired, or unknown contact.

## Notes and questions

- The text of `invalid_code` is not in the docs (Q17); shown as the API sends it.
- Whether the card should say "Cerealista Boa Safra" (company branding) is out of scope: the user is not identified before login.
