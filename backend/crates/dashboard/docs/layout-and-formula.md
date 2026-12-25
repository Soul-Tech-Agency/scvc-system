# Layout, formula and arithmetic

## Entities

### Dashboard

One per `(company_id, user_id)`.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id, user_id | `Uuid` | unique together |
| version | `i32` | 1 on the first save, +1 on every write, the reset included |
| layout | `Layout` | at most 24 cards, unique card ids; the order is the order on screen |

A member with no row reads version 0 and no cards. The reset keeps the row, so a tab opened before it gets 409.

### Card

| Field | Rules |
|---|---|
| id | made by the client; by the server for a suggestion |
| kind | `number`, the only one |
| title | 1 to 60 characters, trimmed, no control or bidi characters. Personal data |
| width | 1 to 3 columns |
| format | `auto`, `number` (as `auto`; the screen hides the unit), `integer`, `percent` |
| formula | below |

### Fields of a later version

A stored card may also have `grid` (`{ x, y, w, h }`, on 12 columns), `model` (a short identifier) and `phone` (the order on a phone). Nothing in this version writes them. They are read and kept so that going back from the version that does loses nothing.

- **They never cross the API.** No answer has them, and one sent in a `PUT` or a preview is an unknown field (400), so a client can neither set nor change them.
- A save takes them from the stored card with the same id, whatever else changes in it. A new card has none, and a removed one takes its own away.
- Their values are not checked. A malformed one is kept as it is stored, and the card works.
- With another unknown field, or anything else this version cannot read, the card is an unsupported one, kept whole.
- They do not count in the 36 KB of a save, which is the body's. Well formed, they add about 2 KB to 24 cards, far from the table's 65 536 bytes. A number-card layout at the limit is stored in less than 65 536 bytes with them. A save that kept values take over that limit fails (500) and changes nothing.
- The screen also accepts them in a card, for a tab of this version still open when a later one is published. It sends them back as received; if the server has gone back to this version by then, the save is a 400 until the page is reloaded.

### Unsupported card

A stored card this build cannot read, by the rules of a save: another `kind`, no `formula`, an unknown metric, chart, field or shape, a limit it breaks. What still makes the whole layout unreadable (500) is the layout itself: a card without a valid `id`, two cards with the same one, more than 24, or any field beside `cards`. **A later version that changes the layout, and not a card, needs a publish of its own first, with a reader that tolerates the change.**

- It is kept exactly as it is stored and is never evaluated. The other cards work.
- It is answered as `{ id, kind: "unsupported", title, width }`; `title` and `width` only when they can be read.
- A save carries it as `{ id, kind: "unsupported" }` (a `title` and a `width` sent are ignored) and the stored card stays, unchanged, in the position sent.
- One stored that a save leaves out **goes back** after the card it followed, so a client that does not know it cannot erase it. It counts for the 24 cards: with no room for it the save is refused, and nothing is lost.
- It leaves only when its id is in the save's `remove_unsupported`, with the reset, or with suggestions that replace every card.
- 400: an `unsupported` card or a `remove_unsupported` id that is not stored, and a readable card with the id of an unsupported one that stays. 409 `conflict`: either of the two for a card this build reads (a tab open across a rollback and a return).
- Big or exact numbers in a card, of any kind, are always text: a JSON number is not kept digit by digit.
- What a member sends is read as strictly as ever.

## Formula

A tree: `{ "metric", "params" }`, `{ "const" }`, or `{ "op", "args" }`.

- `add` and `mul` take 2 to 8 args, `sub` and `div` exactly 2.
- At most 12 leaves and a depth of 12, counting the leaf. The depth is checked while the tree is read.
- A constant is a string with up to 13 integer digits and 6 decimals.
- A parameter the metric does not take is refused; `product_id` and the `owner` of `inventory.stock` are required where they apply; `season` goes only with the current harvest.

## Errors of a save

Unknown fields, an unknown `kind` or `format`, and a body over 36 KB are 400. Everything else is 422 `invalid`, with `field` as the path: `cards/3/title`, `cards/3/formula`, `card/format` in a preview, or `cards` for the whole layout.

These need the product, read from the company:

| Refused | Field |
|---|---|
| a harvest, a type, or a harvest-only metric on a product that is not grain ("Este produto não tem safra.") | formula |
| a current-harvest leaf without `season` in a formula of two or more leaves | formula |
| `percent` on a result with a unit | format |
| more than 48 source calls in the whole layout | `cards` |

None of them is raised for a product that is not found. The product's name appears in a message only to a member with `product:read`. A metric the member cannot read is accepted.

## Arithmetic

`Amount` wraps `Ratio<i128>`. Any numerator or denominator above 10^36, or any overflow, is `too_large`. The divisor is tested before the division, and zero is `division_by_zero`. The answer is rounded once, half away from zero:

| Unit | Decimals |
|---|---|
| R$, R$/sc, R$/kg, R$/t, sc, t, a product's own unit | 2 |
| kg, count | 0 |
| none | 4 |

`integer` always has 0 decimals; `percent` is the exact value × 100 with 2 decimals.

**Units of a result:** the same unit keeps it in `add` and `sub`; a unitless factor or divisor keeps the unit; a unit ÷ itself is unitless; R$ ÷ quantity is a price, and quantity × its price is R$. Any other mix is unitless with the `mixed_units` warning and the units involved. The own units of two different products are different units.

## Usecases

All need a person (`require_user`) and no permission.

| Usecase | Rules |
|---|---|
| `get` | version 0 and no cards without a row |
| `update` | replaces the layout, except the unsupported cards (above). The `field` of an error is the position sent; a stale `version` is 409 `conflict`. A row that disappears after it was read is also 409 |
| `reset` | empties the layout; version 0 without a row answers version 0 and writes nothing |
| `suggest` | see `catalog-and-evaluation.md` |
| `purge_of_user`, `purge_of_company` | `System` only, from the events |
