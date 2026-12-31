# Envio de arquivos em partes (chunked and resumable upload)

**Not a route.** A behavior shared by every screen that sends a file to a route enabled for parts (ADR 0029 D3): the signed copies of a contract, a partner contract's notes, a service contract's signed copies, finance documents (`AttachDocumentDialog`, the settlement dialog's "Comprovante", replace), payroll's accountant PDF, the assistant's attach page `/anexar`, the observations' photos and videos (S2); later the fiscal files (S3). · **Users:** the clerk on the office's or the farm's slow connection; the employee in the field on a phone (S2); a member on `/anexar` · **Layout:** whatever the host screen has; the pieces below sit inside it · **Company kinds:** those of the host screen · Desktop and **360 px phone**, light and dark

Feature: `docs/product/features/chunked-upload.md` (#81; AC-1 to AC-20 for S1, AC-21/22 for S2, AC-23 for S3), approved 2026-11-26. Architecture: ADR 0029 (accepted) and its OpenAPI fragment (`app_upload_open`, `app_upload_part_put`, `app_upload_get`, `app_upload_cancel`). Patterns reused: `design-system.md` 6.4, 6.5, 6.8, 6.17 (file states of `screens/tasks/attachments.md`, "The state of a file"), 7.4, 9, 10. Companion spec of the row itself: `upload-file-row.md`. Words: **envio** (the whole upload of one file), **parte** (1 MiB piece, never named on screen), **retomar/continuar** (resume), **anexar** (the final attach to the record).

## Purpose

The member picks a file and sends it as always. Behind the scenes it goes in 1 MiB parts, so a slow or dropped connection never loses the file. **The member sees no extra step** and no word like "parte", "sessão" or "chunk". What the screen adds is honesty about a slow upload: how much has gone, what happens when the connection drops, until when the sending can be continued, and how to cancel.

Rules that shape every screen below (all decided, none invented here):

- Every file of an enabled route goes in parts, whatever its size (AC-1a). A file of 1 MiB or less is one part and passes through the same states, only faster.
- Part 1 goes alone first; the other parts go 2 at a time (ADR 0029 D4, D6). So a refused type is known before any progress is shown.
- A part that fails is retried by the screen 3 times, after 1 s, 3 s and 9 s, then the row stops as **Envio interrompido** and keeps what was received (AC-9).
- The sending can be continued for **24 h from the opening** (R-1); the deadline is shown (AC-9). To continue after closing the page, the member **chooses the same file again** (Q-4).
- At most 100 MB of unfinished files per person, across companies (AC-16).
- After the last part the screen makes one more call to the record's usual route (AC-5). That call is the **"Anexando…"** moment, still part of the same row.
- Not covered, decided (R-2, AC-1a): the A1 certificate, payroll's spreadsheet import and the NF-e XML preview stay single requests. Their screens do not change, except for the text of a failed single request (T42, below).
- Everything in the app that is not one of those goes in parts once its route is released: S1 now (contract, partner contract and service contract copies, finance documents, the payroll PDF, `/anexar`), S2 (observations) since 2026-12-31, and S3 (fiscal files) later. Until a route is released its screen keeps today's single request and today's texts, except for the text of a failed single request (T42, below).

## Flow of one file

```mermaid
stateDiagram-v2
    [*] --> Refused: checked on the device (type, size, empty)
    [*] --> Preparing: photo reduction / SHA-256 of the file
    Preparing --> Waiting: queue (2 files at once) or 100 MB room
    Waiting --> Checking: opens the upload (POST /uploads)
    Checking --> Refused: open refused (type, size, permission, limit)
    Checking --> Sending: part 1 accepted (progress shown from here)
    Checking --> Failed: 429 budget / 5xx
    Sending --> Retrying: part failed (1 s, 3 s, 9 s)
    Retrying --> Sending: part accepted
    Retrying --> Interrupted: 3 retries failed
    Sending --> Offline: browser offline
    Offline --> Sending: connection back (automatic)
    Interrupted --> Retrying: Tentar de novo
    Sending --> Attaching: last part accepted
    Attaching --> Done: record route answers 2xx
    Attaching --> Failed: corrupt / expired / record refuses
    Failed --> Preparing: Enviar de novo (from zero)
    Sending --> Canceled: Cancelar envio (DELETE /uploads/id)
    Interrupted --> Canceled: Cancelar envio
    Done --> [*]
    Refused --> [*]
    Canceled --> [*]
```

Names of the states on screen (words, never the English): Preparando, Aguardando, Conferindo o arquivo, Enviando, Tentando de novo, Sem internet, Envio interrompido, Anexando, Enviado, Não enviado, Recusado, Cancelado. Each has an icon and words; color is never the only signal.

### Step by step (what the API sees)

| # | Screen does | API |
|---|---|---|
| 1 | Checks on the device (extension and type, size against the route's limit, empty file). Refused: row "Recusado", nothing sent | none |
| 2 | Photo: reduced on the device (6.17). The file's SHA-256 is computed in the browser, "Conferindo o arquivo…" | none |
| 3 | Waits its turn: at most 2 files at once, and the room of the 100 MB (see "Several files") | none |
| 4 | Opens the upload. A 200 with parts already received is **the resume** (below) | `POST /uploads` (`app_upload_open`) |
| 5 | Sends part 1 alone and waits for its answer. Still "Conferindo o arquivo…", **no percentage yet**: a refused file never shows progress | `PUT /uploads/{id}/parts/1` |
| 6 | Sends the other parts 2 at a time; progress counts the parts stored | `PUT /uploads/{id}/parts/{n}` |
| 7 | "Anexando…": calls the record's usual route with `upload_id` and `file_name` instead of the file (the same `Idempotency-Key`, fields and checks as today) | the host's route (e.g. `POST /contracts/{id}/attachments`) |
| 8 | "Enviado" and the host's own success (toast, list read again) | none |
| – | "Cancelar envio" | `DELETE /uploads/{id}` (`app_upload_cancel`) |

## Layout

The row is one component, `UploadFileRow`, placed by the host: in the queue of a sheet (several files), or alone inside a dialog or form (one file). Anatomy, states and sizes are in `upload-file-row.md`. Here, the three placements:

**A. Queue in a sheet (contract copies, observations): several files**

```
+--------------------------------------------------------+
| Adicionar vias assinadas                          [x]  |
| Vias: 3 de 10                                          |
| (!) 1 arquivo não foi enviado. Veja abaixo.            |   Alert warning, role=alert, once
|                                                        |
| PDF 1  contrato-004-assinado.pdf                       |
|   [########----------]  60%    4,2 de 7,0 MB           |
|   Pode ser continuado até 27/11 às 14:30.              |
|   [ Cancelar envio ]                                   |
|--------------------------------------------------------|
| Foto 1  foto-contrato.jpg                              |
|   Aguardando os envios anteriores terminarem           |
|--------------------------------------------------------|
| PDF 2                                                  |
|   (!) Envio interrompido em 35%.                       |
|   Seus dados já enviados ficam guardados. ...          |
|   [ Tentar de novo ] [ Cancelar envio ]               |
|                                                        |
| Mantenha esta tela aberta até terminar.                |
|                                          [ Cancelar ]  |
+--------------------------------------------------------+
```

**B. One file inside a form dialog (finance document, replace, payroll PDF)**: block 1 "Arquivo" of `AttachDocumentDialog` turns into the row once "Anexar" is pressed; fields stay visible and disabled above or below (see "Host screens").

**C. Settlement dialog's "Comprovante"**: the existing result view of `document-attachments.md` 5 is reused; the interrupted text of this spec goes in its `Alert`.

## Resume (Q-4, AC-10 to AC-13)

Two situations, and the screen treats both with the same words.

1. **The page is still open** (the connection dropped, the laptop slept): the `File` is in memory. The row goes to "Envio interrompido" (or "Sem internet" while the browser says it is offline) and **continues by itself when the connection comes back**; "Tentar de novo" does it by hand. No need to choose the file again.
2. **The page was closed, reloaded or the computer restarted:** the row is gone and the form is as new (typed fields of a form are not kept, 6.20; the file is never kept). The member opens the same record, **chooses the same file again** and the row says, as soon as the open answers 200 with parts already received:

   `Continuando o envio de contrato-004-assinado.pdf de onde parou (60%).`

   The bar starts at 60%, announced once (polite). Only the missing parts go. The same text is used on the first line of the row (it replaces "Conferindo o arquivo…") and stays as the muted info line while the file sends.

- **Same file = same bytes** (AC-11): the screen computes the SHA-256 and the API decides. A file with the same name and other content, or another file, is just a new upload from 0%: no message, nothing to explain.
- **The open's 200 with nothing received** (`received` empty: the upload was opened, no part arrived, the 1 h is still running): it is a new upload for the screen, no T6 line and no percentage; part 1 goes as always.
- **After the window** (AC-13): choosing the file starts from zero with no error; the screen cannot tell, so it says nothing.
- **Only the same member, company and record** resume (AC-12): the screen never offers a resume across them; the API answers as if it were new.
- **An upload already complete** (the 200 says every part is stored, `state: complete`): the row skips to "Anexando…" with no progress.
- **Another tab is attaching it** (`upload_in_use`, 409): "Este arquivo já está sendo anexado. Aguarde um instante." as the row's line; the screen retries by itself after 5 s, up to 3 times, then "Não enviado" with "Tentar de novo".

**What the member needs to know, and where it is said:** closing the page is safe; choosing the same file continues; the deadline. It is said in the interrupted text and in the muted deadline line, not in a tutorial.

### The deadline (R-1, AC-9)

- The API's `expires_at` after part 1 is **24 h from the opening** (ADR 0029 D4: part 1 moves it from the opening plus 1 h to the opening plus 24 h, and it never moves again, so the date shown never changes). Before part 1 is accepted it is only 1 h and **is not shown** (it would be wrong to promise 1 h, and untrue to promise 24 h). On a resume, the open's 200 already carries the 24 h date, and the line shows at once. **The date is from the first opening, not from the resume:** choosing the file again does not give 24 new hours.
- Muted line `text-xs` under the progress, from the moment part 1 passed, only for a file of **more than one part** (a one-part file ends in about a second): **"Pode ser continuado até 27/11 às 14:30."**
- In "Envio interrompido" the same date goes inside the sentence (see texts), not as a second line.
- Format `dd/MM às HH:mm` in `America/Sao_Paulo` (7.4 gets this short form as a documented exception: the deadline is always less than 24 h away, so the year says nothing). If the day is today or tomorrow it still reads as the date, never "hoje" or "amanhã" (one form, no "há").
- Once the row is "Enviado" or "Cancelado", the line is gone.

## Cancel (AC-8)

- **"Cancelar envio"** (`ghost` `sm`, `X` icon, 44 px on phones) is on every row in Enviando, Tentando de novo, Sem internet, Envio interrompido and Aguardando-with-session. It is **not drawn in "Anexando…"** (the API answers 409 `upload_in_use` while the record's route holds the file; the row says "Anexando…" and ends by itself).
- **Confirmation only when it costs something:** if the file has **2 or more parts stored**, a `ConfirmDialog` `simple` opens: title "Cancelar o envio?", body "O que já foi enviado de {nome} será descartado e o arquivo não será anexado.", buttons "Voltar" (default focus) and "Cancelar envio" (`destructive`). With fewer parts nothing is lost worth a question: it cancels at once.
- On confirm: the row shows "Cancelando…" (`Spinner`), calls `DELETE /uploads/{id}` (204), then the row leaves the list; polite status "Envio cancelado." Focus goes to the next row's first button, else to the add button.
- If the `DELETE` fails (network): the row still leaves, the in-flight parts are aborted, and the screen tries the `DELETE` once more silently. The API's expiry cleans up anyway. The member is not told (nothing they can do); the 100 MB room comes back when the upload expires.
- **"Remover da lista"** (rows that failed or were refused) is different from "Cancelar envio": it only takes the row off the screen. For a row in "Envio interrompido" it is **not offered**; the choices are "Tentar de novo" and "Cancelar envio", because leaving the unfinished file in the server without saying is what the next paragraph handles.
- **Leaving the host (closing the sheet or dialog) with an interrupted row:** `ConfirmDialog` `simple`, title "Sair sem terminar o envio?", body "{nome} fica guardado até 27/11 às 14:30. Para continuar, abra esta tela de novo e escolha o mesmo arquivo.", buttons "Voltar" (default) and "Sair desta tela". "Sair desta tela" does not call the API. While a file is in Enviando, Tentando de novo, Sem internet, Aguardando or Anexando, the existing rule holds: the buttons that leave are disabled with "Aguarde o envio terminar." and the browser's own warning shows on closing the tab; the only way out is "Cancelar envio" on the row.

## Retry (AC-9, AC-17)

| Failure | Rule |
|---|---|
| A part: network error, timeout, 5xx, 503 `busy` | retried by the screen after 1 s, 3 s, 9 s; each wait is silent, the row shows "Tentando de novo… (1 de 3)" |
| A part: 422 on `part` (digest differs: the part was damaged on the way) | same retries |
| `online` event after a drop | resumes at once, retries counter reset, polite status "Conexão de volta. Continuando o envio." |
| Page back from the background (phone) | one automatic retry when the page becomes visible again, then the normal rules |
| Retries run out | row "Envio interrompido em N%" (below): the parts already received stay; nothing is lost |
| "Tentar de novo" pressed | the counter starts again (3 more tries); focus goes to the row's "Cancelar envio" |
| The final call to the record's route: 503 `busy` | tried again by itself after 5 s, up to 3 times (the rule already used by the tasks and contract screens), then the row "Não enviado. Muitos arquivos sendo enviados agora. Tente novamente em instantes." with "Tentar de novo" (which only repeats the final call; the parts are already there) |
| The final call: a real refusal (permission, record removed, limit reached meanwhile, duplicate) | the host's usual message and controls (AC-6, AC-7); the stored file stays resumable for 24 h but the screen does not mention it (an observation's file is canceled instead, so it holds no room: `screens/tasks/attachments.md`) |

## Several files (AC-21)

- **Queue:** 2 files at a time (an observation's photos and videos, one at a time), in the order chosen, each file's parts 2 at a time. The server's limit per person is 4 parts in flight, which is exactly this. A third file shows "Aguardando".
- **One file's failure never stops another's.** The host's usual `Alert` (warning) above the queue says "{n} arquivo(s) não foram enviados. Reenvie ou remova da lista." and also counts interrupted ones: "{n} arquivo(s) com envio interrompido. Tente de novo ou cancele."
- **100 MB room, kept by the screen so the member rarely meets the error:** the screen sums the declared sizes of its own files that are open and not done, and does **not open** a file whose size would pass 100 MB; it stays "Aguardando os envios anteriores terminarem" and opens when another file of this page completes or is canceled. A file that starts from zero ("Enviar de novo") has no upload open yet, so it holds no room while it waits: two big files never wait for each other. That is not an error and not a retry. A file alone above 100 MB cannot exist (the largest limit is 60 MB). This matters in S2: two videos of 60 MB are never in flight together, so they go one after the other.
- **Another tab, device or company** may hold the rest of the 100 MB. That arrives as 429 `upload_budget` (below); the screen cannot see it before.
- **"Cancelar envio" frees the room at once** (ADR 0029 Delta 3), as completing a file does. After an expiry it comes back when the cleanup runs, up to about 7 minutes: a file opened meanwhile may meet 429 `upload_budget`, and shows T24 and T25 with "Tentar de novo". The screen does not hide this by waiting silently.
- **On an observation** the screen lists the person's stopped uploads at that refusal and offers to cancel them (`screens/tasks/attachments.md`, Stopped uploads).
- **Summary:** under the heading, a muted line "{n} de {total} arquivos enviados", drawn from two files on (polite status at each file that ends, never at each percent; for one file, "1 de 1 arquivo enviado.").
- **Leaving:** the sheet's rules of `contract-signed-copies.md` hold; the interrupted-row exit above is added.

## Errors

The API stays the authority; the screen shows the API's `message` when the table says "API", and the words below when the OpenAPI marks its text as provisional (ADR 0029's fragment: "error texts are provisional"). **The provisional ones are replaced by the words below and chosen by `code`, never by the API's text**: `upload_expired` ("O envio expirou. Selecione o arquivo de novo."), `conflict` ("Esta parte já foi recebida com outro conteúdo. Selecione…"), the claim's `not_found`, `invalid` on `upload_id`, and `upload_incomplete`. The API's "Selecione" becomes "Envie" here because the file is still in memory on the page (the member sends again, not chooses), except where the page was closed (then it is "escolha"). Every error is **on the file's row**, never a modal, and never touches another row. "Recusado" = refused at once, nothing to retry; "Não enviado" = can be tried again.

| When | Code | The row says | Controls |
|---|---|---|---|
| Open or part 1: type not accepted (read from the bytes) | 422 `invalid`, `file` | the consumer's own text, e.g. "Envie o contrato assinado em PDF ou foto (JPG, PNG ou WEBP)." (API) | state **Recusado**: "Remover da lista" |
| Open: declared size over the route's limit | 422 `invalid`, `size_bytes` | the consumer's text, e.g. "O arquivo passa de 20 MB." (API) | Recusado: "Remover da lista" |
| Part 1: type's own limit (a photo over 10 MB) | 422 `invalid`, `file` | e.g. "A foto passa de 10 MB." (API) | Recusado |
| Open: record refuses (permission, record gone, 10-file limit, reversed settlement) | 403, 404, 422 (consumer's codes) | the host's usual message ("Você não pode anexar arquivos a este contrato.", "Este contrato já tem 10 arquivos.") | the host's controls: "Remover da lista" |
| Open: 100 MB in flight | 429 `upload_budget` | **"Você já tem 100 MB de arquivos sendo enviados. Termine ou cancele um envio e tente de novo."** and a second muted line "Envios de outras companhias e de outros aparelhos também contam." | state **Não enviado**: "Tentar de novo", "Remover da lista". If a file of this same page is still sending, the row instead returns to "Aguardando os envios anteriores terminarem" and tries when it ends (no error shown) |
| Open: too many opens | 429 `too_many_requests` | "Muitas tentativas. Tente novamente mais tarde." (API) | Não enviado: "Tentar de novo" (disabled for 60 s with the line "Aguarde um minuto."). On an observation the list waits and goes on by itself (T48) |
| Part, after 3 retries: server busy | 503 `busy` | "Envio interrompido em N%." plus the API's busy sentence (the same one the media limiter already sends, so one text in the app) "Muitos arquivos sendo enviados agora. Tente novamente em instantes." | Envio interrompido: "Tentar de novo", "Cancelar envio" |
| Part, after 3 retries: no network | network error | "Envio interrompido em N%." (below) | the same |
| Part: the upload is gone or expired (laptop slept past the window, the 1 h with no part) | 410 `upload_expired` | **"O envio expirou. Envie o arquivo de novo."** | Não enviado: **"Enviar de novo"** (from zero, new upload; the `File` is still in memory), "Remover da lista" |
| Part: session unknown | 404 `not_found` | "Este envio não existe mais. Envie o arquivo de novo." | same as expired |
| Part: stored with other content / raced | 409 `conflict` | "Não foi possível continuar este envio. Envie o arquivo de novo." | "Enviar de novo" (from zero) |
| Part: a part before part 1 passed | 409 `part_order` | never shown: a screen bug; the row falls back to "Enviar de novo" and the error is logged | – |
| "Anexando…": the whole file does not check | 422 `upload_corrupt` | **"Não foi possível conferir o arquivo. Envie de novo."** (API, AC-5) | Não enviado: "Enviar de novo" (from zero), "Remover da lista" |
| "Anexando…": the route says the file is not finished (parts missing, which the screen does not expect) | 409 `upload_incomplete` | none shown: the row goes back to "Conferindo o arquivo…", opens again (the answer lists the parts received), sends the missing ones and attaches again; if it happens twice, "Envio interrompido em N%." with "Tentar de novo" | the Envio interrompido controls |
| "Anexando…": the upload is gone or ended (404 or 410 on `upload_id`) | 404 `not_found`, 410 `upload_expired` | T28 or T29 | Não enviado: "Enviar de novo" (from zero), "Remover da lista" |
| "Anexando…": the upload is not what the route expects (another record) | 422 `invalid`, `upload_id` | "Este envio é de outro arquivo ou registro. Escolha o arquivo de novo." | Não enviado: "Remover da lista" |
| "Anexando…": the record's usual messages (duplicate, divergence, limit reached meanwhile, 403) | the host's | the host's (AC-6, AC-7) | the host's |
| 401 on any call | `unauthorized` | the app's session-ended flow (9); the typed data of the form stays as today; the interrupted file can be continued after signing in by choosing it again | – |

**Sentence of "Envio interrompido"** (replaces the AC-9 draft, which says "24 horas"; the deadline is a date):

> **Envio interrompido em 60%.**
> O que já foi enviado fica guardado. Toque em Tentar de novo. Se fechar a página, escolha o mesmo arquivo até 27/11 às 14:30 para continuar de onde parou.

At 0% (part 1 never passed): "Envio interrompido. Toque em Tentar de novo." with no deadline sentence (nothing is stored, nothing to continue; a part-1 retry opens a new upload).

**Offline** (the browser says `navigator.onLine` is false): "Sem internet. O envio continua quando a conexão voltar." with a `WifiOff` icon, no countdown, no retry counter; the bar stays at its value; "Cancelar envio" stays.

## States of the surface (the host's, with this behavior)

| State | What the user sees |
|---|---|
| Idle | the host's own empty or file button; nothing of this spec |
| Preparing | "Preparando…" (photo) then "Conferindo o arquivo…" with `Spinner` |
| Sending | the row with progress, MB and the deadline line |
| Retrying | the bar stays, the line "Tentando de novo (1 de 3)…" with `Spinner`; no alarm |
| Offline | "Sem internet…" |
| Interrupted | the `warning` row, two buttons |
| Attaching | "Anexando…" with `Spinner`, no cancel |
| Success | "Enviado" with `CheckCircle2`; the host's toast ("Via enviada.", "Documento anexado.") and its list read again; for one file the host closes the sheet/dialog as today |
| Error | per the table, on the row |
| No permission | decided at the open: the host's refusal on the row; a host without the attach right never draws the add control (as today) |
| Cancelling | "Cancelando…" |
| Loading the host | the host's own |

## Texts for approval (pt-BR)

All in one table so they can be approved at once. The ones marked **API** come from the API/spec and are not changed here.

**Approved by the PO, 2026-12-01** (`docs/product/reviews/2026-12-01-text-approvals.md` §2, policy `docs/ops/delivery-and-resources.md` §4): all SECONDARY, no MAIN text. T1–T23, T25, T27–T30, T32, T34–T41 and T43–T47 are approved, with the PO's corrections UC-1 (T8), UC-2 (T14 and the row states), UC-3 (T18), UC-4 (T23) and UC-5 (T25) applied. T24, T26, T31 and T33 are API texts; T42 was decided by the user (C25, 2026-11-27).

| Id | Where | Text |
|---|---|---|
| T1 | first line while the hash and part 1 run | Conferindo o arquivo… |
| T2 | waiting turn | Aguardando |
| T3 | waiting for room of 100 MB | Aguardando os envios anteriores terminarem |
| T4 | sending | Enviando… 60% |
| T5 | MB line | 4,2 de 7,0 MB |
| T6 | resume (AC-10) | Continuando o envio de contrato-004-assinado.pdf de onde parou (60%). |
| T7 | deadline line | Pode ser continuado até 27/11 às 14:30. |
| T8 | retrying | Tentando de novo (1 de 3)… |
| T9 | offline | Sem internet. O envio continua quando a conexão voltar. |
| T10 | interrupted, title | Envio interrompido em 60%. |
| T11 | interrupted, body | O que já foi enviado fica guardado. Toque em Tentar de novo. Se fechar a página, escolha o mesmo arquivo até 27/11 às 14:30 para continuar de onde parou. |
| T12 | interrupted at 0% | Envio interrompido. Toque em Tentar de novo. |
| T13 | attaching | Anexando… |
| T14 | done | Enviado |
| T15 | cancel button | Cancelar envio |
| T16 | cancel confirm title | Cancelar o envio? |
| T17 | cancel confirm body | O que já foi enviado de contrato-004-assinado.pdf será descartado e o arquivo não será anexado. |
| T18 | cancel confirm buttons | Voltar · Cancelar envio |
| T19 | canceling / canceled (status) | Cancelando… · Envio cancelado. |
| T20 | retry buttons | Tentar de novo (continues) · Enviar de novo (from zero) |
| T21 | leave with interrupted, title | Sair sem terminar o envio? |
| T22 | leave with interrupted, body | contrato-004-assinado.pdf fica guardado até 27/11 às 14:30. Para continuar, abra esta tela de novo e escolha o mesmo arquivo. |
| T23 | leave buttons | Voltar · Sair desta tela |
| T24 | budget 429 (API, spec AC-16) | Você já tem 100 MB de arquivos sendo enviados. Termine ou cancele um envio e tente de novo. |
| T25 | budget, second line | Envios de outras companhias e de outros aparelhos também contam. |
| T26 | too many opens (API) | Muitas tentativas. Tente novamente mais tarde. |
| T27 | wait to retry | Aguarde um minuto. |
| T28 | expired | O envio expirou. Envie o arquivo de novo. |
| T29 | session unknown | Este envio não existe mais. Envie o arquivo de novo. |
| T30 | conflict | Não foi possível continuar este envio. Envie o arquivo de novo. |
| T31 | corrupt (API) | Não foi possível conferir o arquivo. Envie de novo. |
| T32 | wrong record | Este envio é de outro arquivo ou registro. Escolha o arquivo de novo. |
| T33 | busy (API, the media limiter's text, ADR 0029 D6) | Muitos arquivos sendo enviados agora. Tente novamente em instantes. |
| T34 | in use | Este arquivo já está sendo anexado. Aguarde um instante. |
| T35 | phone, while sending | Mantenha esta tela aberta até terminar. |
| T36 | wait for the leaving buttons (existing) | Aguarde o envio terminar. |
| T37 | summary | 2 de 5 arquivos enviados |
| T38 | alert, some interrupted | 2 arquivos com envio interrompido. Tente de novo ou cancele. |
| T39 | polite, back online | Conexão de volta. Continuando o envio. |
| T40 | polite, ended file | 2 de 5 arquivos enviados. · 1 de 1 arquivo enviado. |
| T41 | alert, interruption (once) | O envio de contrato-004-assinado.pdf foi interrompido em 60%. Você pode tentar de novo. |
| T42 | a single-request upload fails by network or a cut (the A1 certificate, payroll's spreadsheet import, the NF-e XML preview, and a route not yet released); replaces the existing "Sem conexão com o servidor…" text only on those | O envio foi interrompido. Verifique a conexão e envie o arquivo de novo. |
| T43 | preparing a photo (before T1) | Preparando… |
| T44 | button of a failed or refused row | Remover da lista |
| T45 | name of the row's cancel button | Cancelar envio de {arquivo} |
| T46 | name of the row's continue button | Tentar de novo o envio de {arquivo} |
| T47 | name of the row's from-zero button | Enviar {arquivo} de novo |
| T48 | too many opens, a list that goes on by itself | Muitos arquivos enviados em pouco tempo. O envio continua sozinho assim que for possível. |

T42 changes ADR 0029 D8's proposed wording ("…selecione o arquivo de novo para continuar de onde parou"): a single request cannot continue where it stopped, so promising it would be false. It is a failed-upload message in the voice of the others, shown at the place each of those screens already shows its network error; those screens' own specs are not edited here (request to `frontend-dev`: one shared string).

Changes against the spec's proposals, for the user to see: T10/T11 replace AC-9's "...em até 24 horas..." by the **date** (R-1 asks the screen to show the deadline); T25 is added to AC-16's text; "%" has no space before it, as the rows of `screens/tasks/attachments.md` ("42%"), where the spec wrote "60 %".

## Accessibility

- **Live regions, three and no more per host:**
  1. One polite `role="status"` region, visually hidden, for: files added ("2 arquivos adicionados."), a file's end ("2 de 5 arquivos enviados."), "Conexão de volta. Continuando o envio.", "Envio cancelado.", the resume line T6 (once, at the open's answer), and T48 (once, when the list starts to wait). **Never the percentage.**
  2. One assertive `role="alert"` region for **needs your action**: T41 when a file ends as "Envio interrompido", and the final error of a file ("Não enviado…"). If several files are interrupted by the same drop, **one** alert for the batch: "3 envios foram interrompidos. Você pode tentar de novo." (not three).
  3. The host's toasts (6.8), unchanged.
- **Retrying is not announced** (it is silent for up to 13 s and resolves by itself). Offline is announced once, politely: T9 text, shortened to "Sem internet."
- **Each row** is a `li` with no `aria-label` of its own: the text is read in order (file name, state line, buttons). Each button is named with its file: "Cancelar envio de contrato-004-assinado.pdf", "Tentar de novo o envio de contrato-004-assinado.pdf". The `Progress` is `aria-hidden`; the percentage and "4,2 de 7,0 MB" are text (6.17 rule).
- **Focus:** pressing "Tentar de novo" moves focus to the same row's "Cancelar envio" (the pressed button disappears). Cancel confirmed: focus to the next row's first button, else the add button. The interrupted alert never moves focus. When a dialog opens (cancel, leave), focus is on "Voltar" (the safe option). The existing sheet rules for focus on open and close hold.
- **Keyboard:** every control is a button in the tab order; no gesture-only action; Esc closes the confirm dialogs only.
- **Contrast and signals:** Envio interrompido uses the `warning` token with `TriangleAlert`; Não enviado and Recusado use `text-destructive` with `AlertCircle`; Sem internet uses muted text with `WifiOff`; all 4.5:1 text, 3:1 icon in light and dark. Words carry every state.
- **Reduced motion:** the bar's width does not animate under `prefers-reduced-motion`; `Spinner` follows the system rule. No animation is required to understand a state.
- **Zoom and reflow:** the row wraps at 320 px and 400 %; no horizontal scroll; the deadline sentence wraps.
- **Time-based information:** the deadline is written as a date and time, never only as a countdown.

## Responsive

| Width | Behavior |
|---|---|
| 360 px | the row is a block: name line (truncated, full in `title`); full-width bar (8 px high); line "Enviando… 60%" left and "4,2 de 7,0 MB" right-aligned tabular on the next line (wraps under each other at 320); deadline line; buttons full width, 44 px, stacked with the primary on top ("Tentar de novo" over "Cancelar envio"). "Mantenha esta tela aberta até terminar." under the list while anything is sending. Sheet from the bottom with the sticky footer, the on-screen keyboard irrelevant here |
| 768–1279 | the row keeps the block; buttons in one line, right-aligned |
| ≥ 1280 | the same row, `max-w-3xl` inside its host; the dialog's and the sheet's widths are the host's |

Phone-specific, because the field user's screen turns off and the browser may pause the page: the screen asks for a **screen wake lock** while a file is sending, and while a list waits to go on by itself (T48), where the browser allows it (no message if it does not), and treats coming back to the page as the "one automatic retry" of the retry table. The member is told once, plainly, T35.

## Host screens (what each existing spec needs, as requests; none was edited)

| Host | Today | With parts |
|---|---|---|
| `screens/finance/contract-signed-copies.md` (contract signed copies; partner contract's notes `partner-contract.md`; service contract's signed copies `service-contract.md`, once #84 S1-F is integrated: AC-1b, `service_contract:update`, `GrainMerchant` only, so the add control is never drawn for a farm and the route has nothing to open) | queue of files, "Enviando… 42%", "Reenviar", 503 retry 5 s | `UploadFileRow` replaces its row; "Reenviar" becomes "Tentar de novo" (continues) / "Enviar de novo" (from zero); the "connection dropped" error text ("Não enviada. Sem conexão... nothing was stored") is replaced by the interrupted state, because something **is** stored now; the 503 `busy` rule keeps its 5 s only for the final call |
| `screens/finance/document-attachments.md` 3.1, 3.7 (`AttachDocumentDialog`, replace) | "Uploading": button "Enviando…", percent in words at every 10%, "Cancelar" aborts | block 1 becomes the row; the 10% sentence goes away (the row shows it); "Cancelar" in the footer still closes only when nothing is sending; "Cancelar envio" on the row cancels. Network failure `Alert` keeps the form and the file, and the row says "Envio interrompido". The leave guard "Descartar o documento?" is unchanged; for an interrupted file the T21 dialog is not shown (the dialog already asks) but its body adds "O envio fica guardado até {data}." |
| `screens/finance/document-attachments.md` 5 (Dar baixa, Comprovante) | second request, result view "O comprovante não foi enviado." | the result view's `Alert` reads "O envio do comprovante foi interrompido em {n}%. A baixa está salva." and its "Tentar enviar de novo" continues the same upload; Esc and X stay locked while the file sends |
| `screens/finance/assistant-attach.md` (`/anexar`) | per-file rows | `UploadFileRow` in its list; sticky bar "Anexar {n} arquivo(s)" stays the one confirmation; a reload of this page opens the same link: choosing the same files again continues |
| `screens/payroll/run.md` (accountant's PDF, 21 MB; confirm the exact host) | single file | the one-file placement (B) |
| `screens/tasks/attachments.md` (S2 photos and videos) | queue, rows | built (S2): `UploadFileRow` with these states; photos are reduced first, one file at a time; a file waits for the 100 MB room (see "Several files") |

## Acceptance criteria covered

AC-1 and AC-1a (every file in parts, no extra step), AC-1b (service contract, as the other contracts), AC-2 and AC-3 (refusals on the row before any progress; part 1 alone), AC-5 ("Anexando…", corrupt text), AC-6 and AC-7 (the host's messages at completion), AC-8 (progress, cancel), AC-9 (retries, interrupted text, deadline), AC-10 to AC-13 (resume by choosing the file again, deadline passed starts from zero), AC-14 and AC-15 (deadline shown from part 1; expired text), AC-16 (budget text), AC-17 (busy retried, upload not lost), AC-20 (the attach page uses the same rows), AC-21 (several files, one failure does not stop the others). No screen for AC-4, AC-18, AC-19, AC-22 to AC-24 (backend; AC-22 is the user's review of the 100 MB with S2).

## Open points

Decided and closed: the deadline is shown and counted from the opening (R-1); the A1 certificate and the spreadsheet import stay single requests (R-2); the single request goes away after 30 days unused (R-3, backend; no screen); the service contract's copies are in S1 (R-4).

Decided by the user: no hint after a reload and no "Pausar" button; T42 as written for failed single requests. Open, marked for S2 (AC-22): the 100 MB in flight per person with videos is decided with the user before S2 ships.
