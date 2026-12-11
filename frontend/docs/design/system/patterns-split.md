# 6.28 Splitting a ticket across contracts (sale and purchase)

One pattern for both sides (ADR 0041 Part A, ADR 0037 Delta 7; features `sale-allocations.md` #121 and `purchase-split.md` #130; decided by the user on 2026-12-11). A ticket's sacas are divided among the contracts of the same trade partner, product and harvest, in the order the business fills them. The sale side edits the sale's allocations (`screens/finance/sale-split.md`); the purchase side registers one purchase per line (`screens/finance/purchase-split.md`). What is common is written here once; the screens say only what differs.

## 6.28.1 The anatomy of the editor

A page (not a dialog: up to 20 lines, extra fields per line, a confirmation), one job, one primary action:

| Region | Content |
|---|---|
| Header | `h1`, the ticket line ("Ticket {código} · {parte} · {produto} {safra} · {data}"), the weight line ("Peso do ticket {kg} kg ({sc} sc)") |
| Notices | blocking first (6.16): what stops the editor, then what limits it |
| Suggestion bar | an `Alert` `info` (6.28.2) |
| Lines | one per contract, in the order that will be saved; a `table` from 768 px, bordered blocks on a phone |
| Summary | `SplitSummary` (6.28.5), `role="status"` |
| What changes | "O que muda ao salvar" or "ao confirmar": a short list the screen works out (a preview; the API decides) |
| Footer | `FormActions`: the primary button, "Cancelar" |

Quantities are typed in **kg** with the sacas under the field (the ticket's unit; the exception to 7.2 already written for the sale editor, `inputs-numbers-dates.md`), compared on integer grams, never on the formatted text. Money is `Money` right-aligned, `tabular-nums`, sacas as "sc".

Keyboard (the clerk's speed): the tab order is, per line, contract, quantity, remove; "Adicionar contrato" comes after the last line and focuses the new line's contract; **Ctrl+Enter** (Cmd+Enter) submits from any field, with the same confirmations as the button; the hint "Ctrl+Enter confirma" is the `title` of the primary button, not visible text. Removing a line says "Linha {n} removida." in the hidden polite status and moves focus to the next line's contract (or to "Adicionar contrato"). Arrow keys inside the contract picker are the combobox's own (6.12).

## 6.28.2 The suggestion (sale AC-27a, purchase AC-2)

The order is fixed by the business and by the API (`fill_in_order`): oldest contract first by delivery start (`delivery_from`), ties by registration; each contract is filled up to its room (`quantity − delivered`) before the next opens; a contract flagged "Contrato completo" is **never** suggested; what no contract takes is left over ("Não alocado" on a sale, "Em depósito" on a purchase). The screen never computes the order: it reads `lines` and `candidates` from the API (`GET /sales/{id}/allocation-suggestion`, `suggestion` of `GET /purchase-splits/{ticket_id}`) and the user's example is the reference case: contracts A (1.000 sc, 900 sc delivered) and B (1.000 sc, nothing delivered), a 400 sc ticket give A 100 sc and B 300 sc.

- **When it is applied.** On opening, only when the ticket has nothing saved yet (a sale with no allocation; a ticket with no purchase of its own free weight is always "new" on the purchase side). A sale that already has lines opens with its saved lines.
- **The bar** (`Alert` `info`, `ListOrdered` icon, `role="status"`), shown while lines come from the suggestion and none was changed: "Sugestão pronta: enchi os contratos do mais antigo para o mais novo, um de cada vez. Confira e mude o que precisar. Nada foi salvo." After the first edit the bar shortens to "Você mudou a sugestão. Nada foi salvo ainda." and keeps the button.
- **Button "Refazer a sugestão"** (`outline`, `sm`; `RotateCcw`): replaces every line with the API's `lines`. When the form was changed, a `ConfirmDialog` `simple` first: title "Refazer a sugestão?", text "As linhas que você mudou serão trocadas pelas da sugestão.", buttons "Cancelar" and "Refazer". It is disabled, with the visible reason "Há linhas travadas: ajuste as outras à mão.", when any line is locked (sale side).
- **Nothing to suggest** (no candidate with room): the bar is `info` "Nenhum contrato tem saldo a entregar para este ticket. O peso fica {sem contrato\|em depósito}; você pode escolher um contrato completo, acima do contrato." and the form opens with one empty line (sale) or no line (purchase).
- **Error reading the suggestion:** the editor still opens, empty, with `Alert` `warning` "Não foi possível montar a sugestão. Preencha os contratos à mão ou tente de novo." and the button "Tentar de novo".

## 6.28.3 Contract flags (sale AC-27b, purchase AC-6a; ADR 0041 A2)

Both are **derived** by the API (`complete`, `over_delivered`), never typed:

| Flag | When | Badge | Where it shows |
|---|---|---|---|
| **Contrato completo** | `delivered ≥ quantity` | `info`, `PackageCheck` | the contract's header (`contract.md`), its row in the contracts list beside "Entregue", every option of a contract picker in the split editors, the contract's notice |
| **Acima do contrato** | `delivered > quantity` | `warning`, `TriangleAlert` (existing, 6.9) | the same places, plus the allocation row on the sale, the delivery row on the contract, the editor line that causes it |

- "Contrato completo" **keeps the contract open**: the contract page says so and offers "Encerrar contrato" (`contract:update`, the existing confirmation); closing is always the user's act. The flag disappears by itself when a reversal or correction takes `delivered` below the quantity.
- In a contract picker a complete contract is **listed and selectable**, with its badge and the line "Já recebeu toda a quantidade. O que for nele fica acima do contrato." It is never preselected. Choosing it is the deliberate act of AC-11 / AC-6: the line shows the over-contract warning at once.
- Never color alone: the word is always there, with the icon.

## 6.28.4 Above the contract, and the excess to the next contract

Same on both sides (sale AC-11, purchase AC-6; ADR 0041 A2 `confirm_over_contract`).

1. **The warning in the line** (not blocking), `text-warning` with `TriangleAlert`: "O contrato {número} fica {kg} kg ({sc} sc) acima da quantidade contratada." (the contract's room is its `remaining` **without** this ticket's own saved part and **minus** the other lines typed for the same contract).
2. **The excess button**, in the same row: `link` button "Passar {kg} kg para o contrato {número do próximo}" (`ArrowDownToLine`). It walks the API's ordered `candidates` after the line's contract and takes the first one that is not complete and still has room (counting what the other lines already hold). It cuts the line to its room and **adds** the excess to the target's line (creating it just below when the target has none, focus on that quantity, hidden status "{kg} kg passados para o contrato {número}."). If the target also overflows, its own warning and button appear. When no contract has room the button says "Nenhum outro contrato tem espaço" and is replaced by nothing (the warning stays: the user may keep the excess here, deliberately).
3. **The confirmation** on save, when at least one line is above: `AlertDialog` "Lançar acima do contrato?" with one sentence per contract "O contrato {número} fica {kg} kg ({sc} sc) acima da quantidade contratada. Ele passa a aparecer como «Acima do contrato»."; buttons "Voltar" (focus returns to the first warned quantity) and the confirm (`default`, nothing is lost): "Lançar acima do contrato" on the sale, "Registrar acima do contrato" on the purchase. It sends `confirm_over_contract: true`. If the API answers 422 `allocation_over_contract` / `purchase_over_contract` (another user took room meanwhile) the same dialog opens with the API's sentences.

## 6.28.5 `SplitSummary` (shared; replaces the sale editor's local `AllocationSummary`)

An `Alert`, `role="status"` `aria-live="polite"` (announced after a 500 ms typing pause), recomputed from the grams at every change. Props: `ticketGrams`, `lineGrams[]`, `side` (`sale` or `purchase`).

| Sum (A) vs weight (Q) | Variant | Sale text | Purchase text | Primary button |
|---|---|---|---|---|
| A = Q | `success`, `CheckCircle2` | "Alocado {kg} kg ({sc} sc) de {kg} kg · Alocada" | "Comprado {kg} kg ({sc} sc) de {kg} kg · Nada em depósito" | enabled |
| A < Q | sale `warning`, `TriangleAlert`; purchase `info`, `Info` | "Alocado … de … · Parcialmente alocada · Não alocado {kg} kg ({sc} sc)" ("Não alocada" when A = 0) | "Comprado … de … · Em depósito {kg} kg ({sc} sc)" | sale enabled; purchase enabled when A > 0 |
| A > Q | `destructive`, `XCircle` | "A soma passa do peso do ticket em {kg} kg." then "Alocado … de …" | "A soma passa do peso do ticket em {kg} kg." then "Comprado … de …" | **disabled**, `aria-disabled` and `aria-describedby` on the summary |

On the purchase side "de {kg}" is the **free** weight of the ticket (final weight minus what its other purchases took), and the weight line above says so. On a phone the summary is sticky above the footer (6.22).

## 6.28.6 `NoteCover`: which note covers a part (sale AC-21b, purchase AC-10; ADR 0041 A3)

The same words on both sides, one component, wherever a part is listed (sale "Contratos", the sale list, the contract's deliveries, the ticket panel, a purchase):

| Cover | Text | Look |
|---|---|---|
| A live note, basis "por sacas" | "NF {número} · por sacas" | `FileText` icon, text; link to the note (`/fiscal/notas/{id}`, with `invoice:read`), plain text without it |
| A live note, basis "por ticket" | "NF {número} · por ticket" | same |
| A note being issued | "NF {número} · por {base} · Processando" | same, with `Clock` |
| None | "Sem nota" | `FileX2`, `text-muted-foreground` |

- A live note is an issued note Processando or Autorizada, or a received note that is linked and not removed. A canceled or rejected note is not shown; the part reads "Sem nota".
- **The basis is one per ticket** (the screens never show both): the first live note sets it; when every note of the ticket is canceled or unlinked it is free again. A sale or ticket **without a split** has one part and its note reads "por ticket" (today's behavior), shown the same way.
- Under **"Por ticket"** every part shows the same "NF {número} · por ticket". Under **"Por sacas"** each part shows its own note or "Sem nota". A part is never shown with two notes.
- The cover is information; the lock it causes (sale AC-21c) is shown by the lock icon of the line, not by the cover.
- `aria`: the text is the name; the icon is decorative. In a narrow table cell the text wraps, it is never cut.

## 6.28.7 `TicketPartsPanel`: where the sacas went

A section of the ticket page (`screens/weighing/ticket.md`, "Para onde foram as sacas") and the shape reused by the contract's deliveries. A table of the ticket's parts plus the part that stayed out: on an inbound ticket the purchases and "Em depósito"; on an outbound ticket the sale's allocations and "Não alocado". Columns, states and texts are in `ticket.md`; the component lives in `features/finance/components` and the weighing page only mounts it (ADR 0041, lane FW).

## 6.28.8 Standard strings

| Where | Text |
|---|---|
| Add a line | "Adicionar contrato" (disabled at 20: "A venda aceita no máximo 20 contratos." / "A divisão aceita no máximo 20 linhas.") |
| Quantity of a line ≤ 0 | "Informe uma quantidade maior que zero." |
| Over the ticket | "A soma passa do peso do ticket em {kg} kg." |
| Stale page (409) | "Este {venda\|ticket} mudou desde que a página abriu." with "Atualizar" |
| Ticket removed from the stock / scale | "Ticket estornado na balança: confira as compras deste ticket." (purchase side, exact text of AC-9a) |
| Success of the sale split | toast "Divisão salva." ("Venda precificada." when it became Precificada) |
| Success of the purchase split | toast "Compras registradas." |
