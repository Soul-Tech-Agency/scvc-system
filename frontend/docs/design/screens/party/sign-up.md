# Criar conta

**Route:** `/cadastro` · **Layout:** Public · **Users:** a person without an account · **Permission:** none

Rules: `backend/crates/party/docs/users.md` (User, register; Unconfirmed users), `backend/crates/auth/docs/login-and-sessions.md` (Sign-up). Patterns: `design-system.md` 3.6, 6.3, 7.6 to 7.8, 9.

## Purpose

Create an account and ask for the confirmation code. The account is born unconfirmed: it cannot log in, be a member, or create a company until the code is confirmed in `/confirmar`. An account not confirmed within 24 hours is erased, which frees its e-mail, phone, and document.

One primary action: "Criar conta".

## Layout

```
+--------------------------------+
|        [M] Management          |
|  +--------------------------+  |
|  | Criar conta              |  |
|  | Preencha seus dados.     |  |
|  | Enviamos um código para  |  |
|  | confirmar.               |  |
|  |                          |  |
|  | Nome completo            |  |
|  | [______________________] |  |
|  | CPF ou CNPJ              |  |
|  | [______________________] |  |
|  | E-mail                   |  |
|  | [______________________] |  |
|  | Celular                  |  |
|  | [______________________] |  |
|  | Receber o código por     |  |
|  | (o) WhatsApp  ( ) E-mail |  |
|  |                          |  |
|  | [      Criar conta     ] |  |
|  +--------------------------+  |
|   Já tem conta? Entrar         |
+--------------------------------+
```

## Components

`Card`, `FieldGroup`, `Field`, `FieldLabel`, `FieldDescription`, `FieldError`, `Input`, `DocumentInput`, `Input` (e-mail), `PhoneInput`, `FieldSet` with `RadioGroup` (two options), `Button` (`lg`, full width), `Alert`, `Spinner`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Nome completo | text, `autocomplete="name"` | none | yes | empty; autofocus | "Informe seu nome." | `name` |
| CPF ou CNPJ | `DocumentInput` (7.6) | CPF `000.000.000-00` or CNPJ `AA.AAA.AAA/AAAA-00` | yes | empty | "Informe um CPF ou CNPJ." · "CPF inválido. Confira os números." · "CNPJ inválido. Confira os caracteres." · "Documento incompleto. Um CPF tem 11 caracteres e um CNPJ tem 14." | `document` (no punctuation, uppercase) |
| E-mail | `type="email"`, `autocomplete="email"` | none | yes | empty | "Informe seu e-mail." · "Confira o e-mail. Exemplo: nome@empresa.com.br." | `email` (lowercase) |
| Celular | `PhoneInput` (7.7) | `(00) 00000-0000` | yes | empty | "Informe o celular com DDD." · "Confira o telefone. Exemplo: (14) 99999-9999." | `phone` (`+55…`) |
| Receber o código por | `RadioGroup`: "WhatsApp" (the celular above) or "E-mail" (the e-mail above) | none | yes | "WhatsApp" | none (always one selected) | `confirmation_channel` (`whatsapp` or `email`) |

- Under the document: "Pessoa física usa CPF; pessoa jurídica usa CNPJ." Under the celular: "Também é onde o código chega, se você escolher WhatsApp." Under each radio option, the contact typed above appears once it is valid (for example, "Enviar para (14) 99999-9999"), so the choice is concrete.
- The labels of the radio options are the channel names; the group's legend is "Receber o código por".
- Why WhatsApp is the default: the people who use the system in the field have WhatsApp at hand; the choice is one tap to change.

## Actions

| Action | What it does | Call |
|---|---|---|
| Criar conta (submit; Enter) | validates; on 201 goes to `/confirmar` with the contact of the chosen channel in the flow state, `purpose: sign_up`, and the other contact as `alternate` | `POST /users` `{ name, email, phone, document, confirmation_channel }` (`party_user_register`; `RegisterUserBody`) → 201 with the user, still unconfirmed (`confirmed_at` is `null`). The route needs no session and no `X-Company-Id` |
| Entrar (link) | goes to `/entrar`, keeping `retorno` | none |

## States and texts

| State | What the user sees |
|---|---|
| Default | as in the layout |
| Submitting | "Criando conta…" with `Spinner`; the fields are disabled |
| 422 `invalid` | the API's message under the field named in `field` (`name`, `email`, `phone`, `document`); focus goes to it |
| 409 `email_in_use` | under "E-mail", with the focus on it: the API's message, "Este e-mail já está em uso por outra conta." |
| 409 `phone_in_use` | under "Celular", with the focus on it: the API's message, "Este telefone já está em uso por outra conta." |
| 409 `document_in_use` | under "CPF ou CNPJ", with the focus on it: the API's message, "Este CPF ou CNPJ já está em uso por outra conta." |
| 429 | `Alert` destructive: "Muitas tentativas. Aguarde um minuto." |
| Network failure | `Alert` destructive: "Sem conexão com o servidor. Confira a internet e tente de novo." |
| Loading, empty, no permission | not applicable |

## Responsive

360 px: one column, `lg` fields and button (44 px), the radio options are stacked, each a 44 px row. 768 px and up: the card is `max-w-sm`; the form stays one column.

## Accessibility

- `h1` "Criar conta"; every field has a visible label; the radio group is a `fieldset` with a legend.
- Masked fields accept paste with or without punctuation; the password manager's autofill fills name, e-mail, and phone through `autocomplete`.
- Errors are tied with `aria-describedby`; after a failed submit focus goes to the first invalid field.
- The 409 errors are field errors (`aria-describedby`, `aria-invalid`), read with the field. Under each one, a second line with the link "Entrar" says: "Se a conta é sua e ainda não foi confirmada, use Entrar para receber um novo código." (an unconfirmed account holds its e-mail, celular, and document for 24 hours).

## Acceptance criteria covered

None (no feature spec). Derived from party and auth: unique e-mail, phone, and document; `confirmation_channel` chooses where the sign-up code goes; the account is unconfirmed until the code is confirmed; an unconfirmed account is erased after 24 hours.

## Open points

- Q5 is answered by the API and confirmed in `openapi.json`: the 409 carries a specific code (`email_in_use`, `phone_in_use`, `document_in_use`) and no `field`, so the screen maps each code to its field. A 409 answers one code at a time, so a person with two taken values may learn the second after fixing the first (the order the API checks them in is not in the docs). A 429 (`too_many_requests`) shares the budget of `/auth/*`.
- Saying which value is taken tells anyone who tries a sign-up that an e-mail, a celular, or a document has an account, on a public screen (see "Voice and tone", 11, which otherwise never reveals who has an account). It is the contract the API chose (Q5); worth a look from `security-qa`, with the sign-up's rate limit as the only brake.
- Terms of use and privacy policy: no text exists, so the screen has no consent line (Q10).
- Someone who mistypes the e-mail and picks "E-mail" as the channel never gets the code and cannot sign up again for 24 hours; the "Receber por WhatsApp" link in `/confirmar` is the way out.
