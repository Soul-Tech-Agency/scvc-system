# Conectar o assistente

**Route:** `/conectar-assistente` · **Layout:** Bare (centered card, no sidebar; the companies are chosen here) · **Users:** any logged-in member · **Permission:** none to open (the companies listed are the ones the person belongs to) · **Phone-first** (`system/patterns-phone-first.md`: opened from Claude on a phone as often as on a desktop)

Rules: `docs/adr/0001-mcp-server.md` (Decision 2: OAuth consent; Decision 7: personal data), `backend/docs/authorization.md`. ADR `docs/adr/0004-mcp-full-access.md` (Decision 2: scope `full`; Decision 9 / Q-19: removals). Feature: `docs/product/features/mcp-assistant.md` (AC-1, AC-1a, AC-2, AC-3, AC-6, AC-31, AC-32, AC-33, AC-43 to AC-46, AC-49), and ADR `docs/adr/0005-mcp-multi-company-connection.md` (Decision 3: consent with several companies, a scope per company). Patterns: `design-system.md` 3.6, 6.3, 6.6, 6.8, 9, 10.

## Purpose

The last step of "Conectar" in Claude: the member sees who asks for access, chooses **one or more companies** and, **for each company, what the assistant may do**, and allows or refuses. Nothing else on the page. The page is never linked from the menu: it is opened by the authorization request of Claude.

## Flow

```mermaid
flowchart TD
  A["Claude abre /conectar-assistente?request=..."] --> B{"Sessão válida?"}
  B -->|não| C["/entrar com retorno = esta URL inteira"]
  C --> B
  B -->|sim| D{"Pedido válido?"}
  D -->|não| E["Estado: pedido inválido (sem redirecionar)"]
  D -->|sim| F{"Alguma companhia com o assistente ativado?"}
  F -->|não| G["Estado: nenhuma companhia liberada"]
  F -->|sim| H["Tela de consentimento"]
  H -->|Permitir| I["Volta para o Claude com o código"]
  H -->|Cancelar| J["Volta para o Claude com acesso negado"]
```

The login is the normal one (`screens/auth/sign-in.md`), reached with `retorno` set to the whole consent URL, so the person lands back here after the code. A person with a valid session sees the consent at once.

## Layout

Several eligible companies, nothing ticked yet (MC-1; a reconnect that replaces a connection comes with the same companies ticked, see "Replaced connection"), desktop and phone alike:

```
+------------------------------------------+
|                 [marca]                  |
|  Conectar o Claude ao SCVC Sistemas      |
|  Entrou como Ana Souza · Não é você?     |
|                                          |
|  Em quais companhias o assistente vai    |
|  trabalhar?                              |
|  Marque uma ou mais.                     |
|  [ ] Cerealista Boa Safra  [Você é       |
|                             proprietário]|
|  [ ] Fazenda Três Marias                 |
|                                          |
|  O assistente não está ativado em        |
|  Armazém Norte. Peça ao proprietário.    |
|                                          |
|  Substitui a conexão atual deste         |
|  assistente.                             |
|                                          |
|  (i) O que o assistente lê é enviado ao  |
|  provedor de IA ... (data notice)        |
|                                          |
|  [ Cancelar ]           [ Permitir ]     |
+------------------------------------------+
```

After ticking, the company's row opens its own choice under it, inside the same bordered row:

```
|  [x] Cerealista Boa Safra  [Você é       |
|                             proprietário]|
|      O que o assistente pode fazer aqui  |
|      (•) Somente consultar               |
|          Ver os dados que você vê ...    |
|      ( ) Acesso completo                 |
|          Faz tudo o que você faz ...     |
|  [x] Fazenda Três Marias                 |
|      O que o assistente pode fazer aqui  |
|      (•) Somente consultar               |
|      ( ) Acesso completo                 |
```

