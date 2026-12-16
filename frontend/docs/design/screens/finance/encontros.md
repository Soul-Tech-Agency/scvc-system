# Encontros de contas: a lista e “Encontros por autor” (#126, E0-UX)

**Route:** `/financeiro/encontros` · **Layout:** App · **Users:** the owner (follows who recorded what and who created the payable) and the finance office; not for the scale operator or the farm manager · **Permission to open:** owner, or `settlement:read` **and** `title:read` (ADR 0048 D4.3; without `title:read` the API answers 403) · **Company kinds:** farm and grain merchant · **Sidebar:** group Financeiro, entry **Encontros de contas** (icon `ArrowLeftRight`), after “Lançamentos” (**Shared change 1**) · **Status:** proposed; texts marked (proposed) wait for the user

Feature: `docs/product/features/offset-settlement.md` (AC-16, AC-22b, AC-28, AC-22). Contract: ADR 0048 D4.3 and its `.openapi.yaml` (`finance_offset_list`, `finance_offset_list_export`, `EncontroListItem`). Patterns: `patterns-lists.md` 6.1, `patterns-filters.md` 6.26, `patterns-states.md` 6.6 and 6.7. The second tab is `encontro-reviews.md`.

## Purpose

The home of the encontros: one dense table of every encontro de contas of the company, to answer “what was settled without money, between whom, when, on whose agreement”, and, with the filter **Encontros por autor**, “who created the payable and who made the encontro”, so the owner can audit the cases where one person created a payable and another settled it, or the same person did both (which only an owner may do).

It is a read screen: no encontro is created here (it starts on a conta) and none is reversed here (the owner reverses on the conta, `encontro-reverse-dialog.md`); each row leads to the conta.

## 1. Layout

```
+----------------------------------------------------------------------------------------+
| Encontros de contas                                      [ Exportar CSV ]              |
| [ Encontros ] [ Para conferir (2) ]                                                    |
|                                                                                        |
| Data do acordo [ de __/__/____ ] [ até __/__/____ ]  Parceiro [ Todos v ]              |
| Encontros por autor [ Todos v ]                                [ Mais filtros ]        |
| (chips) Mesma pessoa que fez o encontro (remover filtro)                               |
|                                                                                        |
| 134 encontros                                                                          |
| +------------------------------------------------------------------------------------+ |
| | Data do   Parceiro        Conta a pagar            Conta a receber      Valor      | |
| | acordo                                                                              | |
| | 25/09/2026 João Pereira   Compra de milho · 1      Adiantamento · 1  R$ 49.185,00   | |
| |   Feito por Ana Souza em 25/09/2026 14:02 · Conta a pagar lançada por Ana Souza     | |
| |   em 23/09/2026 [Mesma pessoa]                                        [Em vigor]   | |
| |   Motivo: Acordo de 25/09: milho abatido do adiantamento                            | |
| | 20/09/2026 Maria Lima     Frete 0042 · 1           Venda 118 · 1     R$ 3.200,00    | |
| |   Feito por Carlos Lima em 20/09/2026 09:10 · Conta a pagar lançada por Integração  | |
| |   em 18/09/2026                                                    [Estornado]      | |
| |   Motivo: Acerto do frete                                                           | |
| |   Estornado por Carlos Lima em 21/09/2026: Lançado na conta errada.                 | |
| +------------------------------------------------------------------------------------+ |
| Linhas por página [20 v]                      1–20 de 134   Anterior  Próxima          |
+----------------------------------------------------------------------------------------+
```

`max-w-7xl`. The page is a `Table` with a second line per row (the pattern of “Baixas” in `title.md`: a full-width cell under the data cells), so the author and the reason have room without a wide table.

## 2. Components

`PageHeader`, `SectionNav` (named “Encontros de contas”: “Encontros” and “Para conferir”), the filter bar (`FilterBar`, 6.26: `FilterField`, “Mais filtros”, `Popover` on desktop, `Sheet` bottom on the phone, active chips), `DateInput` (7.5), the partner picker (6.12, `PartnerPicker`), `Select`, `Table`, `Money`, `DateTime`, `Badge`, `Button`, `Pagination` (6.1), `Empty`, `Skeleton`, `Alert`, `ForbiddenState`, `Spinner`.

## 3. Filters

Defaults: no date range, “Encontros por autor: Todos”, “Situação: Todos” (the audit shows reversed ones too, with their badge; the API default `status=all`). The URL keeps them (6.2): `de`, `ate`, `parceiro`, `autor`, `fez`, `lancou`, `situacao`, `pagina`, `por-pagina`.

