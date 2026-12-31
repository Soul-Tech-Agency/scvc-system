# Compra de insumos: what came ("Entrega") and who only receives

**Route:** `/financeiro/compras-de-insumos/{id}` and the list `/financeiro/compras-de-insumos` · **Layout:** App · **Users:** who receives in the yard, on a phone; the office, on desktop · **Company kinds:** farm and grain merchant · Adds to [input-purchase.md](input-purchase.md) and [input-purchases.md](input-purchases.md).

Rules: `docs/product/features/farm-input-receipt.md` (AC-8, AC-11, AC-12, AC-14 to AC-19, AC-26, AC-35, AC-46).

**Shown** on every purchase that waited for its goods, also with `input_receipts_active` of `GET /finance/settings` turned off again (AC-57). Who only receives enters only while it is `true`. "Estornar recebimento" also needs `INPUT_PURCHASE_UNDO_ASKS_REASON` (`src/lib/records/movements.ts`).

| Act | Permission |
|---|---|
| Open the list and the purchase | owner, `input_purchase:read`, or `input_receipt:create` (without values) |
| Estornar recebimento | owner or `movement:create`, with `movement:read` |

## The section "Entrega"

After "Itens", only for a purchase that waited for its goods (`awaits_delivery`).

- Per item: "Comprado {quantidade} · Recebido {quantidade}" and, while something is missing, "Falta receber: {quantidade}". Two lines of the same product read "{produto}, item 2".
- What was closed as not coming: "Não veio: {quantidade}, {valor}" (no value for who sees no price) and "Encerrado por {nome} em {data}: {motivo}". A reopened one stays, with "Estornado por {nome} em {data}: {motivo}". A purchase of which nothing came and all was closed reads "Não recebida." in the status block, and doesn't wait for the stock.
- **"Recebimentos"** (`receipts[]`, in the order of the server): the date and who received it; each item's quantity; with excess, "A mais: {quantidade}. Motivo: {texto}". No cost in this list, for anybody. None: "Nada foi recebido ainda."
- Undone: "Estornado por {nome} em {data}: {motivo}", with no button. One undone with its purchase shows the purchase's reason. One the stock refused reads "Estornado em {data}: O estoque não pôde dar entrada neste recebimento."
- "Aguardando o estoque", with no button, while the receipt has no entry in the stock; the page reads again every 3 seconds and, after 40 tries, offers "Atualizar". It is said only when the whole list of entries came (up to 100). Past 100 entries in one purchase, "Estornar recebimento" is on the movement's page.
- "Estornar recebimento" (its name says the date) opens the shared dialog "Estornar o recebimento de {data}?", with the required "Motivo do estorno". Afterwards the focus goes to the status heading.

The acts "Encerrar o que falta" and "Reabrir o que falta" (part 8b) wait for the server's part 6.

## Who sees no price

With `input_receipt:create` and without `input_purchase:read`, no money and nothing of the bill is drawn: no total, cost, freight, category, pedido, troca, links to the conta or the movements, notes attached, "Como corrigir", or history; and nothing refused is asked of the server. They see the supplier, the date, the nota's number, the items, the quantities, and the receipts. The status block says what is missing, or "Recebida.", and never the bill.

In the list, the column "Total" isn't there, the row's menu only has "Ver compra", and the filters by supplier and by product need `partner:read` and `product:read`.

With the switch off, the page and the list answer "Sem permissão para ver esta página", as before.
