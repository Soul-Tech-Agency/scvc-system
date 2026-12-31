# Vias assinadas do contrato (signed copies)

**Not a route.** A section of `contract.md`, a mark and a filter in `contracts.md`, and a counter on the home (`/`). · **Users:** the clerk who receives the paper back and scans it; the owner or manager who wants to know which contracts still have no signed copy · **Permission:** see "Permissions" · **Company kinds:** farm and grain merchant (the kinds that have contracts) · **Slice:** #68 slice 6 (AC-37 to AC-46)

Rules: `docs/product/features/contract-and-partner-improvements.md` slice 6; decisions of 2026-10-30 in `docs/delivery/decisions.md` (Q-A to Q-E, D-1); API proposal `inbox/reports/prancheta-contract-attachments.md` (not approved yet: operation ids and field names below are the proposal's). Patterns: `design-system.md` 6.4, 6.5, 6.9, 6.17 and 6.18; the model is `screens/tasks/attachments.md` (queue, per-file state, "Reenviar", viewer, removal), changed where this page says so.

## Purpose

The contract is signed on paper. The system keeps a copy of that paper (a PDF scan or a photo) so anyone with access finds it where the contract is. Nothing here says the contract is legally signed: the system keeps what the user sends and does not check signatures (AC-45). The user never types a signing date (Q-E): the upload date is the date.

Decisions that shape the screen:

- Up to **10 files** per contract, each **PDF or photo, up to 20 MB** (Q-A, Q-B). A PDF goes as it is; a photo is reduced on the device like the observations' photos (6.17).
- **The system names the file** `contrato-<número>-<n>.<ext>` (D-1). The device's file name is sent and kept as `original_name` (ADR 0016 Decision 14; a photo reduced on the device keeps its name with `.jpg`), never shown on this screen, so the queue says "PDF 1" and "Foto 1", and the saved list shows the system's name (`file_name`).
- Each file goes in its own request, so one that fails is sent again alone without touching the others (AC-44). A file is never partly attached.
- A **closed** contract still receives and shows files (AC-42): the paper often arrives after closing.

## Permissions

| Action | Who | What the screen does without it |
|---|---|---|
| See the section, open, download | owner or `contract:read` | the contract's own 403 state |
| Attach | owner or `contract:update` (Q-D) | the "Adicionar" controls are not drawn |
| Remove, contract open | owner or `contract:update` (Q-D, user decision); the person who sent the file does **not** remove it without `contract:update` | "Remover" is not in the row's menu |
| Remove, contract closed, also when it was removed later | the owner only, on the screen (#120, `docs/product/features/signed-copy-owner.md`) | "Remover" is not in the row's menu, and who has `contract:update` reads, under the counter, "Contrato encerrado: só o dono remove uma via assinada." (when there is a copy left to remove) |

A member who may read and not change sees the list and "Abrir" (photo and PDF)/"Baixar" only, with the line "Você pode ver as vias, mas não anexar nem remover." (muted) in place of the add controls. Another company's contract is a 404 and no session a 401 (the app's usual states).

## The mark "Assinado" / "Sem via assinada"

A `Badge` (6.9, contracts), never color alone. Its rule is the API's `signed` (at least one file not removed).

| State | Badge | Variant · icon | `title` |
|---|---|---|---|
| `signed: true` | **Assinado** | `success` · `FileCheck2` | "Há uma via assinada anexada. O sistema não confere a assinatura." |
| `signed: false` | **Sem via assinada** | `outline` neutral · `FileX2` | "Nenhuma via assinada anexada ainda." |

The label of the first is the user's word; the `title` keeps it honest (AC-45). "Sem via assinada" is neutral on purpose: a new contract has none for days, and a warning color would cry wolf. Where it shows:

- **The list** (`contracts.md`): in the "Situação" column, under Aberto/Encerrado, one line below; on the phone card, in the badge row after the kind and the situation.
- **The contract's header** (`contract.md`): beside the kind and the situation badges. It is a link to the section below (`#vias-assinadas`); focus goes to the section's heading.
- Both for open and closed contracts.

## The filter "Via assinada" (list)

A `Select` in the `FilterBar`, after "Situação": **"Via assinada: Todos"**, options Todos, Assinado, Sem via assinada. URL `assinado` (`sim` or `nao`; absent means Todos); API `signed=true|false` on `GET /contracts`. A change goes back to page 1; "Limpar filtros" clears it (the situation goes back to Abertos as today). **Phone:** this one stays inline beside "Situação" (not in the "Filtros" sheet), because the home counter lands here. An unknown value in the URL is dropped without a message. Empty result with this filter: `Empty` `SearchX` "Nada encontrado" with "Limpar filtros"; with `assinado=nao` and nothing found the text is "Todos os contratos desta lista têm via assinada." (`CheckCircle2`), since that is good news, with "Limpar filtros".

## The section "Vias assinadas" (contract page)

`h2` with `id="vias-assinadas"`, after "O contrato" (and "Troca por insumos" when it exists), before "Padrão de classificação". Heading "Vias assinadas ({n})" counts files not removed. `max-w-3xl`.

```
Vias assinadas (2)                         [ + Adicionar vias ]
Contratos assinados no papel: envie o PDF ou a foto. Até 10 arquivos de até 20 MB.

+---------------------------------------------------------------+
| [PDF]  contrato-004-2026-1.pdf                          [ ⋯ ] |
|        PDF · 3,2 MB · enviado por Ana em 30/10/2026 14:05     |
|---------------------------------------------------------------|
| [img]  contrato-004-2026-2.jpg                          [ ⋯ ] |
|        Foto · 1,4 MB · enviado por Ana em 30/10/2026 14:06    |
|---------------------------------------------------------------|
| (FileX2) Via removida por Beto em 30/10/2026.                 |
+---------------------------------------------------------------+
```

- **Row (a file not removed):** a 56 px leading tile (the photo's 320 px preview, fetched when it scrolls into view as a blob; a PDF has a neutral tile with `FileText`), the system name (`file_name`, `font-medium`, truncated, full in `title`), then a muted line "{PDF|Foto} · {FileSize} · enviado por {nome} em {data e hora}" (`uploaded_by.name`, `uploaded_at`; the API sends `name: null` for a person who is no longer a member: the row reads "Usuário (não é mais membro)"). The name and the line are text, not a button.
- **Buttons per row:** on desktop two visible buttons, **"Abrir"** (`outline`, `sm`, `ExternalLink`) and **"Baixar"** (`ghost`, `sm`, `Download`), then the menu `MoreHorizontal` (named "Ações da via contrato-004-2026-1.pdf") with "Abrir", "Baixar" and, for who may, after a `Separator`, "Remover" in `text-destructive`. On the phone only the menu button (44 px), with "Abrir", "Baixar" and "Remover"; the name and the line stay text, and the row is not a tap target (6.1).
- **Removed file:** a line, not a row: `FileX2` and "Via removida por {nome} em {data}." (`removed_by`, `removed_at`), keeping its place in the order (AC-41).
- **Counter and limit:** under the heading, a polite status "Vias: {n} de 10". At 10 the add button is `disabled` and the visible line says "Este contrato já tem 10 arquivos. Remova um para enviar outro." (the API's `attachment_limit` is "Este contrato já tem 10 arquivos."). On a closed contract, for who isn't the owner, in the section and in the sheet: "Este contrato já tem 10 arquivos. Como está encerrado, só o dono remove um."
- **Last file removed:** the mark goes back to "Sem via assinada" (the page is read again).

### Open and download (6.18, third case)

The route needs the session and `X-Company-Id`, so both go through the API client as a blob.

- **Baixar:** `Spinner` and "Baixando…", saves the blob with the name from `Content-Disposition` (the system name), polite status "Arquivo baixado.". Failure: toast with the API's message.
- **Abrir a photo:** opens `MediaViewer` of `screens/tasks/attachments.md` with this contract's photos only (PDFs are not in its walk); `alt` "Via assinada {n} do contrato {número}". Previous and next as there.
- **Abrir a PDF (only for a PDF):** the blob is given the type `application/pdf` whatever the response says (Security QA decision), opened in a new tab with no `opener` for the browser's own viewer; the blob URL is revoked after 60 s. If the browser blocks the new tab, a toast "O navegador bloqueou a abertura. Use Baixar." The API serves a PDF as `attachment` and the page never renders it inside the app. Any other type has only "Baixar" (and a photo opens in `MediaViewer`).

### Adding files (`SignedCopiesField`, a variant of `FileInput`)

A third variant of 6.17, "documents": `multiple`, `accept="application/pdf,image/jpeg,image/png,image/webp,.pdf,.jpg,.jpeg,.png,.webp"`, `maxFiles` 10 (counting `existing`), `maxBytes` 20 MB (a photo is checked after the reduction against 10 MB, the API's own limit). Same control rules as 6.17: real `<input type="file">`, visible button as its label, no drop zone, no `getUserMedia`.

- **Desktop:** the button "Adicionar vias" opens a `Sheet` (`right`) named "Adicionar vias assinadas" with one button "Escolher arquivos" and the queue below. This follows the observations' sheet (its leaving rules are kept: with files in the list the `X`, `Esc`, and outside tap do nothing; "Cancelar" clears and closes and is disabled while a file is "Enviando"; "Enviar" is sticky and pending "Enviando…").
- **Phone:** the same `Sheet` from the bottom, with two buttons: "Fotografar o contrato" (`outline`, `Camera`, `accept="image/*"`, `capture="environment"`) and "Escolher PDF ou foto" (`outline`, `FileUp`, the accept above, `multiple`), both 44 px. The camera opens through the picker; the page never opens it.
- **Names in the queue:** "PDF 1", "Foto 1", counted in the order chosen. The device's name is never shown.
- **Counter in the sheet:** "Vias: {existing + queued} de 10". Choosing more than fits keeps the first ones that fit and an `Alert` (info) "Só cabem 10 arquivos por contrato. Os primeiros foram adicionados."
- **Not in the draft:** files are never written to storage (6.20).

### The state of a file

Same table as `screens/tasks/attachments.md` (Preparando, Pronta, Aguardando, Enviando with `Progress` and "Enviando… 42%", Enviada, Não enviada, Recusada), with these changes: a PDF skips "Preparando"; the progress bar is `aria-hidden` with the percentage in words; at most 2 sent at once, a 503 `busy` goes back to "Aguardando" and retries after 5 s up to 3 times; while a file is "Enviando" or "Aguardando" the browser's close warning shows and the buttons that leave the screen are disabled with "Aguarde o envio terminar."; progress is announced at each file that ends ("{n} de {total} arquivos enviados."), never at each percent. A PDF is not read into memory beyond what the upload needs. An upload may take up to 10 minutes (no shorter timeout).

### Messages (the API stays the authority)

| Case | Message | Controls |
|---|---|---|
| Not a PDF, JPG, PNG or WEBP | "Envie o contrato assinado em PDF ou foto (JPG, PNG ou WEBP)." | Recusada: "Remover da lista" |
| Empty file | "O arquivo está vazio." | same |
| Above 20 MB (PDF) | "O arquivo passa de 20 MB." | same |
| A photo above 10 MB after the reduction | "A foto passa de 10 MB." | same |
| A photo that cannot be read | "Não foi possível ler esta foto. Envie em JPG, PNG ou WEBP." | same |
| The HEIC converter could not be downloaded | "A internet está fraca e a foto não foi preparada. Tente de novo. Se não der, recarregue a página." | "Reenviar" (prepares the photo again) and "Remover da lista" |
| 11th file / `attachment_limit` | "Este contrato já tem 10 arquivos." | "Remover da lista" |
| Connection dropped | "Não enviada. Sem conexão com o servidor. Confira a internet e tente de novo." (nothing was stored) | **"Reenviar"** and "Remover da lista" |
| 503 `busy` after retries | the API's message ("Muitos arquivos sendo enviados agora. Tente novamente em instantes.") | "Reenviar" |
| 403 | "Você não pode anexar arquivos a este contrato." | "Remover da lista" |
| 404 | "Este contrato não existe mais." | "Remover da lista" |
| Any other | the API's message | "Reenviar" |

**Duplicate sends:** "Reenviar" is on the failed row only and disabled while it sends; the API answers 200 with the existing file when the same bytes are already attached (the response of a first try was lost), and the row ends as "Enviada" with no second entry and no message. "Enviar" is disabled while the queue runs. **Some failed:** `Alert` (warning) above the queue "{n} arquivo(s) não foram enviados. Reenvie ou remova da lista." When every file ends, the sheet closes, the contract is read again, and a toast says "Via enviada." / "Vias enviadas.".

### Removing a file

`ConfirmDialog` `simple` from the row's menu. Title "Remover esta via?"; text "O arquivo {file_name} é apagado de vez e não há como recuperá-lo. O contrato continua." (when it is the last: add "Sem ela, o contrato volta a ficar sem via assinada."; on a closed contract the text starts with "O contrato está encerrado."; on a removed one it ends in "O contrato continua removido." and nothing more); buttons "Cancelar" and "Remover" (pending "Removendo…"). Success: toast "Via removida."; the row becomes the line "Via removida por {nome} em {data}.". Error: a toast, the dialog stays open and a retry finishes it; 404 (already removed) closes it and reads the contract again; 403: the API's sentence in the dialog, where only "Fechar" is left, and the contract is read again ("Este contrato está encerrado. Só o dono pode remover a via assinada, pela tela do contrato." when it was closed after the page opened). Focus returns to the heading of the section. The audit records who, name, type, size and SHA-256, never the content (AC-41).

## The counter on the home

**Replaced on 2026-12-26 by the user:** the home shows only the cards of the dashboard, so this counter is not drawn; "Contratos sem via assinada" is an element that each member may add. The rest of this section is the record of the counter as it was. See `screens/dashboard/home.md`.

**Before this slice the home had no screen: `/` redirected to the first visible entry (`navigation.md`, Q144, Q9).** Now `/` is "Dashboard" ("Resumo" until #80 G1) for a member with `contract:read` and, since #80, for a member with a card (`screens/dashboard/home.md`); it still redirects for anyone else. A counter on "the home" needs a real home, which is a product decision beyond this slice. Provisional design, so work can start:

- **A minimal page at `/`** (not "Início", which is the employee's punch at `/inicio`). The page title is **"Dashboard"**, `h1`, with one section "Avisos" (named "Precisa de atenção" until #80) and a grid of `Card`s (one so far: more cards may come, each only for who may read what it counts).
- **The card** "Contratos sem via assinada": the number large (`text-3xl`, `tabular-nums`), the line "contratos abertos sem o arquivo do contrato assinado", and the link "Ver contratos" to `/comercial/contratos?assinado=nao` (`Button` `link`, the whole card is not a link). With zero: `CheckCircle2` "Todos os contratos abertos têm via assinada." and no link.
- **Who sees it:** owner or `contract:read`, company kinds that have contracts. A member with no card on the page keeps today's redirect, so nobody lands on an empty page.
- **Data:** `GET /contracts?signed=false&status=open&per_page=1`, reading `total` (no new endpoint). Loading: `Skeleton` number; error: `Alert` in the card "Não foi possível contar os contratos." with "Tentar de novo"; the page never blocks on it. The count is read again when the page gets focus.
- **What it counts:** open contracts only (the same default as the list, so the number and the list the link opens always agree). Closed contracts without a copy are on the list under "Situação: Todos". The user's request says "contador"; the exact scope is open point 2.
- **Accessibility:** the card is a `section` with the heading "Contratos sem via assinada"; the number and its label are one sentence for a screen reader ("12 contratos abertos sem via assinada"); the zero state is words and an icon.
- **Phone:** one column, the card full width, the link 44 px.

### Menu entry "Dashboard"

Group **"Geral"** (new, first in the sidebar, kinds: every), one entry **"Dashboard"**, route `/painel`, icon `LayoutDashboard`, visible to who may read some figure (`screens/dashboard/home.md`). Decided by the designer (the Maestro's task of bccbb13): "Geral" says "not tied to one module" and leaves "Meu trabalho" for the employee's own screens; `LayoutDashboard` is not `House` (Início) nor a module icon. The entry is not counted by the home redirect (`navigation.md`), so a member who lands on the first menu entry keeps landing where they did.

## Closed and removed contracts

Closed: the section and the sheet work as on an open one (a closed contract has no "Editar", yet "Adicionar vias" stays for `contract:update`); only the owner removes a copy (Permissions). Removed contract (#162, `contract-by-mistake.md`): its files are kept and shown on its page to open, download, and, for who may change contracts (the owner only, when it was closed before being removed), remove (somebody's request to erase their data doesn't wait for the contract to come back, and it can't come back without its partner). None is added there, and there is no counter, limit, or removed files ("Nenhuma via guardada." when there is none). They come back with it; the counter of the list drops while it is removed.

## Printing

The contract print (slice 5) never includes, replaces, or marks the signed copy, and the print's PDF carries no word about a signature (AC-45). The section is hidden in print (`print:hidden`).

## States

| State | What the user sees |
|---|---|
| Loading | heading and "Adicionar vias" at once, then two `Skeleton` rows |
| Empty, may attach | `Empty` `FileSignature` "Nenhuma via assinada." "Envie o PDF ou a foto do contrato assinado no papel." and the button "Adicionar vias" |
| Empty, read only | the same without the button, plus "Você pode ver as vias, mas não anexar nem remover." |
| Error reading the contract | the page's `Alert` destructive with "Tentar de novo" |
| A preview that fails | tile `ImageOff` with "Tentar de novo" (link button); the row stays usable |
| Without `contract:read` | the contract's `ForbiddenState` |

## Responsive

- **360 px:** rows are 72 px high with the 56 px tile, name truncated to one line, the muted line wraps to two; one menu button at 44 px; the sheet is full width at the bottom with a sticky footer; filters "Situação" and "Via assinada" inline, side by side.
- **From 768 px:** the layout above. The list's "Situação" column holds the two badges stacked.

## Accessibility

- The section is an `h2` with a `ul` of files; each row is a `li` whose accessible name is the file name and its line; every row button names its file ("Abrir contrato-004-2026-1.pdf", "Baixar …", "Remover …"). The removed line is plain text.
- The queue is a real list; every row's state is words and an icon; the counters and the end of each file are polite status messages; the choice is announced ("2 arquivos adicionados.").
- The mark is a word with an icon and a `title`; the header mark is a link named "Assinado: ir para as vias assinadas".
- Focus: opening the sheet focuses its first control; closing it returns to "Adicionar vias"; after removing, to the section heading; the viewer returns to the row that opened it.
- Target size 44 px on the phone; contrast from the tokens; the progress bar and spinners respect `prefers-reduced-motion` (no animation, the percentage stays).

## Acceptance criteria covered

AC-37 (attach, several files, limit 10, 20 MB), AC-38 (type and size messages), AC-39 (name, type, size, who, when; open and download; the permissions), AC-40 (mark, list filter, plus the home counter of Q-C), AC-41 (removal, "Via removida por … em …"), AC-42 (closed contract), AC-44 (interrupted upload, "Reenviar"), AC-45 (print independent, no signature claimed). AC-43 (export and purge) and AC-46 have no screen.

## Code for the integration task

`lib/api/` upload helper over `XMLHttpRequest` and `reducePhoto` are the observations' (shared). Shared changes to list: the documents variant of `FileInput` (accepting PDF); `MediaViewer` accepting a contract's route and a photo-only list; a `Card` page at `/` with the redirect kept as fallback. The consumer is the `finance` feature (S2). `frontend-dev` is the engineer; `qa` and Security QA review (the PDF "Abrir").

## Open points

1. **The home.** `/` has no screen today. This spec proposes a minimal "Resumo" with one card; the PO/user must confirm it is acceptable that members who see a card now land there instead of on their first menu entry. Alternative that keeps the landing as it is: show the same card as a banner on the first screen each member lands on (Contratos list). The "Resumo" is now a menu entry (see below); the card page stays provisional until the PO confirms it.
2. **Scope of the counter: decided** (user, `docs/delivery/decisions.md`): open contracts only. Closed contracts without a copy are on the list under "Situação: Todos".
3. **Removal on a closed contract: decided** (user, 2026-11-27, P-114): the owner only. **Removal by the uploader: decided** (user, Q-D): only the owner or `contract:update`; the API proposal's "or the uploader" is not used and the screen does not read `/me` for it.
4. **"Abrir" for PDFs: decided** (Security QA): kept, for a PDF only, with the blob type forced to `application/pdf` and a tab with no opener; other types only "Baixar".
5. **Contract without a number:** the system name uses what the API sends in `file_name`; the Architect states the form for a contract with no number.
