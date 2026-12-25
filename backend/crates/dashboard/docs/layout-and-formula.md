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

A number card. A ready-made chart is a `ChartCard` (`charts.md`).

| Field | Rules |
|---|---|
| id | made by the client; by the server for a suggestion |
| kind | `number`. A stored number never turns into a chart, nor a chart into a number: 422 on `cards/3/kind` |
| title | 1 to 60 characters, trimmed, no control or bidi characters. Personal data |
| width | 1 to 3 columns, for the versions without the grid; derived from the place when there is one |
| format | `auto`, `number` (as `auto`; the screen hides the unit), `integer`, `percent` |
| formula | below |

### Place, model and order on the phone

Three optional fields of a stored card of any kind (ADR 0030 D14.1). `layout_schema` stays 1. They change no value.

| Field | Accepted | Absent |
|---|---|---|
| `grid` | `{ x, y, w, h }`, whole cells on 12 columns: `x` from 0, `y` 0 to 999, `x + w` at most 12. A `number` has `w` 3 to 12 and `h` 2 to 6; a `chart`, `w` 4 to 12 and `h` 3 to 8; an unsupported card, `w` 1 to 12 and `h` 1 to 999 | the screen places the card |
| `model` | `^[a-z_]{1,40}$`. The server does not know the names | automatic |
| `phone` | 0 to 999, ties allowed | after the ones that have it |

- **Absent in a save, a field stays as it is stored** under that id, so a client that does not know it loses nothing. `model: null` goes back to automatic. A new card has only what is sent, and a removed one takes its fields away. A `grid` or a `phone` can be replaced, not cleared.
- **`width` is derived with an accepted `grid`,** sent or stored, and the one sent is ignored: `w` up to 4 is 1, up to 8 is 2, more is 3.
- **Refused, 422 on `cards/{i}/grid`:** a sent place out of the grid, a size out of the card's bounds, and a place over another one sent. 422 on `model` and `phone` out of the table above; another shape or type is 400.
- **A kept place gives way:** when it overlaps one sent, or one kept of a card before it, its `grid` is dropped, and never a 422. The answers also leave out the place of the second of two stored ones that overlap.
- Empty rows are accepted. The server computes no place: a card without one is answered without one, and nothing stored is rewritten on reading.
- **A stored value that is not accepted never makes a card unreadable.** It is kept as it is, takes no room, is never answered, and leaves only when a new one is sent. This must hold for every later version: what is stored is read forever.
- A preview takes the three fields and ignores them.
- **Size:** they count in the 36 KB of a save when sent. Well formed, they add about 2 KB to 24 cards, so a dashboard that fit in the 32 KB of release 1 can save its first places. What the save does not carry, a kept field or a large unsupported card, can take the stored layout over the table's 65 536 bytes; that save fails (500) and changes nothing.
- **Release rule:** the version that writes them is published after the one that only keeps them. After the first place is saved, going back to release 1 is not allowed.

### Unsupported card

A stored card this build cannot read, by the rules of a save: another `kind`, no `formula`, an unknown metric, chart, option, field or shape (a chart with `series` included), a limit it breaks. What still makes the whole layout unreadable (500) is the layout itself: a card without a valid `id`, two cards with the same one, more than 24, or any field beside `cards`. **A later version that changes the layout, and not a card, needs a publish of its own first, with a reader that tolerates the change.**

- It is kept as it is stored, except for its place, and is never evaluated. The other cards work.
- It is answered as `{ id, kind: "unsupported", title, width, grid, phone }`; each after `kind` only when it can be read.
- A save carries it as `{ id, kind: "unsupported" }` (a `title` and a `width` sent are ignored) and the stored card stays, unchanged, in the position sent. With a `grid` or a `phone`, only these change in it, and `width` with the `grid`.
- One stored that a save leaves out **goes back** after the card it followed, so a client that does not know it cannot erase it. It counts for the 24 cards: with no room for it the save is refused, and nothing is lost.
- It leaves only when its id is in the save's `remove_unsupported`, with the reset, or with suggestions that replace every card.
- 400: an `unsupported` card or a `remove_unsupported` id that is not stored, and a readable card with the id of an unsupported one that stays. 409 `conflict`: either of the two for a card this build reads (a tab open across a rollback and a return).
- Big or exact numbers in a card, of any kind, are always text: a JSON number is not kept digit by digit.
- What a member sends is read as strictly as ever.

## Formula

A tree: `{ "metric", "params" }`, `{ "const" }`, `{ "op", "args" }`, `{ "fn", "args" }`, or `{ "card" }` (both below).

