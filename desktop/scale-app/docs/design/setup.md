# Configuração (setup) — aplicativo da balança

**Surface:** desktop app (Windows 10, 64-bit), the "Configurações" view of the app window · **Entry:** the window opens on it by itself on the first run (nothing is read or sent before it is saved, AC-1); later from the tray menu "Configurações" or the tab "Configurações" · **Users:** whoever installs the app or the owner (one Windows account, per-user install, ADR 0006 Q-2); no login inside the app · **Permissions:** none inside the app. The integration key must have `ticket:create` and `scale:read` (ADR Q-4); the SQL login should be read-only (`SELECT` only, ADR Decision 7).

Rules: `docs/product/features/scale-app.md` (AC-1 to AC-8, AC-24, AC-27, AC-37, AC-38), `docs/adr/0006-scale-desktop-app.md` (Decisions 2, 5, 6, 7, 10, 11). Sister file: `status.md` (window, tray, texts shared by both). Not repeated here: the tray and the window rules (they are in `status.md`, "Window and tray").

**Status of this spec.** Built against the intake mapping. The scale computer's facts (SA-1 to SA-5, SA-7) are still pending, so anything that depends on them is marked **(assumption)** and listed in "Open points". Nothing here invents a business rule: the start date follows the user's decision (2026-10-28, first run sends every ticket since a date chosen at setup, oldest first), which replaces the "from the setup day on" recommendation of the ADR and AC-6.

## Stack and components

The screens are plain TypeScript + Vite in the Tauri webview, **no framework** (ADR Decision 12), so shadcn/ui (React) is not used. The design keeps its look: the semantic tokens of `frontend/docs/design/system/tokens-color.md` (the same CSS variables, light and dark following Windows) and `tokens-type-spacing.md` (IBM Plex Sans, 14 px body minimum, `--radius` 0.5 rem), and names every control by the shadcn component it mirrors, so the engineer builds the native HTML equivalent with the same behavior: `Input`, `Label`, `RadioGroup`, `Button` (`default`, `outline`, `ghost`), `Alert` (`info`, `warning`, `destructive`, `success`), `AlertDialog` (a `<dialog>` opened with `showModal()`), `Collapsible` (`<details>`), `Spinner`, `Badge`. No new visual component.

## Window

One window, **minimum 440 × 520 px, default 520 × 680 px**, resizable, never maximized by default; it remembers size and position (reset to the default if the saved position is off every screen). The form is a **single column** (`max-width: 480px`, centered when wider) with 16 px gutters, so it works at the minimum size and on a 1366 × 768 screen without horizontal scroll. The content scrolls; the title and the action bar do not: the bar with `Testar conexões` and `Salvar` is **fixed at the bottom** of the window.

## Layout

First run (no tabs; there is nothing else to open):

```
+--------------------------------------------------+
| Balança · SCVC Sistemas                          |
| Configurar o aplicativo                          |
| Preencha os dados abaixo, teste e salve. O       |
| aplicativo só começa a enviar depois disso.      |
|                                                  |
| (1) Sistema                                      |
|  Endereço do sistema                             |
|  [ https://app.exemplo.com.br               ]    |
|  Chave de integração                             |
|  [ ••••••••••••                             ]    |
|  Identificador da balança                        |
|  [ 00000000-0000-0000-0000-000000000000     ]    |
|                                                  |
| (2) Banco de dados do programa da balança        |
|  Servidor do banco de dados                      |
|  [ localhost\SQLEXPRESS                     ]    |
|  Banco de dados                                  |
|  [ gerenciadorpesagem                       ]    |
|  Como entrar                                     |
|  (•) Usuário e senha do SQL Server               |
|  ( ) Autenticação do Windows                     |
|  Usuário [ scvc_leitura ]  Senha [ •••••••• ]    |
|                                                  |
| (3) Quais tickets enviar                         |
|  Enviar os tickets desde                         |
|  [ dd/mm/aaaa ]                                  |
|  Os tickets finalizados desde essa data, do mais |
|  antigo para o mais novo, entram no estoque.     |
|                                                  |
|  > Avançado                                      |
|                                                  |
| Resultado do teste                               |
|  (nada testado ainda)                            |
|--------------------------------------------------|
| [ Testar conexões ]                    [ Salvar ]|
+--------------------------------------------------+
```

Later (editing): the window has the two tabs "Status" and "Configurações" under the title; the form shows the saved values; the secrets show "Chave salva" and "Senha salva" with `Trocar`; the start date is read-only (see Fields); the bar has `Cancelar` (discard changes) besides the two buttons. After a test the "Resultado do teste" block shows two lines:

```
 Resultado do teste (14:32)
  ✔ Banco da balança: Conectou ao banco da balança.
  ✖ Sistema: A chave de integração não foi aceita.
     O que fazer: peça uma chave nova ao dono da companhia e use "Trocar".
```

