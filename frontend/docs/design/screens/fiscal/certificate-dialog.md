# Enviar certificado digital

**Route:** none of its own: a `Dialog` opened from `/fiscal/perfil` (see `profile.md`) and, by the link in the bell's notice, from `/fiscal/perfil?certificado=enviar` · **Layout:** App · **Users:** the owner · **Permission:** owner only (the profile and the certificate are owner only in the module)

Rules: `backend/crates/fiscal/docs/profile-and-certificate.md` (Certificate, Usecases: profile set certificate, Routes, Errors). Contract: `src/infra/http/profile.rs` (`fiscal_profile_set_certificate`) and `application/usecases/profile/set_certificate.rs` (the messages). Patterns: `design-system.md` 6.3, 6.4, 6.17 (`FileInput`), 7.11, 9.

## Purpose

Send the company's A1 digital certificate: the `.pfx` file and the password that opens it. One short task with two fields, so it is a dialog (6.4). It is used to send the first certificate and to replace one that is about to expire or has expired.

The module checks that the file opens with the password, that it belongs to the company's document (a CPF: the whole number; a CNPJ: the first 8 characters, the root), and that it has not expired. The screen shows what the module answers. It does not read the file in the browser.

## Layout

```
+--------------------------------------------------------------+
| Enviar certificado digital                              [x]  |
| O certificado A1 (arquivo .pfx) e a senha dele. Sem um       |
| certificado válido, a companhia não emite notas.             |
|                                                              |
| Arquivo do certificado                                       |
| [ Escolher arquivo ]  certificado-boasafra.pfx  (4 KB)  [x]  |
|                                                              |
| Senha do certificado                                         |
| [______________________________________]  [ (olho) ]        |
|                                                              |
| (i) O certificado precisa ser da mesma empresa: os 8         |
|     primeiros números do CNPJ têm de ser iguais. O arquivo   |
|     e a senha ficam guardados com criptografia.              |
|                                                              |
|                       [ Cancelar ] [ Enviar certificado ]    |
+--------------------------------------------------------------+
```

`sm:max-w-lg`. When the company already has a certificate the title is "Trocar certificado digital" and the description adds "O certificado atual deixa de valer e é trocado por este.", and the button is "Trocar certificado". For a company with a CPF the note says "O certificado precisa ser do mesmo CPF da companhia." The `Alert` (info) is a plain note under the fields.

## Components

`Dialog`, `Field`, `FieldLabel`, `FieldDescription`, `FieldError`, `FileInput` (6.17), `Input` (`type="password"`) inside `InputGroup` with a `ghost` icon button, `Alert`, `Button`, `Spinner`.

## Fields

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Arquivo do certificado | `FileInput`, `accept=".pfx,.p12"`, `maxBytes` **64 KB** (65.536 bytes: the API's limit on the `file` part); the extension check accepts the two endings of the same format, because the API does not look at the name | yes | empty; autofocus | "Escolha o arquivo do certificado (.pfx)." (the API's own message for a missing or empty file) · "Use o arquivo do certificado, com final .pfx ou .p12." · "O arquivo passa de 64 KB: não parece um certificado A1 (.pfx)." (the API's own message) | `file` (multipart part) |
| Senha do certificado | `Input` `type="password"`, `autocomplete="off"`, with the button "Mostrar senha" (`aria-pressed`, toggles `type`) | yes | empty | "Informe a senha do certificado." (the API's own message) | `password` (multipart part) |

The password is never kept after the dialog closes, never logged, and never put in the URL or in a toast. After a refusal the file stays chosen and the password field is cleared and focused.

## Actions

| Action | What it does | Call |
|---|---|---|
| Enviar certificado, Trocar certificado (submit; Enter) | validates the two fields, sends them as `multipart/form-data` with exactly the parts `file` and `password` (any other part is a 400). On 200: the dialog closes, toast "Certificado enviado.", the profile section and the status block update with the profile in the answer (`certificate.owner` and `certificate.expires_at`; the API's expiry warnings start over), the shell's certificate query is refreshed (the notice in the bell may disappear), and focus goes to the section's heading | `POST /fiscal-profile/certificate` (`fiscal_profile_set_certificate`; owner only; the route takes a body of at most 128 KB) |
| Cancelar, `X`, Esc | closes with no question (what was typed can be typed again) | none |

## States and texts

Every refusal of the certificate itself is a 422 `invalid` with a `field` of `file` or `password`, so it lands under a field.

| State | What the user sees |
|---|---|
| Ready | as in the layout |
| Sending | "Enviando…" with `Spinner` on the button; both fields disabled |
| 422 `invalid`, `field` `file` | the API's message under the file, with the focus on "Escolher arquivo": the file is missing or over 64 KB, it does not open, it is expired, it is not of the company's document ("Este certificado não é do CNPJ da companhia." or "…do CPF da companhia."), or it took too long to open ("O certificado demorou demais para abrir. Exporte o arquivo (.pfx) de novo e envie-o.") |
| 422 `invalid`, `field` `password` | the API's message under the password, which is cleared and focused (a wrong password comes here) |
| 404 `not_found` (the profile was not saved yet) | `Alert` (destructive) at the top: the API's message; the dialog is never offered before the first save, so it only covers a page out of date |
| 409 `conflict` (the profile changed at the same time) | `Alert` (destructive): the API's message and "Tentar de novo"; the file stays and the password is cleared |
| 403 | toast with the API's message; the dialog closes |
| 400 `bad_request` (a body over 128 KB, or a part that is not `file` or `password`) | toast with the API's message; the 64 KB check keeps the first from happening |
| 502 `gateway_error` (the company's document could not be read, or the certificate could not be sealed) | toast with the API's message; the person tries again; the file stays and the password is cleared |
| Network failure | `Alert` (destructive): "Sem conexão com o servidor. Confira a internet e tente de novo."; the file and the password stay |
| Success | the toast above |

The screen never repeats the API's reason with its own guess: the module's message says which check failed.

## Responsive

360 px: the dialog is full width at the bottom, with rounded top corners, "Escolher arquivo" full width at 44 px, the footer stacked with the confirm button on top (6.4). The system file picker opens from the button; no camera.

## Accessibility

- `role="dialog"` with the title and the description; focus starts on "Escolher arquivo" and returns to the button that opened the dialog (or to the target section of the bell's notice when opened by `?certificado=enviar`).
- The chosen file is announced politely ("Arquivo escolhido: certificado-boasafra.pfx, 4 KB"). The show-password button has `aria-label` "Mostrar senha" / "Ocultar senha" and `aria-pressed`.
- Errors are tied to their fields with `aria-describedby`; a dialog-level error is `role="alert"`.

## Acceptance criteria covered

From `docs/product/features/tax-rules.md`: AC-10 (a CPF issuer's certificate must belong to that CPF): the note under the fields names the right document, and the module's refusal shows as it comes.

From `docs/product/features/certificate-expiry-warning.md`: AC-6 (a new certificate starts the warnings over) has no interface; the dialog is where the owner acts on the warning.

## Open points

- The route, the part names (`file`, `password`), the 64 KB limit, and the `field` of each refusal are the API's as built (Q47 answered). The extension check (`.pfx` or `.p12`) is the screen's convenience: the API does not look at the file's name, so a PKCS#12 file with another ending is refused only by the screen.