| Where | Control | Type | Options | API parameter |
|---|---|---|---|---|
| Main | Data do acordo | two `DateInput`s, “de” and “até” (the label says “Data do acordo”; it is the date typed on the agreement, not the date of the record) | | `from`, `to` (on `settled_on`) |
| Main | Parceiro | partner picker, one | | `partner_id` |
| Main | **Encontros por autor** | `Select` “Encontros por autor: Todos” | Todos · Conta a pagar lançada por outra pessoa · Conta a pagar lançada pela mesma pessoa que fez o encontro · Autor desconhecido · Sistema · Integração (proposed names) | `payable_author` = `different`, `same`, `unknown`, `system`, `integration` |
| Mais filtros | Quem fez o encontro | member picker (6.12) | | `created_by` |
| Mais filtros | Quem lançou a conta a pagar | member picker (6.12) | | `payable_created_by` |
| Mais filtros | Situação | `Select` | Todos · Em vigor · Estornados | `status` = `all`, `live`, `reversed` |

Notes:

- **What the options mean** is under the select in a helper line (proposed): “Mesma pessoa: só um dono pode fazer este encontro. Autor desconhecido: a conta é anterior ao registro de quem a lançou.” The words are the spec's (AC-22b).
- The two member pickers answer “who recorded the encontro” and “who created the payable”, and can be combined with the author select.
- “Sistema” and “Integração” are the author of a conta created automatically or by an integration key, shown as such; “Sistema” does not trigger the owner rule; “Integração” does (Q-21 (encontro), decided 2026-12-15), and the filter shows it.
- Chips: “Encontros por autor: {opção}” and one per other active filter, each a `secondary` button named “{Nome do filtro} (remover filtro)”; “Limpar filtros” (6.26).
- The scope note (6.26a) is not needed: no filter hides rows by something not shown.
- Only a title the caller can read is listed; the screen never says that rows were left out.

## 4. The table

| Column | Content | Alignment | API field |
|---|---|---|---|
| Data do acordo | `DateInput` format | right | `settled_on` |
| Parceiro | the name, link to `/parceiros/{partner_id}` with `partner:read`; “Parceiro removido” when `partner_name` is null | left | `partner_id`, `partner_name` |
| Conta a pagar | `description` and “parcela {n}”, a link to `/financeiro/contas-a-pagar/{title_id}` | left | `payable.description`, `.installment_number`, `.title_id` |
| Conta a receber | the same, to `/financeiro/contas-a-receber/{title_id}` | left | `receivable.*` |
| Valor | `Money`, with “R$” | right | `amount` |
| Situação | `Badge` “Em vigor” (`outline`, `Check`) or “Estornado” (`secondary`, `Undo2`) | left | `reversed` |

Second row of each encontro (full width, muted text, `text-sm`):

1. “Feito por {created_by_name} em {dd/MM/yyyy HH:mm}” (`created_by_name`, `created_at`) and “Conta a pagar lançada por {nome ou (não é mais membro) ou Autor desconhecido ou Sistema ou Integração} em {dd/MM/yyyy}” (`payable_created_by_kind`, `payable_created_by_name`, `payable_created_at`: kind `user` shows the name, or “(não é mais membro)” when the name is null, as elsewhere (T-1, approved); “Autor desconhecido” only for an unknown kind (it is also the filter option of the same name); `system` “Sistema”; `integration` “Integração”).
2. The badge **“Mesma pessoa”** (`outline`, `UserRound`; name “A mesma pessoa lançou a conta a pagar e fez o encontro”) when both are the same member. The screen needs the two ids (**Shared change 2**); without them no badge is drawn and the filter still works.
3. “Motivo: {motivo}” (`reason`, clamped to two lines with “Ver tudo” that expands the row in place, a `Button` `link`; plain text, never HTML). After a partner's data-deletion request it reads “Removido a pedido do titular”, shown as stored.
4. When reversed: “Estornado por {nome} em {dd/MM/yyyy}: {motivo do estorno}” (`reversed.by_name`, `.at`, `.reason`), never struck through.

Order: the API's (`settled_on` descending, then `created_at` descending). The headers are not sortable (the list is ordered by the API, and no sort parameter exists).

Rows are not links as a whole; the two contas are links (a link is never nested in a link). There is no row menu: nothing here changes data.

### The CSV

“Exportar CSV” (`outline`, `Download`; named “Exportar os encontros de contas em CSV”), for whoever can open the page. It calls `GET /offsets/export.csv` with the filters in force (not the page): the file name is `encontros-de-contas-{AAAA-MM-DD}.csv` (proposed), with `;` and UTF-8 BOM as the module's CSVs. The columns are the list's, plus both contas, the author columns and the reversal's, as the filter (AC-22b). Pending: the button shows `Spinner` and “Exportando…”; success: the browser downloads, toast “Arquivo exportado.” (proposed); failure: toast with “Não foi possível exportar. Tente de novo.” (proposed). The file may end with a “truncado” line when the company has more rows than the cap; the page says nothing about it (the API owns it). Texts that begin with a formula sign are exported as plain text (the API's rule); the screen does nothing.

