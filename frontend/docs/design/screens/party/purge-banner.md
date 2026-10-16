# Aviso de companhia a ser apagada

**Route:** none: a banner in the shell's banner slot (`design-system.md` 3.4), on every page of the App layout while a purge is scheduled · **Users:** every member of the company sees it; only the owners have the button to cancel · **Permission:** none to see it (every member); owner only to cancel · **Company kinds:** farm and grain merchant

Rules: `backend/crates/party/docs/companies-and-members.md` (Company get), `backend/crates/party/docs/company-purge.md` (Purging a company, steps 3 and 4), `backend/crates/notification/CLAUDE.md` (Templates `CompanyPurgeScheduled`, `CompanyPurgeCanceled`). Feature: `docs/product/features/company-data-export.md` (AC-5, AC-6, AC-9). Patterns: `design-system.md` 3.4, 6.5, 6.8, 8.

## Purpose

For 24 hours after the owner confirms, the company works as usual, and **every member must know that it will be erased**: a farm manager registering the harvest's inputs, a clerk typing a purchase. The banner says it on every page, with the date and time, and gives the owners a button to cancel. The page `company-purge.md` is where the request is made; this is how the rest of the company learns about it.

It also covers the moment the 24 hours end, when the company leaves the person's hands in the middle of a page.

## The banner

```
+------------------------------------------------------------------------------+
| (!) Esta companhia será apagada em 15/10/2026 às 14:30.  [Cancelar o pedido] |
+------------------------------------------------------------------------------+
```

