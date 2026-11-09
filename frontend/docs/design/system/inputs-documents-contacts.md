# Inputs and formats: documents, phone, e-mail, codes, display, fiscal formats (sections 7.6 to 7.12)

### 7.6 Documents (`DocumentInput`)

One field for CPF or CNPJ.

- **Mask:** up to 11 digits it shows the CPF mask `000.000.000-00`; as soon as a 12th character is typed, or any letter, it switches to the CNPJ mask `AA.AAA.AAA/AAAA-00`: the first 12 positions accept letters and digits, the last 2 only digits (alphanumeric CNPJ). Letters are shown in uppercase. Input is `inputMode="text"` with `autocapitalize="characters"` and `autocomplete="off"`.
- **Value:** without punctuation, uppercase (`12ABC34501DE35`). The form keeps it so, and the API receives it so.
- **Validation** (mirrors the backend): 11 characters → CPF check digits; 14 → CNPJ check digits (character value = ASCII − 48, weights and rules in `shared_kernel`); a sequence of one repeated character is invalid. Messages: "Informe um CPF ou CNPJ." (empty), "CPF inválido. Confira os números." (11 characters), "CNPJ inválido. Confira os caracteres." (14), "Documento incompleto. Um CPF tem 11 caracteres e um CNPJ tem 14." (other lengths, shown on blur).
- **Display:** always masked (`Document` component): "123.456.789-09", "12.ABC.345/01DE-35".

### 7.7 Phone (`PhoneInput`)

