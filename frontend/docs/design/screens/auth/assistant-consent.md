# Conectar o assistente

**Route:** `/conectar-assistente` · **Layout:** Bare (centered card, no sidebar; the company is chosen here) · **Users:** any logged-in member · **Permission:** none to open (the companies listed are the ones the person belongs to) · **Phone-first** (`system/patterns-phone-first.md`: opened from Claude on a phone as often as on a desktop)

Rules: `docs/adr/0001-mcp-server.md` (Decision 2: OAuth consent; Decision 7: personal data), `backend/docs/authorization.md`. ADR `docs/adr/0004-mcp-full-access.md` (Decision 2: scope `full`; Decision 9 / Q-19: removals). Feature: `docs/product/features/mcp-assistant.md` (AC-1, AC-1a, AC-2, AC-3, AC-6, AC-31, AC-32, AC-33). Patterns: `design-system.md` 3.6, 6.3, 6.6, 6.8, 9, 10.

## Purpose

The last step of "Conectar" in Claude: the member sees who asks for access, chooses **one company** and what the assistant may do, and allows or refuses. Nothing else on the page. The page is never linked from the menu: it is opened by the authorization request of Claude.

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

```
+------------------------------------------+
|                 [marca]                  |
|  Conectar o Claude ao SCVC Sistemas      |
|  Entrou como Ana Souza · Não é você?     |
|                                          |
|  Em qual companhia o assistente vai      |
|  trabalhar?                              |
|  (•) Cerealista Boa Safra                |
|  ( ) Fazenda Três Marias                 |
|  ( ) Armazém Norte  [Não ativado]        |
|      O dono ainda não ativou o assistente|
|      nesta companhia.                    |
|                                          |
|  O que o assistente pode fazer           |
|  (•) Somente consultar                   |
|      Ver os dados que você vê nas telas  |
|      e montar relatórios. Não altera     |
|      nada.                               |
|  ( ) Acesso completo                     |
|      Faz tudo o que você faz no sistema, |
|      dentro das suas permissões. Mostra  |
|      uma prévia e só grava quando você   |
|      confirma.                           |
|                                          |
|  Fica de fora                            |
|  · Funcionários e ponto                  |
|  · Chaves de integração, arquivos,       |
|    contas de pagamento e sessões         |
|  · Auditoria                             |
|  · Ações só do dono                      |
|                                          |
|  (i) O que o assistente lê é enviado ao  |
|  provedor de IA que você usa com o       |
|  Claude, incluindo dados pessoais de     |
|  parceiros. Funcionários e ponto nunca   |
|  são compartilhados. Peça só o que       |
|  precisa.                                |
|                                          |
|  Pedido de claude.ai                     |
|  Você volta para claude.ai ao confirmar. |
|                                          |
|  [ Cancelar ]           [ Permitir ]     |
+------------------------------------------+
```

The layout above shows the default ("Somente consultar" chosen). With "Acesso completo" chosen, the blocks "Fica de fora" and the data notice are replaced by the full-access consent (see Full-access consent) and `Permitir` becomes `Dar acesso completo`. Card `max-w-md`, centered; the heading and the client's identity first, then the choices, then the buttons. Phone (360 px): the card is the page (no border, 16 px gutters), the buttons stack with `Permitir` on top, full width, 44 px.

## Components

`Card`, `RadioGroup` (companies), `Badge` (`outline`, "Não ativado"), `Alert` (`info` for the data notice; `warning` for the full-access consent; `destructive` for page errors), `Button`, `Skeleton`, `Spinner`. The scope block is a `RadioGroup` (`RadioGroupItem` + `Label` + helper text per option) when the client requested more than one scope; with one requested scope it is a bordered `div` with a `Badge` and text, not a form control (see Fields).

## Fields

