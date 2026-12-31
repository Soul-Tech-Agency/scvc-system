# Notas

**Route:** `/fiscal/notas` · **Layout:** App · **Users:** the office clerk (finds a note, sees which ones were rejected, attaches the ones received), the owner or manager (what was issued, to whom); read-only for anyone with only `invoice:read` · **Permission to open:** owner or `invoice:read`; the actions need `invoice:create` (attach a received note, send a rejected one again), `invoice:update` (cancel, edit a received note), and `invoice:delete` (remove a received note) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/fiscal/docs/invoices.md` (Invoice, IssueData, Keeping a note issued elsewhere, Usecases: invoice get / list / download, Routes, Errors), `backend/crates/fiscal/docs/issuing.md` (Issuing a note for a sale). Contract: `src/infra/http/invoice.rs` (`fiscal_invoice_list`, `fiscal_invoice_remove`, `fiscal_invoice_download`, `fiscal_invoice_download_pdf`). Patterns: `design-system.md` 6.1, 6.2 (period, with "Todo o período"), 6.6, 6.9 (fiscal), 6.13, 6.16 (attention strip), 6.18, 7.1, 7.4, 7.11, 8. **Invoice import** (ADR 0018) changes this list: `import.md` section 10; it is in the tables below. Fields read: `source`, `signature`, `company_role`, `retained_until`, `retention_ended` (ADR 0018 Amendment 3, A7).

## Purpose

The home of the Fiscal group: every nota fiscal of the company in one list, the ones it issues and the ones it keeps.

- **Emitidas:** NF-e issued for a sale. They are never typed here: the clerk issues one from the sale (`issue-invoice-dialog.md`), and it appears in this list with its situation at SEFAZ.
- **Recebidas:** notes issued elsewhere that the company keeps (the producer's note on a purchase, the supplier's NF-e, the carrier's CT-e), attached as XML, PDF, or both.

The list answers two questions, in this order: "Is there a note that needs me?" (rejected by SEFAZ, or still waiting) and "Where is the note of that sale or that purchase?"

The law requires keeping the XML of every note for 5 years, and the list is where they are found; each row downloads its files (`invoice.md`).

## Layout

Desktop:

```
+------------------------------------------------------------------------------------------------------+
| Notas                                   [ Anexar nota recebida ]  [ Importar notas ]                 |
| 46 notas                                                                                             |
| As notas que você emite pelas vendas e as que recebe e anexa. Para emitir uma nota, abra a venda e   |
| use Emitir nota fiscal.                                                                              |
|                                                                                                      |
| (!) Notas que precisam de você                                                                       |
|     2 notas foram rejeitadas pela SEFAZ e esperam correção.                          [ Ver notas ]  |
|     1 nota ainda espera a resposta da SEFAZ.                                          [ Ver notas ]  |
|                                                                                                      |
| [ Últimos 30 dias v ] [ Sentido: Todas v ] [ Espécie: Todas v ] [ Situação: Todas v ]               |
| [ CPF ou CNPJ                ]                                                         Limpar filtros |
| +--------------------------------------------------------------------------------------------------+ |
| | Nota                  Cliente ou fornecedor    Data        Total          Situação     Vínculo [..]| |
| |--------------------------------------------------------------------------------------------------| |
| | 12                    Empresa B                14/10/2026  R$ 78.000,00   [Autorizada]            | |
| | [NF-e] [Emitida]      12.345.678/0001-95                                  [Homologação]  Venda de Soja | |
| | 11                    João da Silva            13/10/2026  R$ 13.150,00   [Rejeitada]   Venda de Soja | |
| | [NF-e] [Emitida]      123.456.789-09                                                          | |
| | 4821                  Agro Insumos Ltda        10/10/2026  R$ 21.960,00   —        Compra de insumos | |
| | [NF-e] [Recebida]     98.765.432/0001-10                                                      | |
| +--------------------------------------------------------------------------------------------------+ |
| 1–20 de 46         Linhas por página [20 v]               < Anterior 1 2 3 Próxima >                  |
+------------------------------------------------------------------------------------------------------+
```

Phone (360 px): the search-like field is the document filter; the period stays inline and the other filters go into a "Filtros" sheet. Each note is a list item:

```
+--------------------------------+
| Nota 12 · série 1           [..]|
| Empresa B                       |
| 14/10/2026 · R$ 78.000,00       |
| [NF-e] [Emitida]                |
| [Autorizada] [Homologação]      |
+--------------------------------+
```

## Components

`PageHeader` (primary action "Importar notas" with `Upload` and `outline` "Anexar nota recebida" with `Paperclip`, both owner or `invoice:create`), `Alert` (warning, the attention strip, 6.16), `FilterBar` (`PeriodFilter` with "Todo o período", `Select`, a document filter, the "Filtros" `Sheet` on phones, "Limpar filtros"), `DataTable` with `mobileRow` and the pager, `Badge` (6.9, fiscal), `Money`, `DateTime`, `Document`, `DropdownMenu`, `ConfirmDialog` (`simple`), `Empty`, `Skeleton`, `Button`, `RequirePermission`.

## Tabs

Under the header, a `SectionNav` named "Notas fiscais": "Notas" (this page) and "Inutilizações" (`voidings.md`).

## The attention strip

An `Alert` (`warning`, `role="status"`) between the header and the filters, titled "Notas que precisam de você", built as 6.16 says. It counts the notes of the whole company, whatever the filters say, with two list calls that read only `meta.total` (`per_page=1`, no period): `direction=issued&status=rejected` and `direction=issued&status=processing`.

| Line | Shown when | Text | Button |
|---|---|---|---|
| Rejeitadas | the count is above 0 and the list is not already filtered to it | "{n} notas foram rejeitadas pela SEFAZ e esperam correção." ("1 nota foi rejeitada pela SEFAZ e espera correção.") | "Ver notas" (sets `situacao=rejected&sentido=issued&periodo=todos`) |
| Processando | the count is above 0 and the list is not already filtered to it | "{n} notas ainda esperam a resposta da SEFAZ." ("1 nota ainda espera a resposta da SEFAZ.") | "Ver notas" (sets `situacao=processing&sentido=issued&periodo=todos`) |

A denied note is not in the strip: nothing can be done with it (`invoice.md` says so). With both counts at 0 the strip is not drawn; the table waits for the counts before leaving its skeleton.

## Filters

The default view is the last 30 days by the note's date, 20 per page, newest first (the API's order).

| Control | Label | Options | URL | API parameter |
|---|---|---|---|---|
| Período | the shared `PeriodFilter` (6.2): the button shows "Últimos 30 dias" and its accessible name is "Período: Últimos 30 dias" (with "Todo o período" chosen it shows "Período: Todo o período") | the presets of 6.2 plus "Todo o período"; on the note's date (`issued_on`) | `periodo`, `de`, `ate` | `from`, `to`: **dates** (`yyyy-MM-dd`, both included), not times; a `to` before `from` is a 422 `invalid`, and the popover's own message shows first |
| Sentido | "Sentido: Todas" | Todas; Emitidas (`issued`); Recebidas (`received`) | `sentido` (the API's value) | `direction` |
| Espécie | "Espécie: Todas" | Todas; NF-e (`nfe`); CT-e (`cte`); Outra (`other`) | `especie` | `kind` |
| Situação | "Situação: Todas" | Todas; Processando (`processing`); Autorizada (`authorized`); Rejeitada (`rejected`); Denegada (`denied`); Cancelada (`canceled`); Inutilizada (`voided`). It filters the issued notes only; with "Recebidas" chosen it is disabled with the helper "Só as notas emitidas têm situação." | `situacao` | `status` |
| CPF ou CNPJ | an `InputGroup` with `Search`, label hidden "CPF ou CNPJ do cliente ou fornecedor", placeholder "CPF ou CNPJ", the mask of 7.6; applies when the document is complete (11 or 14 characters) or empty, with the message "Documento incompleto. Um CPF tem 11 caracteres e um CNPJ tem 14." | masked | `documento` (without punctuation) | `document`: the API matches the **issuer or the recipient** of the note |
| Vínculo | "Vínculo: Todos" | Todos; Sem operação (`none`). Choosing it removes a chip of "Um vínculo" below | `operacao=none` | `operation=none` |
| (chip) Um vínculo | "Só desta venda" · "Só desta compra" · "Só desta compra de insumos" · "Só deste frete", with an `X` (`aria-hidden`); the chip is one `secondary` button named "Só desta venda (remover filtro)" (6.2), and removing it sends focus to the page heading; appears only when opened from an operation | none | `operacao` (`sale`, `purchase`, `input_purchase`, `freight`, `title`) and `operacao_id` | `operation` and `operation_id` |

A change in any filter goes back to page 1. "Limpar filtros" clears every filter and chip and puts the period back to Últimos 30 dias. The strip's buttons send `periodo=todos`, so the whole history of that situation shows.

There is no search by number, access key, or name: the API as built has no `search` on this list (Q50 stays open), so the filters are the ones above. The clerk who has the number of a note in hand uses the period and the document. This is the same gap as the tickets' search had (Q25).

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Nota | the number as a link to `/fiscal/notas/{id}`; below it "Série {s}" in `text-muted-foreground` when there is one; below that the badges of the species (NF-e, CT-e, Outra) and of the direction (Emitida, Recebida), and on a received note the marks "Sem XML" and "Assinatura não verificada" when they apply | left, `tabular-nums` | `number`, `series`, `kind`, `direction` |
| Cliente ou fornecedor | for an issued note, the buyer (the recipient); for a received one, who issued it; below, the masked document in `text-muted-foreground`; "—" for a recipient with no document. The API has no `counterparty` object, so the screen picks by `direction` (Q49) | left | issued: `recipient_name` (the buyer's name, `null` when the registry no longer finds him: then "Cliente removido") and `recipient_document`; received: `issuer_name` and `issuer_document` |
| Data | `issued_on` as `dd/MM/yyyy` | right, `tabular-nums` | `issued_on` |
| Total | `Money` | right, `tabular-nums` | `total` |
| Situação | for an issued note, the situation badge (6.9, fiscal) and, beside it, the mark "Homologação" when it was sent to the test environment; "—" for a received note | left | `issue.status`, `issue.environment` |
| Vínculo | the operation as text and a link when the member may read it: "Venda", "Compra de grão", "Compra de insumos", "Frete", "Conta" (the API gives the kind and the id, no label: there is no "de Soja"); the `outline` badge "Sem operação" when none, which is not a warning. Links: `/comercial/vendas/{operation_id}`, `/comercial/compras/{operation_id}`, `/financeiro/compras-de-insumos/{operation_id}`, `/financeiro/fretes/{operation_id}`, and for a conta `/financeiro/contas-a-pagar/{operation_id}` or `/financeiro/contas-a-receber/{operation_id}` by the note's `company_role`. Hidden below 1024 px, where "Sem operação" joins the row's badges | left | `operation` (`sale`, `purchase`, `input_purchase`, `freight`, `title`), `operation_id` |
| (Ações) | `MoreHorizontal` menu | right | — |

## Row actions

The menu button is named "Ações da nota {número}".

| Item | Visible when | What it does |
|---|---|---|
| Ver nota | always | goes to `/fiscal/notas/{id}` |
| Baixar XML | the note has an XML (an issued one that is Autorizada or Cancelada; a received one with an XML: a `files` entry of kind `received_xml`) | downloads it (6.18): the authorized XML for an issued note |
| Baixar DANFE (PDF) | an issued note that is Autorizada or Cancelada | downloads it; the API renders it from the authorized XML when it was never stored, and a 502 `gateway_error` means it could not be rendered |
| Baixar PDF | a received note with a PDF (a `files` entry of kind `received_pdf`) | downloads it |
| Editar | a received note, owner or `invoice:update` | goes to `/fiscal/notas/{id}/editar` |
| Ver a venda, a compra… | the note has an operation the member may read | goes to it |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=invoice&registro={id}` |
| Remover | a received note, owner or `invoice:delete`; after a `Separator`, `text-destructive` | the confirmation below |

