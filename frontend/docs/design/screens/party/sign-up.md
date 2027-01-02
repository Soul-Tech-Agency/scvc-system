# Criar conta

**Route:** `/cadastro` · **Layout:** Public · **Users:** a person without an account (an owner, a clerk, or an employee on his phone, with or without e-mail) · **Permission:** none

Rules: `backend/crates/party/docs/users.md` (User, register; Unconfirmed users), `backend/crates/auth/docs/login-and-sessions.md` (Sign-up). Feature: `docs/product/features/accounts-without-email.md` (AC-1 to AC-3). Patterns: `design-system.md` 3.6, 6.3, 7.6 to 7.8, 9.

## Purpose

Create an account and ask for the confirmation code. The account is born unconfirmed: it cannot log in, be a member, or create a company until the code is confirmed in `/confirmar`. An account not confirmed within 24 hours is erased, which frees its e-mail, phone, and document.

**The e-mail is optional** ("Not everyone has e-mail, but everyone has WhatsApp"). The celular is what every account has and the way in for a person without e-mail: with no e-mail, the code goes by WhatsApp to the celular. With an e-mail, the person chooses where the code goes.

One primary action: "Criar conta".

## Layout

```
+--------------------------------+
|        [S] SCVC Sistemas       |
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
|  | Celular                  |  |
|  | [______________________] |  |
|  | É por ele que você entra.|  |
|  | Confira os números.      |  |
|  | E-mail (opcional)        |  |
|  | [______________________] |  |
|  | Sem e-mail? Deixe em     |  |
|  | branco. Enviaremos o     |  |
|  | código pelo WhatsApp.    |  |
|  |                          |  |
|  | [      Criar conta     ] |  |
|  +--------------------------+  |
|   Já tem conta? Entrar         |
+--------------------------------+
```

When an e-mail is typed, the choice of the channel appears under it (and goes away if the e-mail is cleared):

```
|  | E-mail (opcional)        |  |
|  | [ ana@fazenda.com.br   ] |  |
|  | Receber o código por     |  |
|  | (o) WhatsApp  ( ) E-mail |  |
|  |   Enviar para            |  |
|  |   (14) 99999-9999        |  |
```

The order is the person's: who he is (name, document), the number he has in hand (celular), and then the optional e-mail, so a person without e-mail passes straight from the celular to the button.

## Components

`Card`, `FieldGroup`, `Field`, `FieldLabel`, `FieldDescription`, `FieldError`, `Input`, `DocumentInput`, `PhoneInput`, `Input` (e-mail), `FieldSet` with `RadioGroup` (two options, only with an e-mail), `Button` (`lg`, full width), `Alert`, `Spinner`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Nome completo | text, `autocomplete="name"` | none | yes | empty; autofocus | "Informe seu nome." | `name` |
| CPF ou CNPJ | `DocumentInput` (7.6) | CPF `000.000.000-00` or CNPJ `AA.AAA.AAA/AAAA-00` | yes | empty | "Informe um CPF ou CNPJ." · "CPF inválido. Confira os números." · "CNPJ inválido. Confira os caracteres." · "Documento incompleto. Um CPF tem 11 caracteres e um CNPJ tem 14." | `document` (no punctuation, uppercase) |
| Celular | `PhoneInput` (7.7) | `(00) 00000-0000` | yes | empty | "Informe o celular com DDD." · "Confira o telefone. Exemplo: (14) 99999-9999." | `phone` (`+55…`) |
| E-mail (opcional) | `type="email"`, `autocomplete="email"` | none | **no** | empty | "Confira o e-mail. Exemplo: nome@empresa.com.br." (only when something is typed) | `email` (lowercase; **omitted** when empty, never sent as an empty text) |
| Receber o código por | `RadioGroup`: "WhatsApp" (the celular above) or "E-mail" (the e-mail above). **Shown only while the e-mail field has text**; hidden otherwise | none | yes, when shown | "WhatsApp" | none (always one selected) | `confirmation_channel` (`whatsapp` or `email`); **always sent**, as `whatsapp` when the e-mail is empty |