With "Acesso completo" ticked in one or more companies, the block "Fica de fora" and (if no company is "Somente consultar") the data notice are replaced by the full-access consent (see below), naming those companies. The layout shows the default of each ticked company ("Somente consultar" chosen). Card `max-w-md`, centered; the heading and the client's identity first, then the companies, the line about the replaced connection, the notices, and the buttons. Phone (360 px): the card is the page (no border, 16 px gutters), the buttons stack with `Permitir` on top, full width, 44 px; each company row is a bordered block, 44 px minimum for the checkbox line, the scope choice indented under it.

One eligible company (AC-43, "as before"): no checkbox. The company is a fixed bordered block with its name (and the owner mark), already counted as chosen, with the scope choice under it. While `multi_company` is off (rollout, ADR 0005) the screen is the single choice of before: a `RadioGroup` of companies (the member picks exactly one, the first enabled one preselected as before), then the scope choice for it; the API refuses more than one company (422).

## Components

`Card`, `Checkbox` (one per company when several are eligible, in a `fieldset` with `legend`), `RadioGroup` (companies while `multi_company` is off; the scope of each ticked company), `Badge` (`outline`: "Você é proprietário"), `Alert` (`info` for the data notice; `warning` for the full-access consent; `destructive` for page errors), `Button`, `Skeleton`, `Spinner`. The scope of a company is a `RadioGroup` (`RadioGroupItem` + `Label` + helper text per option) when the client requested more than one scope; with one requested scope it is a bordered `div` with a `Badge` and text, not a form control (see Fields). No new component.

## Fields

| Field | Control | Default | Validation | API field |
|---|---|---|---|---|
| Companhias | `fieldset` with `legend` "Em quais companhias o assistente vai trabalhar?" and the hint "Marque uma ou mais." with `Checkbox` per company the member belongs to **where the assistant is enabled** (`assistant_enabled`), by name. The row's name is the label; the owner of that company gets the `Badge` `outline` "Você é proprietário" (from `owner` of the authorization answer). Companies where it is not enabled are **not offered** (no checkbox): they are listed after the group as plain `text-muted-foreground` lines "O assistente não está ativado em {empresa}. Peça ao proprietário." (AC-43); when the member is that company's owner the line is "O assistente não está ativado em {empresa}. Ative em Dados da companhia." (no link: the page belongs to the active company, which may be another). At most 50 are submitted (API bound); a member with more than 50 eligible companies is not expected | **none ticked when more than one is eligible** (MC-1); with exactly one eligible, it is the fixed block, already chosen | at least one: "Escolha ao menos uma companhia." | `companies[].company_id` |
| O que o assistente pode fazer, **per ticked company** | the options the client requested (`scopes_supported`/`scopes` of the request; none requested counts as `read`), in the order of the table below. Two or more: a `RadioGroup` inside the company row, each item with its label and helper text under it (tied by `aria-describedby`), disabled while sending; the group is named "O que o assistente pode fazer em {empresa}". One: a fixed bordered block with a `Badge` and the helper text, nothing to choose | "Somente consultar" when requested; **"Acesso completo" is never the default** and never preselected (AC-32) | always has a value for a ticked company | `companies[].scope` (`read` or `full`) |

Unticking a company removes its scope choice and its answer; ticking it again starts at "Somente consultar".

Scope options (never show a scope the system does not serve, nor one the client did not request):

| Option | Value | Text under it |
|---|---|---|
| Somente consultar (default, Q-13) | `read` | "Ver os dados que você vê nas telas e montar relatórios. Não altera nada." |
| Acesso completo (never preselected, AC-32) | `full` | "Faz tudo o que você faz no sistema, dentro das suas permissões. Mostra uma prévia e só grava quando você confirma." |
| Consultar e cadastrar parceiros e contas | `partners_titles` | **not offered** to new connections (ADR 0004, Decision 2). It stays valid for the connections that already hold it and is labelled on `assistant-connections.md` |
| Funcionários e ponto | — | never a separate option: it is part of "Acesso completo" |

