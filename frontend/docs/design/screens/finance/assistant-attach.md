# Anexar pelo assistente

**Route:** `/anexar` with the link's parameters [ADR 0023 Decision 2: `empresa` = company id, `alvo` = `conta` | `baixa` | `contrato`, `ids` = 1 to 50 target ids separated by commas (one for `contrato`), `tipo` = the suggested document type, optional] · **Layout:** Bare (no sidebar: the page is a single task opened from a chat; the header shows "Empresa: {nome}" and the ghost link "Ir para o sistema", 3.7) · **Users:** a member who asked the assistant to attach a file, often on a phone · **Permission:** behind the member's login; the attach right on every target: a conta, owner or `settlement:create` or `title:update`; a baixa, owner or `settlement:create`; a contract, owner or `contract:update` · **Company kinds:** every kind that has `finance`

Feature: `docs/product/features/assistant-document-upload.md`, S1 (AC-1 to AC-13) and S2 (AC-14). Rules reused: `docs/product/features/document-attachments.md`, ADR 0016 Decision 11, ADR 0018 Decision 11 (the import's link, the pattern reused here). Screens reused: `document-attachments.md` 3 (`AttachDocumentDialog`: file, type, fields, duplicates, errors), `contract-signed-copies.md` (`SignedCopiesField` and the file states), `screens/fiscal/import.md` 2 (the assistant's link behind the login). Patterns: `design-system.md` 3.7, 6.6, 6.7, 6.12, 6.17, 6.20, 8, 9. The assistant's words for the link are in `system/assistant-texts.md` 15.2.

## Purpose

The connector cannot carry a file, so the assistant answers a link. This page is the **preview** of the attach and its button **"Anexar" is the one confirmation** for every file chosen there (Q-2): it says which company, which targets (in words), which type, which fields, and which files, before anything is stored. It only **attaches new files** (Q-3, AC-8): no replace, unlink, link of an existing document, field edit, or removal; those stay on the conta, baixa, and contract screens.

```mermaid
flowchart TD
    A["Chat: 'anexe o comprovante na baixa…'"] --> B["Assistant answers the link"]
    B --> C{"Logged in?"}
    C -->|"no"| D["/entrar?retorno=… then back here"]
    C -->|"yes"| E["Read company and targets"]
    D --> E
    E -->|"ok"| F["Preview: empresa, alvos, tipo, campos, arquivos"]
    E -->|"no access / not found / reversed / no right"| G["Blocking state, nothing to attach"]
    F -->|"Anexar"| H["Upload each file, one document linked to every target"]
    H -->|"all done"| I["Pronto. Volte à conversa…"]
    H -->|"some failed"| J["Per-file: Tentar de novo / Remover"]
```

## Layout

Phone first (the link is most often opened on the phone that holds the PIX receipt); the same column, `max-w-2xl`, on desktop.

```
+------------------------------------------------------+
| SCVC                       Empresa: Fazenda Boa Vista |
|                                       Ir para o sistema |
|                                                      |
| Anexar comprovante                                   |
| Pedido feito na conversa com o assistente. Confira   |
| e toque em Anexar. O arquivo não passa pelo chat.    |
|                                                      |
| Onde o arquivo fica                                  |
|  Baixa de R$ 50.000,00 de 03/10/2026 · parcela 2 ·   |
|  Venda soja TX · TX                    [ 0 de 10 ]   |
|                                                      |
| Tipo do documento                                    |
| [ Comprovante de pagamento                       v ] |
| Sugerido pelo assistente. Você pode trocar.          |
|                                                      |
| Arquivos                                             |
| [ Escolher arquivos ]                                |
| PDF, JPG, PNG, HEIC ou XML da nota, até 20 MB        |
|  pix-tx-0310.pdf · PDF · 180 KB          [ Remover ] |
|   > Dados do documento (opcional)                    |
|     Data do pagamento [ 03/10/2026 ]                 |
|     Valor             [ R$ 50.000,00 ]               |
|     Banco             [ Sicredi ]                    |
|     Número da transação [ E2E… ]                     |
|                                                      |
| ---------------------------------------------------- |
| [ Anexar 1 arquivo ]                    (sticky bar) |
+------------------------------------------------------+
```

