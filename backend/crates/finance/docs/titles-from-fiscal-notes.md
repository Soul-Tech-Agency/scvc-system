# Titles from a fiscal note's duplicatas

"Criar conta a pagar a partir das duplicatas" (or "a receber", when the company issued the note elsewhere): a manual title made from the duplicatas of a note `fiscal` keeps (ADR 0018 Decision 9, Amendment 1 L6 and M3, Amendment 2 L5 and L6; spec `invoice-import` AC-25). Nothing is created until the member confirms; importing or linking a note never creates a title.

## The title

- An ordinary **manual** title (`origin = manual`, editable and removable as any other) with `fiscal_invoice_id` naming the note. No `TitleOrigin` variant is added.
- `Title::name_fiscal_invoice(invoice_id)` sets it: only on a manual title (`invalid`, field `fiscal_invoice_id`), and never to another note. Only this usecase sets it; `update` keeps it.
- Kind: `Payable` when the company is the note's recipient, `Receivable` when it is the issuer. An entry note (`tpNF` 0) brings goods in for its issuer (a purchase, or a return) and makes no title, whoever issued it; the direction is never inverted. Neither does a note of a sale for future delivery (see below). Partner: the company's partner with the note's counterpart document (`FiscalNoteReader`). Installments: the duplicatas sorted by due date, numbered 1..n, with their amounts. Description: the one sent, or "NF-e {número} – {parceiro}".
- One live title per note and company: `UNIQUE (company_id, fiscal_invoice_id) WHERE fiscal_invoice_id IS NOT NULL AND deleted_at IS NULL` (`titles_fiscal_invoice_key`). A removed title frees the note and keeps its `fiscal_invoice_id` as history.
- "Sem nota fiscal" is false for a title whose note is active in `finance.fiscal_notes` (see `docs/documents.md`).

## A sale for future delivery

