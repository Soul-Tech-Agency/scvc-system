# UploadFileRow (the row of a file being sent in parts)

**Not a screen:** a shared component that every host of `chunked-upload.md` places. It replaces the feature-local rows of `screens/tasks/attachments.md` ("The state of a file") and `screens/finance/contract-signed-copies.md`, and is the "`FileUploadProgress`" shared candidate listed in `screens/finance/document-attachments.md` 11. Behavior, texts and errors are in `chunked-upload.md`; this file is the anatomy, props and states of the one row. · **Users:** every member that sends a file · **Phone-first at 360 px**, light and dark

## Anatomy

```
Desktop / tablet (one row, li)
+------------------------------------------------------------------------+
| [icon]  contrato-004-assinado.pdf                                      |
|         PDF · 7,0 MB                                                   |
|         [##########-----------]  60%         4,2 de 7,0 MB             |
|         Pode ser continuado até 27/11 às 14:30.                        |
|                                              [ Cancelar envio ]       |
+------------------------------------------------------------------------+

Phone 360 px
+------------------------------------+
| [icon] contrato-004-assinado.p…    |
| PDF · 7,0 MB                       |
| [##########----------------]       |
| Enviando… 60%      4,2 de 7,0 MB   |
| Pode ser continuado até 27/11 às   |
| 14:30.                             |
| [      Cancelar envio           ]  |  44 px, full width
+------------------------------------+
```

1. **Leading icon (24 px):** the state's icon (below); a photo or PDF tile is the host's (the contract copies keep their 56 px preview tile **before** the row, the row does not own it).
2. **Name:** what the host decides: the real file name (finance documents, `/anexar`, the payroll PDF) or "PDF 1" / "Foto 1" (contract copies, observations; the device's name is never shown there). `font-medium`, truncated with `title` and, when it is the real name, `wrap-anywhere`.
3. **Meta line (muted):** type and size with `FileSize`: "PDF · 7,0 MB".
4. **Progress block** only from the first part accepted (never before): `Progress` (`aria-hidden`, 8 px, `bg-primary` on `bg-muted`), the words "Enviando… 60%" and "4,2 de 7,0 MB" (`tabular-nums`, right-aligned; the MB uses `FileSize`'s decimal comma and unit). The percentage never goes back while the row is alive: a part that is retried does not lower the bar.
5. **State line** (words, one line, may wrap): the table below.
6. **Deadline line** (muted `text-xs`): "Pode ser continuado até 27/11 às 14:30.", for a file of more than one part, from part 1 accepted until the row ends.
7. **Buttons:** the state's controls, `sm` on desktop, 44 px full width on phones, stacked with the primary action first.

## Props (for `frontend-dev`)

| Prop | Meaning |
|---|---|
| `name` | what to show as the file's name |
| `kind` | `pdf`, `photo`, `video`, `xml`, `zip`: icon and meta word |
| `sizeBytes` | declared size |
| `status` | one of the states below |
| `receivedBytes` | bytes in the parts stored (drives the bar and the MB line) |
| `partsReceived` | decides the cancel confirmation (2 or more) |
| `expiresAt` | the API's `expires_at`, shown only when `partsTotal > 1` and part 1 passed |
| `retry` | `{ attempt, of }` for "Tentando de novo (1 de 3)…" |
| `resumedFrom` | percent when the open answered 200 with parts, for T6 |
| `message` | the text of Recusada, Não enviada or Envio interrompido |
| `onRetry`, `onRestart`, `onCancel`, `onRemove` | "Tentar de novo" (continue), "Enviar de novo" (from zero), "Cancelar envio", "Remover da lista" |

The row never calls the API; the helper `uploadInParts` (ADR 0029 D8) and the host's queue do, and tell the row what to show. The row is presentational with its own live-text rules.

## States

| `status` | Icon | State line | Bar | Buttons |
|---|---|---|---|---|
| `preparing` | `Spinner` | "Preparando…" (photo) or "Conferindo o arquivo…" | none | none |
| `waiting` | `Clock` | "Aguardando" · "Aguardando os envios anteriores terminarem" | none | "Cancelar envio" only if an upload is already open; otherwise "Remover da lista" |
| `checking` (open + part 1) | `Spinner` | "Conferindo o arquivo…" | none (**no percentage until part 1 passes**) | "Cancelar envio" |
| `sending` | `Upload` | "Enviando… 60%" + MB line; when resumed, first the T6 line | yes | "Cancelar envio" |
| `retrying` | `Spinner` | "Falhou. Tentando de novo (1 de 3)…" | frozen | "Cancelar envio" |
| `offline` | `WifiOff` | "Sem internet. O envio continua quando a conexão voltar." | frozen | "Cancelar envio" |
| `interrupted` | `TriangleAlert`, `warning` token | the T10 + T11 text (deadline inside the sentence), or T12 at 0% | frozen at the stored value | **"Tentar de novo"** (`default`), "Cancelar envio" (`outline`) |
| `attaching` | `Spinner` | "Anexando…" | full | none |
| `done` | `CheckCircle2`, `success` token | "Enviada" | none | none |
| `failed` | `AlertCircle`, `text-destructive` | "Não enviada. {message}" | none | the table of errors: "Tentar de novo" or "Enviar de novo", and "Remover da lista" |
| `refused` | `AlertCircle`, `text-destructive` | the consumer's message | none | "Remover da lista" |
| `canceling` | `Spinner` | "Cancelando…" | none | none |

- **A block of buttons never mixes the two retries:** "Tentar de novo" appears when something stored can be continued (interrupted, 429 budget, 503 on the final call); "Enviar de novo" when it must start from zero (expired, corrupt, conflict). Only one of them is drawn.
- **Done rows** leave the list when the host does (the sheet closes), or stay "Enviada" while others are still going; they have no controls.
- **Disabled-with-reason:** "Tentar de novo" for too many opens is disabled for 60 s with the visible line "Aguarde um minuto.".

## Live text (what is announced)

Detailed in `chunked-upload.md` Accessibility. For the component: the row writes **no** live region itself. It exposes its state text; the **queue** (`UploadQueue`) owns the one polite region and the one assertive region, so a batch of rows cannot make a storm.

## Dark and tokens

Only semantic tokens: `primary` for the bar, `muted` for its track and the meta lines, `warning`, `destructive` and `success` for the icons with their words. No new token. The bar's track must be 3:1 against the card in both themes (`tokens-color.md`).

## Responsive and touch

Phone: buttons 44 px full width, the MB line under the percentage, the deadline wraps. At 320 px and 400 % zoom nothing scrolls sideways. Rows are not tap targets; only the buttons are.

## Acceptance

The row shows, for each of the 11 states, an icon and words (never color alone); the percentage is absent before part 1 passes; the bar never goes backwards; the deadline is absent for one-part files and after the row ends; "Cancelar envio" is absent in `attaching`; the two retry buttons are never drawn together; every button is named with its file.