## 5. States

| State | What the user sees |
|---|---|
| Loading | the header and tabs at once; the filter bar and 8 `Skeleton` rows with their second lines; hidden text “Carregando…”; the count says “Carregando…” |
| Empty, no encontro at all | `Empty` (`ArrowLeftRight`): title “Nenhum encontro de contas ainda”, text “Quando um parceiro deve e tem a receber da companhia, você pode acertar uma conta contra a outra, sem mexer em conta bancária. Abra a conta do parceiro e escolha Mais ações, Encontro de contas.” (proposed), button “Ir para contas a pagar” (link) |
| Empty with filters | `Empty` (`SearchX`): “Nenhum encontro de contas com estes filtros”, button “Limpar filtros” |
| Error | `Alert` destructive with the API's message and “Tentar de novo”; the filters stay |
| No permission | `ForbiddenState` (“Você não tem permissão para ver os encontros de contas.” (proposed)); the sidebar entry is not drawn |
| Partner purged | the partner reads “Parceiro removido”, the reason “Removido a pedido do titular”; rows stay in the list with the same amounts and dates |
| Closed month | no effect on this list (read only); the reversal's refusal is on the conta |
| Success | none (nothing is written here) |
| Counts | “1 encontro” / “134 encontros” (`meta.total`) |

## 6. Responsive

- From 1280 px: the table above. Between 768 and 1279 px: the same, with “Conta a pagar” and “Conta a receber” in one cell as two lines. The filter bar follows 6.26a (two lines at most).
- 360 px: each encontro is a block (`Card`-less, bordered): first row date and `Money` (right), then the partner, then “Conta a pagar: …” and “Conta a receber: …” (each a link, 44 px), the badges “Em vigor” or “Estornado” and “Mesma pessoa”, then the author lines, the reason and the reversal. “Mais filtros” is a `Sheet` bottom; the main controls stack: “Data do acordo” de/até side by side, “Parceiro” and “Encontros por autor” full width; “Exportar CSV” is an icon button with the same accessible name, in the header.
- No horizontal scrolling at 360 px.

## 7. Accessibility

- `h1` “Encontros de contas”; the table has a hidden `caption` “Encontros de contas”; each encontro's second row is a `td colSpan` in the same `tbody` group, tied to the first by `aria-describedby` of the first link.
- The `SectionNav` is a `nav` with `aria-current="page"`; the tab's count is part of its name (“Para conferir, 2”).
- “Em vigor”, “Estornado” and “Mesma pessoa” are words with icons.
- The filter's `Select` has a visible label; the helper under it is tied by `aria-describedby`; chips are buttons named with the removal.
- Focus after applying a filter stays in the control; after the page change it goes to the table's heading; the count is `aria-live="polite"`.

## 8. Acceptance criteria covered

AC-22b (the list, the filter “Encontros por autor”, the columns and the CSV, with “Autor desconhecido”, “Sistema” and “Integração”), AC-16 (the CSV of the list; the `baixas.csv` and `compensacoes.csv` of the company's export are the export screen's), AC-22 (permission: `settlement:read` and `title:read`; titles the member cannot read never appear), AC-28 (the stored text), AC-17 (the reversed row with who, when and why).

## 9. Texts marked “proposed”

The nav label “Encontros de contas” (the spec names the feature, not the entry) · the options of “Encontros por autor” and their helper · “Mesma pessoa” and its name · the empty states · “Exportando…”, “Arquivo exportado.”, “Não foi possível exportar. Tente de novo.”, the file name · “Você não tem permissão para ver os encontros de contas.”.

## 10. Shared changes and gaps

1. **Sidebar** (`navigation.md`, owner of the shell): `Financeiro / Encontros de contas / /financeiro/encontros / ArrowLeftRight / owner or (settlement:read and title:read) / both`, after “Lançamentos”; and `screen-index.md` rows for the five encontro specs. The design system index does not change (no new topic file).
2. **List item**: `created_by` and `payable_created_by` (member ids) beside the names, for the badge “Mesma pessoa”.
3. **Filter by name**: the member pickers need the members the company has; `member:read`-free source (the list's authors only) is a question for the Architect: a member without `member:read` could not pick anyone. Fallback: the two member pickers are drawn only for the owner or for `member:read`.
4. **CSV**: the screen cannot tell whether the file was cut; if wanted, the response header could say so (not requested).
