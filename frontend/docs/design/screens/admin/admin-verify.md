# Entrar na área administrativa (código do aplicativo autenticador)

**Route:** any `/admin/*` path (the step is drawn in place, the address does not change) · **Layout:** Admin gate (3.8), the Auth template · **Users:** the platform admin (the system's owner; later one or two support people) · **Permission:** an active admin (`party.platform_admins`); anyone else never sees this step (AC-1)

Rules: `docs/product/features/platform-admin.md` (D1, slice 1, AC-1 to AC-4). Patterns: 3.6, 3.8, 6.7, 6.11 (only the field and its error handling; there is no resend), 7.9.

## Purpose

Prove the second factor before the admin area opens: the 6-digit code of an authenticator app (TOTP), asked when the admin enters `/admin` and again when the last confirmation is older than 12 hours (D1, AC-3). One field, one button.

**No enrolment screen.** The authenticator is set up only in the server's console: `grant-admin` prints the secret and the QR as text once (AC-2), and no route creates, resets, or shows a TOTP secret (AC-4). So there is no QR, no secret, and no recovery codes on any screen. An admin who lost the app asks the operator to run the console command again (see Questions).

## Flow

```mermaid
flowchart TD
    A["abre /admin/..."] --> B["GET /admin/me"]
    B -->|"401 (sem sessão)"| C["/entrar?retorno=/admin/..."]
    B -->|"404"| D["Página não encontrada (igual a qualquer endereço desconhecido)"]
    B -->|"segundo fator pedido"| E["passo do código, no lugar da página"]
    B -->|"200"| F["área administrativa (3.8)"]
    E --> G["POST /admin/second-factor"]
    G -->|"200"| F
    G -->|"422 código inválido"| H["limpa o código: Código inválido."]
    H --> E
    G -->|"429"| I["Muitas tentativas. Aguarde um minuto."]
    F -->|"uma leitura responde segundo fator pedido (12 h passaram)"| E
    F -->|"uma gravação responde segundo fator pedido"| J["diálogo com o mesmo campo; ao confirmar, repete a gravação uma vez"]
```

## Layout

The gate draws nothing of the admin area (no sidebar, no header, no title) until `GET /admin/me` answers 200: a non-admin must not see that the area exists (AC-1). While it checks, the page is the plain background with a visually hidden status "Carregando." (no skeleton of the admin shell).

```
+--------------------------------------------+
|              [S] SCVC Sistemas             |
|  +--------------------------------------+  |
|  | (ShieldCheck) Área administrativa     |  |  Card, max-w-sm
|  | Digite o código do seu aplicativo     |  |
|  | autenticador.                         |  |
|  | Pedimos este código ao entrar e de    |  |
|  | novo a cada 12 horas.                 |  |
|  |                                       |  |
|  | Código do aplicativo                  |  |
|  | [ ][ ][ ][ ][ ][ ]                    |  |
|  | O código muda a cada 30 segundos. Ao  |  |
|  | digitar o último número, conferimos   |  |
|  | sozinhos.            (error replaces) |  |
|  |                                       |  |
|  | [ Entrar na área administrativa     ] |  |
|  |                                       |  |
|  | Voltar para o sistema                 |  |
|  +--------------------------------------+  |
|  Trocou de celular ou perdeu o aplicativo? |
|  O código só é cadastrado de novo no       |
|  console do servidor.                      |
+--------------------------------------------+
```

At 360 px: the Public layout's rule (3.6): no card border, content from the top, the six joined slots are 264 px wide.

**The re-ask in the middle of a write.** When the 12 hours end while the admin is filling the restore-test dialog (`backups.md`), the save answers "second factor required". The typed form is not thrown away: a `Dialog` "Confirme o código" opens on top with the same field, button "Confirmar", and "Cancelar". On success it closes, the save is sent again once by itself, and its own toast follows; "Cancelar" returns to the form with everything typed. A read that answers the same (opening a page, a refetch on focus) replaces the content by the card above, keeping the address, and after the code the page loads as asked.

## Components

`Card`, `Field`, `FieldLabel`, `FieldDescription`, `FieldError`, `CodeInput` (`InputOTP`, 7.9), `Button` (`lg`), `Button` variant `link`, `Alert`, `Spinner`, `Dialog` (the re-ask during a write). Not `CodeConfirmation` as a whole: an authenticator code has no "Pedir novo código", no countdown, and no hourly limit line.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Código do aplicativo | `CodeInput` (6 joined slots), `autocomplete="one-time-code"`, `inputMode="numeric"` | 6 digits | yes | empty; autofocus | incomplete on submit: "Digite os 6 números do código."; wrong (422): "Código inválido." (AC-3; the API's `message` wins when it sends one) | `code` |

## Actions

| Action | What it does | Call (names confirmed by the ADR of the admin caller) |
|---|---|---|
| Check access (on every `/admin/*` page load) | decides between not found, the code step, and the area | `GET /admin/me` → 200 `{ name, second_factor_expires_at }`; 404; 401; a "second factor required" answer (proposed: 403 `second_factor_required`) |
| Entrar na área administrativa (also automatic on the 6th digit) | sends the code; on success invalidates `GET /admin/me` and draws the page that was asked | `POST /admin/second-factor` `{ code }` → 200 `{ second_factor_expires_at }` |
| Confirmar (dialog) | the same call; then repeats the write that was refused, once | same |
| Voltar para o sistema | goes to `/` (the company app); no call | none |

## States and texts

| State | What the user sees |
|---|---|
| Checking | plain background, hidden status "Carregando." |
| Not an admin, or revoked (404) | the "Página não encontrada" page of 6.7 (icon `SearchX`, "Confira o endereço ou volte ao início.", "Ir para o início"), identical to an unknown route; nothing says "admin" |
| No session (401) | `/entrar?retorno=/admin/...`, as every route |
| Default | the card above, slots focused |
| Verifying | slots disabled, button "Conferindo…" with `Spinner` |
| Wrong code | slots clear, focus to the first slot, `FieldError` "Código inválido." The wrong tries count toward the existing caps (AC-3) |
| 429 | `Alert` destructive "Muitas tentativas. Aguarde um minuto." |
| Network failure | `Alert` destructive "Sem conexão com o servidor. Confira a internet e tente de novo."; the code stays |
| Success | no toast: the area appears; a hidden polite status says "Área administrativa liberada." |

## Responsive and accessibility

- Desktop first (the admin uses a computer); at 360 px it is the Public layout's phone form.
- The helper announces the automatic submit before it happens (WCAG 3.2.2). Paste and the password manager's suggestion work (3.3.8).
- The error is tied with `aria-describedby`, the group gets `aria-invalid`; icon + text, never color alone.
- The dialog's title is "Confirme o código"; focus goes to the first slot and returns to the button that saved.
- No time limit is imposed by the screen; the authenticator's 30-second window is the app's.

## Acceptance criteria covered

AC-1 (404 page, nothing drawn before the check), AC-2 (the next request asks for the code; no enrolment on screen), AC-3 (the 12-hour re-ask, "Digite o código do seu aplicativo autenticador.", "Código inválido."), AC-4 (no screen creates, resets, or shows a TOTP).

## Open points

- The answer for "second factor required" (status and code), and whether `GET /admin/me` returns `second_factor_expires_at` (the admin user menu shows it, `admin-shell.md`), are the ADR's.
- How the wrong tries are capped for TOTP (the existing caps are per e-mailed code): the screen only shows the 422 and the 429; if the API locks for longer, its `message` is shown as it comes.