- `add` and `mul` take 2 to 8 args, `sub` and `div` exactly 2.
- At most 12 leaves, every constant included (the places of `round` too), and a depth of 24, counting the leaf and the comparison of an `if`. The depth is checked while the tree is read.
- A constant is a string with up to 13 integer digits and 6 decimals.
- A parameter the metric does not take is refused; `product_id` and the `owner` of `inventory.stock` are required where they apply; `season` goes only with the current harvest.

### Functions

The name is stored, so a formula reopens as it was written.

| `fn` | `args` | Value | Unit |
|---|---|---|---|
| `sum` | 2 to 12 | as `add` | as `add` |
| `avg` | 2 to 12 | the sum ÷ how many; the count is not a leaf | as `add` |
| `min`, `max` | 2 to 12 | exact comparison | common |
| `if` | `{ "cmp", "args": [a, b] }`, then, otherwise | the condition, then only the chosen side | common to the two sides; the comparison adds its own warning |
| `if_error` | value, fallback | the fallback only when the value is `division_by_zero` | common |
| `abs` | 1 | without the sign | kept |
| `round` | value, `{ "const": "0" }` to `"6"` | half away from zero; the only rounding before the answer | kept |

- `cmp` is `eq`, `ne`, `lt`, `le`, `gt` or `ge`, between exact values, only as the first argument of `if`.
- **Common unit:** a side made only of fixed numbers takes the unit of the others, with no warning of its own; the rest follow `add`. Only the values count: an `if` between two fixed numbers is fixed whatever its condition compares, also inside another function or operation. A condition that mixes units still warns. All sides fixed: no unit. The unit and the warning come from the shape, never from the side chosen.
- **A figure without permission, unavailable, failed or without harvest** gives the card that state wherever it is: in the condition, in the side not chosen or inside `if_error`. `Formula::metrics()` walks all of them, and every check uses it.
- A division by zero or a value too large in the side not chosen does not matter; in the condition it does. With two problems, the first in the order of the args is the card's, and `if_error` looks only at that one.
- A formula with a function never answers `lines`: a current-harvest leaf in it names its `season`, even alone.
- A version without functions reads a card that uses one as unsupported and keeps it whole.

### Another card

`{ "card": "<id>" }` is a leaf: another number card of the same dashboard.

- **Resolved first.** `References` puts the used card's formula in its place, and only that formula goes to the permission check, the 48 calls, the units and the arithmetic. So the value is exact, before the used card's rounding and `format`; its filters, unit, warnings, harvests and state come with it, and what it reads is read once. `Formula::Card` alone has no figure: never check or evaluate a formula that was not resolved.
- **Permission:** a figure hidden in a used card, at any distance, makes the card `no_permission`, also when the formula has a circle or another problem. No source is called for it.
- **Measured once per card,** without building the tree: the 12 numbers and the depth of 24 count those of the used cards.
- **Problems:** a circle, itself included; more than 12 numbers or a depth of 24; a used card that answers `lines`, or that is a chart; `percent` on a result with a unit. A save is refused only when it introduces one: the formula of the card is new or changed, or the problem was not there before and the save changed the card's format or a card it uses. The error is on the card whose formula changed. When that card uses no other, it breaks nothing of its own: the error is on the first card that breaks, and the message of the numbers, of the depth and of `percent` names it.
- **Already stored,** a problem never stops the save of another card. The card answers `unavailable` with `card_not_usable`, reads nothing and counts no call, and so does every card that uses it.
- **Always accepted:** a card that is not in the dashboard (`card_removed`, the same for the card of another member) and an unsupported one (`card_not_usable`).
- **Preview:** `uses` has the unsaved cards the formula needs, at most 23. They win over the stored ones. A problem is 422 on `card/formula`, or on `uses` for a rule of one of them; with a `card_id` it is `card_not_usable`.

## Errors of a save

Unknown fields, an unknown `kind`, `format`, chart or chart option, and a body over 36 KB are 400. Everything else is 422 `invalid`, with `field` as the path: `cards/3/title`, `cards/3/formula`, `cards/3/ready/options/months`, `card/format` in a preview, or `cards` for the whole layout.

These need the product, read from the company:

| Refused | Field |
|---|---|
| a harvest, a type, or a harvest-only metric on a product that is not grain ("Este produto não tem safra.") | formula |
| a current-harvest leaf without `season` in a formula with an operation or a function | formula |
| `percent` on a result with a unit | format |
| more than 48 source calls in the number cards together, those of the cards they use included. A chart is evaluated alone (`charts.md`) | `cards` |

None of them is raised for a product that is not found. The product's name appears in a message only to a member with `product:read`. A metric the member cannot read is accepted.

## Arithmetic

`Amount` wraps `Ratio<i128>`. Any numerator or denominator above 10^36, or any overflow, is `too_large`. The divisor is tested before the division, and zero is `division_by_zero`. Except for `round`, a value is rounded once, in the answer, half away from zero:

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