Order: "Somente consultar" first and chosen, "Acesso completo" second and unchosen. A `partners_titles` in the client's request is ignored. The permissions of the member differ per company (AC-45): the text says "dentro das suas permissões" and the screen does not list them.

**When the request asks only `full`** (scopes supported by the client reduced to `full`): there is no radio; each ticked company shows the fixed block with the `Badge` "Acesso completo" and its text, the full-access consent appears as soon as one company is ticked, and the button is `Dar acesso completo`. Nothing is preselected in the sense of AC-32: the member still has to tick the company and press the explicit button. **When it asks only `read`:** each ticked company shows the fixed block "Somente consultar" and, once under the group, "Este pedido só pede consulta."; "Acesso completo" cannot be chosen.

**Mixed choice.** The consent text for the full-access companies is the same for one or several: it lists the names ("Acesso completo em: Cerealista Boa Safra e Fazenda Três Marias.") and a line for the others, "Em {empresas}, o assistente só consulta." The scope of a company never spreads to another: the helper text of each company's own radio is all that applies to it (AC-45).

**"Fica de fora"** shows only when **every** ticked company is "Somente consultar" (or none is ticked) and lists: "Funcionários e ponto", "Chaves de integração, arquivos, contas de pagamento e sessões", "Auditoria", "Ações só do dono", and "Cadastrar, alterar, remover ou dar baixa". As soon as one company is "Acesso completo", it is replaced by the consent below (which has its own "fica de fora" line).

