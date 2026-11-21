# My account (minha conta)

## Purpose, users, route

- **Purpose:** the user sees and edits their own data, changes their e-mail or phone with a code, and can delete their account.
- **Users:** every logged-in user, desktop or phone.
- **Route:** `/conta` (assumed, A2), from the user menu "Meu perfil". Account layout (no sidebar), no active company needed. Sub-screens: `/conta/sessoes` (`auth/sessions.md`) and `/conta/empresas-apagadas` (`party/removed-companies.md`), linked from here.
- **API:**

| Use | Call | In `openapi.json`? |
|---|---|---|
| Read | `GET /me` (`UserData`: `id`, `name`, `email`, `phone`, `document`, `confirmed_at`, `created_at`) | yes |
| Change name | `PATCH /me { name }` | yes |
| Delete account | `DELETE /me` (soft) or `POST /me/purge` (hard) | yes (Q8) |
| Ask a contact change | `POST /me/contact-changes { email }` or `{ phone }` (202) | **no** (slice #2, Q16) |
| Confirm it | `POST /auth/contact-changes { contact, code }` (200) | **no** (Q16) |
| List the user's companies | `GET /companies` | yes |

The contact change part is specified now and ships when its endpoints exist.

## Layout

```
Minha conta
+--------------------------------------------------------------+
| Seus dados                                                   |
| Nome              [ Ana Souza                    ] [Salvar]  |
| E-mail            ana@exemplo.com                [Alterar]   |
| Celular           (14) 99999-9999                [Alterar]   |
| CPF               123.456.789-09  (lock) Não pode ser alterado|
+--------------------------------------------------------------+
| Segurança                                                    |
| Sessões e dispositivos  Veja onde você está conectado.   >   |
+--------------------------------------------------------------+
| Empresas                                                     |
| Fazenda Boa Vista    [Fazenda]     [Dono]                    |
| Cerealista Boa Safra [Cerealista]                            |
| Empresas apagadas  Peça a exclusão definitiva...            >|
+--------------------------------------------------------------+
| Excluir conta                                                |
| Apaga seus dados e encerra o acesso. [Excluir minha conta]   |
+--------------------------------------------------------------+
```

Cards stacked in one column (max width 40rem), the danger card last with `border-destructive`.

## Components

`Card`, `Field`, `Input`, `Button`, `Badge`, `Dialog`/`ResponsiveDialog`, `CodeStep` (`InputOTP`), `PhoneInput`, `Alert`, `AlertDialog`, `Skeleton`, `sonner`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Nome | `Input`, `autocomplete="name"` | none; trimmed | yes | current name | "Informe o nome." | `name` of `PATCH /me` |
| E-mail | read-only text + "Alterar" | none | n/a | current | n/a | shown from `email` |
| Celular | read-only text, masked | `(00) 00000-0000` | n/a | current | n/a | shown from `phone` |
| CPF ou CNPJ | read-only text with lock icon, masked, help "Não pode ser alterado depois." | CPF/CNPJ | n/a | current | n/a | `document` |

"Salvar" is enabled only when the name changed. Success: toast "Nome salvo." and the header user menu updates.

## Contact change (dialog, two steps)

Opened by "Alterar" next to the e-mail or the phone. `ResponsiveDialog`, no side effects until the code is confirmed.

```mermaid
flowchart TD
  A[Alterar e-mail / celular] --> B[Step 1: new contact]
  B -->|POST /me/contact-changes: 202| C[Step 2: CodeStep to the NEW contact]
  B -->|422 contact_unchanged / contact_in_use / invalid| B
  C -->|POST /auth/contact-changes: 200| D[Success: refetch GET /me until it shows the new contact]
  C -->|422 invalid_code| C
  C -->|Reenviar: POST /me/contact-changes again| C
  C -->|Voltar| B
```

Step 1 fields:

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Novo e-mail (when changing the e-mail) | `Input type="email"` | lowercased, trimmed | yes | empty | "Informe um e-mail válido." | `email` |
| Novo celular (when changing the phone) | `PhoneInput` | `(00) 00000-0000`, `+55` | yes | empty | "Informe o celular com DDD." | `phone` |

Help: for e-mail "Enviaremos um código para este e-mail." for phone "Enviaremos um código por WhatsApp para este número." Button "Enviar código". The contact is changed **only after the code** (the text says it: "O seu e-mail atual continua valendo até você confirmar.").

Step 2 is the `CodeStep` (13.2): "Enviamos um código para {destino mascarado}. Vale por 10 minutos." Resend runs `POST /me/contact-changes` again (the pending change for the channel is replaced; only the newest code works, AC-8). After 5 wrong attempts the code stops working: the API answers `invalid_code` and the user asks for a new one with "Reenviar código"; the help line says "Se o código não funcionar mais, peça um novo."

Success: the dialog closes, toast "E-mail alterado." / "Celular alterado.", plus an `Alert` (info) on the page: "Você saiu dos outros dispositivos por segurança." (the other sessions end, the current one stays: AC-5). The profile updates a moment later: refetch `GET /me` every 2 s, up to 10 s, until the contact shows the new value; during that, the row shows the old contact with "Atualizando..." (`aria-live="polite"`). If it did not change after 10 s (AC-9: the contact was taken meanwhile), show a warning `Alert`: "Não foi possível trocar o contato. Tente de novo." with a button "Alterar".

Contact change errors:

| Status / code | Placement |
|---|---|
| 422 `contact_unchanged` | under the field: "Este já é o seu contato atual." |
| 422 `contact_in_use` | under the field: "Este e-mail ou telefone já está em uso por outra conta." |
| 422 `invalid`, field `email` / `phone` | under the field |
| 422 `invalid_code` | under the slots (API text, Q17) |
| 429 | `Alert` in the dialog: "Muitas tentativas. Aguarde um minuto." The code limits (1 per minute and 5 per hour per destination) send nothing without telling the UI: the 60 s countdown plus the help text cover it. |

## Delete account

Card "Excluir conta": text "Seus dados pessoais são apagados e você perde o acesso. Esta ação não pode ser desfeita." Button "Excluir minha conta" (`destructive outline`).

Written for Q8 option (b), hard delete (`POST /me/purge`); if the user decides otherwise only the endpoint and the text change.

Dialog (`AlertDialog`, level 2: type to confirm):
- Title "Excluir sua conta?"
- Text "Você perde o acesso ao sistema e seus dados pessoais são apagados. Esta ação não pode ser desfeita."
- Field "Digite APAGAR para confirmar" (`Input`, case-insensitive compare); the button "Excluir minha conta" (`destructive`) is enabled when it matches. "Cancelar" has focus.
- 200: the cookie is gone; go to `/entrar` with a toast "Conta excluída." (the toast shows on the login page through a one-time in-memory flag).
- 422 `sole_owner`: `Alert` destructive **inside the dialog**, the API's text "Você é o único dono da empresa {nome}. Defina outro dono antes de excluir sua conta." (several companies: all names, per the contract). The dialog stays open; a link "Ver membros da empresa" is added only when the user's active company is the one named (it goes to `/configuracoes/membros`); otherwise the text alone, since the user must switch company first.

## States

| State | Text |
|---|---|
| Loading | `Skeleton` card blocks |
| Error loading | `ErrorState`, "Tentar de novo" |
| Saving name | "Salvando..." |
| No permission | n/a (own data) |
| No companies | in "Empresas": "Você ainda não participa de nenhuma empresa." with "Cadastrar empresa" |
| Unconfirmed | n/a (an unconfirmed user cannot log in) |

## Responsive and accessibility

- 360 px: cards full width; the read-only rows put the "Alterar" button under the value, full width, 44 px; the dialogs are bottom drawers; the OTP keyboard is numeric.
- Read-only rows use `<dl>`; "Alterar" buttons have `aria-label="Alterar e-mail"` / `"Alterar celular"`.
- The success of the contact change is both a toast (`role="status"`) and the persistent `Alert`, so it isn't missed.
- The typed confirmation field has a visible label; no reliance on color for the destructive card (icon `AlertTriangle` + title).
- Paste allowed in the code slots (3.3.8).

## Acceptance criteria covered (feature `contact-change.md`)

AC-1, AC-2 (code goes to the new contact: the step-2 text names it), AC-3 (`contact_in_use` under the field), AC-4 (`contact_unchanged`), AC-5 (success, other sessions end, current stays: the info `Alert`), AC-6 (`invalid_code`), AC-8 (resend replaces the code: the resend button), AC-9 (the dropped change: the warning after 10 s), AC-10, AC-12 (limits: countdown). AC-7, AC-11 are backend only.

## Questions

Q8 (remove or purge), Q16 (contact change bodies and availability), Q17 (`invalid_code` text), Q15 (leaving a company from here is not offered).