One sale, one debt, however many notes it has (user, 2026-11-26 and 2026-12-29, FIS-50; backlog #109, spec `docs/product/features/future-delivery-note.md`). The note of the whole value (CFOP 5.922 or 6.922) and the one of each trip (5.116, 5.117, 6.116, 6.117) make no title: the purchase or the sale does. One item with the code is enough, and a note with both is the one of the whole value. A normal note (`finNFe` 1) of the same issuer with other codes that names, in its XML, the note of the whole value, which the company has, is one of its trips too. A complementary note (`finNFe` 2) is neither, whatever its codes: it charges something more than the sale, so it makes its title. The code is read from the kept XML when the draft is asked and again before the create, so it holds for a note imported before the rule. A code missing or odd, or a file that can't be read, changes nothing. A title typed by hand is untouched, and a note that already made its title keeps showing it.

## Usecases

| Usecase | Who | What |
|---|---|---|
| `TitleDraftFromFiscalNoteUseCase` (`GET /fiscal-notes/{invoice_id}/title-draft`) | owner, or both `title:create` and `invoice:read` (user decision 3a) | a pure read: `kind`, `partner { id, name }` or `null` with `partner_missing: true`, `installments [ { number, due_on, amount } ]`, `total`, `note_total`, `description` (the default), `note_mark` (`verified`, `signature_not_verified`, or `without_xml`: the mark shown next to the installments, L6), `warnings { total_differs, past_due: { count } \| null, registered, from_producer, file_unread }` (see What the draft warns about), `existing_title` (`{ id, kind, description }`, `{ hidden: true }` without `title:read` or for a payroll title without `payroll:read`, or `null`), and `draft_sha256` |
| `CreateTitleFromFiscalNoteUseCase` (`POST /titles/from-fiscal-note` `{ invoice_id, category_id, description?, draft_sha256, confirm_duplicate? }`) | the same | 201 `{ created: true, data: title }`; a note with a live title answers **200** `{ created: false, data }` with that title (`data` is `null` when the caller may not see it, as above), never a second one |

`draft_sha256` is the SHA-256 (hex) of what the title is made of: the note's id, the kind, the partner, the note's total, its mark, and each installment's number, due date, and amount. The existing title, the warnings, and the description are left out, so a second confirm with the same hash answers the existing title.

### What the draft warns about

A warning never stops the draft. Besides the sum and the due dates:

- `registered`: what the same partner already has for exactly the note's total or the installments' sum (net of what was withheld), up to 30 days before or after the note's date (`SAME_BILL_DAYS`): a purchase, sale, input purchase, freight, or an account typed by hand, each `{ kind, id, label, date, amount }`, from `find_matching_operations` (at most 20 per amount, the closest first). One that already has another note is listed too. None has `id` nor `label` for who may not read its kind (`purchase:read`, `sale:read`, `input_purchase:read`, `freight:read`, `title:read`), and a payroll account is left out without `payroll:read`.
- A purchase of supplies opened from a note makes the same comparison, and answers what it found in `error.registered` (`docs/input-purchases.md`).
- `from_producer`: a payable whose partner has the type `producer`. The title comes out without the Funrural, which only a purchase withholds.
- `file_unread`: the kept XML is gone, altered, or unreadable, so nothing says whether this is an entry note.

`registered` and `file_unread` also stop the create until `confirm_duplicate: true` (step 6). A purchase registered after the title isn't compared with it; linking the note to that purchase is refused by fiscal (`invoice_has_title`).

### The create, in order

1. The permission check.
1a. Before the lock, the reads it does not need (CR-L2: the locked transaction never waits for a second pool connection on them): the category, the note with the partner it names now (exists, and its name when no description is sent), what its kept XML says (entry or exit, and future delivery; file storage, so never under the lock), and, without `confirm_duplicate`, what may be the same bill. Nothing is refused here; the results are used in steps 5 and 6. The note itself is read again under the lock.
2. A transaction holding `pg_advisory_xact_lock(hashtextextended('nfe-title:' || invoice_id, 0))`, the lock fiscal's `PATCH /invoices/{id}` takes before reading finance (`title_by_fiscal_invoice`) and linking. Neither side reads the other until the first commits: a note linked at the same time refuses the title, and a title made at the same time refuses the link (fiscal's `invoice_has_title`). A `PATCH` that brings typed fields along with the link, and restoring a removed note with a link, take the same lock. So does a purchase opened from the note, of grain or of supplies, after the locks of its months (`docs/purchases-sales-withdrawals.md`, A purchase opened from a received note; ADR 0060).
3. The note, read through `FiscalNoteReader` under the lock (the adapter has connections of its own, so the creates that hold every connection of the pool never wait for each other): unknown, of another company, or removed answers 404 `not_found`.
4. A live title of the note, read under the lock: answered with `created: false`.
5. The refusals, in this order (all 422 but the hash): `invoice_linked_to_title` "Esta nota já está ligada a uma conta." (the note's operation is a manual title; when it is a payroll one the person can't see, 404 `not_found` instead, as on the note's own page: `hide_payroll_note`); `invoice_operation_has_title` "Esta nota já tem uma compra, uma venda ou um frete, que já gerou a conta." (any other operation: a sale, input purchase, or freight, or the purchase, of grain or of supplies, that uses the note: the one opened from it, even before its link arrives, or the one it is linked to, unless it is `canceled`); `fiscal_note_without_duplicatas` "A nota não tem duplicatas para criar a conta."; `fiscal_note_is_entry`, "Esta é uma nota de entrada da própria empresa e não vira conta. Se for compra de grão, registre a compra." or, issued by the other side, "Esta é uma nota de entrada de outra empresa e não vira conta. Se ela comprou de você, registre a venda."; `fiscal_note_future_delivery`, with one text for each note and each side (AC-1 to AC-3 of the spec); `partner_missing` "Cadastre o parceiro da nota antes de criar a conta."; 409 `fiscal_note_draft_changed` "A nota mudou desde a prévia. Confira as parcelas e confirme de novo." when the hash differs, or when the note, its kept XML included (`xml_sha256`), is not the one read in step 1a (it changed in between).
6. The category (404 `not_found`; `category_kind_mismatch` as for any title), the partner (404), and the title's own rules, from step 1a's reads. Then the first of these 409, also read in step 1a; `confirm_duplicate: true` saves anyway: a live title that looks the same (`possible_duplicate_title` with `duplicates`, `titles-and-settlements.md`, Routes); something in `registered` (`possible_duplicate_title` without `duplicates`, "Este parceiro já tem um registro com este valor, perto da data da nota. Confira antes de salvar."); the kept XML that can't be read (`fiscal_note_unread`, "O arquivo guardado desta nota não pode mais ser lido. Confira se ela não é uma nota de entrada antes de salvar.").
7. The title, its installments, and the audit in the locked transaction. A `23505` on `titles_fiscal_invoice_key` (a race past step 4) rolls back and answers the winner's title with `created: false`.

Money (SEC-L1): fiscal keeps each `vDup` as read (any positive i64). The draft and the confirm both sum the duplicatas in i128 and refuse a total past i64 with `invalid` on `installments` ("A soma das duplicatas da nota passa do valor máximo aceito."), and refuse a duplicata above the money cap with `invalid` on `installments`, right after `fiscal_note_without_duplicatas` and before `fiscal_note_is_entry`.

The draft refuses the same way as step 5 except for `partner_missing` (it shows the partner as missing), the hash, and an entry or future delivery note that already has a live title (it shows the title).

The payroll rules of `docs/documents.md` apply to the title as to any other; a payroll category is allowed.

## Audit

`finance.title.register` (ADR 0018 Decision 13, Note 2 CR-L1: the existing action, so the audit screen labels and filters it as any registration): `after` is the title as in a manual register plus `fiscal_invoice_id`; the description is personal; `subject_ids` is the partner.

## Ports and queries

- `FiscalNoteReader::note_for_title(company_id, invoice_id)` and `reading(company_id, invoice_id)` (see `docs/integration.md`).
- `FiscalNoteTitleRepository::purchase_using(company_id, invoice_id, linked)`, also under the lock: the purchase, not canceled, that uses the note.
- `find_title_by_fiscal_invoice`, `find_matching_operations`, and `find_operation_ids` with `OperationKind::Title`, for fiscal (see `docs/integration.md`).

## Table

`finance.titles.fiscal_invoice_id UUID NULL` (migration `20261109100000_add_titles_fiscal_invoice`): no foreign key (fiscal's record), `CHECK (fiscal_invoice_id IS NULL OR origin = 'manual')` (`titles_fiscal_invoice_manual_check`), and `titles_fiscal_invoice_key`. The down migration refuses while any value is set.