- **Helper texts.** Under the celular: "É por ele que você entra e recebe o código. Confira os números." Under the e-mail (label "E-mail (opcional)"): "Sem e-mail? Deixe em branco. Enviaremos o código pelo WhatsApp." It stays while the field is empty; once there is text, the line is replaced by the radio group. Under the document: "Pessoa física usa CPF; pessoa jurídica usa CNPJ." Under each radio option, the contact typed above appears once it is valid ("Enviar para (14) 99999-9999").
- **The choice appears and goes away** with the e-mail field. A polite status announces it: "Campos do canal do código mostrados" and "Campos do canal do código ocultos" (6.3). When the e-mail is cleared, the channel goes back to "WhatsApp".
- **A valid e-mail must be typed to choose "E-mail".** While the text is not a valid e-mail, submitting shows the e-mail's message; the person is never sent a code to an address that does not exist.
- Why WhatsApp is the default: the people who use the system in the field have WhatsApp at hand; the choice is one tap to change.

## Actions

| Action | What it does | Call |
|---|---|---|
| Criar conta (submit; Enter) | validates; on 201 goes to `/confirmar` with the contact of the chosen channel in the flow state (the celular for WhatsApp, the e-mail for e-mail), `purpose: sign_up`, and what was typed, only to fill this form again (see "Coming back to correct"); the other contact is not offered there, since the code is confirmed only through the chosen channel (`accounts-without-email.md`, AC-16) | `POST /users` `{ name, phone, document, email?, confirmation_channel }` (`party_user_register`; `RegisterUserBody`) → 201 with the user, still unconfirmed (`confirmed_at` is `null`, `email` may be `null`). The route needs no session and no `X-Company-Id` |
| Entrar (link) | goes to `/entrar`, keeping `retorno` | none |

