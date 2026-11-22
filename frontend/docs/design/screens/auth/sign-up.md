# Sign-up (cadastro)

## Purpose, users, route

- **Purpose:** create a user account (a person or a legal entity) and confirm it with a code, which also logs the user in.
- **Users:** a new owner (desktop or phone) or a person who will later be added as a member (an employee or an accountant). The person is a user, not yet a company: the company comes after (see `party/company-choose-create.md`).
- **Routes:** `/cadastro` (the form) and `/confirmar` (the code), group `(public)`. `/confirmar` opened without the in-memory state (reload, typed by hand) redirects to `/entrar`.
- **API:** `POST /users`, then `POST /auth/sessions` (the sign-up code is confirmed here, as in login), `POST /auth/codes` for resend.

## Flow

```mermaid
flowchart TD
  A[/cadastro: form/] -->|POST /users: 201, unconfirmed| B[/confirmar: code/]
  A -->|422 email_in_use / phone_in_use / document_in_use / invalid| A
  A -->|429| A
  B -->|POST /auth/sessions: 201| C[Logged in: GET /companies]
  B -->|422 invalid_code| B
  B -->|Reenviar: POST /auth/codes| B
  B -->|Receber por outro canal| B
  B -->|Voltar| A
  C --> D[/empresas/nova: no company yet/]
```

An account not confirmed within 24 hours is removed by the backend, freeing its e-mail, phone, and document. The screen says so in the code step.

## Layout (`/cadastro`)

```
+------------------------------------+
|             [logo]                 |
|  Criar conta                       |
|  Já tem conta? Entrar              |
|                                    |
|  Nome completo                     |
|  [                              ]  |
|  E-mail                            |
|  [                              ]  |
|  Celular (com DDD)                 |
|  [ (  )       -                 ]  |
|  help: Usamos para enviar códigos. |
|  CPF ou CNPJ                       |
|  [                              ]  |
|                                    |
|  Onde você quer receber o código?  |
|  (o) E-mail      ( ) WhatsApp      |
|                                    |
|  [         Criar conta          ]  |
+------------------------------------+
```

Code step (`/confirmar`) is the `CodeStep` of the login spec, with the title "Confirme seu cadastro" and, below the resend button, the secondary link "Receber por {WhatsApp|e-mail}".

## Components

`Card`, `Field`/`FormField`, `Input`, `PhoneInput`, `DocumentInput`, `RadioGroup` (two choices, each in a bordered 44 px tall option), `Button size="lg"`, `Alert`, `CodeStep` (`InputOTP`), `sonner`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Nome completo | `Input`, `autocomplete="name"` | none; trimmed | yes | empty | "Informe o nome." | `name` |
| E-mail | `Input type="email"`, `autocomplete="email"` | lowercased and trimmed on blur | yes | empty | "Informe um e-mail válido." | `email` |
| Celular (com DDD) | `PhoneInput`, `autocomplete="tel-national"` | `(00) 00000-0000`, sent with `+55` | yes | empty | "Informe o celular com DDD." | `phone` |
| CPF ou CNPJ | `DocumentInput` | CPF `000.000.000-00`, switches to CNPJ `00.000.000/0000-00` (letters allowed in the first 12 positions); sent without punctuation, uppercase | yes | empty | "Informe um CPF ou CNPJ válido." (the client checks length and shape; the API checks the digits) | `document` |
| Onde você quer receber o código? | `RadioGroup`: "E-mail", "WhatsApp" | none | yes | E-mail | "Escolha onde receber o código." | `confirmation_channel` (`email` or `whatsapp`) |

Help texts: phone "Usamos este número para enviar códigos por WhatsApp, se você escolher." Document "Seu CPF, ou o CNPJ se você é uma empresa. Não pode ser alterado depois." (the document of the user is immutable per the contact-change feature spec, out of scope: "Changing the document: not allowed").

Open: acceptance of terms and privacy policy (Q7). Not in the form.

## Actions

| Action | What it does |
|---|---|
| Criar conta (primary) | `POST /users` with the five fields. 201: keep contact and channel in memory, go to `/confirmar`. The contact used for the code step is the e-mail when the channel is E-mail, the phone when WhatsApp. |
| Código (6th digit) | `POST /auth/sessions { contact, code }`. 201: logged in; `GET /companies`, then the post-login rule of the login spec (a new account has no company, so it lands on `/empresas/nova`). |
| Reenviar código | `POST /auth/codes { contact }` (an unconfirmed user receives a new sign-up code). 60 s countdown. |
| Receber por {outro canal} | `POST /auth/codes` with the other contact (e-mail or phone typed in the form); then the step shows the new masked destination and the resend counts per destination. Useful when WhatsApp or the e-mail is late. |
| Voltar | back to the form with the values kept (3.3.7). |
| Entrar (header link) | `/entrar`. |

## Error mapping (`POST /users`, texts from the API; the three `*_in_use` texts are the provisional ones of the contract)

| Status / code | Placement | Text |
|---|---|---|
| 422 `invalid`, `field` = `name`, `email`, `phone`, `document`, `confirmation_channel` | under that field, focus it | API message |
| 422 `email_in_use` | under E-mail | "Este e-mail já está cadastrado." Next to it a link "Entrar com este e-mail" (opens `/entrar` with the e-mail filled, in memory). |
| 422 `phone_in_use` | under Celular | "Este telefone já está cadastrado." with the link "Entrar com este celular". |
| 422 `document_in_use` | under CPF ou CNPJ | "Este CPF ou CNPJ já está cadastrado." |
| 429 `too_many_requests` | `Alert` above the form | "Muitas tentativas. Aguarde um minuto."; button disabled 60 s with countdown. |
| 502 `gateway_error` (code could not be sent) | toast with the API message and the button "Tentar de novo" | |
| 500, network | design-system 7.2 | |

The sign-up answers which field is taken (user decision, contract section 5), so showing the exact field is allowed here and only here.

## States

- **Loading:** none on first paint (a static form). Submit: button disabled with spinner and "Criando conta...".
- **Empty:** n/a.
- **Error:** above.
- **Success:** the code step; no toast. After the code, the app opens.
- **No permission:** n/a (anonymous). A logged-in user who opens `/cadastro` is redirected to `/`.

## Responsive and accessibility

- 360 px: single column, 48 px fields, primary button full width and not fixed (the form is short; the keyboard would cover a fixed bar). 1024 px: the same card centered.
- On submit with errors: focus goes to the first invalid field. No summary `Alert` (the form has 5 fields; design-system 5.2 asks for one only above 6).
- Labels always visible, `autocomplete` tokens set, errors in text plus icon, `aria-describedby` for help and error, `RadioGroup` has a `legend`.
- Pasting into the code slots allowed. The code step announces its heading.
- Personal data (document, phone) never goes to the URL or storage.

## Acceptance criteria covered

No feature spec. Follows `crates/party/CLAUDE.md` (User register) and `crates/auth/CLAUDE.md` (Sign-up, steps 1 to 5) and contract section 5 (which field is taken).

## Questions

- Q7 (terms and privacy acceptance), Q17 (`invalid_code` text), Q2 (generic API texts).
- The placeholder `*_in_use` texts differ from the longer ones in the party doc ("...Entre com o código que enviaremos para ele."). Decision applied: the contract's placeholders, as instructed; the link "Entrar com este e-mail" covers the same next step.
