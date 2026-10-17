# Inputs and formats: money, quantities, dates (section 7 intro and 7.1 to 7.5)

## 7. Inputs and formats

Money, quantities, dates, and documents are formatted by helpers in `lib/` (`formatters`, `units`, `masks`) and shown by the display components. The API's formats are in `frontend/CLAUDE.md`; here is how they look and behave.

**Validation mirrors the backend and is never stricter.** The backend is the authority (`frontend/CLAUDE.md`, Forms): a form's Zod schema repeats the rules the backend applies, so the person finds the error before sending, and nothing more. A field never refuses a value the API accepts, because then a legitimate value could not be saved and the two rules would drift apart. When a check is useful and the backend lacks it (an area code that exists, the ninth digit of a mobile number), it is asked of the backend as a change in the shared value object (Q61); only when the backend validates it does the frontend add the same check, in the same release. The masks and the messages below follow this rule.

### 7.1 Money

- **Display:** `Intl.NumberFormat('pt-BR', { style: 'currency', currency: 'BRL' })` → "R$ 1.234,56". Right-aligned, `tabular-nums`. Negative values use the minus sign "−" (U+2212) before the symbol ("−R$ 1.234,56") and `text-destructive`; the sign carries the meaning, the color only helps. Zero is "R$ 0,00". Null is "—". A value too large for the browser to keep exact is "Valor muito grande" (7.12).
- **Input (`MoneyInput`):** `InputGroup` with the prefix "R$" and a right-aligned value. Typing digits fills from the right (typing 1, 2, 3, 4, 5 gives "123,45"); Backspace removes the last digit; `inputMode="numeric"`. Pasting "1.234,56" or "1234,56" is read as pt-BR; a pasted "1234.56" (one dot followed by one or two digits) is read as decimal. The form value is an integer of cents, computed with integer math. Messages: "Informe um valor." (empty), "Informe um valor maior que zero." (when the screen requires it).
- **Price per saca and other rates:** a price of grain is per saca of 60 kg and always written with it: "R$ 121,00 / sc" (the `Money` display takes `per="sc"`; the same for "R$ 8,50 / km", "R$ 95,00 / t", "R$ 120,00 / h"). `MoneyInput` takes a right addon with the same words ("por saca", "por km"). The API's price is in cents per saca.
- **Value of a quantity:** the screens that show a value before the API answers (a purchase being typed, a fixation) compute it as the backend does: `quantity in grams × price per saca in cents ÷ 60.000`, in integer math, rounded half up to the cent (`lib/units.ts`, `valueOf`). It is a preview; the API's number is the one saved and shown afterwards.
- **A balance that can be negative** (the opening balance of an account): `MoneyInput` stays non-negative, because phone number pads have no minus key. A `Checkbox` "Saldo negativo" beside the field makes the value negative; the saved balance is then shown with the minus sign and `text-destructive` as above.

### 7.2 Quantities

