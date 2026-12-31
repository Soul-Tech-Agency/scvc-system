# Impostos retidos de um parceiro

**Route:** `/parceiros/{id}/impostos-retidos` · **Layout:** App · **Users:** the purchasing clerk and the owner (a producer says he contributes on payroll, "na folha"); read-only for anyone with only `withholding_tax:read` · **Permission to open:** owner or `withholding_tax:read` **and** `partner:read` (the page shows the partner's name); the change needs `withholding_tax:update` · **Company kinds:** grain merchant (a farm has no withheld taxes: no link leads here, and the address shows `NotAvailableState`, without calling the API)

Rules: `backend/crates/finance/docs/withholdings.md` (ProducerWithholding, Usecases: producer withholdings get and update, Routes), `docs/product/features/purchase-tax-withholding.md` (AC-2, AC-3, AC-17). Patterns: `design-system.md` 3.5 (Settings, `SectionNav`), 6.3, 6.9, 7.3, 8, 9. The operation names (`finance_producer_withholding_get`, `finance_producer_withholding_update`) follow the module's pattern and are confirmed when the backend is built. The page lives under `/parceiros/{id}` because it belongs to the partner, but its data is `finance`'s: the screen's code is in `features/finance` and is mounted by the partner's route.

## Purpose

Say, once, how each tax is withheld from this producer, so his purchases start right. The business has two ways, and the screen uses its words:

- **Retido na nota:** the company withholds the tax and pays it to the government.
- **Na folha:** the company withholds nothing, of any part: the producer pays it himself on his payroll.

Each tax has a default of its own (`withheld_by_default`, in the registry), and the producer's setting, when there is one, wins. There is no year and no rule by CPF or CNPJ: the setting holds until someone changes it. It never changes a purchase already registered; for that, `purchase-withholding-form.md`.

## Layout

```
+------------------------------------------------------------------+
| Parceiros / Pedro                                                |
|                                                                  |
| Impostos retidos de Pedro                                        |
|                                                                  |
| Dados   Contas para pagamento   Impostos retidos                 |
|                                 ----------------                 |
| Vale para as compras novas deste parceiro. Em cada compra você   |
| ainda pode mudar.                                                |
|                                                                  |
| Funrural · 1,63% · pago à Receita Federal                        |
| (•) Seguir o padrão do imposto: retido na nota                   |
| ( ) Retido na nota                                               |
|     A companhia retém e paga ao governo.                         |
| ( ) Na folha                                                     |
|     O produtor paga. A companhia não retém.                      |
|                                                                  |
| Imposto B · 0,20% · pago à Receita Federal    [Inativo]          |
| ...disabled...                                                   |
|                                                                  |
|                          [ Cancelar ] [ Salvar ]                 |
+------------------------------------------------------------------+
```

`max-w-2xl`. The `SectionNav` ("Dados", "Contas para pagamento", "Impostos retidos") is the one of the partner's pages (`partner-form.md`, "The partner's pages"): each link shows with its permission, and it is not drawn with a single link. One `FieldSet` per tax, with the legend "{nome} · {percentual}% · pago a {favorecido}", and a `RadioGroup` of three options:

| Option | Label | Under it | `withheld` sent |
|---|---|---|---|
| Follow the tax | "Seguir o padrão do imposto: retido na nota" or "…: na folha" (by the tax's own default) | none | `null` |
| Retained | "Retido na nota" | "A companhia retém e paga ao governo." | `true` |
| On payroll | "Na folha" | "O produtor paga. A companhia não retém." | `false` |

An **inactive** tax is listed after the active ones, with the badge **Inativo** (`secondary`) and the options disabled, and the line "Este imposto está inativo e não é retido nas compras novas."

Phone (360 px): the options are 44 px rows; the `SectionNav` scrolls inside its container if it does not fit; `FormActions` is the sticky bottom bar.

## Components

`PageHeader` with `Breadcrumb`, `SectionNav`, `FieldGroup`, `FieldSet` with `RadioGroup`, `Badge` (6.9), `Alert`, `FormActions`, `ConfirmDialog` (`simple`, leaving a dirty form), `Empty`, `LabeledValue` (read-only mode), `Skeleton`, `Spinner`.

## Fields

One group per tax that the API returns (`GET /producer-withholdings/{producer_id}`: each tax not removed, with the producer's setting or none, and whether it is withheld for him).

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| {nome do imposto} | `RadioGroup` of three, as above | no | the producer's current setting: "Retido na nota" (`true`), "Na folha" (`false`), or "Seguir o padrão" (none) | none | `taxes[].tax_id`, `taxes[].withheld` (`true`, `false`, or `null` for the default) |
| Por que este produtor fica sem o imposto? | the same `WithholdingReasonField` of `purchase-withholding-form.md`, after the taxes, shown while a changed choice leaves the producer without a tax ("Na folha", or back to a default that is not withheld); one reason for the whole save (user, 2026-12-29, FIS-P5) | while shown | empty | "Diga por que este produtor fica sem o imposto." · "Escreva o motivo com pelo menos 10 caracteres." | `withholding_reason` |

The page sends only the taxes whose choice changed.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the partner and the producer's settings | `GET /partners/{id}` (`party_partner_get`, for the name); `GET /producer-withholdings/{producer_id}` (`finance_producer_withholding_get`) |
| Salvar (submit; Enter) | sends the taxes that changed; toast "Alterações salvas."; the page stays and shows the saved state. A save that changes nothing sends nothing and still shows the toast | `PATCH /producer-withholdings/{producer_id}` `{ taxes: [{ tax_id, withheld }] }` (`finance_producer_withholding_update`); `withheld` is `true`, `false`, or `null` |
| Cancelar | back to `/parceiros/{id}`; with unsaved changes, asks "Descartar as alterações?" (6.3) | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the real title and the `SectionNav`; skeletons for 2 groups |
| Empty, no tax registered | `Empty` with icon `Percent`, title "Nenhum imposto cadastrado", text "Cadastre os impostos que a companhia retém para definir como cada produtor é tratado.", button "Cadastrar imposto" (only with `withholding_tax:create`, goes to `/financeiro/impostos-retidos/impostos/novo`) |
| Submitting | "Salvando…" on the button; the form disabled |
| 404 `not_found` (the partner, or a tax removed meanwhile) | the not-found state (6.7), "Voltar para parceiros"; for a tax, an `Alert` with the API's message and the taxes are read again |
| 409 `conflict` | `Alert` destructive with the API's message and "Atualizar" |
| Read-only (without `withholding_tax:update`) | the groups as `LabeledValue`s ("Funrural: retido na nota, pelo padrão do imposto" · "…: na folha, definido para este parceiro"), `Alert` info "Você pode ver estes dados, mas não pode alterá-los.", and only "Voltar" |
| No permission | `ForbiddenState` |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| Success | the toast above |

## Responsive

360 px as above.

## Accessibility

- `h1` "Impostos retidos de Pedro" (`<title>` "Impostos retidos de Pedro · {APP_NAME}"): each page of the partner has its own `h1` and title, so the three pages of the `SectionNav` are told apart (the "Dados" page keeps the partner's name).
- Each tax is a `fieldset` with a legend and real radios; the sentence under an option is tied by `aria-describedby`. The badge **Inativo** is a word with an icon.
- After saving, focus stays on the "Salvar" button, and a polite status says "Alterações salvas."

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-2 (a producer without a setting: the purchase starts with the Funrural, the tax's default) | the first option of each group, "Seguir o padrão do imposto" |
| AC-3 (a producer with the Funrural set as not withheld, "na folha", starts without it) | the option "Na folha" |
| AC-17 (a member without `withholding_tax:*` cannot change a producer's setting) | the read-only mode; the page needs `withholding_tax:read` |

## Open points

- **No type is required:** the module lets any partner have these settings, and a partner who is a cerealista can sell grain too (Q31), so the `SectionNav` shows "Impostos retidos" for every partner of a grain merchant whose viewer has `withholding_tax:read`, not only for producers.