Several targets (one PIX for 5 baixas):

```
| Onde o arquivo fica (5 baixas)                       |
|  Baixa de R$ 10.000,00 de 03/10/2026 · parcela 1 ·…  |
|  Baixa de R$ 10.000,00 de 03/10/2026 · parcela 2 ·…  |
|  … (all listed; from 6 on, a Collapsible "Ver as 5") |
| Cada arquivo fica ligado às 5 baixas.                |
```

The contract (S2):

```
| Anexar via assinada                                  |
| Onde o arquivo fica                                  |
|  Contrato de venda 004/2026 · Agro Comércio  [3 de 10]|
| Arquivos                                             |
| [ Fotografar o contrato ]  [ Escolher PDF ou foto ]  |
```

## Components

Bare layout header with the company line, `PageHeader` (no breadcrumb), `Alert`, `LabeledValue`, `Badge`, `Select` (type), `FileInput` 6.17 (multiple, the documents variant) or `SignedCopiesField` (S2), the type's fields of `AttachDocumentDialog` 3.3 (shared, not copied), `Collapsible`, `Progress`, `Button`, `Spinner`, `Skeleton`, `Empty`, the page states of 6.7.

The fields and checks are **the same components** as `AttachDocumentDialog` (3.1 file checks and the XML preview, 3.2 types, 3.3 fields, 3.5 duplicates) and `SignedCopiesField` (S2), laid out as a page instead of a dialog. Block 4 of the dialog ("Vincular também a") does not exist here: the targets come from the link and cannot be added or removed on the page (AC-3, AC-8).

## Sections and fields

### Header: the company (AC-5)

- "Empresa: {nome}" in the Bare header, from `empresa` of the link, always visible. The page sends that company on its calls (`X-Company-Id`) **without changing the member's active company** in other tabs. When the active company is another, an `Alert` (info) under the title says: "Este pedido é da empresa {nome}. O anexo vai para ela, não para {empresa ativa}."
- "Ir para o sistema" (`ghost`) goes to `/` in the active company.

### Title and intro

`h1`: "Anexar documento" (contas), "Anexar comprovante" (baixas; "Anexar documento" when the suggested type is Recibo or Outro reads the same), "Anexar via assinada" (contrato). Intro: "Pedido feito na conversa com o assistente. Confira e toque em Anexar. O arquivo não passa pelo chat."

### "Onde o arquivo fica" (the targets, AC-6)

One `li` per target, in words, read-only:

| Target | Text |
|---|---|
| Baixa | "Baixa de {valor efetivo} de {data} · parcela {n} · {descrição da conta} · {parceiro}" ("Sem favorecido" without one) |
| Conta | "Conta a pagar {descrição} · {parceiro}" / "Conta a receber {descrição} · {parceiro}" |
| Contrato | "Contrato de compra {número} · {parceiro}" / "Contrato de venda {número} · {parceiro}" |

- At the right of each, a count `Badge` (`outline`) "{n} de 10" (documents already on the target), so the limit is seen before choosing.
- With more than one target, the line "Cada arquivo fica ligado às {n} baixas." ("…às {n} contas.") under the list; from 6 targets the list after the 5th is a `Collapsible` "Ver as {n}".
- The page never shows a link to the target's screen before the attach (the member stays on the task); after it, see Success.

### Tipo do documento (contas and baixas; AC-3)

The `Select` of `document-attachments.md` 3.2 with the options of the target kind. Default: the link's `tipo` when it is a valid option for the kind; else empty (required, "Escolha o tipo do documento."). With a suggestion, the helper "Sugerido pelo assistente. Você pode trocar." One type applies to every file of the page, except an NF-e XML, which is always Nota fiscal (3.1): its row says "Nota fiscal (lida do XML)". A contract has no type (the file is the signed copy).