- **Units:** the API sends the smallest unit (grams, milliliters, units). The screen says the unit it shows; the number is always followed by it: "12.500 kg", "208,33 sc", "1.200 L", "40 un". `sc` is a saca of 60 kg and only for grain, where the spec says so; `un` (unidade) is for products measured in units.
- **Display:** `kg` and `L` show up to 3 decimals without trailing zeros ("12.500 kg", "12.500,5 kg"); `sc` always shows 2 decimals; `un` is a whole number. Right-aligned, `tabular-nums`. A conversion to `sc` is for display only and rounds there; the stored value never changes. A signed quantity (a movement) takes "+" or "−" (U+2212) before the number.
- **Input (`QuantityInput`):** `InputGroup` with a right suffix that is the unit (or a `Select` of units when the screen allows more than one, default `kg` for grain). Decimal comma; accepts a dot as decimal when pasted. Up to 3 decimals for `kg` and `L`, 2 for `sc`, none for `un`. The form value is an integer in the smallest unit, computed with integer math (`kg` × 1.000 = g; `sc` × 60.000 = g, which stays whole with 2 decimals; `L` × 1.000 = ml). Messages: "Informe a quantidade.", "Use até 3 casas decimais." (2 for sc), "Use um número inteiro." (un), "A quantidade deve ser maior que zero.", and "Quantidade grande demais. Confira o número." for a value whose integer in the smallest unit the browser cannot keep exact (above 2^53 − 1, `Number.MAX_SAFE_INTEGER`; the API's integers are 64-bit, and a larger number would be rounded on its way in or out). The check runs after the unit conversion, so the same number can pass in `kg` and fail in `sc`; the form value is never set to a rounded number.
- **Grain in two units:** where a screen shows grain stock, it shows the kilos and, under them in `text-muted-foreground`, the sacas ("12.500 kg" over "208,33 sc"); in a single-line cell the sacas go in parentheses. Products outside grain show their own unit only.
- **Weights of a scale ticket** are whole kilograms (`i32`), not grams. `Quantity` and `QuantityInput` take `base="kg"` when the API's integer is in kilograms: the input accepts only whole numbers ("Use um número inteiro de quilos."), has the suffix "kg", and no unit `Select`; the form value is the integer as typed. Sacas beside a ticket weight are display only (kg ÷ 60, 2 decimals) and only when the ticket's product is grain.
- **Unit of a product:** the unit comes with the product (`kilogram` is shown as "kg", `liter` as "L", `unit` as "un"); a screen that shows a quantity of a product always has the product's unit at hand (see Q15 in section 14).
- **Finance trades in sacas.** On the finance screens (contracts, purchases, sales, withdrawals, fixations) a grain quantity is written with the saca first and the kilos under it ("200,00 sc" over "12.000 kg"; in a single-line cell "200,00 sc (12.000 kg)"), the opposite of the stock screens, and `QuantityInput` starts on `sc` (the unit `Select` still offers `kg`). The spec of each screen says so; the stored value is the same integer of grams. Quantities of supplies keep their own unit (kg, L, un).

### 7.3 Percent, counts, and plain numbers

Percent: "12,5%". Counts: "1.234". Never abbreviated (no "1,2 mil").

**Input (`PercentInput`).** The rate of a tax and the percentage of a commission are typed as a percent: an `InputGroup` with a right suffix "%", a right-aligned value, decimal comma, **up to 2 decimal places** (the API's limit; a third is refused with its message, never silently cut), no minus sign, `inputMode="decimal"`, `autocomplete="off"`. A pasted "1,63", "1.63", or "1,63%" is read as 1,63. The form keeps the value as the **decimal string the API takes** (`"1.63"`), built from the typed text with string and integer math (hundredths of a percent as an integer, as the module stores it), never from a float. The display writes it with its comma and the sign, as above ("1,63%", "0,50%", "14,00 %" in a quality limit, whose unit has its own spacing: 6.21). Messages, when the screen requires the range the API enforces for a rate: "Informe o percentual." (empty) and "Informe um percentual maior que 0 e até 100, com até 2 casas decimais." (0, above 100, or more than 2 places; the API's own sentence).

### 7.4 Dates and times

- **Display:** dates `dd/MM/yyyy`; time `HH:mm` (24 h); together in running text "14/10/2026 às 14:30", in tables "14/10/2026 14:30". Always in `America/Sao_Paulo`, through `date-fns` with `@date-fns/tz`. No relative times ("há 3 dias") in data.
- **Dates without time** come as `yyyy-MM-dd` and are parsed as calendar dates, never through `new Date('2026-10-14')` (which shifts the day in Brasília).
- **Hint format** in helpers: "dd/mm/aaaa".
- **Audit screens** (many records happen within the same minute) show seconds: "14/10/2026 14:30:07".

### 7.5 Date input (`DateInput`)

`InputGroup`: a text `Input` with the mask `dd/mm/aaaa` (`inputMode="numeric"`) and a `CalendarDays` icon button that opens a `Popover` with `Calendar` (pt-BR, week starts on Sunday, "hoje" highlighted). Typing is the fast path; the calendar is the alternative. Messages: "Informe uma data." and "Data inválida. Use dd/mm/aaaa." Time (`HH:mm`) is a second `Input` with the mask `00:00`, "Hora inválida. Use hh:mm.".
