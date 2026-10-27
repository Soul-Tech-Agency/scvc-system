# Conectar o assistente

**Route:** `/conectar-assistente` · **Layout:** Bare (centered card, no sidebar; the company is chosen here) · **Users:** any logged-in member · **Permission:** none to open (the companies listed are the ones the person belongs to) · **Phone-first** (`system/patterns-phone-first.md`: opened from Claude on a phone as often as on a desktop)

Rules: `docs/adr/0001-mcp-server.md` (Decision 2: OAuth consent; Decision 7: personal data), `backend/docs/authorization.md`. Feature: `docs/product/features/mcp-assistant.md` (AC-1, AC-1a, AC-2, AC-3, AC-6). Patterns: `design-system.md` 3.6, 6.3, 6.6, 6.8, 9, 10.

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
|  ( ) Consultar e cadastrar parceiros e   |
|      contas                              |
|      Além de consultar, cadastra e edita |
|      parceiros e contas a pagar e a      |
|      receber. Mostra uma prévia e só     |
|      grava quando você confirma.         |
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

Card `max-w-md`, centered; the heading and the client's identity first, then the choices, then the buttons. Phone (360 px): the card is the page (no border, 16 px gutters), the buttons stack with `Permitir` on top, full width, 44 px.

## Components

`Card`, `RadioGroup` (companies), `Badge` (`outline`, "Não ativado"), `Alert` (`info` for the data notice; `destructive` for page errors), `Button`, `Skeleton`, `Spinner`. The scope block is a `RadioGroup` (`RadioGroupItem` + `Label` + helper text per option) when the client requested more than one scope; with one requested scope it is a bordered `div` with a `Badge` and text, not a form control (see Fields).

## Fields

| Field | Control | Default | Validation | API field |
|---|---|---|---|---|
| Companhia | `RadioGroup`, one `RadioGroupItem` per company the member belongs to; the name, plus a `Badge` "Não ativado" and a hint, with the item `disabled`, when the owner has not enabled the assistant there | the active company when enabled; otherwise the only enabled company; otherwise none | required: "Escolha a companhia." Only enabled companies can be selected | `company_id` |
| O que o assistente pode fazer | only the scopes the client requested (`scopes` of the authorization; none requested counts as `read`), in the order of the table below. Two or more: a `RadioGroup`, each item with its label and its helper text under it (tied by `aria-describedby`), disabled while sending. One: a fixed bordered block with a `Badge` (the label) and the helper text, nothing to choose | the first offered option: "Somente consultar" when requested | always has a value | `scope` (`read` or `partners_titles`) |

Scope options (never show a scope the system does not serve yet, nor one the client did not request):

| Option | Value | Text under it | Slice |
|---|---|---|---|
| Somente consultar | `read` | "Ver os dados que você vê nas telas e montar relatórios. Não altera nada." | 1 |
| Consultar e cadastrar parceiros e contas | `partners_titles` | "Além de consultar, cadastra e edita parceiros e contas a pagar e a receber. Mostra uma prévia e só grava quando você confirma." | 2 (PROVISÓRIA, decisions 2026-10-27; the user may rename the label) |
| Funcionários e ponto | — | not shown | 4, after the legal item |

Claude requests both `read` and `partners_titles`, so today the person sees the radio group with "Somente consultar" first and checked. Existing connections keep their scope; they never gain writes.

"Fica de fora" lists what the chosen scope never does: always "Funcionários e ponto", "Chaves de integração, arquivos, contas de pagamento e sessões", "Auditoria", "Ações só do dono"; while "Consultar e cadastrar parceiros e contas" is chosen, the last item "Nunca remove nem faz baixa" is added (it leaves when the person goes back to "Somente consultar").

Heading: "Conectar o {cliente} ao {APP_NAME}". The product name always comes from `APP_NAME` ("SCVC Sistemas", decided by the user 2026-10-27), never a hard-coded brand; the user decides the brand.

Data notice (`Alert` `info`, approved by the user on 2026-10-27, exact text): "O que o assistente lê é enviado ao provedor de IA que você usa com o Claude, incluindo dados pessoais de parceiros. Funcionários e ponto nunca são compartilhados. Peça só o que precisa." Naming the AI provider and the international transfer wait for the lawyer (A5); until then the text does not change.

Identity lines, read from the request: **client name** (the registered name, e.g. "Claude") in the heading and **redirect host** under it ("Pedido de claude.ai"). The host is the one that receives the person after the decision; the backend only registers hosts on `ASSISTANT_REDIRECT_HOSTS`, the screen shows it so a look-alike client is visible.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open | validates the request, loads the person's companies with their `assistant_enabled`, and the scopes the client may ask | assumed, to be fixed by S2: `GET /auth/assistant/authorizations/{request}` → `{ client: { name, redirect_host }, companies: [{ id, name, assistant_enabled }], scopes: [...] }` |
| Permitir | validates the company; sends `{ request, company_id, scope }`; on success leaves the app and goes to the `redirect_to` of the answer (the client's redirect URI with the code) | assumed: `POST /auth/assistant/authorizations/{request}/consent` → `{ redirect_to }` (cookie session, under CSRF) |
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
| Submitting | `Permitir` shows `Spinner` and "Permitindo…", both buttons and the radios disabled; a second click does nothing (the request is sent once) |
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
- The scope section is labelled by its `h2` "O que o assistente pode fazer": the radio group has `aria-labelledby` on it and each radio its helper text by `aria-describedby`; with one scope the fixed block is read as one unit ("Somente consultar. Ver os dados…"). "Fica de fora" is a real list; the added item is plain text in it, not announced.
- Invalid choice: `aria-invalid` and `aria-describedby` on the group, error in `role="alert"`; focus moves to the first enabled radio.
- Esc does not cancel (the page is not a dialog); `Cancelar` is a button. Tab order: radios, `Cancelar`, `Permitir`. The default focus is never on `Permitir`.
- The data notice is an `Alert` (`role="status"`, text first, icon decorative); contrast AA.
- Redirect host is real text, not an image, readable at 200% zoom and reflow to 320 px without horizontal scroll.

## Acceptance criteria covered

AC-1 (one company, the scope with "Somente consultar" by default), AC-1a (a company not enabled cannot be picked), AC-2 (one company per connection), AC-8a (HR and time clock stay out; "Funcionários e ponto" not offered), the ADR's consent rules (client name and redirect host shown, PKCE and CSRF handled by the API).

## Open points

- The consent API is not defined yet (S2); the calls above are an assumption for `backend-dev` and `frontend-dev` to align on.
- Request lifetime (how long the page may stay open before "Este pedido não vale mais") is not decided; recommendation: 10 minutes, as the confirmation token.
- "Não é você?" and "Ativar em Dados da companhia" leave the page; recommendation: keep both, because the request is kept for its lifetime and `retorno` brings the person back.
