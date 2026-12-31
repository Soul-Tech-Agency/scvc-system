# Compra de insumos: what came ("Entrega") and who only receives

**Route:** `/financeiro/compras-de-insumos/{id}` and the list `/financeiro/compras-de-insumos` · **Layout:** App · **Users:** who receives in the yard, on a phone; the office, on desktop · **Company kinds:** farm and grain merchant · Adds to [input-purchase.md](input-purchase.md) and [input-purchases.md](input-purchases.md).

Rules: `docs/product/features/farm-input-receipt.md` (AC-8, AC-11, AC-12, AC-14 to AC-19, AC-26, AC-35, AC-46).

**Shown** on every purchase that waited for its goods, also with `input_receipts_active` of `GET /finance/settings` turned off again (AC-57). Who only receives enters only while it is `true`. "Estornar recebimento" also needs `INPUT_PURCHASE_UNDO_ASKS_REASON` (`src/lib/records/movements.ts`).

| Act | Permission |
|---|---|
| Open the list and the purchase | owner, `input_purchase:read`, or `input_receipt:create` (without values) |
| Receber | owner or `input_receipt:create`; people only |
| Estornar recebimento | owner or `movement:create`, with `movement:read` |

## The section "Entrega"

After "Itens", only for a purchase that waited for its goods (`awaits_delivery`).

- Per item: "Comprado {quantidade} · Recebido {quantidade}" and, while something is missing, "Falta receber: {quantidade}". Two lines of the same product read "{produto}, item 2".
- What was closed as not coming: "Não veio: {quantidade}, {valor}" (no value for who sees no price) and "Encerrado por {nome} em {data}: {motivo}". A reopened one stays, with "Estornado por {nome} em {data}: {motivo}". A purchase of which nothing came and all was closed reads "Não recebida." in the status block, and doesn't wait for the stock.
- **"Recebimentos"** (`receipts[]`, in the order of the server): the date and who received it; each item's quantity; with excess, "A mais: {quantidade}. Motivo: {texto}". No cost in this list, for anybody. None: "Nada foi recebido ainda."
- Undone: "Estornado por {nome} em {data}: {motivo}", with no button. One undone with its purchase shows the purchase's reason. One the stock refused reads "Estornado em {data}: O estoque não pôde dar entrada neste recebimento."
- "Aguardando o estoque", with no button, while the receipt has no entry in the stock; the page reads again every 3 seconds and, after 40 tries, offers "Atualizar". It is said only when the whole list of entries came (up to 100). Past 100 entries in one purchase, "Estornar recebimento" is on the movement's page.
- "Estornar recebimento" (its name says the date) opens the shared dialog "Estornar o recebimento de {data}?", with the required "Motivo do estorno". Afterwards the focus goes to the status heading.

## "Encerrar o que falta" and "Reabrir o que falta"

Owner or `input_receipt:create`, on a purchase Registrada and not undone. Who sees no price reads no value, no link to the conta, and nothing about the discount.

- **"Encerrar o que falta"** (`outline`, under the items, while something is missing) opens "Encerrar o que falta?": "O que falta não vai mais chegar? A conta a pagar não muda. Se o fornecedor vai descontar, registre o desconto na conta. Encerrar não corrige compra digitada errada.", "Ver a conta a pagar" (`title:read`), the items with something missing as checkboxes ("{produto}", "Falta {quantidade} · {valor}"; none ticked, or the only one ticked), and the required "Motivo", which takes the first focus. Messages: "Escolha pelo menos um item." · "Informe o motivo." Call: `POST /input-purchases/{id}/closings` `{ version, lines, reason }`. Success: "O que faltava foi encerrado."
- **"Reabrir o que falta"** (on each closing in force, after "O que faltava deste item foi encerrado em {data}. Se ele chegou, reabra antes, para entrar com o custo."; without the permission, neither shows) opens "Reabrir o que falta de {produto}?": "{quantidade} volta para “Falta receber”, com o custo de {valor}. O encerramento continua no histórico como “Estornado”.", with the required "Motivo do estorno". Call: `POST /input-purchases/{id}/closings/{closing_id}/reopen` `{ version, reason }`. Success: "Item reaberto."
- `conflict`: "Esta compra mudou desde que você abriu. Atualize e tente de novo." and "Atualizar", which reads again and keeps the reason; in "Encerrar o que falta", the alert takes the focus. When there is nothing left to do, "Atualizar" closes the dialog and a notice says why: "Não falta mais nada nesta compra." · "Este item já tinha sido reaberto." · "Esta compra foi estornada ou desfeita." `input_purchase_not_waiting`: the API's message and "Atualizar". 422 `invalid`: under the field. After a success the focus goes to the status heading.