- **Mask:** Brazilian, `(00) 00000-0000` for 11 digits and `(00) 0000-0000` for 10, switching at the 11th digit. `inputMode="tel"`, `autocomplete="tel-national"`.
- **Value:** the digits with `+55` in front (`+5514999999999`); the field never asks for the country code, and pasting a number that starts with `+55` or `55` removes it.
- **Validation (the backend's `Phone`, nothing stricter):** the national number has 10 or 11 digits, does not start with 0, and its second digit (the second of the DDD) is not 0. The frontend does **not** check that the DDD exists, nor that an 11-digit number has a 9 as its third digit: the backend only normalizes and does not check them, so a field that did would refuse numbers the API accepts, and a list of area codes would go stale. If the product owner wants either check, it goes into the backend first (Q61).
- **Messages:** "Informe o telefone com DDD." (empty or short), "Confira o telefone. Exemplo: (14) 99999-9999." (a length other than 10 or 11 digits, or a DDD that breaks the rule above). For a phone the API refuses anyway, the field shows the API's message ("Telefone inválido.") under it.
- Sign-up uses the label "Celular" because the access code may go by WhatsApp; other forms use "Telefone".

### 7.8 E-mail, CEP, contact

- **E-mail:** `type="email"`, `inputMode="email"`, `autocomplete="email"`, trimmed, shown as typed and sent in lowercase. Message: "Confira o e-mail. Exemplo: nome@empresa.com.br.".
- **CEP (`CepInput`):** mask `00000-000`, `inputMode="numeric"`, `autocomplete="postal-code"`; sent as 8 digits. Messages: "Informe o CEP." (empty, when the form needs it) and "CEP inválido. Use 8 números." (incomplete). There is no lookup from the CEP: the frontend only talks to the Rust API.
- **Contact (`ContactInput`):** one field that takes an e-mail or a phone, with the backend's rule (`Contact` in `auth` and in `party`, decided in Q62): **a value with "@" is an e-mail; anything else is a phone.** The field classifies the text on every change and never by its first character.
  - **Keyboard:** the field is `type="text"` with `inputMode="email"`, `autocomplete="username"` (sign-in) or `off`, `autocapitalize="none"`, `spellcheck="false"`. It always opens the e-mail keyboard on a phone and **cannot switch to the phone keypad** once the person starts typing a phone: the rule that tells the two apart is "has an @", which is not known until the person has typed it, so the keyboard cannot be chosen from the first characters. Digits are one tap away on that keyboard. A screen that wants the keypad uses `PhoneInput` (7.7) and asks for the phone alone.
  - **With "@":** plain text, trimmed, shown as typed, sent in lowercase; validated as in "E-mail" above.
  - **Without "@":** a phone. While the text has only digits and phone punctuation (digits, spaces, `(`, `)`, `-`, `+`), the phone mask applies as in 7.7 (`+55` or `55` pasted in front is dropped; the value is sent as `+55…`). Once a letter appears with no "@" yet, the mask stops and the text stays as typed (the person is on the way to an e-mail); if it is still without "@" on blur or submit, it is a phone that fails.
  - **Helper** (only on screens that send a code), by classification: empty, the screen's neutral line, and only then; with "@", "O código será enviado por e-mail."; without "@" and with phone characters only, "O código será enviado por WhatsApp."; without "@" and with a letter, **no helper at all**: not the neutral line either, because the field neither says e-mail nor WhatsApp until the "@" arrives. A screen's own neutral line never shows beside typed text.
  - **Messages:** four, by what the text is:
    - empty: "Informe seu e-mail ou celular." (the screen may name the person, as member-form does);
    - with "@" and not an e-mail: "Confira o e-mail. Exemplo: nome@empresa.com.br.";
    - without "@", with **no digits or too few of them** (fewer than the 10 a national number has, after a leading `+55` or `55` is dropped as in 7.7; a "+" alone has none): "Informe o celular com DDD. Exemplo: (14) 99999-9999.";
    - without "@", with enough digits and **anything else that is not a phone** by the rule of 7.7 (more than 11 digits, a leading 0, a DDD that starts with 0, or letters mixed among the digits): "Confira o celular. Exemplo: (14) 99999-9999.".

    So the first asks the person to fill in what is missing and the second asks them to check what they typed. A text with letters and no digits at all (someone halfway through an e-mail) gets the first. For a contact the API refuses anyway, the field shows the API's message ("Informe um e-mail ou telefone válido.", `invalid` on `contact`) under it. `PhoneInput` (7.7), which asks for a phone alone, keeps its own two messages.

### 7.9 Access code (`CodeInput`)

`InputOTP` with 6 slots in a single group (`pattern` digits only), `inputMode="numeric"`, `autocomplete="one-time-code"`. Slots are 44 px wide and tall, `text-xl`, `tabular-nums`, and **joined**: shadcn's own `InputOTPGroup` look, one shared border with a divider between slots and the rounded corners only at the two ends, so the row is 6 × 44 = 264 px (decided in Q63). There are no gaps between slots: the row fits 320 px without scrolling, and being one connected control it reads as one field. The slot in focus has the focus ring (2 px `ring`, `ring-offset-2`) and a caret; an invalid code puts `border-destructive` on the whole group. It accepts paste of the whole code (with spaces or a dash, which are ignored) and the browser's or phone's code suggestion. It submits by itself when the 6th digit is typed, and says so in its helper text ("Ao digitar o último número, entramos sozinhos."), so the change is announced beforehand (WCAG 3.2.2); the form also has a visible submit button. On a wrong code the slots clear, an error appears under them, and focus returns to the first slot. Label: "Código de 6 dígitos". A paste is never blocked (WCAG 3.3.8).

### 7.10 Display components

`Money`, `Quantity`, `DateTime`, `Document`, `Phone` take the raw API value (cents, grams, ISO string, normalized text) and render it per this section, with `tabular-nums` and, in tables, `text-right` for money and quantities. An absent value renders "—" with the hidden text "não informado". They never show ids.

`Duration` takes a whole number of minutes and renders the hours worked as `8h04`: hours without padding, minutes with two digits, `tabular-nums`; zero is `0h00`; a month's total reads `142h30`, and above a thousand hours the thousands dot is used (`1.002h30`). An absent value renders "—" with the hidden text "não informado". The minutes are truncated by the API, never rounded by the screen. `Area` shows an area in the three units (7.13).

**A payment account (`PaymentAccountSummary`, `components/shared`).** It renders one of a partner's ways to be paid (`screens/party/payment-accounts.md`) and is also the "Como pagar" block of a conta a pagar (`screens/finance/title.md`), which is why it is shared: `party` and `finance` both need it and neither imports the other. It takes the account as the API sends it (`method`, `pix`, `bank_account`, `holder`, `notes`, `primary`) and the partner's name (for "O próprio {nome}"). The first line is the method with its icon (PIX `QrCode`, Conta bancária `Landmark`, Boleto `Barcode`, Cheque `PenLine`, Dinheiro `Banknote`; the icon never replaces the word) and, for the principal, the badge **Principal** (6.9). Then a `dl`: for **PIX**, "Tipo da chave" (CPF ou CNPJ, Celular, E-mail, Aleatória) and "Chave" shown as the type asks (`Document`, `Phone`, the e-mail as typed in lowercase, a random key in `font-mono` and `break-all`) with the copy button; for a **conta bancária**, "Banco" (the code and the kind: "001 · Corrente"), "Agência" and "Conta" each with its copy button; for boleto, cheque, and dinheiro, nothing more. Always "Titular" ("O próprio {nome}", or "{nome} · {CPF ou CNPJ}", the document masked) and "Observações" ("—" when empty). The copy buttons are those of 6.3: "Copiar" with `Copy`, "Copiado" with `Check` for 3 seconds, accessible names "Copiar chave PIX", "Copiar agência", "Copiar número da conta" (while copied, "Copiado chave PIX" and so on), and a hidden polite status ("Chave PIX copiada.", "Agência copiada.", "Número da conta copiado.") that never repeats the value. A key, an agency, and an account number are never put in a toast, a `title`, a log, the URL, or the query cache's keys; they are real selectable text.

**A name the scale left blank.** The scale may send a product, a participant, or a discount with a code and no name (`name` is `null` in the ticket's `product`, `participants[]`, and `discounts[]`, and in the code lists). Every screen that shows such a name shows "Código {código}" in its place, in `text-muted-foreground`, and leaves out the separate "código {código}" line that would only repeat it. The name is never invented. The name on a ticket stays the one it came with; the name of a code (`name` in the lists) is the latest one the scale sent, and a ticket without a name never erases it.

### 7.11 Fiscal and file formats

| Value | Display | Input | Messages |
|---|---|---|---|
| NCM | 8 digits as `0000.00.00` ("1201.90.00"), `tabular-nums` (`Ncm`) | `NcmInput`: mask `0000.00.00`, `inputMode="numeric"`, accepts a paste with or without dots, sends 8 digits | "Informe o NCM." · "NCM inválido. Use 8 números." |
| CFOP | 4 digits as typed ("5101") | a text field, `inputMode="numeric"`, `max-w-32`, no mask | "Informe o CFOP com 4 números." |
| Chave de acesso | 44 characters, which may include letters, in 11 groups of four, separated by spaces, `font-mono`, selectable, with a "Copiar" button (`AccessKey`; accessible name "Copiar chave de acesso", then "Copiado chave de acesso" for 3 seconds as the audit's copy buttons do, and the polite status "Chave de acesso copiada.") | `AccessKeyInput`: digits and letters (`[0-9]{6}[0-9A-Z]{12}[0-9]{26}`), lower case becomes upper case, grouped by four as typed, accepts a paste with spaces, dots, or dashes, sends 44 characters | "Informe a chave de acesso." · "A chave de acesso tem 44 caracteres." · "Chave de acesso inválida. Confira os caracteres." (the last digit is a check digit: modulo 11 of the first 43, each valued at its ASCII code minus 48, weights 2 to 9 from the right, repeating; remainder 0 or 1 gives 0, otherwise 11 minus the remainder) |
| Inscrição estadual | as stored; "Isento" for `ISENTO`; "Sem inscrição" when none | digits only (and the word ISENTO where the form allows it) | "Informe a inscrição estadual. Use só números." |
| Número and série of a note | whole numbers without separators, `tabular-nums` | digits | "Informe o número da nota." |
| Size of a file | `FileSize`: base 1.024, with "KB", "MB", and from 1.024 MB "GB", no decimal under 1 MB and one from 1 MB ("310 KB", "1,2 MB", "48,3 MB", "1,2 GB"; GB is for the backup panel, `screens/admin/backups.md`); a file with content but smaller than 1 KB reads "1 KB", and only an empty one reads "0 KB" | — | — |
| A contact, partly hidden | the e-mail keeps its first letter and the domain ("l•••@fazenda.com.br"); the celular keeps the area code and the last four digits ("(14) •••••-1111") | — | — |

Dates of a note's answers use the seconds format of the audit screens ("14/10/2026 14:31:07", 7.4).

### 7.12 A value too large to show

The API's integers are 64-bit; the browser keeps an integer exact only up to `Number.MAX_SAFE_INTEGER` (9.007.199.254.740.991, which is about R$ 90 trillion in cents). The finance module also leaves a figure out on purpose when it does not fit in 64 bits: a contract's `margin_total` is `null`, with `margin_per_sack` still given, for absurd quantities (around 10^17 grams). The screen never shows a rounded number in either case.

- **The text is "Valor muito grande"**, in `text-muted-foreground`, in the place of the number, with the unit left out. `Money`, `Quantity`, and any other display component take this form by themselves when the integer they receive is above `Number.MAX_SAFE_INTEGER` (or below its negative), so no screen decides it.
- **The raw value is in a tooltip,** with the words "O valor passa do que a tela mostra com exatidão. Valor exato: {dígitos} {centavos | gramas | mililitros | unidades}." The digits are the integer as the API sent it, with no separator and no rounding. The element is focusable (`tabIndex=0`), the tooltip opens on hover and on focus from 768 px (it is a `Tooltip`, 5.1), and below 768 px a tap opens a `Popover` with the same text, so the value is never only a tooltip (the rule of 5.1). The same sentence is visually hidden text after the label, so a screen reader reads it with no hover.
- **When the API gave no number** (`margin_total` is `null` and `margin_per_sack` has a value), the label is the same and the tooltip says "O total passa do que o sistema consegue calcular. A margem por saca está certa." with no raw value, because none exists. The screen says it for the figure it knows is missing (`contracts.md`, `contract.md`).
- **The exact digits above 2^53 need the client to read the response's integers as text,** because a plain `JSON.parse` rounds them before any component sees them. That is a decision for `frontend-dev` (Q79 in 14.2): until it is taken, the tooltip shows the digits the browser holds and the sentence "(valor aproximado)" after them.
- **Inputs are the other half:** a typed value the browser cannot keep exact is refused with "Quantidade grande demais. Confira o número." (7.2, Q65); `MoneyInput` follows the same rule with "Valor grande demais. Confira o número.".

---
