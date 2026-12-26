# Parceiro com cadastro incompleto (sem CPF/CNPJ, sem telefone)

**Routes:** `/parceiros/novo`, `/parceiros/{id}`, `/parceiros`, `/` (Resumo), every screen with `PartnerCombobox`, and the NF-e refusals of `issue-invoice-dialog.md` and `invoice.md` · **Layout:** App · **Users:** the scale operator and the office clerk (register), anyone who reads partners (badge, banner, picker) · **Company kinds:** farm and grain merchant

Feature: `docs/product/features/partner-incomplete.md` (#79, revision 2, `po/partner-incomplete` 657f84ec), AC-13 to AC-19b, AC-20 (texts), AC-26. Contract: ADR 0026 (`build/arch-partner-incomplete` f23b0a00) D2, D3, D5 and "Q-2 (b), the duplicate-name warning". This spec **extends** `partner-form.md`, `partners.md`, `partner-optional-phone.md`, `system/patterns-pickers.md` 6.12, `screens/fiscal/issue-invoice-dialog.md` and `screens/fiscal/invoice.md`; everything they say still holds unless a section here replaces it.

**What "incomplete" means on screen.** The API decides it: `incomplete` and `missing_fields` (`["document","phone"]`, in that order) come in every `PartnerData`. The screen **never recomputes** the flag from `document`/`phone`; it only reads those two fields. `person_kind` (`individual` | `company`) is always present in responses.

Slices: F1 (`features/party/**`, `/parceiros` routes) owns sections 1 to 5 and the card component of section 6; F2 (`lib/**`, `components/**`, `app/(app)/page.tsx`) owns section 7 (picker), section 8 (refusal fix) and mounting the card.

## 1. The form (`/parceiros/novo`, `/parceiros/{id}` edit)

### 1.1 Layout delta

```
+------------------------------------------------------------------+
| Nome                                                             |
| [____________________________________________]                   |
| CPF ou CNPJ (opcional)            Tipo de pessoa                 |
| [_____________________]           ( ) Pessoa física              |
| Sem ele, o cadastro fica          ( ) Pessoa jurídica            |
| incompleto e não dá para emitir                                  |
| NF-e para este parceiro.                                         |
|                                                                  |
| Telefones (opcional)                                             |
| Nenhum telefone cadastrado.                                      |
| [ + Adicionar telefone ]                                         |
| Tipo de parceiro ...  (unchanged)                                |
```

- From 640 px, "CPF ou CNPJ (opcional)" and "Tipo de pessoa" share one row (`grid sm:grid-cols-2`), so showing or hiding "Tipo de pessoa" never moves the fields below. Below 640 px they stack, "Tipo de pessoa" right under the document.
- **Row reserve (from 640 px).** The row has a minimum height equal to its tallest state at the default text size: "Tipo de pessoa" with its error (today `min-h-44`, 11rem). With a document typed ("Tipo de pessoa" hidden) the space left under the helper (about 59 px more than the usual field gap at 1280 px) is **intended**: it is the price of the fields below never moving while the clerk types or erases the document. Do not shrink the reserve below the group-with-error height and do not collapse it when the group is hidden.
- **Text resize (WCAG 1.4.4).** "Tipo de pessoa" is a normal grid item in the row (in the flow, not absolutely positioned), so the row grows with its content. The minimum height keeps the no-move rule at the default text size; when the person enlarges text (e.g. 200% text-only at a wide viewport) and the group with its error is taller than the reserve, the row grows and the fields below move down. Nothing may overlap or be cut at any text size; no-move is secondary to that.
- The rest of the form (phones block of `partner-optional-phone.md`, types, inscrição estadual, address) is unchanged.

### 1.2 Fields (replaces the "CPF ou CNPJ" row of `partner-form.md` and adds one)

| Label | Type | Required | Shown when | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| CPF ou CNPJ (opcional) | `DocumentInput`, helper (`FieldDescription`) "Sem ele, o cadastro fica incompleto e não dá para emitir NF-e para este parceiro." | **no** (no asterisk, no "Informe um CPF ou CNPJ.") | always | empty; edit: the saved value | only when something was typed: "CPF inválido. Confira os números." · "CNPJ inválido. Confira os caracteres." · "Documento incompleto. Um CPF tem 11 caracteres e um CNPJ tem 14." (unchanged) · 409 `partner_document_in_use` (unchanged) · 422 on `document` "O CPF/CNPJ não corresponde ao tipo de pessoa." (API message, shown as returned) | `document`: no punctuation, uppercase; **omitted** on register when empty; on edit `null` when a saved value was emptied (clear, ADR 0026 D3), omitted when unchanged |
| Tipo de pessoa | `RadioGroup` in a `FieldSet` (legend "Tipo de pessoa"), two options "Pessoa física" (`individual`) and "Pessoa jurídica" (`company`) | **yes, only while it is shown** | the CPF/CNPJ field is **empty** (nothing typed, or only spaces) | new: none chosen; edit: the partner's `person_kind` (so clearing a saved document keeps its type, AC-13a) | "Informe se é pessoa física ou jurídica." (client, on submit; the same text when the API answers 422 on `person_kind`) | `person_kind`: sent **only** when the document is empty; never sent with a document (the API derives it, D2), so the form cannot itself produce the mismatch |

**Behaviour of "Tipo de pessoa".**
- It appears and disappears as the document field becomes empty or not; the value chosen is **kept** while hidden (the clerk who types a CPF and erases it finds the choice again). Edit: preselected from `person_kind`.
- Hidden means removed from the tab order and from the accessibility tree (not `display:none` on a still-focusable control). Its error, if shown, goes away with it.
- No live announcement when it appears: it appears after the field the person is in, in the tab order.
- Mismatch (422 on `document`, "O CPF/CNPJ não corresponde ao tipo de pessoa."): under "CPF ou CNPJ", focus on it. In practice it only happens on an edit whose partner had a stored kind and a race; the frontend sends no `person_kind` with a document.

**Read-only view and the "Dados" page.** A new row "Tipo de pessoa" after "CPF ou CNPJ": "Pessoa física" / "Pessoa jurídica" (from `person_kind`). "CPF ou CNPJ" empty: "—" with the hidden text "não informado" (as the address, AC-18).

### 1.3 The duplicate-name warning (AC-19a, ADR 0026 Q-2 (b))

**When:** on submit of a **new** partner ("Cadastrar parceiro" and "Salvar e cadastrar outro"), after the client validation passes, **only if the CPF/CNPJ is empty**. Never on edit **[assumption of AC-19a, kept]**; never with a document (the 409 covers it).

**Check:** `GET /partners?search={nome}&per_page=100` (`party_partner_list`). A match is an item whose `name`, lowercased, without accents and with spaces collapsed and trimmed, equals the typed name treated the same way **[AC-19a assumptions: case, spaces, accents ignored]**.

**On a match**, before sending `POST /partners`: `ConfirmDialog` (6.4, `simple`, **not destructive**):

```
+----------------------------------------------------+
| Já existe um parceiro com este nome. Continuar?    |
|                                                    |
| João da Silva · 123.456.789-09 · Produtor          |
| João da Silva · sem CPF/CNPJ · Cliente             |
|                                                    |
|                        [ Voltar ]  [ Continuar ]   |
+----------------------------------------------------+
```

- Title (`AlertDialogTitle`): **"Já existe um parceiro com este nome. Continuar?"** (exact).
- Description (`AlertDialogDescription`): a list (`ul`) of the matching partners, at most 3, each "{nome} · {CPF/CNPJ masked or "sem CPF/CNPJ"} · {tipos, comma separated}"; "e mais {n}" when there are more. Text only, no links (leaving the dialog would lose the form). Purpose: help the clerk see whether it is really the same person.
- Buttons: **"Voltar"** (`outline`, **initial focus**, Esc does the same) closes the dialog and returns focus to the submit button that opened it, with every field kept; **"Continuar"** (default) sends `POST /partners` as usual. While saving: "Cadastrando…", both buttons disabled, Esc ignored.
- After "Continuar" the normal success path runs (1.4), including "Salvar e cadastrar outro".

**When the check cannot run:** no `partner:read` (a member with `partner:create` only), a network error, any non-2xx: **save without warning** (the ADR's accepted limit: a missed warning, never a block). No error is shown for the check itself.

**Duplicate submit:** from the first click the submit buttons show "Cadastrando…" and are disabled through the check, the dialog and the save; Enter does nothing more while busy.

### 1.4 The notice after saving (AC-14)

On a successful save (register, "Salvar e cadastrar outro", edit) whose **response** has `incomplete: true`, the success toast carries a second line:

| Toast title (unchanged) | Description (new, exact) |
|---|---|
| "Parceiro cadastrado." / "Alterações salvas." | **"Cadastro incompleto: lembre de preencher CPF/CNPJ e telefone."** |

- `toast.warning` (the app's `Toaster` gives it the `TriangleAlert` icon; toasts keep the neutral popover colors, so the icon and the words carry the meaning), **not** an error; sonner announces it politely; it does not block navigation (the form still goes back to `/parceiros` or `retorno` as `partner-form.md` says), default duration ×2 (it carries two lines).
- Read from the response, not from the form (the API is the source of `incomplete`).
- With "Salvar e cadastrar outro" the polite status becomes "Parceiro cadastrado com cadastro incompleto. Formulário limpo."
- The same fixed sentence is used whatever is missing (AC-14 gives one text); see open question PO-1.

## 2. The list (`/parceiros`)

### 2.1 Badge (AC-15)

- In the "Nome" cell, after the link, a `Badge` **"Cadastro incompleto"**, variant `warning`, icon `TriangleAlert` (`system/patterns-badges.md`), on every row with `incomplete: true`. On 360 px it ends the name line and wraps under it when long.
- Its accessible name is the visible text; the reason is not in the badge (the partner's page says what is missing).
- "Documento" column: a missing document is "—" with the hidden text "Sem CPF/CNPJ" (the phone already has "—" / "Sem telefone", `partner-optional-phone.md`). Phone row on 360 px: the second line shows what exists; nothing when both are missing (no "—, —").

### 2.2 Filter "Só incompletos" (AC-15, AC-8)

| Control | Label | URL | API parameter |
|---|---|---|---|
| `Switch` in the `FilterBar` after "Tipo" (`FilterField kind="switch"`; inline at every width, the phone included: see below) | **"Só incompletos"** | `incompletos=sim` | `incomplete=true`; off: the parameter is **not sent** |

- Off by default; on applies at once and goes back to page 1; combines with search and type (AND). "Limpar filtros" turns it off. On a phone the list has 2 filters ("Tipo" and this switch), so both stay inline under the search and there is no "Filtros" sheet (`system/patterns-filters.md`, "On phones": "A list with 2 filters or fewer and nothing hidden keeps them inline"). Before #79 the list had only "Tipo", also inline, and never used the sheet. The switch row is at least 44 px tall on a phone (`min-h-11`). Its on/off state is the active-filter sign; no chip "Só incompletos" (visible filters do not repeat as chips, same pattern, "Active chips"). Should the list later reach 3 filters, the switch goes into the sheet and becomes a chip there.
- While on, a helper line under the title: "Mostrando só os parceiros sem CPF/CNPJ ou sem telefone."
- A URL with any other `incompletos` value is read as off (the frontend never sends a value the API answers with 400).
- The screen never sends `incomplete=false` (the spec allows it; no control needs it).

### 2.3 States (additions)

| State | What the user sees |
|---|---|
| Empty, only "Só incompletos" on | `Empty`, icon `CheckCircle2`, title "Nenhum cadastro incompleto", text "Todos os parceiros têm CPF/CNPJ e telefone.", button "Limpar filtros" |
| Empty, "Só incompletos" with search or type | the existing "Nada encontrado" (`partners.md`) |
| Loading, error, no permission, empty without partners | unchanged (`partners.md`) |

### 2.4 Accessibility

The switch is a labelled `role="switch"`; the result count keeps its polite announcement ("3 parceiros encontrados"). The badge is text plus icon (`aria-hidden` icon), never color alone; the warning colors meet 4.5:1 on their soft background (`tokens-color.md`).

## 3. The partner page, banner (AC-16, AC-19)

On `/parceiros/{id}` ("Dados" only, edit and read-only views), when `incomplete: true`: an `Alert` variant `warning` (icon `TriangleAlert`) **at the top of the content**, under the `PageHeader`/`SectionNav` and above the read-only `Alert` info when both show.

```
+------------------------------------------------------------------+
| (!) Faltam: CPF/CNPJ, telefone             [ Completar cadastro ] |
+------------------------------------------------------------------+
```

| `missing_fields` | Title (`AlertTitle`, exact) |
|---|---|
| `["document","phone"]` | **"Faltam: CPF/CNPJ, telefone"** |
| `["document"]` | **"Faltam: CPF/CNPJ"** |
| `["phone"]` | **"Faltam: telefone"** |

- **Button "Completar cadastro"** (`outline`, small; on 360 px full width 44 px under the title): **only with `partner:update`** (or owner). Without it (AC-19), the banner shows the title alone, no button and no substitute text.
- What the button does (the edit form is on this same page): scrolls to and focuses the **first missing field**: the "CPF ou CNPJ" input when `document` is missing; otherwise the "Adicionar telefone" button. Scroll is instant under `prefers-reduced-motion`, smooth otherwise. It does not open anything or change the URL.
- The banner reflects the **saved** partner (the `GET` response), not what is being typed; it goes away after a save that completes the partner (the page reloads the partner or leaves, as today).
- Not shown on "Contas para pagamento" or "Impostos retidos", nor on `/parceiros/novo`.
- The `Alert` is static content (no `role="alert"`): it is present on load, not an event.
- Complete partner: no banner, no space reserved.

## 4. Everywhere a document or phone is shown (AC-18)

Tables: "—" with a hidden text ("Sem CPF/CNPJ" / "Sem telefone"); `dl` rows: "—" with hidden "não informado"; inline secondary lines (pickers, dialogs, mobile rows): the part is left out, or "sem CPF/CNPJ" where the line exists only to show the document (section 7). Never "undefined", "null", or a bare separator. The farm link dialog (`company-links.md`, `link-farm-dialog`): a partner without a document shows "sem CPF/CNPJ" under the name; choosing it gives the existing refusal "O cadastro escolhido na cerealista não tem o documento da fazenda." (unchanged rule, #61).

## 5. Permissions summary

| Element | Who sees it |
|---|---|
| Form fields, warning dialog, notice | `partner:create` (new) / `partner:update` (edit) |
| Duplicate check | runs only with `partner:read`; skipped silently without it |
| Badge, filter, banner title | `partner:read` (who sees the list/page) |
| "Completar cadastro" | `partner:update` or owner |
| Home card | `partner:read` or owner (section 6) |

## 6. Home card (AC-26, optional slice)

**Replaced on 2026-12-26 by the user:** the home shows only the cards of the dashboard, so this card is not drawn; the partners are found by the filter "Só incompletos" of `/parceiros`. The rest of this section is the record of the card as it was. See `screens/dashboard/home.md`.

Card **"Cadastros incompletos"** in the "Avisos" grid of "Resumo" (`/`), one column, right **after** "Contratos sem via assinada" and before the totals card (`ContractsTotalsCard`, full width). The page passes it to `ContractsNotices` through its `attention` slot (`app/(app)/summary-view.tsx`). The code base has no "Saldos negativos" card on the Resumo; if it is added later, the order is decided then.

**Component (F1):** the same composition as the sibling "Contratos sem via assinada", so the cards in the grid share surface, radius, padding and shadow: shadcn `Card` > `CardHeader` > `CardTitle` (`role="heading"`, `aria-level={3}`, with an `id`) and `CardContent` (the sentence and the link). The `Card` keeps `aria-labelledby` pointing to the title's `id` as its region name. No hand-made bordered `section`.

```
+--------------------------------------------+
| Cadastros incompletos                      |
| (!) 3 parceiros com cadastro incompleto    |
| Ver parceiros                              |
+--------------------------------------------+
```

- **Data:** `GET /partners?incomplete=true&per_page=1`, `meta.total` (ADR 0026 D3; no new endpoint). Read again when the page gets focus, as the other cards.
- **Text (exact, AC-26):** "{n} parceiros com cadastro incompleto"; singular **"1 parceiro com cadastro incompleto"**. Icon `TriangleAlert` (warning, `aria-hidden`). The number and its words are one sentence (no split large number here: the sentence is the AC's).
- **Link:** `Button` `link` **"Ver parceiros"** to `/parceiros?incompletos=sim` (44 px on a phone).
- **Zero:** **no card at all** (AC-26: "with none, nothing shows"; unlike the other cards' "all fine" state), no gap in the grid.
- **Loading:** no skeleton card (it would appear and vanish when the count is 0): the card is rendered only once the count is known and > 0. **Error:** no card (the count is optional; the other cards are not affected). See open question PO-2 if the PO prefers a visible error.
- **Permission:** owner or `partner:read`. **It does not open the "Resumo" page by itself**: the page keeps its existing rule (`contract:read` for "Avisos", or a card in "Meu painel" since #80; else the redirect to the active company's home), so nobody lands on a page whose only card may be absent. PO-3 answered: #79 does not change who sees the Resumo; a member with `partner:read` only uses the "Só incompletos" filter of `/parceiros`.
- Company isolation is the API's (`X-Company-Id`).

## 7. Partner picker (`PartnerCombobox`, AC-17; F2)

Every option, and the chosen value in the trigger, for a partner with `incomplete: true`:

```
| João da Silva  (!)               |
| sem CPF/CNPJ                     |
```

- After the name, icon `TriangleAlert` `size-4 text-warning`, `aria-hidden`, followed by a visually hidden text **"Cadastro incompleto"** (so the option's accessible name is "João da Silva, Cadastro incompleto"). Not a `Badge` (options are dense).
- Second line: the masked document as today; **"sem CPF/CNPJ"** in `text-muted-foreground` when `document` is `null` (this is also the null-safe fix of `maskDocument`). A partner with a document but no phone shows only the icon.
- **Selecting stays allowed** everywhere (weighing links, contracts and buyers, titles, freights, purchases, inventory, payroll…): no confirm, no extra line in the form.
- Icon contrast: `text-warning` on the popover background ≥ 3:1 (non-text, 1.4.11).

## 8. NF-e refusals: recipient and carrier (AC-19b, AC-20; F2)

Extends the refusal table of `screens/fiscal/issue-invoice-dialog.md` ("Refusals before a number is taken"), reused by "Reenviar nota" in `screens/fiscal/invoice.md` and by the issue preview. The message is the API's, shown as returned in the existing destructive `Alert`; the fix is under it.

| Code | Message (API, exact) | What the screen offers |
|---|---|---|
| `recipient_incomplete` (existing code; new message) | "Não é possível emitir NF-e: o destinatário {nome} está sem CPF/CNPJ." | unchanged: the link **"Completar o cadastro de {comprador}"** to `/parceiros/{buyer_id}` with `partner:update`; without it, "Peça a quem cadastra parceiros para completar o nome, o documento e o endereço do comprador." |
| **`carrier_incomplete`** (new) | "Não é possível emitir NF-e: o transportador {nome} está sem CPF/CNPJ." | with `partner:update` **and a known carrier id**: the link **"Completar o cadastro de {transportador}"** to `/parceiros/{carrier_id}`. Otherwise the line **"Peça a quem cadastra parceiros para completar o CPF/CNPJ do transportador."** |

- **Never** send `carrier_incomplete` to the buyer's page (the reason for the new code, ADR 0026 D5).
- **How the carrier id is known (proposal, no contract change):** the sale already carries `ticket_id`; the freight of that ticket is `GET /freights?ticket_id={ticket_id}&per_page=1` → `carrier_id`, `carrier_name` (needs `freight:read`). Fetched only after a `carrier_incomplete` refusal, while the `Alert` already shows the message (the link appears when it arrives; no spinner in the `Alert`). No `ticket_id`, no `freight:read`, an error, or no freight found → the line, never a wrong link. `{transportador}` is `carrier_name`, falling back to "transportador". This contradicts ADR 0026 F2 ("no link") and needs the Architect's ruling: open question ARQ-1.
- Link focus: the `Alert` keeps `role="alert"`; the link is the first focusable element inside it, so Tab from the dialog's top reaches it first. Following it leaves the dialog/page; no number was taken, so nothing is lost (AC-21).
- After the partner is completed, issuing again works (AC-22): no cached refusal; the dialog clears the `Alert` on the next attempt.
- Both recipient and carrier missing: the API answers the recipient's message (ADR order); the screen shows whatever comes.

## 9. Responsive (360 px to desktop)

- Form: section 1.1; the warning dialog is full width minus 16 px, buttons stacked full width 44 px ("Continuar" on top, "Voltar" below), the list wraps.
- List: badge on the name line; "Tipo" and the switch inline under the search (no sheet: 2 filters), the switch row 44 px.
- Banner: title on its own line, the button full width under it.
- Card: full width, link 44 px.
- Picker: unchanged widths; the icon never truncates (the name truncates before it).
- Minimum usable width 320 px: nothing scrolls horizontally except the list's table area (unchanged).

## 10. Acceptance criteria covered

AC-13 (1.2), AC-13a (1.2), AC-14 (1.4), AC-15 (2.1, 2.2), AC-16 (3), AC-17 (7), AC-18 (4), AC-19 (3, 5), AC-19a (1.3), AC-19b (8), AC-20 texts (8), AC-26 (6). Backend ACs are not screen work. Post-deploy checklist steps 1 to 9 map to sections 1.3, 1.4, 1.2, 2, 3, 6, 8.

## 11. Open questions

- **PO-1** AC-14 gives one sentence. Should it name only what is missing ("…lembre de preencher o telefone.") when the document is there? Default: the fixed sentence of AC-14.
- **PO-2** Home card on error: hidden (default, the counter is optional) or a one-line "Não foi possível contar os cadastros incompletos." with "Tentar de novo" like the other cards?
- **PO-3** (answered by the PO, `inbox/reports/bussola-79-design-questions.md`): no; the Resumo page rule is unchanged and a member with `partner:read` only uses the "Só incompletos" filter. A count beside "Parceiros" in the sidebar is a possible later improvement, not in #79.
- **PO-4** AC-19a matching ignores accents (assumption kept); punctuation differences are not normalized (ADR limit). Confirm.
- **ARQ-1 (Architect)** AC-19b says the carrier refusal links to the carrier; ADR 0026 F2 says no link. Section 8 proposes resolving the carrier through `GET /freights?ticket_id=` (no contract change). Confirm that the freight found this way is the one `prepare()` uses (one non-removed freight per ticket), or give the carrier id in the error (`ErrorDetail.field`/`reason`) instead.

## 12. Handoff

| Surface | Engineer | QA |
|---|---|---|
| Sections 1 to 5, card component (F1, `features/party/**`) | Frontend F1 | Frontend QA |
| Picker, refusal fix, card mount (F2, `lib/**`, `components/**`, `app/(app)/page.tsx`) | Frontend F2 | Frontend QA |

Tests to keep: the exact strings above as constants (`*_TEXTS`); MSW handlers for `incomplete`, `missing_fields`, `person_kind`, `document: null`, `carrier_incomplete`; e2e: create without document/phone → warning toast → badge → banner → complete → badge gone.