## Fields

All labels are visible above the control; the helper text is tied by `aria-describedby`; the error replaces nothing, it is added under the field (text + icon, never color alone). Trim spaces on blur. Validation runs on blur and on `Salvar`; the first invalid field takes the focus and an `Alert` `destructive` summary at the top of the form lists the errors as links ("Corrija 2 campos para salvar.").

| Field | Control | Default | Validation (message) | Maps to |
|---|---|---|---|---|
| Endereço do sistema | `Input` `type=url`, `inputmode=url`, autocomplete off | empty | required: "Informe o endereço do sistema."; must start with `https://` (`http://` is accepted only for `localhost`, for the developer): "O endereço deve começar com https://."; a trailing `/` is removed | `settings.api_url` |
| Chave de integração | `Input` `type=password`, IBM Plex Mono, autocomplete off, `spellcheck=false`, with `Mostrar`/`Ocultar` (`Button` `ghost`, `aria-pressed`); on first run required. Once saved the field is replaced by the text "Chave salva" and the button `Trocar` (opens an empty field; `Cancelar troca` goes back). The app never shows a saved key (AC-5) | empty | required on first run: "Informe a chave de integração."; the key has the form `<id>.<segredo>`: "Cole a chave inteira, como o sistema mostrou." | Credential Manager `SCVC Balança/api-key` |
| Identificador da balança | `Input`, IBM Plex Mono, no autocomplete; paste allowed; helper: "Copie na tela da balança no sistema." | empty | required: "Informe o identificador da balança."; format of an id **(assumption: a UUID)**: "O identificador tem o formato 00000000-0000-0000-0000-000000000000." After a successful test the scale's **name** is shown under the field: "Balança: {nome}" (ADR Decision 10) | `settings.scale_id` |
| Servidor do banco de dados | `Input`, mono; helper: "Nome do computador e da instância, como `localhost\SQLEXPRESS`, ou `servidor,1433`." | empty **(assumption: no suggested value until the host/port facts are in)** | required: "Informe o servidor do banco de dados." | `settings.sql_host` (host, port or instance) |
| Banco de dados | `Input` | empty **(assumption: the n8n's database name, to be filled by D0)** | required: "Informe o nome do banco de dados." | `settings.sql_database` |
| Como entrar | `RadioGroup`: "Usuário e senha do SQL Server" / "Autenticação do Windows" | "Usuário e senha do SQL Server" | required | `settings.sql_auth` |
| Usuário | `Input` | empty | required when SQL authentication: "Informe o usuário do banco." Helper: "Recomendado: um usuário só de leitura. O aplicativo nunca altera o banco da balança." (AC-8). Hidden with Windows authentication | `settings.sql_user` |
| Senha | `Input` `type=password` with `Mostrar`/`Ocultar`; "Senha salva" + `Trocar` after saving | empty | required on first run with SQL authentication: "Informe a senha do banco." | Credential Manager `SCVC Balança/sql` |
| Enviar os tickets desde | `Input` `type=text` with the mask `dd/mm/aaaa` and a calendar button (a `Popover` calendar; keyboard-typed date always works), no time of day | **empty: the person must choose** (user decision 2026-10-28) | required on first run: "Escolha a data inicial."; a real date: "Digite uma data válida, como 01/10/2026."; not after today: "A data não pode ser no futuro."; not before 01/01/2000 **(assumption)**: "Digite uma data válida." | `start_point.date` (midnight of that day in the zone America/Sao_Paulo, ADR Decision 3) |
| Avançado › Conferir edições dos últimos (dias) | `Input` `type=number`, `inputmode=numeric`, `Collapsible` closed; helper: "Tickets mais antigos só são reenviados com 'Reenviar'." | 30 (ADR Q-9) | whole number 1 to 90 **(assumption: bounds)**: "Digite de 1 a 90 dias." | `settings.window_days` |
| Avançado › Diferença aceita no peso final (kg) (AC-18a, #62 D2b) | `Input` `inputmode=decimal` (not `type=number`, so the comma works), inside the same `Collapsible`, after "Conferir edições"; suffix text "kg"; helper: "Um ticket de entrada fica retido quando o peso final calculado pelo sistema difere do peso final da balança em mais que isso. Padrão: 1 kg." | 1 (empty field saves 1) | 0 to 100, at most 3 decimal places, comma or point: "Digite de 0 a 100 kg, com até 3 casas decimais." **(PROVISIONAL bounds, Maestro; adjust in the pilot)** | `settings.final_weight_tolerance_kg` |

Helper under "Enviar os tickets desde" (always visible): "Os tickets finalizados desde essa data, do mais antigo para o mais novo, entram no estoque do sistema. Desligue o fluxo antigo (n8n) hoje: os dois não devem enviar ao mesmo tempo." Under it, a `Alert` `warning` appears when the chosen date is **more than 30 days ago**: "Isso pode enviar muitos tickets e leva algum tempo. O aplicativo envia aos poucos, sem travar a balança." (information only; it does not block).

**After the first run** the start date is **read-only** and reads "Enviando desde 01/10/2026" with the helper "A data inicial não muda depois que o aplicativo começa." Bringing older tickets after that is a decision outside this screen (see "Open points" 3).

**Pending facts that change a field:** the Servidor/Banco defaults (D0), the id format (SA), trailer or other columns (none here).

## Actions

| Action | Behavior | Maps to |
|---|---|---|
| `Testar conexões` | validates the fields (the same rules, without the start date), then tests the database and the system **separately and in parallel**; each line shows `Spinner` and "Testando…" until it answers, then the result below. Sends no ticket and writes nothing in the system or in the database (AC-3). With a saved secret and an untouched field, the saved value is used. A second press while testing does nothing (the button shows "Testando…", disabled). Timeout 10 s per side, then "Não houve resposta em 10 segundos." | provisional command `test_connections` |
| `Salvar` | validates; if the **last test did not pass for the current values** (or none was made), opens `AlertDialog` "Salvar mesmo assim?" ("O envio não vai funcionar até as conexões responderem.", `Voltar` / `Salvar mesmo assim`, AC-4); on the first run it then opens the start confirmation (below); on success the form goes back to "saved" mode, a toast reads "Configurações salvas." and, on the first run, the window goes to `Status` | `save_settings` |
| `Cancelar` (editing only) | discards the changes and shows the saved values; asks nothing when nothing changed, else "Descartar as alterações?" (`Voltar` / `Descartar`) | none |
| `Trocar` (key or password) | shows an empty secret field; a changed secret is written to the Credential Manager only on `Salvar` | `save_settings` |
| `Mostrar`/`Ocultar` | shows the text of the field being typed (never of a saved secret) | none |

**First-run start confirmation** (`AlertDialog`, not dismissed by Esc or a click outside, initial focus on `Voltar`): title "Começar a enviar os tickets desde {dd/mm/aaaa}?"; text "O aplicativo vai enviar ao sistema todos os tickets finalizados desde essa data, do mais antigo para o mais novo. Eles entram no estoque e isso não se desfaz por aqui. Antes de continuar, confirme que o fluxo antigo (n8n) está desligado."; buttons `Voltar` (`outline`) and `Salvar e começar` (`default`).

**Change of scale or database** (AC-7): if `Identificador da balança` or the database (server or name) changed, `Salvar` first asks `AlertDialog` "Mudar a balança ou o banco muda quais tickets são enviados. Continuar?" (`Voltar` / `Continuar`).

## Test results — texts and what to do

Each line: icon (`CircleCheck`, `CircleX`) + the sentence + (on failure) a second line "O que fazer: …". `role="status"` live region, announced once per result.

| Side | Result | Text |
|---|---|---|
| Banco | ok | "Conectou ao banco da balança." |
| Banco | server not found | "Não foi possível conectar ao banco da balança: não encontramos o servidor {servidor}." · O que fazer: "Confira o nome do servidor e se o programa da balança está aberto neste computador." |
| Banco | login refused | "Não foi possível conectar ao banco da balança: usuário ou senha recusados." · "Confira o usuário e a senha." |
| Banco | database not found | "Não foi possível conectar ao banco da balança: o banco {nome} não existe nesse servidor." · "Confira o nome do banco." |
| Banco | cannot read | "Não foi possível conectar ao banco da balança: o usuário não consegue ler a tabela {tabela}." · "Peça a quem cuida do banco para liberar leitura (SELECT) a este usuário." |
| Banco | cannot read a column (SQL 230) | "Não foi possível conectar ao banco da balança: o usuário não consegue ler a coluna {coluna}." · "Peça a quem cuida do banco para liberar leitura (SELECT) a este usuário." |
| Banco | column not found (SQL 207) | "Não foi possível conectar ao banco da balança: a coluna {coluna} não existe nesse banco." · "Confira se este é o banco do programa da balança." |
| Banco | query timeout (15 s) | "Não foi possível conectar ao banco da balança: a consulta demorou demais para responder." · "Tente de novo em instantes." |
| Banco | timeout | "Não foi possível conectar ao banco da balança: sem resposta em 10 segundos." · "Confira se o programa da balança está aberto." |
| Sistema | ok | "Conectou ao sistema." and "Balança: {nome}." |
| Sistema | address wrong or unreachable | "Não foi possível conectar ao sistema: o endereço não respondeu." · "Confira o endereço e a internet." |
| Sistema | 401 | "A chave de integração não foi aceita." · "Peça uma chave nova ao dono da companhia e use Trocar." |
| Sistema | 403 (the test calls `GET /scales/{id}`, which needs Balanças: Ver) | "A chave de integração não tem a permissão Balanças: Ver." · "Peça ao dono da companhia que marque Balanças: Ver na chave de integração e teste de novo." The 403 of the ticket send keeps its own text. |
| Sistema | 404 | "Esta balança não existe na empresa da chave." · "Confira o identificador da balança." |
| Sistema | other | the system's own message, then "Tente de novo em instantes." |

The database error text never contains the connection string or the password (ADR Decision 9); the technical detail goes to the log and to "Copiar diagnóstico".

## Navigation and cancellation

- First run: no tabs; closing the window (X) hides it to the tray, the app stays in the state "Não configurado" and the tray menu opens the window again. Nothing is read or sent.
- Editing: switching to `Status` with unsaved changes asks "Descartar as alterações?"; `Esc` closes a dialog, never the window.
- The saved configuration survives updates and restarts; the next start reads it and goes to work.

## Duplicate submit and recovery

- `Testar conexões` and `Salvar` are disabled while running, with `Spinner` and a changed word ("Testando…", "Salvando…"); the command also ignores a second call.
- A failed save (disk or Credential Manager error) leaves the form as typed and shows an `Alert` `destructive` above the bar: "Não foi possível salvar as configurações: {motivo}. Tente de novo." plus `Copiar diagnóstico`. Nothing is half-saved: secrets and settings are written together or not at all.
- A wrong key, scale or database after saving is not a setup error: the app starts and the status screen says what is stopped (`status.md`).

## Accessibility and keyboard (WCAG 2.2 AA)

- Native controls, real `<label for>`, `fieldset`/`legend` for "Como entrar"; tab order = reading order; `Enter` in a text field does **not** submit (the bar buttons are the actions); `Esc` closes the date popover or a dialog.
- Focus: on open, the first field (first run) or the `h1`; after `Testar conexões`, focus stays on the button and the result is announced (`aria-live=polite`); after an invalid `Salvar`, focus goes to the first invalid field; closing a dialog returns focus to the button that opened it.
- Visible focus ring 2 px, ≥ 3:1 against the background and the control; text ≥ 4.5:1, borders and icons ≥ 3:1 (the system tokens already meet this in light and dark); status is text plus icon, never color alone; Windows **high contrast** (`forced-colors`) keeps borders and focus visible with system colors.
- Controls are ≥ 36 px high and the bar buttons 44 px (a scale PC may have a touch screen); the layout reflows without horizontal scroll down to 440 px and at 200% zoom.
- `prefers-reduced-motion`: the `Spinner` is replaced by the static text "Testando…"/"Salvando…".
- Pasting into every field is allowed (the key and the id are pasted); no field blocks paste.

## Acceptance criteria covered

AC-1 (setup before reading), AC-2 (the fields and their texts), AC-3 (separate tests, specific reasons), AC-4 (save with a failing test only after a confirmation), AC-5 (secrets never shown again), AC-6 as **replaced by the user's decision of 2026-10-28** (a start date chosen at setup instead of the "só os novos" option), AC-7 (reopen and change, confirmation on scale or database change), AC-8 (the read-only hint), AC-22 (nothing starts until the facts are in), US-6.

## Open points

1. **Facts from the scale computer** (SA-1 to SA-5, SA-7) are pending: defaults of "Servidor"/"Banco", the format of the scale's id, the SQL named instance, and the tables named in the "cannot read" message.
2. **The key's format and the id's format** (`<id>.<segredo>`; a UUID for the scale) are taken from ADR Decision 6 and the weighing module; the engineer confirms.
3. **Older tickets after the start date.** The start date is read-only after the first run, but "Reenviar ticket nº" (`status.md`) works by code, and the core drops tickets older than the start date (ADR Decision 3). Does the user want a way to widen the start date later (e.g., "Enviar também os tickets anteriores a…" with the same confirmation)? Not specified until decided.
4. **Window range** (1 to 90 days) and the **earliest allowed date** (01/01/2000) are my assumptions; the owner/architect fix the real bounds.
5. **n8n cutover** is only a text here (a reminder in the helper and in the confirmation); the app cannot verify that the n8n is off.
6. **Data of the test** ("Balança: {nome}") needs the system to answer the scale's name to a key with `scale:read` (ADR Q-4); if the key lacks `scale:read`, the line reads "Conectou ao sistema." without the name.

Engineer: Desktop Application Engineer A (D3). QA: desktop QA on a Windows 10 VM (ADR Decision 12). Provisional command names in this file (`get_settings`, `test_connections`, `save_settings`) are suggestions; D3 owns the real ones.