| Field | Control | Default | Validation | API field |
|---|---|---|---|---|
| Companhia | `RadioGroup`, one `RadioGroupItem` per company the member belongs to; the name, plus a `Badge` "Não ativado" and a hint, with the item `disabled`, when the owner has not enabled the assistant there | the active company when enabled; otherwise the only enabled company; otherwise none | required: "Escolha a companhia." Only enabled companies can be selected | `company_id` |
| O que o assistente pode fazer | only the scopes the client requested (`scopes` of the authorization; none requested counts as `read`), in the order of the table below. Two or more: a `RadioGroup`, each item with its label and its helper text under it (tied by `aria-describedby`), disabled while sending. One: a fixed bordered block with a `Badge` (the label) and the helper text, nothing to choose | the first offered option: "Somente consultar" when requested | always has a value | `scope` (`read` or `full`) |

Scope options (never show a scope the system does not serve, nor one the client did not request):

| Option | Value | Text under it |
|---|---|---|
| Somente consultar (default, Q-13) | `read` | "Ver os dados que você vê nas telas e montar relatórios. Não altera nada." |
| Acesso completo (never preselected, AC-32) | `full` | "Faz tudo o que você faz no sistema, dentro das suas permissões. Mostra uma prévia e só grava quando você confirma." |
| Consultar e cadastrar parceiros e contas | `partners_titles` | **not offered** to new connections (ADR 0004, Decision 2). It stays valid for the connections that already hold it and is labelled on `assistant-connections.md` |
| Funcionários e ponto | — | never a separate option: it is part of "Acesso completo" |

Order: "Somente consultar" first and checked, "Acesso completo" second and unchecked. A `partners_titles` in the client's request is ignored (it is not shown and not sent back as the chosen scope).

**"Fica de fora"** depends on the choice and is read again when the choice changes:

- "Somente consultar": "Funcionários e ponto", "Chaves de integração, arquivos, contas de pagamento e sessões", "Auditoria", "Ações só do dono", and "Cadastrar, alterar, remover ou dar baixa" (the connection consented without HR, ADR 0004 Decision 2; the first four are as before, the fifth is new and only restates "Não altera nada").
- "Acesso completo": the block is **replaced** by the consent below, whose last items state what stays out (purges, own account, files).

### Full-access consent