- **The options are the types the route returns** (`types` of `GET /attach-targets`: the types every target accepts). A `tipo` in the link that is not among them is dropped with no message, and the helper "Sugerido pelo assistente…" is not shown.
- **A compensation baixa** ("Compensado na troca", `offset` on the target): the route returns only "Outro", so the `Select` has that one option, already chosen, and the helper says: "Esta baixa é uma compensação da troca: não houve pagamento, então o tipo é Outro." (several baixas: "Uma das baixas é uma compensação da troca: não houve pagamento, então o tipo é Outro."). The target's row also shows the badge "Compensado na troca" (`secondary`).

### Arquivos (AC-6)

- **Contas and baixas:** `FileInput` multiple, the accept and limits of 3.1 (PDF, JPG, PNG, HEIC, XML; 20 MB; the device checks and messages of 3.1). Button "Escolher arquivos" (44 px; no camera requested, the phone's picker offers it).
- **Contrato:** `SignedCopiesField` on the page (not in a `Sheet`): on a phone "Fotografar o contrato" and "Escolher PDF ou foto"; on desktop "Escolher arquivos"; PDF 20 MB, photo JPEG/PNG/WebP 10 MB after the reduction.
- **Each chosen file is a row:** the file's name (this page shows it, as the documents section does, because the member must recognize what they chose; S2 keeps the contract's "PDF 1", "Foto 1"), its type in words (PDF, JPG, PNG, HEIC, XML da nota, WEBP), its size (`FileSize`), and "Remover" (named "Remover {nome}").
- **Per file, "Dados do documento (opcional)"** (contas and baixas): a `Collapsible` with the type's fields of 3.3 (closed for Notinha, Contrato, Pedido, Outro; open for Nota fiscal, Boleto, Comprovante, Recibo, as 3.3). An XML fills its own fields read-only (3.1) and asks for the unverified signature checkbox when needed. Values are never prefilled with the target's (3.3.3: a prefilled value would hide a real divergence).
- **The limit (10 per target):** the number of files that can be chosen is `10 − the fullest target's count`. Choosing more keeps the first ones that fit and shows `Alert` (info) "Só cabem {n} arquivos em {alvo}. Os primeiros foram adicionados." A target already at 10 blocks the page (States).
- **Duplicates (AC-7):** on choosing, the hash check of 3.1 / 3.5 runs per file; a hit puts the 3.5 warning **under that file's row** ("Possível duplicidade. Este arquivo já está anexado em …", the targets named only as text, no links, since the page offers no navigation away from an unsent file). It never blocks.

### The action bar

Sticky at the bottom on a phone (`FormActions` 6.3 rules), at the end of the form on desktop. One primary button: "Anexar {n} arquivo(s)" ("Anexar 1 arquivo", "Anexar 3 arquivos"); with no file, "Anexar" enabled and the message "Escolha pelo menos um arquivo." on submit. No "Cancelar": closing the tab is the way out; with chosen files the browser's leave warning shows (3.7 of the dialog), and nothing was stored.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open | session check; then the company and the targets | no session: `/entrar?retorno={this URL}` and back; the company is checked against the memberships the shell already holds (no call when it is not among them); then one read, `GET /attach-targets?target=title|settlement|contract&ids=…&type=` with `X-Company-Id: {empresa}`: labels, counts, states (`ok`, `not_found`, `reversed`, `full`), `offset`, and `types` (ADR 0023 Decisions 2 and 5) |
| Anexar | sends each file, at most 2 at once: **one `POST /documents` per file with `links` = every target** and its own `Idempotency-Key` (atomic: never half-linked; a retry replays); a contract: one `POST /contracts/{id}/attachments` per file. The page never calls `/documents/{id}/links` | as the screens (AC-7) |
| Tentar de novo (a failed file) | resends that file only, same `Idempotency-Key` | same |
| Remover (a file before or after a failure) | takes it out of the list | none |
| After all files end | the counts and the targets' documents are read again for the summary | `GET /attach-targets` again, and `GET /titles/{id}/documents` / the contract's read for the indicators |

## States and texts