**Replaced connection.** When the member already has an active connection from this same client, redirect and resource (the answer of the request says so: `replaces_connection`, to be added by backend), one line under the companies, `text-muted-foreground`: "Substitui a conexão atual deste assistente." Decided by the user (2026-10-30, F5; AC-49 over the ADR's MC-1): the companies of the replaced connection that are still eligible come **already ticked, each with "Somente consultar" and never "Acesso completo"**, so the member sees what the new connection replaces and confirms. **Exception: a request that asks only `full`** has no "Somente consultar" to put there, so nothing is ticked; the member ticks each company and presses the explicit `Dar acesso completo` (the warning and the button are the whole confirmation; nothing is ever pre-confirmed). A company of the old connection that is no longer eligible (left the company, assistant disabled) is simply not ticked. The line under the companies is "Substitui a conexão atual deste assistente." and, when companies came ticked, adds " Marcamos as mesmas companhias; confira." (recommended; the code of `a600d57` shows only the first sentence: see the "Delta to the code" point in the open points). The line is not an option and nothing is asked: the old connection ends when the new one is created.

**More than one company ticked.** One more sentence joins the data notice (AC-54 in the member's words): "Com mais de uma companhia, o que o assistente lê de cada uma vai ao mesmo provedor de IA, na mesma conversa." The notice is `Alert` `info`; the fixed text approved on 2026-10-27 stays whole and first, the new sentence follows it.

### Full-access consent

Shown, in place of "Fica de fora" (and of the data notice only when no ticked company is "Somente consultar"), while at least one ticked company is "Acesso completo" (`Alert` `warning`, `role="group"`, labelled by its title). Texts (AC-31 and Q-19; the facts are the PO's, the wording is final):

- Title: "Dar acesso completo ao assistente"
- "Acesso completo em: {empresas}." (the ticked ones, by name) and, when others are ticked, "Em {empresas}, o assistente só consulta."
- "O assistente poderá fazer tudo o que você faz no sistema, dentro das suas permissões em cada empresa: consultar, cadastrar, editar, remover e dar baixa, emitir NF-e e, se você puder, gerenciar membros, permissões, chaves de integração, sessões e contas de pagamento."
- **Owner line**, only when the member is owner of at least one "Acesso completo" company: "Em {empresas}, você é proprietário: o assistente também poderá fazer o que só o proprietário faz, exceto apagar de forma definitiva." (the names are those companies only).
- "O cadastro, os pagamentos, a folha e o ponto dos funcionários ficam de fora: o assistente não lê nem altera. Os relatórios de gastos de meses já terminados incluem o total dos salários, sem dizer de quem. O nome de um funcionário escrito à mão num texto, ou de quem também é membro, ainda pode ir ao provedor de IA." (**proposed** on 2026-12-31, waits for the user; the text of 2026-12-03 said "nada deles é enviado", and those names still go. The reports are the one by category, the expenses' and the drying cost: they count the payroll only over whole months that ended, AC-8c)
- "Nada é apagado de forma definitiva: o assistente nunca exclui para sempre, nem apaga a empresa nem purga um registro. Um registro removido fica registrado, e só alguns, como contratos e contas bancárias, podem voltar para as telas." (the last sentence is **proposed** on 2026-12-31, waits for the user; it replaces "Um registro removido fica registrado, mas não volta para as telas.")
- "Alguns tipos de registro, quando removidos, não poderão ser recuperados. O assistente avisa na prévia."
- "Antes de cada alteração, o assistente mostra uma prévia do que vai mudar, e só grava depois da sua confirmação. Cada prévia mostra a empresa."
- "O assistente nunca pode mais do que você. Se você ganhar uma permissão, ele passa a poder usá-la; se perder, ele deixa de poder na hora. Você pode revogar este acesso, ou tirar uma empresa dele, a qualquer momento."
- "Não é o assistente que decide: um texto dentro de um documento que ele lê não é uma ordem. Leia cada prévia e confira a empresa antes de confirmar." (with several companies, a text read in one company can try to drive an action in another: the reminder names it as "a empresa da prévia").
- Last line, what stays out (AC-38, AC-38a): "Fica de fora: funcionários e ponto, apagar de forma definitiva, criar companhia, mudar seu contato de login, remover sua conta e enviar o certificado A1."

The consent is never collapsed or cut: on a phone it scrolls with the page, and `Dar acesso completo` is below it. The member confirms by pressing `Dar acesso completo`; there is no pre-checked box and no extra checkbox (Maestro, F5).

Heading: "Conectar o {cliente} ao {APP_NAME}". The product name always comes from `APP_NAME` ("SCVC Sistemas", decided by the user 2026-10-27), never a hard-coded brand; the user decides the brand.

Data notice (shown while at least one ticked company is "Somente consultar", or none is ticked yet; `Alert` `info`, approved by the user on 2026-10-27, except the sentences about employees, **proposed** on 2026-12-31 in place of "Funcionários e ponto nunca são compartilhados.", which wait for the user): "O que o assistente lê é enviado ao provedor de IA que você usa com o Claude, incluindo dados pessoais de parceiros. O cadastro, os pagamentos, a folha e o ponto dos funcionários ficam de fora: o assistente não lê nem altera. Os relatórios de gastos de meses já terminados incluem o total dos salários, sem dizer de quem. O nome de um funcionário escrito à mão num texto, ou de quem também é membro, ainda pode ir ao provedor de IA. Peça só o que precisa." Naming the AI provider and the international transfer wait for the lawyer (A5); until then the text does not change.

Identity lines, read from the request: **client name** (the registered name, e.g. "Claude") in the heading and **redirect host** under it ("Pedido de claude.ai"). The host is the one that receives the person after the decision; the backend only registers hosts on `ASSISTANT_REDIRECT_HOSTS`, the screen shows it so a look-alike client is visible.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open | validates the request, loads the person's companies with `owner` and `assistant_enabled`, the scopes the client may ask, `multi_company` and whether a connection of this client will be replaced | assumed (S2) and ADR 0005 Decision 3: `GET /auth/assistant/authorizations/{request}` → `{ client: { name, redirect_host }, companies: [{ id, name, owner, assistant_enabled }], scopes: [...], multi_company, replaces_connection }` (`replaces_connection` is to be added; see Open points) |
| Permitir / Dar acesso completo | validates at least one company; sends `{ companies: [{ company_id, scope }] }`; on success leaves the app and goes to the `redirect_to` of the answer. The label is `Dar acesso completo` while any ticked company is `full`, otherwise `Permitir` | `POST /auth/assistant/authorizations/{request}/consent` → `{ redirect_to }` (cookie session, under CSRF). The old body `{ company_id, scope }` is not sent |
| Cancelar | no confirmation; sends the refusal and goes to the answer's `redirect_to` (the client's URI with `error=access_denied`) | `POST .../deny` → `{ redirect_to }` |
| Não é você? | `ConfirmDialog` `simple` "Entrar com outra conta?" ("Você sai desta conta neste aparelho e volta para este pedido depois de entrar."; buttons "Cancelar" and "Entrar com outra conta"); on confirm ends the current session and goes to `/entrar` with `retorno` = this URL | `DELETE /auth/sessions/current` (`auth_session_remove_current`) |

The frontend only follows the `redirect_to` of the API; it never builds a redirect from the URL's own parameters.

## States and texts

| State | What the person sees |
|---|---|
| Loading | card with `Skeleton` for the heading, three company rows, and the buttons; the page is usable only after the request is validated |
| Ready, several companies | as in the layout, nothing ticked, `Permitir` enabled (the click validates) |
| One company only (enabled) | the fixed block, already chosen, with its scope choice |
| `multi_company` off | single choice: `RadioGroup` of companies; picking one opens its scope choice; same texts otherwise |
| Company not enabled | not offered; the line "O assistente não está ativado em {empresa}. Peça ao proprietário." (owner: "… Ative em Dados da companhia.") |
| No company enabled | no form: `Alert` `info`, title "Nenhuma companhia liberada", text "O dono da companhia precisa ativar o assistente antes de você conectar." and one button `Cancelar` (the refusal above) |
| Not a member of any company | same as above with text "Você ainda não faz parte de uma companhia." and the link "Criar uma companhia" (`/companhias/nova`) |
| No company ticked | on Permitir: inline error under the group "Escolha ao menos uma companhia." and focus goes to the first checkbox |
| Company ticked, then unticked | its scope choice and the full-access mention of it go away; if it was the last "Acesso completo", the consent leaves and "Fica de fora" and the data notice return; focus stays on the checkbox |
| "Acesso completo" chosen, then back to "Somente consultar" | same, per company; nothing is kept from before |
| Reopening the page after Cancelar or an error | no company ticked (several eligible) and "Somente consultar" everywhere: "Acesso completo" is never remembered or preselected |
| Request asked only `read` / only `full` | as under Fields |
| Submitting | the button shows `Spinner` and "Permitindo…", both buttons, checkboxes and radios disabled; a second click does nothing (the request is sent once) |
| Invalid or expired request (API 404 or 400) | `Alert` `destructive`, title "Este pedido não vale mais", text "Volte ao Claude e toque em Conectar de novo." No button that redirects; the host is not trusted when the request is unknown |
| A company not enabled any more (409 `assistant_disabled` on Permitir) | the list is read again, that company leaves the offered ones and its line appears under the group; the other ticked companies and their scopes are **kept**; an `Alert` above the buttons says "O assistente foi desativado em {empresa}. Confira a escolha e permita de novo." If it was the only ticked one, nothing stays ticked |
| 403 or 409 for another reason | `Alert` `destructive` above the buttons with the API's message and the buttons enabled |
| 422 `invalid` on `companies` | the list is read again (`multi_company` may have been turned off); `Alert` above the buttons "Escolha uma companhia só." and the single choice appears |
| 429 `too_many_requests` | toast with the API's message |
| Offline | the `AppBanner` of the Bare layout; the button disabled |
| Success | no page: the browser leaves for the client's URI. If the redirect takes over 3 s, the text "Voltando para claude.ai…" with a link "Continuar" |

## Responsive

Described under Layout. Checkbox and radio rows are 44 px high minimum with the whole row clickable; long company names wrap, never truncate; with many companies (up to 50) the group scrolls with the page, never inside a box.

## Accessibility

- `h1` "Conectar o {cliente} ao {APP_NAME}" ("Conectar o Claude ao SCVC Sistemas"; `<title>` "Conectar o assistente · {APP_NAME}"); focus on load goes to the `h1` (`tabIndex=-1`).
- The companies are a `fieldset` with `legend`; each `Checkbox` has the company name as its label, and "Você é proprietário" is part of its description (`aria-describedby`), so a screen reader hears "Cerealista Boa Safra, Você é proprietário, não marcado". The group's error is tied by `aria-describedby`, announced in `role="alert"`, and sets `aria-invalid`.
- The scope `RadioGroup` of a company is named "O que o assistente pode fazer em {empresa}" (`aria-labelledby` on a visually present line with the company name), so two groups are never read as the same. It appears right after its checkbox in the tab order and is announced as expanded (`aria-expanded` on the checkbox, `aria-controls` to the group). Ticking moves no focus.
- The full-access consent is a group named by its title, tied to the radios by `aria-controls`; the warning is text, not only color or icon. When it appears or changes (a company ticked or unticked), the sentence "Acesso completo em: {empresas}." is the first text in it, in a polite live region, so the change is heard once.
- Not-enabled companies are plain text lines (not disabled controls), read in order after the group.
- Esc does not cancel (the page is not a dialog); `Cancelar` is a button. Tab order: checkboxes with their radios, `Cancelar`, `Permitir`. The default focus is never on `Permitir`.
- The data notice is an `Alert` (`role="status"`, text first, icon decorative); contrast AA.
- Redirect host is real text, not an image, readable at 200% zoom and reflow to 320 px without horizontal scroll.

## Acceptance criteria covered

AC-1 (companies chosen, scope default "Somente consultar"), AC-1a (a company not enabled cannot be picked), AC-2 (superseded by AC-43: one or more companies), AC-8a (HR and time clock stay out of "Somente consultar"; they enter only with "Acesso completo", which says so), AC-31 (title, text and facts of the full-access consent), AC-32 ("Somente consultar" the default; "Acesso completo" never preselected; `partners_titles` not offered, existing connections gain nothing), AC-33 (the consent says the assistant follows the member's permissions, now and later), AC-43 (several companies, none preselected, the not-enabled line), AC-45 (a scope per company), AC-46 (each preview shows the company; the consent says it), AC-49 (the replaced-connection line), AC-4 and AC-38 (purges stated as never done), the ADR's consent rules (client name and redirect host shown, PKCE and CSRF handled by the API).

## Open points

- **Authorization answer.** `multi_company` and `owner` per company are in ADR 0005; `replaces_connection` is not defined there. Backend: add it, or say the screen must infer it (it can not: the connection list is of the active company).
- **Prefill when replacing: decided** (user, 2026-10-30, F5). The companies of the replaced connection come ticked with "Somente consultar" only; "Acesso completo" is never pre-chosen, and a request that asks only `full` ticks nothing. The ADR 0005 Decision 3 / MC-1 ("none preselected") yields to the user's decision for this case; the ADR's text is for the PO/Architect to update.
- **Delta to the code (`a600d57`, not changed here).** (a) Code shows only "Substitui a conexão atual deste assistente." when companies come ticked: the spec asks for the added " Marcamos as mesmas companhias; confira." so a pre-ticked box is explained (low; text in `assistant-scopes.ts`, `REPLACES_TEXT`, plus a variant when something is ticked). (b) Everything else in this block matches the code: `full`-only returns `{}`, and a ticked company whose scope is no longer offered is treated as unticked.
- **Requested scopes.** The screen offers "Acesso completo" only when the request asks `full` (the connector's `scopes_supported` lists `read` and `full`, Maestro); to be verified with the real Claude connector after release.
- **Q-19.** The removal sentence says that only some records can come back: contracts and accounts have a way back on the screen, and an invoice sent again comes back; the assistant itself restores nothing.
- The consent API and the request lifetime (recommendation: 10 minutes) stay as agreed with S2; "Não é você?" keeps the request for its lifetime.