An issued note is never removed: the menu has no such item, and the text on the note's page says why.

**Remover confirmation (`simple`):** title "Remover a nota {número}?"; the text depends on the note's retention end, {data} = `retained_until` (AC-36, `import.md` 11.5): with the period running (`retention_ended` false), "Ela sai da lista e fica sem vínculo. Os arquivos ficam guardados até {data}. Até lá, importar ou anexar a nota de novo a traz de volta com os arquivos que já tinha, sem vínculo."; with it over (`retention_ended` true), "Ela sai da lista e fica sem vínculo. O prazo de guarda desta nota terminou em {data}: os arquivos serão apagados em definitivo em até um dia. Esta ação não pode ser desfeita."; a note with a purchase adds the sentence of `invoice.md` ("Actions"), and for it the list reads the note (`GET /invoices/{id}`) when the question opens, only when it has no link or its link is a grain purchase (the row doesn't say that a link is on its way): meanwhile "Conferindo se esta nota tem uma compra…", with "Remover" waiting, and a failed reading lets it go on without the sentence; buttons "Cancelar" and "Remover". Pending "Removendo…". Success: toast "Nota removida." and the list reloads. Errors: `invoice_issued` ("Uma nota emitida não muda nem é removida. Para desfazê-la, cancele-a.", 422) shows as an `Alert` inside the dialog (the menu never offers the removal of an issued note, so it covers a stale page); a 409 `conflict` is an `Alert` with "Atualizar"; any other error is a toast and the dialog stays open (section 9).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the list; filter; page | changes the URL, then the query | `GET /invoices?page=1&per_page=20&direction=&kind=&status=&document=&operation=&operation_id=&from=&to=` (`fiscal_invoice_list`; newest first; an `operation_id` without `operation` is a 422; a 502 `gateway_error` means `finance` or `party` could not be read, shown as the list's error) |
| Importar notas | goes to `/fiscal/importar` (`import.md`) | none |
| Anexar nota recebida | goes to `/fiscal/notas/anexar` | none |
| Baixar … | downloads the file with the session and the company header; the file is named after the access key | `GET /invoices/{id}/xml` or `GET /invoices/{id}/pdf` (`fiscal_invoice_download`, `fiscal_invoice_download_pdf`) |
| Remover | the confirmation above | `DELETE /invoices/{id}` (`fiscal_invoice_remove`) |
| Strip counts | two small list calls | `GET /invoices?direction=issued&status=rejected&per_page=1` and `...status=processing&per_page=1` |

## What the response carries

As built (Q49 answered in part: flat fields, no `counterparty` object, no operation label):

| Part | Fields |
|---|---|
| Invoice | `id`, `direction`, `kind`, `access_key`, `number`, `series`, `issuer_document`, `issuer_name`, `recipient_document`, `recipient_name` (the buyer, for an issued note), `issued_on`, `total`, `operation`, `operation_id`, `issue`, `files`, `created_at`, `deleted_at` |
| Issue data | `issue: { status, environment, tax_rule_id, tax_rule_name, answers, cancellation }` on an issued note, `null` on a received one |
| Files | `files[]`: `kind` (`signed_xml`, `authorized_xml`, `danfe`, `cancellation_xml`, `received_xml`, `received_pdf`), `content_type`, `size` |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header; the strip waits for its counts; 8 skeleton rows (5 list items on a phone) |
| Loaded | as in the layout |
| Empty, nothing yet | `Empty` with icon `FileText`, title "Nenhuma nota ainda", text "As notas que você emitir pelas vendas e as que importar ou anexar aparecem aqui.", and, with `invoice:create`, the buttons "Importar notas" and "Anexar nota recebida" (`outline`) |
| Empty, filtered | `Empty` with `SearchX`, title "Nada encontrado", text "Nenhuma nota corresponde aos filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A name or link the member may not open | plain text instead of the link |
| Success | the toast of the removal |

## Responsive

360 px as above: the document filter is the search field and stays visible, the period too; Espécie, Sentido, Situação, and Vínculo are in the "Filtros" sheet ("Filtros (2)"). The primary button goes under the title, full width. The actions button is at the top right of each item, the badges at the bottom.

## Accessibility

- Table `caption` "Lista de notas fiscais"; the species, the direction, the situation, and "Homologação" are words with icons. The link of the first column is named "Nota 12, série 1" (its visible text is the number alone, which the name contains). The menu button of a row is named "Ações da nota 12"; the actions column header is the hidden text "Ações".
- The strip is `role="status"`. A download button announces "Baixando…" and, when it ends, "Arquivo baixado." politely.
- Focus after a removal goes to the page heading.

## Acceptance criteria covered

None (no feature spec for the list). Derived from the module: filters `direction`, `kind`, `status`, `operation` with `operation_id`, `document`, and a period by `issued_on`; an issued note has its answers and cancellation; `Received` notes may be removed and issued ones never are.

## Open points

- Names and the counterparty are answered by the API as built (Q49). Still open in `design-system.md`, 14.2 (Q50): a `search` on the list (number, access key, name).
- `invoice purge` (owner only, received notes only) has no screen: there is no list of removed notes to purge from, and "apagar" is not offered (Q11).
