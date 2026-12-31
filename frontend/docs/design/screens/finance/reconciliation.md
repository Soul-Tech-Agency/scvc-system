# Conciliação de uma conta num mês

**Route:** `/financeiro/fechamento/{aaaa-mm}/{conta_id}` · **Layout:** App · **Users:** the finance clerk (uploads, matches), the owner (also closes and reopens) · **Permission to open:** the owner, or a member with `bank_statement:reconcile` (read and match) **and** `transaction:read` **and** `account:read` (the system side shows lançamentos and balances; ADR 0045 R2.9 F1); `bank_statement:create` alone uploads but does not open the page (see "Upload without the full permissions" below); `account:read` alone sees the state in `period-close-month.md`, not the lines. A member who has `bank_statement:reconcile` but lacks `transaction:read` or `account:read` gets `ForbiddenState` with the text "Para conciliar, você também precisa ver lançamentos e contas. Peça a um dono da companhia." · **Company kinds:** farm and grain merchant · Desktop first, usable at 360 px

Rules: `backend/crates/finance/docs/period-close.md` (Statement, Reconciliation, Accounts without a statement, Close per account). Feature: `docs/product/features/period-close.md`, slice 1, AC-1 to AC-19, AC-32, AC-35. Patterns: 6.1, 6.6, 6.9, 6.17 (`FileInput`), 6.22 (sticky bar), 6.28, 7.1, 7.4, 8. Dialogs: `period-close-dialogs.md`. "Lançar": `docs/product/features/post-from-statement.md` (#177). Routes and fields are proposed. All texts of this screen are approved (2026-12-15 and 2026-12-16; the texts added from ADR 0045 R7 and R8 on 2026-12-19, by the Maestro under the user's delegation).

## Purpose

For one account and one month: compare what the bank says with what the system recorded, fix the differences, and close. The page has two modes, chosen by the account's setting:

- **Com extrato:** upload the OFX, see the three lists, match by hand what the system could not, make the balances equal, close.
- **Sem extrato** (cash, card, virtual accounts): no lists to match; the owner types the counted balance; the page shows the account's movements of the month for reference and closes when the balance is equal.

## Layout: com extrato

```
+--------------------------------------------------------------------------------------+
| Fechamento > novembro de 2026 > Sicredi Principal                                    |
| Sicredi Principal · novembro de 2026  [Aberta]                [ Substituir extrato ] |
| Extrato enviado em 03/12/2026 por Ana · 128 lançamentos        [ Fechar Sicredi ... ]|
|                                          Ainda há 3 diferenças. (or "Falta o dono")   |
| +----------------------+ +----------------------+ +----------------------+           |
| | Saldo do extrato em  | | Saldo do sistema em  | | Diferença            |           |
| | 30/11/2026           | | 30/11/2026           | |   R$ 1.200,00        |           |
| | R$ 118.800,00        | | R$ 120.000,00        | |   (!) Não bate       |           |
| +----------------------+ +----------------------+ +----------------------+           |
|                                                                                      |
| No extrato, falta no sistema (2 · −R$ 1.238,00)  | No sistema, falta no extrato (1 ...|
| [ ] 12/11 TARIFA PACOTE        −R$ 38,00         | [ ] 10/11 Transferência p/ Caixa   |
|     [ Lançar ]                                   |      Transferência · Caixa da bal. |
| [x] 12/11 PIX RECEBIDO JOSE    +R$ 1.200,00      |                    −R$ 5.000,00    |
|     Sugestão: 2 lançamentos [ Ver ]              |                                    |
|     [ Lançar ]                                   |                                    |
|                                                                                      |
| ---- Conciliar: extrato R$ 1.200,00 · sistema R$ 1.200,00 ------- [ Conciliar ] ---- |
|                                                                                      |
| v Conciliados (125 · R$ 31.400,00)     (Collapsible, closed when there are differences)|
+--------------------------------------------------------------------------------------+
```

Regions: header (title, state badge, statement line, actions); the three figures; the two "falta" lists side by side with a sticky match bar; "Conciliados" collapsible. Widths: two panes from 1024 px; below, the `ToggleGroup` described in Responsive.

**Header.**
- Title: "{conta} · {mês por extenso}" with the account badge (6.28). Breadcrumb: Fechamento > month > account.
- Statement line: "Extrato enviado em {dd/mm/aaaa} por {nome} · {n} lançamentos" (singular: "· 1 lançamento"). Memos are not repeated here.
- Buttons: "Enviar extrato" (`default`, `Upload`) when there is none, or "Substituir extrato" (`outline`, `Upload`) when there is one and the account is open (`bank_statement:create`); hidden when closed. The month's primary button is "Fechar {conta} em {mm/aaaa}" (owner only, `default`, `Lock`): the screen has one primary: "Enviar extrato" while there is no statement, then "Fechar…" (the upload turns `outline`).
- Under the close button, a visible reason line when it is disabled (AC-11): "Ainda há {n} diferenças." (singular: "Ainda há 1 diferença."; n = items in both "falta" lists) · "O saldo do sistema difere do extrato em {valor}." · "Informe o saldo do extrato." · "Envie o extrato para conciliar." · "Feche {mm/aaaa} desta conta antes." · "Escolha o primeiro mês a fechar desta conta." · "Esta conta só fecha a partir do primeiro mês escolhido nas configurações." (approved by the Maestro under the user's delegation of 2026-12-19; `period_close_order` with `can_close.month` null, that is, {mm/aaaa} is before the first month; the owner also gets the link "Configurar fechamento"). For a non-owner member where the account is ready: "Falta o dono fechar.".
- Closed account: badge Fechada, the line "Fechada em {dd/mm/aaaa} por {nome}.", `PeriodLockNotice` (account), and "Reabrir" (owner, `outline`, `LockOpen`). All match actions and uploads are hidden; lists are read-only.

**The three figures** (`section`, three equal blocks, `Card` is not nested): "Saldo do extrato em {dd/mm/aaaa}", "Saldo do sistema em {dd/mm/aaaa}", "Diferença" (labels from AC-7), the date being the month's last day. `Money`, display size (2.2), right-aligned in the block, `tabular-nums`. Diferença = extrato − sistema, with the sign; at zero: `CheckCircle2` and "Saldos iguais"; otherwise `TriangleAlert` and "Não bate". The statement balance block:
- balance came from the file: plain value, with the small text "Do arquivo";
- the file has no balance of the month's last day: the block is an `Alert` warning inside the block "O extrato não traz o saldo de {dd/mm/aaaa}. Digite o saldo impresso no extrato." (AC-10) with `MoneyInput` "Saldo do extrato em {dd/mm/aaaa}" and "Salvar saldo"; once saved, the value shows with "Digitado por {nome}" and a link "Corrigir" (while open).

**Two lists** (open and closed alike; closed has no checkboxes). Each pane is a `section` with an `h2` carrying count and net total: "No extrato, falta no sistema" · "{n} · {total}" and "No sistema, falta no extrato" · "{n} · {total}" (labels from AC-7). Net total is signed (entradas minus saídas).

| Pane | Columns | Notes |
|---|---|---|
| No extrato, falta no sistema | checkbox, Data, Descrição (the memo, truncated, full in `title`), Valor (signed `Money`, right) | under the description, "Lançar" for who may also register entries (see "Lançar") |
| No sistema, falta no extrato | checkbox, Data, Descrição (partner or counterpart account, and the origin under it: "Baixa de conta a pagar", "Transferência para {conta}", "Manual · {categoria}", "Pagamento entre companhias", "Pagamento de fatura", "Reembolso no cartão"), Valor, a link icon button named "Abrir lançamento de {data}, {valor}": a manual row goes to the lançamento's edit page; a baixa goes to its título; a transfer goes to the statement of the other account (`counterpart_account_id`, also when that account was removed) for the same month; the two of a credit card have no link; a "Pagamento entre companhias" row has no link (`counterpart_account_id` is null; ADR 0045 R7.1) | the same origin lines as `transactions.md` |

**Pagamento de pessoal (#158).** A system row, a matched one or a movement with `payroll_hidden: true` shows only its date, its amount and "Pagamento de pessoal" in the look of `transactions.md`: no origin line and no link. It is selected and matched as any other. The bank's own line stays as the bank wrote it.

Entrada/saída: signed values with the minus sign; no red or green (as `transactions.md`). Rows with 2 or more automatic candidates, or with one candidate that another line also wants, carry `Sugestão: {n} lançamentos` (singular: "Sugestão: 1 lançamento"; approved by the Maestro under the user's delegation of 2026-12-19) (`Lightbulb` icon) and a "Ver" button: it selects the line and its candidates and scrolls the right pane to the first one. A line shows at most 10 suggestions; when the API says `suggestions_truncated` the row reads "Mais de 10 sugestões" instead of the count, and "Ver" selects the first 10 only; the rest are matched by choosing the rows by hand. Order: date ascending, then amount.

**Duplicates and memos.** Lines of the file that repeat a `FITID` are dropped and counted: the upload answer carries `duplicates`, and when it is above zero the success `Alert` after the upload adds "{n} lançamentos repetidos no arquivo foram ignorados." (singular: "1 lançamento repetido no arquivo foi ignorado."); the counts-only toast below adds the same sentence. The memo shown in the lists is `memo_display`: the memo without the spaces and hyphens at its end and the spaces at its start. The system stores the memo as the bank sent it (`memo`) (ADR 0045 R4.1, R5.1).

**Upload without the full permissions.** A member with `bank_statement:create` who lacks `transaction:read` or `account:read` (or both) can send the file but the answer carries only counts: the dialog closes with the toast "Extrato enviado. {n} lançamentos lidos, {m} conciliados sozinhos." (singular: "1 lançamento lido", "1 conciliado sozinho") (or "Extrato substituído. …"), and, when `dropped_matches` is non-zero, "{k} conciliações feitas à mão foram desfeitas." (singular: "1 conciliação feita à mão foi desfeita.") with no list. The page is not opened afterward (the member goes back to where the dialog started, `period-close-month.md`); the wrong-account refusal then reads only "O extrato é de outra conta." without bank, branch and number.

**The match bar** (sticky below the panes; `FormActions` with `summary`, 6.3): at the left the live sums of the selection: "Extrato {valor} · Sistema {valor}"; at the right "Conciliar" (`default`, `Link2`). "Conciliar" is enabled only when all of these hold (ADR 0045 D6.2): at least one line on each side; **one side has exactly one item** (1:1, 1:n, n:1; never n:m); **at most 50 items on each side**; equal signed totals. Otherwise it is disabled and the bar shows one short reason as text (never an error toast), the first that applies in this order. Pending "Conciliando…". With nothing selected the bar is not drawn. Selecting is by checkbox or by clicking the row (the whole row is the hit area; the checkbox is the real control). The checkboxes are never blocked: the user can select freely and the bar explains.

| Case (in order) | Reason in the bar |
|---|---|
| Only one side has items | "Escolha também um lançamento do sistema." / "Escolha também uma linha do extrato." |
| More than one on both sides (n:m) | "Escolha uma linha de um lado e uma ou mais do outro. Não dá para conciliar várias com várias." |
| More than 50 on a side | "Dá para conciliar até 50 de cada vez. Você escolheu {n} {no extrato / no sistema}." |
| Totals differ | "Os valores não batem: extrato {valor}, sistema {valor}." (AC-8) |

The reason sits beside the sums (below them on a phone), in muted text with a `Info` icon (the icon is decoration; the words carry the meaning). The 50 limit and n:m are checked on the client from the counts, and the API stays the authority: a 422 for any of them (`match_totals_differ` or the shape refusal) shows the API's text in the same slot and keeps the selection. The API's texts (approved by the Maestro under the user's delegation of 2026-12-19): an empty side, "Escolha ao menos uma linha e um lançamento."; more than 50 on a side, "Escolha no máximo 50 linhas ou 50 lançamentos de cada vez."; n:m, "Concilie uma linha com vários lançamentos, ou várias linhas com um lançamento."; 409 `already_matched` (a stale page), "Esta linha ou este lançamento já está conciliado." in the same slot, and the page refetches. Totals are compared as signed values (Q-D1).

**Announcement.** The reason is a `role="status"` (`aria-live="polite"`) text, announced when it changes (at most once per second, same debounce as the sums), without the memo: for example "Não dá para conciliar várias com várias. Escolha uma linha de um lado e uma ou mais do outro." The disabled "Conciliar" uses `aria-disabled="true"` (stays focusable) with `aria-describedby` pointing to the reason, so a keyboard user who reaches the button hears why; activating it does nothing. When the selection becomes valid the status reads "Pode conciliar: extrato {valor}, sistema {valor}.".

One line to several transactions, several lines to one, and one-to-one are the valid shapes of the same selection.

**Conciliados** (`Collapsible`, trigger "Conciliados" with "{n} · {total}"; open by default when both "falta" lists are empty, closed otherwise). Table: Data do extrato, Descrição do extrato, Valor, then the matched system rows (Data, Descrição, link), "Como": the badge "Automática" (`outline` neutral, `Wand2`) or "Manual" (`outline` neutral, `Hand`) with "por {nome} em {dd/mm}" for manual; action "Desfazer conciliação" (`ghost` `sm`, `Unlink`; `bank_statement:reconcile`, only while open). A group (1 to n) is one row block with its lines indented. Phone: each pair is a list item.

## Layout: sem extrato

```
| Caixa da balança · novembro de 2026   [Aberta] [Sem extrato]                          |
| +----------------------+ +----------------------+                                    |
| | Saldo do sistema em  | | Saldo contado em     |  Diferença R$ 0,00 (v) Saldos iguais |
| | 30/11/2026           | | 30/11/2026           |                                    |
| | R$ 13.200,00         | | [ R$ 13.200,00 ]     |  [ Fechar Caixa da balança em 11/2026 ] |
| +----------------------+ +----------------------+                                    |
| Movimentos de novembro de 2026 (46)     table as `transactions.md`, read-only        |
| ...                                                                                  |
| Ver no extrato completo                                  (50 or fewer: link only)    |
```

With more than 50 entries in the month:

```
| Movimentos de novembro de 2026 (132)    table, the 50 newest rows                    |
| ...                                                                                  |
| Mostrando 50 de 132 · Ver no extrato completo                                        |
```

The `MoneyInput` "Saldo contado em {dd/mm/aaaa}" (required, no default, owner only; others see the value "—" and "Falta o dono informar o saldo contado."). Diferença is computed live as contado − sistema; the close button is enabled only at R$ 0,00; otherwise the line: "O saldo contado ({valor}) difere do saldo do sistema ({valor}). Acerte os lançamentos antes de fechar." (AC-12). Below, the account's lançamentos of the month (newest first, `balance_after` column, as the extrato of `transactions.md`; no filters; the list stays at the 50 newest, no pager) with the link "Ver no extrato completo".

**Partial list (user decision 2026-12-19).** When the month has more than 50 entries (`N > 50`), the line "Mostrando 50 de {N}" sits in the footer of the list, on the same line as the link and before it, separated by " · ": "Mostrando 50 de 132 · Ver no extrato completo". Style: `text-sm text-muted-foreground`, `tabular-nums`, `N` formatted pt-BR with the thousands separator ("1.250"), no icon, no `Alert`, not a toast. It is plain text, not a live region (it is there on load, nothing changes it). The heading count always shows the total N ("Movimentos de novembro de 2026 (132)"), so the owner reads that the list is partial from the heading too, before reaching the counted-balance field. Singular and plural: none, since the line appears only above 50, always plural. With N of 50 or fewer the line is not drawn and the footer has only the link; the link is always drawn. Phone: the text on its own line, the link under it (44 px target). The link goes to `/financeiro/lancamentos?conta={id}&periodo=...` of the month, as the row menu "Ver lançamentos do mês" of `period-close-month.md`. The counted value is saved when the close is confirmed (it is part of the close, not a draft); if the owner leaves, it is not kept (a counted balance is a fact of the day).

**Account with no movements in the month** (the "Movimentos de novembro de 2026" list is empty): the figures stay (system balance carried from the previous month, counted field, Diferença), and the list is replaced by `Empty`, icon `Inbox`, title "Sem movimentos em {mês por extenso}", text "Nenhum lançamento nesta conta no mês. Se o saldo contado for igual ao saldo do sistema, você pode fechar.", and the link "Ver no extrato completo". The heading reads "Movimentos de {mês por extenso} (0)". Closing is not blocked by the empty list; only by the counted balance rule above.

**Mode "Com extrato" is only for bank accounts** (ADR 0045 R2.9 F5). In the account settings dialog (`period-close-dialogs.md`, field "Como esta conta é conferida") the option "Com extrato do banco" is disabled for cash and card accounts, with the visible reason under it: "Só contas bancárias recebem extrato.", tied with `aria-describedby`; the option stays visible, `aria-disabled`, not selectable, and "Sem extrato" is the fixed value. If the API still refuses it, the dialog shows the API's text. This page never offers "Enviar extrato" for those accounts.

A card account is the same mode; its text says "fatura" nowhere: a card closes by counted balance (out of scope: card bills).

## "Lançar"

On each line of "No extrato, falta no sistema", under the description: `Button` `outline` `sm` (44 px on phones), named "Lançar 12/11/2026, −R$ 35,00, TARIFA PACOTE" (the bank's text tells two lines of the same day and value apart). Only for who has `bank_statement:reconcile` **and** `transaction:create`, while the account is open. It doesn't tick the line. The window (`period-close/components/statement-post-dialog.tsx`, the finance `FormDialog`):

```
Lançar do extrato
Banco Exemplo · 12/11/2026 · Saída de R$ 35,00
(!) O sistema já tem 1 lançamento de R$ 35,00 perto desta data. Se for este
    dinheiro, feche e use Conciliar.
Categoria   [ Escolha a categoria ▾ ]
Descrição   [ TARIFA PACOTE                              ]
            Sem CPF e CNPJ. Quem vê os lançamentos lê este texto.
> Mais detalhes (opcional)
É o pagamento ou o recebimento de uma conta? Registre a baixa na conta, que já
cria o lançamento. É dinheiro entre contas da empresa? Use a transferência.
Contas a pagar   Fazer uma transferência
                                           [Cancelar] [Lançar saída]
```

| Field | Component | Required / default | Message | API field |
|---|---|---|---|---|
| account, date, direction, value | fixed text, wraps on phones | the line's | | read by the server from the line |
| "Categoria" | `CategorySelect`: only despesas for a saída, receitas for an entrada | yes, empty | "Escolha a categoria." | `category_id` |
| "Descrição" | `Input`, 200 letters | yes, the memo without CPF and CNPJ (11 or 14 digits, with or without punctuation; a CNPJ with letters only with its punctuation), cut at 200 | "Escreva a descrição." | `description` |
| "Safra", "Talhão (opcional)" | `PlantingDetails`, the closed details of "Novo lançamento"; only a farm's saída | no | | `planting_id` |

- **Similar entries** (the line has suggestions): a warning, part of the window's description, that never blocks. Two or more: "O sistema já tem 2 lançamentos de R$ 500,00 perto desta data. Se um deles for este dinheiro, feche e use Conciliar."; `suggestions_truncated`: "O sistema já tem mais de 10 lançamentos…".
- An entrada has "Contas a receber" and "Lançar entrada". The links to the bills need `title:read`; the transfer form opens with this account as "Sai da conta" for a saída. The links leave the page, nothing is saved.
- **Saved:** the entry and its match together. The window closes, the figures update, and the line is in "Conciliados" with "Manual", "por {nome} em {dd/mm}". Toast and polite status: "Lançado e conciliado. Diferença {valor}.". The focus goes to the "Lançar" now in that position; with none, to the list's heading, or to the page's title when everything is matched.
- **Undone** with "Desfazer conciliação", the line and the entry go back to their lists and stay apart, also when a person had matched them: the system doesn't join them again by itself, a person can. While an entry taken off the line that way is in "No sistema, falta no extrato", "Lançar" on the line is refused (`line_already_posted`), whatever the entry is (typed by hand, the payment of a bill, a transfer) and whatever its day and value.

| Answer | What the user sees |
|---|---|
| 409 `already_matched`, 404 `statement_line_gone` | the window closes, toast with the server's sentence, the page reads again |
| 422 `period_closed` | the window closes, the page's `Alert` with the server's sentence |
| 409 `line_already_posted` | alert in the window: "Já existe um lançamento de R$ 35,00 em 12/11/2026 que foi separado desta linha. Concilie ou estorne esse lançamento antes de lançar de novo. Se for outro pagamento, use “Novo lançamento”." The date and the value are the entry's, not the line's (of a group, one of its entries); the button is off |
| 422 `category_kind_mismatch`; `invalid` on the description or the plantio | on the field |
| 422 `invalid` on the date (before the account's opening), 403, any other 404 or 409 | alert in the window, which keeps what was typed; the categories and the plantios are read again when one of them may be gone |
| No answer | the window stays; sending again uses the same key: "Este registro já tinha sido salvo. Nada foi duplicado." |
| No `category:read` | "Você não tem permissão para ver as categorias."; the button is off |

The focus starts on "Categoria". Escape and "Cancelar" close it, back on the line's "Lançar"; nothing closes it while saving.

## Components

`PageHeader` with `Breadcrumb`, `Badge`, `Button`, `Checkbox`, `Table` (TanStack, `DataTable` variant without pager in the panes; the panes load all lines of the month, up to 5.000, with row virtualization above 200 rows), `ToggleGroup` (phone), `Collapsible`, `MoneyInput`, `Money`, `Alert`, `Empty`, `Skeleton`, `FormActions`, `StatementPostDialog`, `StatementUploadDialog`, `CloseAccountDialog`, `ReopenAccountDialog` (`period-close-dialogs.md`), `PeriodLockNotice`, `RequirePermission`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Saldo do extrato em {dd/mm/aaaa} | `MoneyInput` (7.1) | R$, comma | yes, when the file has no balance of that day | empty | "Informe o saldo do extrato." | `balance_cents` |
| Saldo contado em {dd/mm/aaaa} | `MoneyInput` | R$ | yes, to close | empty | "Informe o saldo contado." | `counted_balance_cents` |
| Selection (checkboxes) | local state | none | at least one each side | none | "Os valores não batem: extrato {valor}, sistema {valor}." | `line_ids[]`, `transaction_ids[]` |

The selection lives in the page's state, not in the URL; changing the month, the account, or replacing the statement clears it. The tab `lista` (phone only) is in the URL.

## Actions

| Action | What it does | Call (proposed) |
|---|---|---|
| Open the page | statement summary, balances, the lists, the matches | `GET /accounts/{id}/reconciliations/{yyyy-MM}` (`finance_reconciliation_get`) |
| Enviar / Substituir extrato | `StatementUploadDialog` | `POST /accounts/{id}/statements/{yyyy-MM}` multipart (`finance_statement_upload`) |
| Salvar saldo | stores the typed statement balance. The 200 `data` is the reconciliation, or `null` for a caller without both reads (`transaction:read` and `account:read`; ADR 0045 R7.2): then the toast "Saldo informado." only (approved by the Maestro under the user's delegation of 2026-12-19), with no reconciliation refresh and no navigation (the page is not readable by that caller anyway); with `data`, the page refreshes from it | `PUT /accounts/{id}/statements/{yyyy-MM}/balance` `{ balance_cents }` |
| Conciliar | matches the selection | `POST /accounts/{id}/reconciliations/{yyyy-MM}/matches` `{ line_ids, transaction_ids }`; 422 on unequal totals |
| Lançar | registers the entry of a line and its match, together; 201, or 200 when it was already saved | `POST /accounts/{id}/reconciliations/{yyyy-MM}/lines/{line_id}/transaction` `{ category_id, description, planting_id? }` with `Idempotency-Key` (`finance_statement_line_post`) |
| Desfazer conciliação | removes a match, by hand or automatic, and the system never makes that pair again by itself; no confirmation (it only moves rows back to the lists, and a person can match them again); toast "Conciliação desfeita." with no undo | `DELETE /accounts/{id}/reconciliations/{yyyy-MM}/matches/{match_id}` |
| Fechar {conta} em {mm/aaaa} | `CloseAccountDialog` | `POST /accounts/{id}/period-closes` |
| Reabrir | `ReopenAccountDialog` | `POST /accounts/{id}/period-closes/{yyyy-MM}/reopen` |

**Contract needs (sem extrato list).** The page needs the number of the account's entries in the month, `N`, independent of the 50 returned. Expected field: `meta.total` on the month's entries list of the sem-extrato reconciliation (the same name `meta.total` that `commissions.md` uses), or `movements_total` in `finance_reconciliation_get` if the list is embedded in it. Count of all the entries the list would show (same filter as the rows), not only the page. Without the field the page cannot draw "Mostrando 50 de {N}"; it then falls back to the link alone and the heading count of the rows received.

After "Conciliar", the selection clears, the rows move to Conciliados, the figures update, focus goes to the first remaining row of the left pane (or the heading of the empty pane), and a polite status announces: "Conciliado: {n} linhas do extrato com {m} lançamentos. Diferença {valor}." (singular: "1 linha do extrato", "1 lançamento"). A change made elsewhere that drops a match (AC-9) shows after the next load; the page refetches on focus and after any write, and an info `Alert` "Uma conciliação foi desfeita porque o lançamento mudou." is shown once when the refetch finds fewer matches than before.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | header, three figure skeletons, two panes with 6 skeleton rows each |
| Current month, not ended | in place of the figures and the lists, `Alert` info: "O mês ainda não terminou. O extrato e o fechamento ficam para depois de {dd/mm/aaaa}." ({dd/mm/aaaa} the month's last day; approved by the Maestro under the user's delegation of 2026-12-19); no upload and no close. An API answer 422 `period_not_ended` shows "O mês {mm/aaaa} ainda não terminou." (approved, same date) |
| 422 `reconciliation_too_large` | `Alert` destructive "Este mês tem lançamentos demais para conciliar de uma vez." (approved by the Maestro under the user's delegation of 2026-12-19) |
| No statement yet (open, with extrato) | the figures are replaced by `Empty`, icon `FileUp`, title "Envie o extrato de {mês por extenso}", text "Use o arquivo OFX do banco. O sistema compara com os lançamentos da conta e mostra o que falta.", button "Enviar extrato" (`bank_statement:create`); otherwise the text "Peça a quem pode enviar extratos para enviar o arquivo.". The system's lançamentos of the month are not listed until the statement arrives |
| Both lists empty and balances equal | `Alert` success in place of the panes: "Tudo conciliado. Saldos iguais.", and the owner's close button enabled; the Conciliados block open |
| Both lists empty and balances different, for who can match | `Alert` info above the panes: "Confira o saldo do extrato, o saldo inicial da conta e os lançamentos de meses anteriores." |
| One pane empty | `Empty` inside the pane: "Nada falta no sistema." / "Nada falta no extrato." |
| Match bar, selection not valid | "Conciliar" disabled with the reason of the table in "The match bar" |
| Sem extrato, no movements | `Empty` "Sem movimentos em {mês por extenso}", see "Layout: sem extrato" |
| Closed | read-only, `PeriodLockNotice`, no checkboxes |
| Error | `Alert` destructive with the API's message, "Tentar de novo" |
| No permission | `ForbiddenState` |
| Statement with a matched line still valid after replace | `Alert` info after a replace: "{n} conciliações feitas à mão foram desfeitas porque a linha mudou no novo extrato:" (singular: "1 conciliação feita à mão foi desfeita porque a linha mudou no novo extrato:") with a list of the dropped matches, each with its `posted_on` (date) and `total_cents` (amount), no memo (AC-5; ADR 0045 R5.1), shown once; dismissed by the close button; not kept after leaving |
| 422 `period_closed` on any write | `Alert` destructive with the API's text; the page refetches (the account closed in another tab) |

## Responsive

- 1024 px and up: two panes side by side, each scrolling inside the page (no inner scroll box: the page scrolls, the match bar is sticky).
- 768 to 1023 px: panes stacked, left first.
- Below 768 px (360 px tested): the figures stack; `ToggleGroup` with three views and counts: "No extrato (2)", "No sistema (1)", "Conciliados (125)", URL `lista`; default is the first with items among the two "falta" views. The selection persists across views, so a line chosen in one view and a transaction in the other can be matched; the sticky bar (44 px buttons, full width "Conciliar") shows the sums. Rows are list items with the checkbox at the left (44 px target), description, date, and value at the right.
- The upload and close dialogs are full width with the footer stacked.

## Cartão com faturas

A credit card's account (`has_bills`) closes by its printed bill, not by a balance. In place of the counted balance the page has the section "A fatura impressa":

- **The owner** types "Total da fatura que fechou em {mm/aaaa}" (`MoneyInput`, helper "Digite o total impresso na fatura do banco."), and marks "A fatura veio com crédito a favor da companhia (total negativo)" when the printed total is negative. The system's total is not shown before: neither on the page nor in the reason of the disabled button, which is only "Informe o total da fatura.".
- With a credit from the bill before: "Crédito da fatura anterior: {valor}".
- What the printed bill doesn't show, from `GET /accounts/{id}/bill-to-close/{month}`: the notice "Estes lançamentos de {dd/mm} a {dd/mm} não estão na fatura impressa. Eles vão para a fatura que vence em {dd/mm/aaaa}. Confira se falta algum: depois de fechar, incluir outro exige reabrir o mês.", with each entry and the total; or "Nenhum lançamento de {dd/mm} a {dd/mm}. Se houve compra nesses dias, lance antes de fechar.". It never blocks.
- The dialog's summary is "Total impresso na fatura: {valor}.". A different total answers 422 `counted_balance_differs`, shown in the dialog with the API's message.
- A member who is not an owner reads "Falta o dono informar o total da fatura.". A closed month shows the total it was closed with.
- A card without bills keeps "Saldo contado".

## Accessibility

- Each list is a `table` with a `caption` ("Lançamentos do extrato que faltam no sistema", "Lançamentos do sistema que faltam no extrato"); checkboxes are named "Selecionar {data}, {valor}" (memo is read as the row text, not in the name).
- The sticky bar is a `region` named "Conciliação da seleção"; its sums and the reason for a disabled "Conciliar" are `aria-live="polite"` (at most once per second, no memo); the button is `aria-disabled` with `aria-describedby` on the reason.
- The state of Diferença is a word and an icon; red is not used alone.
- Disabled "Fechar" keeps its reason as visible text tied with `aria-describedby`.
- Keyboard: Tab goes row by row to checkboxes; Space selects; after the last row Tab reaches the bar. No custom shortcuts in slice 1. Focus after each action is set as above; focus returns to the opener when a dialog closes.
- Long memos are truncated with the full text in the row's `title` and in the accessible description, not in the toast or announcements (6.28).

## Acceptance criteria covered

AC-1 (upload and open the reconciliation), AC-5 (replace and the dropped matches list), AC-7 (the three lists, balances, links), AC-8 (manual match, unmatch, message), AC-10 (typed balance), AC-11, AC-12, AC-13 (close checks and messages), AC-16 (lock texts), AC-18 and AC-19 (reopen, close again), AC-9 (changes after matching), AC-32 (personal data handling), AC-35 (the two modes). AC-31 ("Lançar"): AC-1 to AC-11 of `post-from-statement.md`. AC-30 (CSV import) is out: the statement import is OFX only (decided 2026-12-15), so there is no CSV step on this screen.

## Open points

- **Q-D1 Signed or same-direction totals.** The rule says "totals equal". Can a match mix directions (a refund and a payment netting to zero)? Options: (a) signed totals, so a −100 and a +100 line can be matched together; (b) only the same direction on both sides. Recommended: (a), the bank nets reversals this way; it follows "equal totals" literally.
- **Q-D3 Closing at zero with unmatched lines on purpose.** Q-6 says no difference in the lists. No "ignore this line" is designed; if the clerk faces a line that never matches (a bank error reversed the next day) he needs a hand match of the pair of lines to nothing. Option: "Marcar como conferida" with a reason. Recommended: not now; ask after real use.