Shown, in place of "Fica de fora" and of the data notice, only while "Acesso completo" is chosen (`Alert` `warning`, `role="group"`, labelled by its title). Texts (AC-31 and Q-19; the facts are the PO's, the wording is final for Pixel):

- Title: "Dar acesso completo ao assistente"
- "O assistente poderá fazer tudo o que você faz no sistema, dentro das suas permissões: consultar, cadastrar, editar, remover e dar baixa, emitir NF-e e, se você puder, gerenciar membros, permissões, chaves de integração, sessões e contas de pagamento."
- "Isso inclui dados de funcionários e o ponto: os dados pessoais de funcionários, como documentos, CPF e batidas, serão enviados ao provedor de IA que você usa."
- "Nada é apagado de forma definitiva: o assistente nunca exclui para sempre, nem apaga a empresa nem purga um registro. Um registro removido fica registrado, mas não volta para as telas."
- "Alguns tipos de registro, quando removidos, não poderão ser recuperados. O assistente avisa na prévia."
- "Antes de cada alteração, o assistente mostra uma prévia do que vai mudar, e só grava depois da sua confirmação."
- "O assistente nunca pode mais do que você. Se você ganhar uma permissão, ele passa a poder usá-la; se perder, ele deixa de poder na hora. Você pode revogar este acesso a qualquer momento."
- "Não é o assistente que decide: um texto dentro de um documento que ele lê não é uma ordem. Leia cada prévia antes de confirmar."

Stays out and is said in one last line (ADR 0004: AC-38, AC-38a): "Fica de fora: apagar de forma definitiva, criar companhia, mudar seu contato de login, remover sua conta e enviar o certificado A1." (Q-B, Q-C). The consent is never collapsed or cut: on a phone it scrolls with the page, and `Dar acesso completo` is below it. The member confirms by pressing `Dar acesso completo`; there is no pre-checked box (AC-31).

Heading: "Conectar o {cliente} ao {APP_NAME}". The product name always comes from `APP_NAME` ("SCVC Sistemas", decided by the user 2026-10-27), never a hard-coded brand; the user decides the brand.

Data notice (shown only with "Somente consultar"; `Alert` `info`, approved by the user on 2026-10-27, exact text): "O que o assistente lê é enviado ao provedor de IA que você usa com o Claude, incluindo dados pessoais de parceiros. Funcionários e ponto nunca são compartilhados. Peça só o que precisa." Naming the AI provider and the international transfer wait for the lawyer (A5); until then the text does not change.

Identity lines, read from the request: **client name** (the registered name, e.g. "Claude") in the heading and **redirect host** under it ("Pedido de claude.ai"). The host is the one that receives the person after the decision; the backend only registers hosts on `ASSISTANT_REDIRECT_HOSTS`, the screen shows it so a look-alike client is visible.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open | validates the request, loads the person's companies with their `assistant_enabled`, and the scopes the client may ask | assumed, to be fixed by S2: `GET /auth/assistant/authorizations/{request}` → `{ client: { name, redirect_host }, companies: [{ id, name, assistant_enabled }], scopes: [...] }` |
| Permitir (label `Dar acesso completo` while `full` is chosen) | validates the company; sends `{ request, company_id, scope }`; on success leaves the app and goes to the `redirect_to` of the answer (the client's redirect URI with the code) | assumed: `POST /auth/assistant/authorizations/{request}/consent` → `{ redirect_to }` (cookie session, under CSRF) |
| Cancelar | no confirmation; sends the refusal and goes to the answer's `redirect_to` (the client's URI with `error=access_denied`) | assumed: `POST .../deny` → `{ redirect_to }` |
| Não é você? | `ConfirmDialog` `simple` "Entrar com outra conta?" ("Você sai desta conta neste aparelho e volta para este pedido depois de entrar."; buttons "Cancelar" and "Entrar com outra conta"); on confirm ends the current session and goes to `/entrar` with `retorno` = this URL | `DELETE /auth/sessions/current` (`auth_session_remove_current`) |

The frontend only follows the `redirect_to` of the API; it never builds a redirect from the URL's own parameters.

## States and texts

| State | What the person sees |
|---|---|
| Loading | card with `Skeleton` for the heading, three radio rows, and the buttons; the page is usable only after the request is validated |
| Ready | as in the layout |
| One company only (enabled) | the radio list has that one, already selected |
| Company not enabled (item) | disabled item, `Badge` "Não ativado", hint "O dono ainda não ativou o assistente nesta companhia." If the person is the owner of that company, the hint becomes a link "Ativar em Dados da companhia" (opens `/companhia` in the same tab, after confirming nothing is lost: the request is kept 10 minutes; see Open points) |
| No company enabled | no form: `Alert` `info`, title "Nenhuma companhia liberada", text "O dono da companhia precisa ativar o assistente antes de você conectar." and one button `Cancelar` (the refusal above) |
| Not a member of any company | same as above with text "Você ainda não faz parte de uma companhia." and the link "Criar uma companhia" (`/companhias/nova`) |
| No company chosen | on Permitir: inline error under the group "Escolha a companhia." and focus goes to the first enabled item |
| Request asked only `read` | no radio: the fixed bordered block with `Badge` "Somente consultar" and its text, then "Fica de fora" of that option. Under it, `text-muted-foreground`: "Este pedido só pede consulta." No way to choose "Acesso completo" here; widening is a new connection that asks for it |
| "Acesso completo" chosen, then back to "Somente consultar" | the consent leaves, "Fica de fora" and the data notice return, `Dar acesso completo` becomes `Permitir`; nothing is kept from before. Focus stays on the radio |
| Reopening the page after Cancelar or an error | the choice is "Somente consultar" again: "Acesso completo" is never remembered or preselected |
| Submitting | `Permitir` (or `Dar acesso completo`) shows `Spinner` and "Permitindo…", both buttons and the radios disabled; a second click does nothing (the request is sent once) |
| Invalid or expired request (API 404 or 400) | `Alert` `destructive`, title "Este pedido não vale mais", text "Volte ao Claude e toque em Conectar de novo." No button that redirects; the host is not trusted when the request is unknown |
| Company not enabled any more (409 or 403 on Permitir) | the list is read again, the item becomes disabled, and an `Alert` above the buttons says "O assistente foi desativado nesta companhia. Escolha outra." |
| 429 `too_many_requests` | toast with the API's message |
| Other error | `Alert` `destructive` above the buttons with the API's message and the buttons enabled |
| Offline | the `AppBanner` of the Bare layout; `Permitir` disabled |
| Success | no page: the browser leaves for the client's URI. If the redirect takes over 3 s, the text "Voltando para claude.ai…" with a link "Continuar" |

## Responsive

Described under Layout. Radio rows are 44 px high minimum with the whole row clickable; long company names wrap, never truncate.

## Accessibility

- `h1` "Conectar o {cliente} ao {APP_NAME}" ("Conectar o Claude ao SCVC Sistemas"; `<title>` "Conectar o assistente · {APP_NAME}"); focus on load goes to the `h1` (`tabIndex=-1`), so a screen reader starts from the question.
- `RadioGroup` has `aria-labelledby` pointing to "Em qual companhia o assistente vai trabalhar?"; a disabled item's hint is tied by `aria-describedby`, so the reason is read, and "Não ativado" is text, not only color.
- Choosing "Acesso completo" moves no focus; the consent appears right under the group and is announced as a group named by its title (`role="group"`, `aria-labelledby`), and the radio is tied to it by `aria-controls`. The warning is text, not only color or icon. Going back removes it without losing the focus.
- The scope section is labelled by its `h2` "O que o assistente pode fazer": the radio group has `aria-labelledby` on it and each radio its helper text by `aria-describedby`; with one scope the fixed block is read as one unit ("Somente consultar. Ver os dados…"). "Fica de fora" is a real list; the added item is plain text in it, not announced.
- Invalid choice: `aria-invalid` and `aria-describedby` on the group, error in `role="alert"`; focus moves to the first enabled radio.
- Esc does not cancel (the page is not a dialog); `Cancelar` is a button. Tab order: radios, `Cancelar`, `Permitir`. The default focus is never on `Permitir`.
- The data notice is an `Alert` (`role="status"`, text first, icon decorative); contrast AA.
- Redirect host is real text, not an image, readable at 200% zoom and reflow to 320 px without horizontal scroll.

## Acceptance criteria covered

AC-1 (one company, the scope with "Somente consultar" by default), AC-31 (title, text and facts of the full-access consent, in the member's active confirmation), AC-32 ("Somente consultar" the default; "Acesso completo" never preselected; `partners_titles` not offered, existing connections gain nothing), AC-33 (the consent text says the assistant follows the member's permissions, now and later), AC-4 and AC-38 (purges stated as never done), AC-1a (a company not enabled cannot be picked), AC-2 (one company per connection), AC-8a (HR and time clock stay out of "Somente consultar"; they enter only with "Acesso completo", which says so), the ADR's consent rules (client name and redirect host shown, PKCE and CSRF handled by the API).

## Open points

- The consent API is not defined yet (S2); the calls above are an assumption for `backend-dev` and `frontend-dev` to align on.
- Request lifetime (how long the page may stay open before "Este pedido não vale mais") is not decided; recommendation: 10 minutes, as the confirmation token.
- "Não é você?" and "Ativar em Dados da companhia" leave the page; recommendation: keep both, because the request is kept for its lifetime and `retorno` brings the person back.
- **Confirmation for full access (PO).** The member confirms by pressing `Dar acesso completo`, with the radio never preselected (AC-31). A separate `Checkbox` ("Entendi e quero dar acesso completo") would add friction on a phone and is **not** specified; say if the PO wants it.
- **Client request (backend/Pixel).** The screen offers "Acesso completo" only when the request asks `full`; the client needs to request it. If the connector asks only `read` today, the member never sees the choice (state "Request asked only `read`").
- **Q-19 is provisional (Maestro).** "fica registrado, mas não volta para as telas" holds while no module restores records; if a restore ships, the removal sentence changes.