## Who sees no price

With `input_receipt:create` and without `input_purchase:read`, no money and nothing of the bill is drawn: no total, cost, freight, category, pedido, troca, links to the conta or the movements, notes attached, "Como corrigir", or history; and nothing refused is asked of the server. They see the supplier, the date, the nota's number, the items, the quantities, and the receipts. The status block says what is missing, or "Recebida.", and never the bill.

In the list, the column "Total" isn't there, the row's menu only has "Ver compra", and the filters by supplier and by product need `partner:read` and `product:read`.

With the switch off, the page and the list answer "Sem permissão para ver esta página", as before.

## "Receber"

A button under the status block, full width on the phone: the primary one while something is missing, `outline` when nothing is (more may still come). Shown for a purchase Registrada that waited for its goods, not undone, with at least one item not closed. It opens a dialog with **no price for anybody**: "Confira o que chegou. Deixe em branco o que não veio."

| Label | Default | Messages | API field |
|---|---|---|---|
| Data do recebimento | today | "Informe a data do recebimento." · "Data inválida. Use dd/mm/aaaa." · "A data não pode ser no futuro." | `received_on` |
| Chegou agora (per item, in its unit) | empty | "Informe a quantidade de pelo menos um item." (under the first open item) · "A quantidade deve ser maior que zero." · "Use até 3 casas decimais." · "Use um número inteiro." | `items[] { line, quantity }`; an empty item isn't sent |
| Motivo (only with excess) | empty | "Informe o motivo do que veio a mais." | `excess_reason` |

- "Chegou tudo o que falta" fills every open item with what is missing and announces "Quantidades preenchidas."
- Each item is a `group` named by its product, with "Comprado … · Recebido …", "Falta …" (the field's description), and "Já recebido: {data} · {quantidade} · {nome}" for each receipt in force.
- More than is missing, when the field loses the focus: "A mais do que foi comprado: {quantidade}. Entra no estoque sem custo, porque não foi cobrado. Se a quantidade da compra foi digitada errada, estorne a compra e registre de novo." One "Motivo" serves every item.
- An item with a closing in force has no field: "O que faltava deste item foi encerrado em {data}. Se ele chegou, reabra antes, para entrar com o custo."
- A date before the purchase is accepted, with "A data é antes da compra ({data}). Confira."
- `Enter` in the date or in a quantity goes to the next field and never submits.

**Call:** `POST /input-purchases/{id}/receipts` with `Idempotency-Key`. `version` is the one the dialog opened with, also on a retry. Success: "Recebimento registrado." (200 on a retry: "Este registro já tinha sido salvo. Nada foi duplicado."), the page reads again, and the focus goes to the status heading.

| Refusal (the dialog stays open and keeps what was typed) | What the user sees |
|---|---|
| no answer | the shared text of the lost answer; the same key and version go again |
| 409 `conflict` | "Esta compra mudou desde que você abriu. Atualize e tente de novo." and "Atualizar": reads again and counts "Falta" and the excess anew |
| `input_item_closed`, `input_purchase_not_waiting` | the API's message and "Atualizar"; the dialog closes when the purchase can't be received any more |
| `period_closed`, 422 `invalid` | under the field |
| 403, 404, `idempotency_key_reused`, `idempotency_record_removed` | the API's message |
