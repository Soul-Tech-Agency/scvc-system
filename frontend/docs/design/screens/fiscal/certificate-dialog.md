# Enviar certificado digital

**Route:** none of its own: a `Dialog` opened from `/fiscal/perfil` (see `profile.md`) and, by the link in the banner, from `/fiscal/perfil?certificado=enviar` · **Layout:** App · **Users:** the owner · **Permission:** owner only (the profile and the certificate are owner only in the module)

Rules: `backend/crates/fiscal/CLAUDE.md` (Certificate, Usecases: profile set certificate). Patterns: `design-system.md` 6.3, 6.4, 6.17 (`FileInput`), 7.11, 9.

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
| Arquivo do certificado | `FileInput`, `accept=".pfx,.p12"`; the screen refuses a file above 1 MB (a certificate is a few KB; the limit is the screen's, and the API decides) | yes | empty; autofocus | "Escolha o arquivo do certificado." · "Use o arquivo do certificado, com final .pfx." · "O arquivo é grande demais para um certificado. Confira se é o arquivo certo." | `file` (multipart) |
| Senha do certificado | `Input` `type="password"`, `autocomplete="off"`, with the button "Mostrar senha" (`aria-pressed`, toggles `type`) | yes | empty | "Informe a senha do certificado." | `password` (multipart) |

The password is never kept after the dialog closes, never logged, and never put in the URL or in a toast. After a refusal the file stays chosen and the password field is cleared and focused.

## Actions

| Action | What it does | Call |
|---|---|---|
| Enviar certificado, Trocar certificado (submit; Enter) | validates the two fields, sends them as `multipart/form-data`. On 200: the dialog closes, toast "Certificado enviado.", the profile section and the status block update, the shell's certificate query is refreshed (the banner may disappear), and focus goes to the section's heading | `POST /fiscal-profile/certificate` (fiscal, profile set certificate; assumed route and field names) |
| Cancelar, `X`, Esc | closes with no question (what was typed can be typed again) | none |

## States and texts

| State | What the user sees |
|---|---|
| Ready | as in the layout |
| Sending | "Enviando…" with `Spinner` on the button; both fields disabled |
| 422 `invalid` with `field` `file` or `password` | the API's message under that field, with the focus on it |
| 422 `invalid` for another reason (the file does not open, belongs to another document, or has expired) | the API's message in an `Alert` (destructive) at the top of the dialog; the file stays, the password is cleared and focused |
| 403 | toast with the API's message; the dialog closes |
| Network failure | `Alert` (destructive): "Sem conexão com o servidor. Confira a internet e tente de novo."; the file and the password stay |
| 413 or another size refusal | `Alert` (destructive) with the API's message |
| Success | the toast above |

The screen never repeats the API's reason with its own guess: the module's message says which of the three checks failed.

## Responsive

360 px: the dialog is full width with 16 px margins, "Escolher arquivo" full width at 44 px, the footer stacked with the confirm button on top (6.4). The system file picker opens from the button; no camera.

## Accessibility

- `role="dialog"` with the title and the description; focus starts on "Escolher arquivo" and returns to the button that opened the dialog (or to the link in the banner's target section when opened by `?certificado=enviar`).
- The chosen file is announced politely ("Arquivo escolhido: certificado-boasafra.pfx, 4 KB"). The show-password button has `aria-label` "Mostrar senha" / "Ocultar senha" and `aria-pressed`.
- Errors are tied to their fields with `aria-describedby`; the dialog-level error is `role="alert"`.

## Acceptance criteria covered

From `docs/product/features/tax-rules.md`: AC-10 (a CPF issuer's certificate must belong to that CPF): the note under the fields names the right document, and the module's refusal shows as it comes.

From `docs/product/features/certificate-expiry-warning.md`: AC-6 (a new certificate starts the warnings over) has no interface; the dialog is where the owner acts on the warning.

## Open points

- The route, the part names (`file`, `password`), and which `field` each refusal carries are assumed (Q47). Without a `field`, every refusal goes to the dialog's `Alert`.
- The 1 MB limit and the `.p12` extension are the screen's guesses.