| State | What the member sees |
|---|---|
| No session (AC-5) | the login (`/entrar?retorno=…`); after it, this page opens again with the same parameters. A member who logs in as someone else gets the states below as that person |
| Link incompleto (a parameter missing or malformed, an unknown `alvo`, no `ids` or more than 50, more than 1 for a contract; ADR 0023 Decision 2) | page state (6.7), checked before any call: icon `LinkOff`, title "Link incompleto", text "Peça um novo link ao assistente.", button "Ir para o sistema". Unknown extra parameters are ignored, not an error |
| Loading | the Bare header with a `Skeleton` for the company; the title; `Skeleton` blocks for the targets |
| Company the member does not have (not a member, or a removed company) | page state (6.7): title "Este link não é para você", text "Ele é de uma empresa que você não acessa. Peça um novo link ao assistente, entrando com a conta certa.", button "Ir para o sistema". Nothing of the company or targets is shown |
| Target not found (removed, another company's, or never existed; AC-4, AC-5) | page state 6.7: "Não encontramos onde anexar", "A conta, a baixa ou o contrato deste link não existe mais ou não é desta empresa. Peça um novo link ao assistente.", button "Ir para o sistema". With several targets and only some missing: the same state (the link is one request; the page does not attach to part of it) |
| No attach right on a target (403; AC-5) | `ForbiddenState` with the screen's text: "Você não tem permissão para anexar arquivos nesta baixa." ("…nesta conta.", "…neste contrato."), the target not named. A payroll conta without "Folha" answers as not found, never as forbidden (document-attachments AC-51) |
| Reversed baixa (AC-4) | the targets list shows it with the badge "Baixa estornada" (`secondary`, `Undo2`) and an `Alert` destructive: the API's `settlement_reversed` message, as it comes (the screens' text, not repeated here); no file field and no "Anexar". With several baixas, the same: the page asks for a new link ("Peça ao assistente um novo link sem esta baixa.") |
| A target already at 10 documents | its badge "10 de 10" (`warning`), an `Alert` warning "{alvo} já tem 10 documentos. Remova um documento pela tela da conta para anexar outro, ou peça ao assistente um link sem ela."; the file field and "Anexar" are not drawn |
| Choosing (ready) | focus on the `h1` when the page opens (the member reads the preview first); Tab order: targets → type → "Escolher arquivos" → files and their fields → "Anexar" |
| Device refusal of a file | under the file's row, the messages of 3.1 (or S2's table); the file is not kept |
| Sending | "Anexar" becomes "Anexando…" with `Spinner`, disabled; the type and the fields disabled; each row shows its state: Aguardando · Enviando ({n}%, the bar `aria-hidden`, the percent in words) · Anexado (`CircleCheck`) · Não enviado · Recusado. A polite status at each file that ends: "{n} de {total} arquivos anexados." ("1 de 1 arquivo anexado."). The browser's leave warning while any file is sending |
| Duplicate submit | prevented: the button is disabled from the first tap; each file has its `Idempotency-Key`, so a retry never attaches twice (the contract's same bytes keep one copy, S2) |
| 409 `possible_duplicate` on a file | the row shows the 3.5 `Alert` (warning) with "Anexar mesmo assim" (resend with `confirm_duplicate=true`). "Vincular o mesmo documento" is **not** offered here (AC-8: linking an existing document stays on the screens) |
| 200 `linked_existing` (an NF-e whose same content the company already holds) | the row ends as "Anexado" with the line "Esta nota já estava anexada; ligamos a mesma nota aqui." (the screen's rule, AC-7) |
| 409 `note_already_attached` / `conflicting_content` / `restricted_note` | the row is "Recusado" with the API's message, as 3.5 (no link button on this page) |
| 422 limit on a file (`attachment_limit`, someone attached meanwhile) | the row "Recusado": "{alvo} já tem 10 documentos." |
| 422 on a field | under that file's field, the file's `Collapsible` opens; the other files continue |
| 403 / 404 during the send | the page state of the matching row above replaces the page after the queue stops; the files already attached are listed there ("Já anexados: {nomes}.") so the member knows what stayed |
| Storage or network failure (503, connection; AC-7, AC-13) | the row "Não enviado" with "Nada foi guardado deste arquivo." and "Tentar de novo" (and "Remover"). A 503 `busy` retries by itself after 5 s up to 3 times (S2's rule) before showing it. With any file not sent, an `Alert` (warning) above the bar: "{n} arquivo(s) não foram anexados. Toque em Tentar de novo ou remova da lista." and the button becomes "Tentar de novo os {n}" ("Tentar de novo" for one) |
| Success (every file Anexado; AC-9) | the form is replaced by an `Empty`-like block with `CircleCheck`: title "Pronto. Volte à conversa e diga que terminou.", text "{n} arquivo(s) anexado(s) em {alvo ou "{n} baixas"}. O assistente confere e confirma para você.", the list of files, and, per target, the indicators read again: "Divergência de valor" with its sentence ("O comprovante diz {valor}; a baixa pagou {valor efetivo}."), "Possível duplicidade". Below, `outline` "Ver {a baixa / a conta / o contrato}" (to its page, switching to the link's company with the switcher's usual confirm when it is not active) and "Anexar outro arquivo" (resets the file list, same targets). Focus on the title |
| Expired session during the send | the files not sent stay "Não enviado"; the login opens in place (`retorno`), and back on the page the list is empty again (files are never kept in a draft, 6.20), with the `Alert` "Sua sessão terminou. Escolha os arquivos de novo." |

## Responsive

360 px first: one column; the target rows wrap between words; the count badge under the target text; each file row: name (truncated with the full name in `title`, wrapping at 320 px), then "PDF · 180 KB", then "Remover" (44 px); the fields full width at 44 px; the sticky bar with the one button full width `h-11` plus the safe-area inset. From 768 px: the name, the type and size, and "Remover" on one line; the bar is the end of the form. Reflow to 320 CSS px with no horizontal scroll; at 400 % zoom the sticky bar becomes static (as `AttachDocumentDialog` under 480 px of height).

## Keyboard

Tab order as in Choosing; Enter in a field does not submit (a form with files, as 3.7); "Anexar" is the form's submit by Space/Enter on it; the file rows' "Remover" moves the focus to the next row's "Remover" or, with none, to "Escolher arquivos"; after "Tentar de novo" focus stays on that row. After success, focus on the success title; after a blocking state, on its title.

## Accessibility

- `<title>` "Anexar · {empresa} · {APP_NAME}". `h1` the title; "Onde o arquivo fica", "Tipo do documento", "Arquivos" are `h2`; targets and files are `ul`.
- The company line is text, never color only; the info `Alert` about another active company is in the reading order before the targets.
- The file input is a real `<input type="file">` labeled by its button (6.17); each row's name is the accessible name of its "Remover" and of its state ("pix-tx-0310.pdf: Enviando, 40%").
- States per file are words with icons (`aria-hidden` icons); progress is announced per file that ends, never per percent; the failure `Alert` is `role="alert"` once.
- Targets ≥ 44 px on a phone; focus visible; the sticky bar never covers the focused field (`scroll-margin-bottom` the bar's height). WCAG 2.2 AA, reduced motion respected (no animated progress beyond the bar's width).

## Acceptance criteria covered

AC-3 (1 to 50 targets of one kind; the suggested type, editable), AC-4 and AC-5 (the page's side: not found, no right, reversed, payroll silent, another company, no secret in the link), AC-6 (the preview: company, targets in words, type, fields, files), AC-7 (the screen's attach unchanged: checks, limit, duplicates, divergence, "Tentar de novo"), AC-8 (attach only), AC-9 (the success sends the member back to the chat; the assistant's read is 15.2), AC-13 (the failure state while uploads fail), AC-14 (the contract, S2). AC-1, AC-2, AC-10 to AC-12 are the assistant's (`assistant-texts.md` 15.2) and the backend's.

## Open points (for the Architect, Prancheta)

1. Answered (ADR 0023 Decision 2): `empresa`, `alvo`, `ids`, `tipo` in the URL, no id; the malformed link is the "Link incompleto" state.
2. Answered: one read, `GET /attach-targets` (Decisions 2 and 5). Its `full` text is "Este destino já tem 10 documentos. Desvincule um antes de anexar outro."; the page keeps its own wording above, which names the target.
3. Answered: one `POST /documents` per file with every target in `links` (atomic).