**Coming back to correct.** "Corrigir os dados", in `/confirmar`, opens this form with everything that was typed, every field free to change. What was typed is kept only in the memory of the tab (never in the URL or in the browser's storage) and is dropped when the person gets in, when a login asks for a code, when somebody starts from "Criar conta" in `/entrar`, 30 minutes after the code was asked for, and on a reload. What was typed and never sent is dropped 30 minutes after the last typing. The 30 minutes are checked when the form opens or is shown again, never while somebody is using it. They are checked too when the browser shows the tab or the page again (`visibilitychange`, `pageshow`), for a tab left open or the browser's "Voltar" from another site: there they count from the last typing or sending, so that looking at the code in WhatsApp never empties a form in use. Once it is dropped, a form left behind in the browser's history is emptied too, also one that was typed and never sent, so "Voltar" doesn't show it. Sending the form again is a new sign-up with the same CPF ("A CPF with a pending sign-up", below), with the code by WhatsApp.

## States and texts

| State | What the user sees |
|---|---|
| Default | as in the layout |
| Submitting | "Criando conta…" with `Spinner`; the fields are disabled |
| 422 `invalid` | the API's message under the field named in `field` (`name`, `email`, `phone`, `document`); focus goes to it. The one the screen cannot produce but handles: `invalid` on `email` with the channel `email` and no e-mail ("Informe o e-mail para receber o código por e-mail.") goes under "E-mail" |
| 409 `email_in_use` | under "E-mail (opcional)", with the focus on it: the API's message, "Este e-mail já está em uso por outra conta." Only an e-mail that was typed can be in use: two sign-ups without e-mail never collide (AC-3). When it is the e-mail of the sign-up being corrected, the second line is "Ele ficou no seu cadastro anterior, ainda sem confirmar. Deixe em branco agora e inclua depois, em Meu perfil.": confirming the new sign-up frees it |
| 409 `phone_in_use` | under "Celular", with the focus on it: the API's message, "Este telefone já está em uso por outra conta." When it is the celular of the sign-up being corrected, the second line is "Ele ficou no seu cadastro anterior, ainda sem confirmar. Se o código chegou, digite o código. Se não, use outro celular ou espere até 2 dias.", with the link "digite o código" to `/confirmar` (the daily clean-up erases a sign-up not confirmed for 24 hours) |
| 409 `document_in_use` | under "CPF ou CNPJ", with the focus on it: the API's message, "Este CPF ou CNPJ já está em uso por outra conta." Only a confirmed account holds a document now (see "A CPF with a pending sign-up") |
| 422 `invalid` on `confirmation_channel` (a claim of a CPF with a pending sign-up, asked with the channel e-mail) | under the radio group "Receber o código por", with the focus on it: the API's message, "Este CPF ou CNPJ tem um cadastro esperando confirmação. Receba o código pelo WhatsApp para confirmar que é seu." The channel goes back to "WhatsApp" and what was typed stays; the person sends the form again |
| 429 `too_many_requests` | `Alert` destructive with the API's message: "Muitas tentativas. Aguarde um minuto.", or, past 30 accounts created in one hour from the same internet (IP), "Muitas contas foram criadas nesta internet na última hora. Tente de novo mais tarde." |
| Network failure | `Alert` destructive: "Sem conexão com o servidor. Confira a internet e tente de novo." |
| Loading, empty, no permission | not applicable |

## Responsive

360 px: one column, `lg` fields and button (44 px), the radio options are stacked, each a 44 px row. 768 px and up: the card is `max-w-sm`; the form stays one column. The celular field opens the numeric keypad (`inputMode="tel"`); the e-mail field opens the e-mail keyboard.

## Accessibility

- `h1` "Criar conta"; every field has a visible label; the radio group is a `fieldset` with a legend.
- Masked fields accept paste with or without punctuation; the password manager's autofill fills name, celular, and e-mail through `autocomplete`.
- Errors are tied with `aria-describedby`; after a failed submit focus goes to the first invalid field.
- The 409 errors are field errors (`aria-describedby`, `aria-invalid`), read with the field. Under the e-mail and celular ones (not the document one: a CPF held by a pending sign-up is claimed, not refused), a second line with the link "Entrar" says: "Se a conta é sua, use Entrar com o contato pelo qual escolheu receber o código." It serves a confirmed account (someone invited to the time clock who already has one) and an unconfirmed one, which holds its e-mail, celular, and document for 24 hours and gets its code only through that contact. When the value is the one of the sign-up being corrected, the second line is the one of the 409 rows above.
- The group that appears and disappears is announced politely; focus does not move to it.

## Acceptance criteria covered

From `docs/product/features/accounts-without-email.md`:

| AC | Where |
|---|---|
| AC-1 (name, CPF, and celular without e-mail: the account is created unconfirmed and the code goes by WhatsApp) | the optional e-mail; `confirmation_channel` always `whatsapp` without it; `/confirmar` |
| AC-2 (without e-mail asking for the code by e-mail: 422 `invalid` on `email`, "Informe o e-mail para receber o código por e-mail.") | the channel is not offered without e-mail; the API's message is handled under "E-mail" |
| AC-3 (two sign-ups without e-mail both work; only a present e-mail must be unique) | `email` is omitted, so no `email_in_use` for empty; the 409 stays for a typed e-mail |

## Open points

- Q5 is answered by the API and confirmed in `openapi.json`: the 409 carries a specific code (`email_in_use`, `phone_in_use`, `document_in_use`) and no `field`, so the screen maps each code to its field. A 409 answers one code at a time, so a person with two taken values may learn the second after fixing the first. A 429 (`too_many_requests`) shares the budget of `/auth/*`.
- Saying which value is taken tells anyone who tries a sign-up that an e-mail, a celular, or a document has an account, on a public screen (see "Voice and tone", 11). It is the contract the API chose (Q5); worth a look from `security-qa`, with the sign-up's rate limit as the only brake.
- Terms of use and privacy policy: no text exists, so the screen has no consent line (Q10).
- **A CPF with a pending sign-up** (`accounts-without-email.md`, slice 2, AC-9a to AC-9d): a pending sign-up holds the document for at most 24 hours, and a new sign-up with the same document is a claim. The form is the same and the answer is the same 201, so the screen does not tell the person that it is a claim, and it goes to `/confirmar` with the code sent by WhatsApp to the celular typed now. The first to confirm takes the CPF; the other sign-up is purged, and a code confirmed afterwards answers the generic `invalid_code` of `/confirmar`. A person who typed a wrong celular just signs up again with the right one, with no waiting (AC-9a); the old number's code stops working. The only new error here is the e-mail channel on a claim (the row above); an e-mail of any other user, pending ones included, is still 409 `email_in_use`, and a celular that another user confirmed by WhatsApp, or that another sign-up waits to confirm by WhatsApp, is 409 `phone_in_use`. If another person confirmed the CPF first, the next sign-up answers 409 `document_in_use` and the second line under the field applies.
- **A mistyped celular without e-mail** no longer traps the person for 24 hours: signing up again with the same CPF replaces it (above). The helper under the celular and the number shown in `/confirmar` still reduce the chance, and "Corrigir os dados", there, brings the form back filled.
