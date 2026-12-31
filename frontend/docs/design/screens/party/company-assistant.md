# Assistente de IA (section of Dados da companhia)

**Route:** `/companhia` (a section of `screens/party/company-settings.md`, after "Sua participação" and before the removal section) · **Layout:** App · **Users:** every member sees the state; the owner turns it on and off · **Permission:** owner only for the buttons; `RequireOwner` hides them for others (design-system 8)

Rules: `docs/adr/0001-mcp-server.md` (Decision 2: company enablement; Decision 7: employees' data out), `docs/adr/0005-mcp-multi-company-connection.md` (Decision 3: one connection, several companies), `backend/docs/authorization.md`. Feature: `docs/product/features/mcp-assistant.md` (AC-1a, AC-6, A5, AC-50, AC-54). Patterns: `design-system.md` 3.5 (Settings), 6.4, 6.5, 6.8, 9, 10.

## Purpose

Let the owner decide whether the company's members may connect an AI assistant (Claude) to it, after reading what that means for the data. Turning it off ends the company's access in every connection at once; a connection that also reaches other companies of the member keeps working there.

## Layout

Off, owner:

```
| Assistente de IA                                                  [Desativado] |
| Os membros podem conectar o Claude para consultar os dados da companhia e      |
| pedir relatórios. Cada assistente tem só o acesso do membro que o conectou.    |
|                                              [ Ativar o assistente ]           |
```

On, owner:

```
| Assistente de IA                                                   [Ativado]   |
| 2 assistentes conectados.  Ver assistentes conectados                          |
| O que o assistente lê é enviado ao provedor de IA de cada membro.              |
|                                              [ Desativar o assistente ]        |
```

Member who is not owner: the same text without the button and with the line "Só o dono pode ativar ou desativar." The link "Ver assistentes conectados" goes to `/assistentes` for everyone.

## Components

The Settings section (`<section>` with `h2`), `Badge` (`success` "Ativado", `outline` "Desativado"), `Button` (`default` to enable, `outline` to disable), `Dialog` (enable, with the notice), `ConfirmDialog` `simple` (disable), `Checkbox`, `Alert` `info`.

## Enable dialog

`Dialog` (a form of one required answer, 6.4), title **"Ativar o assistente de IA?"**, description "Leia antes de ativar.".

Body:

- "Quando um membro conecta o Claude, o que o assistente lê da {companhia} é enviado ao provedor de IA que esse membro usa. O assistente vê só o que o membro vê nas telas."
- "O cadastro, os pagamentos, a folha e o ponto dos funcionários ficam de fora: o assistente não lê nem altera. Os relatórios de gastos de meses já terminados incluem o total dos salários, sem dizer de quem. O nome de um funcionário escrito à mão num texto, ou de quem também é membro, ainda pode ir ao provedor de IA." (**proposed** on 2026-12-31, waits for the user; it replaces "Os dados de funcionários e o ponto nunca são lidos pelo assistente.")
- "Cada membro escolhe se conecta; você pode desativar quando quiser e todas as conexões acabam na hora."
- "Um membro que trabalha em várias companhias pode conectar um só assistente a todas. O que o assistente lê aqui vai ao provedor de IA do membro, na mesma conversa em que ele lê os dados das outras companhias dele. Você não vê quais são."
- "Você não pode impedir uma conexão com várias companhias, mas pode remover a {companhia} de qualquer conexão ou desativar o assistente." (AC-54: no opt-out; the sentence says so)
- `Checkbox` "Entendi que os dados vão para o provedor de IA de cada membro que conectar, inclusive junto com os de outras companhias dele." (required, unchecked by default; error "Marque para ativar.")

Footer: `Cancelar` (`outline`) and `Ativar o assistente` (`default`; never disabled for the unchecked box: the error shows on click, so the reason is visible and read by screen readers). Success: toast "Assistente ativado.", the dialog closes, the section shows "Ativado". Focus returns to the button that opened it, now "Desativar o assistente".

## Disable confirmation (`simple`)

Title "Desativar o assistente?"; text "{n} assistente(s) conectado(s) perde(m) o acesso a {companhia} na hora, e ninguém consegue conectar de novo até você ativar. Os dados que já foram enviados ao provedor de IA não voltam." (no connections: "Ninguém poderá conectar o assistente até você ativar de novo."). Buttons "Cancelar" and "Desativar" (`destructive`). Success: toast "Assistente desativado." The count comes from the same list as `/assistentes` (`meta.total` of the company view).

## Actions

| Action | Call |
|---|---|
| Open | the company's flag with the page's data; assumed: `assistant_enabled` on `GET /companies/{id}` (`party`), to be confirmed by S2 |
| Ativar | assumed: `PUT /companies/{id}/assistant` `{ enabled: true }` (owner only; changes only this flag) → 200 |
| Desativar | assumed: `PUT /companies/{id}/assistant` `{ enabled: false }` → 200, revokes every connection |

## States and texts

| State | What is shown |
|---|---|
| Loading | `Skeleton` for the section with the rest of the page |
| Off | as in the layout |
| On | as in the layout; "Nenhum assistente conectado." when the count is 0 |
| Enabling or disabling | the button shows `Spinner` and "Ativando…" or "Desativando…", both buttons disabled; a second click does nothing |
| 403 `forbidden` | the dialog stays open with the API's message (the person stopped being owner) |
| 409 or other error | the dialog stays open with an `Alert` of the API's message |
| 429 | toast with the API's message |
| Company removed (read-only pages) | the section is hidden (the page already is read-only for removed companies) |

## Responsive

360 px: the badge goes under the title, the button full width under the text; the dialog follows 6.4 (footer stacks, confirm on top).

## Accessibility

- `h2` "Assistente de IA" with the badge as text in the same line; the state is read as "Assistente de IA, Ativado".
- Dialog focus starts on the checkbox (the first control); the checkbox's label is the whole sentence; its error is tied by `aria-describedby` and announced.
- `AlertDialog` semantics for the disable confirmation, focus on `Cancelar`.
- The notice is plain text in the dialog (not a tooltip, not collapsed): it is the consent evidence.

## Acceptance criteria covered

AC-1a (the owner sees the notice on enabling; members can connect only after it), AC-6 (disabling ends the connections), A5 (the notice says HR and time clock are never read).

## Open points

- Whether the owner's acceptance is recorded (who, when) for LGPD evidence is a backend question; recommendation: yes, the change of the flag already goes to `audit` with the member, and that is enough for slice 1.
- Reads of the company (`GET /companies/{id}`) may not carry the flag yet; the route above is an assumption for S2.