An `Alert` (`warning`, `role="status"`, icon `TriangleAlert`) with one sentence and, for an owner, one action, as 3.4 says. Second in the stack (after the connection banner, before the certificate's).

| Who | Sentence | Action |
|---|---|---|
| Every member | "Esta companhia será apagada em {dd/mm/aaaa} às {HH:mm}." (the module's own words) | none |
| An owner | the same sentence | "Cancelar o pedido" (`outline`, `sm`): opens the confirmation below |

- **It cannot be dismissed.** It goes away when the purge is canceled (by an owner, or by the system when whoever asked is no longer an owner at the end of the 24 hours).
- The date and time are the request's `purge_at`, in Brasília time. The banner shows no countdown: dates only (7.4).
- A member who is not an owner has no button and no hint of who can cancel; the banner is a notice, and the owners were told by e-mail and WhatsApp.
- It is drawn in the App layout only. A removed company has no banner: nobody is using it (`removed-companies.md`).

## Where the data comes from

`GET /company` (`party_company_get`) returns the scheduled request as `purge: { status: "scheduled", purge_at, requested_by, requested_by_name }`, and `purge: null` when there is none, or it is awaiting its code or canceled (an active company never shows `exporting`: the company is removed when the purge starts). The banner needs only `purge.status` and `purge.purge_at`. The shape is the API's as built (Q55 answered) and is in `openapi.json`. The shell already asks for the company; the banner reads it from the same query and adds no request of its own. The company is refreshed when the window regains focus and after any cancel, so a cancel by another owner makes the banner disappear on the next focus.

## Cancelar o pedido (`ConfirmDialog`, `simple`)

```
+--------------------------------------------------------------+
| Cancelar o pedido para apagar a companhia?                   |
| Nada será apagado e a companhia continua como está. Os       |
| donos são avisados do cancelamento.                          |
|                                                              |
|                      [ Voltar ] [ Cancelar pedido ]          |
+--------------------------------------------------------------+
```

- Because the action is named "Cancelar pedido", the dismiss button is "Voltar" (6.5). The confirm is `default` (it undoes the destructive request; it is not destructive itself); pending "Cancelando…", both buttons disabled.
- **Success:** toast "Pedido cancelado."; the company is read again, and the banner and the "Apagar a companhia" block of `/companhia` go away.
- **Error:** the dialog stays open and the API's message is a toast (section 9). If the 24 hours passed in the meantime, the company is already removed and the cancel is refused (403 or 404, since the active company is gone; `purge_not_cancelable` is the code of the removed-company route, `removed-companies.md`); after the toast the company is read again, so the banner or the dialog "A companhia saiu do ar" takes over. A 404 because another owner canceled first is an info toast, "Esse pedido já tinha sido cancelado.", and the banner goes away.
- Call: `POST /company/purge/cancel` (`party_company_cancel_purge`; any owner, not only the one who asked; it also cancels a request still awaiting its code). The answer is the request, `canceled`, with `canceled_by`. The route is in `openapi.json`.

## When the 24 hours end

The system starts the purge on a one-minute job: the company is removed (nobody opens it, its integration keys are revoked) and `data_export` builds the .zip. The person may be in the middle of a page. The banner handles it so that nobody sees a confusing "Sem permissão".

```mermaid
flowchart TD
    A["Banner visível, purge_at no futuro"] --> B["Chega purge_at"]
    B --> C["A cada 20 s, até 10 vezes: GET /company"]
    C -->|"200 sem purge_at"| D["O pedido foi cancelado: o banner some; aviso 'O pedido para apagar a companhia foi cancelado.'"]
    C -->|"200 com purge_at"| C
    C -->|"403 ou 404"| E["Diálogo: A companhia saiu do ar"]
    E -->|"Escolher outra companhia"| F["limpa a companhia ativa e o cache; vai para /companhias"]
```

1. The banner sets a timer for `purge_at`. When it passes, the shell asks `GET /company` every 20 seconds, up to 10 times (about 3 minutes).
2. **The company is gone** (403 or 404 to that call, or it is no longer in `GET /companies`): an `AlertDialog` that closes only by its button: title "A companhia saiu do ar", text "O prazo de 24 horas terminou. Ninguém mais abre esta companhia. Os dados vão para o dono que pediu, em um arquivo .zip.", button "Escolher outra companhia", which clears the active company and the cache and goes to `/companhias`. The same dialog opens if any other call of the page answers 403 or 404 for the company while this banner was showing.
3. **The request was canceled** (the company answers with no `purge_at`): the banner goes away and a polite status says "O pedido para apagar a companhia foi cancelado." No dialog: nothing changed for the person.
4. After 10 tries with the company still answering with a `purge_at` in the past, the shell stops asking and keeps the banner; the next focus or navigation asks again.

The 403 or 404 is read as "the company went away" only while a scheduled banner had been drawn; at any other time it is the normal `ForbiddenState` (section 9).

## States and texts

| State | What the user sees |
|---|---|
| No purge scheduled | nothing (the slot takes no space) |
| Scheduled, a member | the banner with the sentence |
| Scheduled, an owner | the banner with the sentence and "Cancelar o pedido" |
| Canceling | the dialog's "Cancelando…" |
| Canceled (here or by another owner) | the banner leaves; toast "Pedido cancelado." where the person canceled; the polite status elsewhere |
| After `purge_at`, the company gone | the dialog "A companhia saiu do ar" |
| Network failure on the cancel | `Alert` destructive inside the dialog (a network failure keeps its message on the dialog, section 9): "Sem conexão com o servidor. Confira a internet e tente de novo." |

## Responsive

360 px: the sentence wraps to two lines at most, and the button is full width under it at 44 px. The cancel dialog is full width with a stacked footer.

## Accessibility

- `role="status"`: the banner is announced politely when it appears and when it disappears; it is not announced again on each page change. The sentence has the date in text; the icon and the word "apagada" carry the meaning, not the color.
- The button's accessible name is "Cancelar o pedido para apagar a companhia". The dialog returns focus to the button, or to the page heading when the button is gone.
- The "A companhia saiu do ar" dialog is an `alertdialog` with a title and description, focus on its only button.

## Acceptance criteria covered

From `docs/product/features/company-data-export.md`:

| AC | Where |
|---|---|
| AC-5 (company `get` returns `purge_at`; every member keeps working) | the banner reads it; nothing else is blocked |
| AC-6 (any owner cancels within the 24 hours; every owner is told; nothing is deleted) | "Cancelar o pedido"; the owners are told by the system |
| AC-8 (whoever asked is no longer an owner at the end: the request is canceled) | the banner disappears with the polite status |
| AC-9 (after 24 hours the company disappears from every member's list and cannot be canceled anymore) | the dialog "A companhia saiu do ar"; the refusal of a late cancel |
| AC-3, AC-4, AC-7, AC-10 to AC-16 | `company-purge.md`, the system, and `screens/data_export/company-exports.md` |

## Open points

- The names `purge.purge_at`, `purge.requested_by`, and `purge.requested_by_name` in `GET /company` are the API's as built (Q55 answered).
- The banner counts the time with the device's clock; a wrong clock moves the moment the shell starts asking. The server decides when the company goes away, and the polling covers the difference.
- The banner does not say who asked (one sentence, as the module words it). The page `company-purge.md` shows it to the owners.
