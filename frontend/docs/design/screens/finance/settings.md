# Configurações do financeiro

**Route:** `/financeiro/configuracoes` (the sections are reached by `#socios`, `#fazendas-dos-socios` and `#prazos`) · **Layout:** App · **Users:** the owner (sets the fee, the acréscimo, the sócios, the sócio of each farm, and the payment terms), the grain buyer and the clerk (see them); every member may open it · **Permission to open:** any member of the company (the module lets any member read the settings); only an owner changes them · **Company kinds:** grain merchant only (on a farm the page shows the "not available" state, 6.7, without calling the API; company-kinds.md); the section "Prazos de pagamento" only for a grain merchant

Rules: `backend/crates/finance/docs/board-price-and-settings.md` (Settings, BoardPrice and Settings usecases), `backend/crates/finance/docs/purchases-sales-withdrawals.md` (Withdrawal), `backend/crates/finance/docs/stock-and-pricing.md` (Applying a movement, Pricing), `backend/crates/finance/docs/receiving-capacity.md` (Terms), `backend/crates/finance/docs/harvest-position.md` (the owners' groups), `backend/crates/finance/docs/shareholder-position.md` (The sócio's farm), `docs/product/features/receiving-capacity-panel.md` (AC-12, AC-13) and `docs/product/features/harvest-position.md` (slice 2). Contract: `src/infra/http/settings.rs` (`finance_settings_get`, `finance_settings_update`), and `finance_shareholder_farm_list` and `finance_shareholder_farm_set`. Patterns: `design-system.md` 3.5 (Settings), 6.3, 6.5, 6.12, 7.1, 8, 9.

## Purpose

What the company sets once and the finance module uses everywhere:

- **Taxa de secagem e limpeza:** what a producer pays per saca when he takes his own grain out. While it is not set, retiradas wait without a fee.
- **Acréscimo na compra para retirada:** what a producer pays over the lousa, per saca, for the grain he buys from the company when he wants to withdraw more than he has. It starts at R$ 10,00.
- **Sócios:** the partners whose grain is the house's, like the company's own. Their grain never counts as third parties' in the receiving capacity (`receiving-capacity.md`) or in the harvest position (`harvest-position.md`). Empty for every company until the owner fills it.
- **Fazendas dos sócios (cerealista):** which sócio each farm belongs to, so that his position shows what the farm owes. The owner's choice wins; without one, the farm's CPF decides (user, 2026-12-30).
- **Prazos de pagamento (cerealista):** the business days the buyer takes to pay the company and the company takes to pay the producer. The first two give the due date of the next purchases and sales without a contract (`default-term.md`, FIN-02) and feed the "folga" of the receiving capacity; the third, "Prazo da cobrança de isenção" (#84), proposes the due date of a taxa de secagem e limpeza a cobrar when finance approves it.

The page says what each setting does and what saving it will cause, because setting the fee turns every retirada that was waiting into a conta a receber, and changing the sócios changes what the company owes producers on the panel.

## Layout

```
+------------------------------------------------------------------+
| Configurações do financeiro                                      |
| Valores da retirada, quem são os sócios e os prazos de pagamento.|
|                                                                  |
| Taxa de secagem e limpeza                                        |
| Cobrada por saca quando o produtor tira do armazém o grão que é  |
| dele. Enquanto não houver taxa, as retiradas ficam esperando.    |
| [ R$ 3,00 ] por saca                                             |
|                                                                  |
| Acréscimo na compra para retirada                                |
| O produtor que quer retirar mais do que tem compra a diferença   |
| pela lousa mais este valor, por saca.                            |
| [ R$ 10,00 ] por saca                                            |
|                                                                  |
| A mudança vale daqui em diante. As retiradas e as vendas que já  |
| têm taxa ou preço não mudam.                                     |
|                                                [ Salvar ]        |
| ---------------------------------------------------------------- |
| Sócios                                                           |
| O grão guardado para os sócios é da casa, como o da própria      |
| companhia: não conta como de terceiros no fechamento de safra.   |
|                                                                  |
|   Magno Antonio Moreira Lemos                       [ Remover ]  |
|   Clovis Barbosa da Costa Neto                      [ Remover ]  |
|                                                                  |
| Adicionar sócio                                                  |
| [ Buscar parceiro                                            v ] |
|                                                [ Salvar ]        |
| ---------------------------------------------------------------- |
| Fazendas dos sócios                        (owner, cerealista)   |
| De quem é cada fazenda que você acessa. A posição do sócio       |
| mostra, fora do total, o que a fazenda dele deve à Cerealista.   |
| Sem escolha, vale o CPF da fazenda.                              |
|                                                                  |
|   Fazenda Exemplo                           [ Escolher sócio ]   |
|   De Maria. Escolha de Ana em 30/12/2026.                        |
|   Pelo CPF seria de João.                                        |
| ---------------------------------------------------------------- |
| Prazos de pagamento                                (cerealista)  |
| Contam de segunda a sexta, sem os feriados nacionais.            |
|                                                                  |
| Prazo do comprador                                               |
| [ 2 ] dias úteis                                                 |
| Depois da venda sem contrato, em quantos dias úteis vence a      |
| conta a receber. Em branco, vence no dia da venda.               |
|                                                                  |
| Prazo do produtor                                                |
| [ 3 ] dias úteis                                                 |
| Depois da compra sem contrato, em quantos dias úteis vence a     |
| conta a pagar. Em branco, vence no dia da compra.                |
| Prazo da cobrança de isenção                                     |
| [ 5 ] dias úteis                                                 |
| Vencimento proposto ao aprovar uma taxa de secagem e limpeza     |
| a cobrar.                                                        |
|                                                                  |
| Os prazos do comprador e do produtor valem para as próximas      |
| compras e vendas sem contrato, e dá para mudar a data em cada    |
| uma. Se o preço vier dias depois, o prazo conta do dia do        |
| preço. Contas que já existem não mudam. Contratos e retiradas    |
| não usam estes prazos. O assistente também os usa para dizer     |
| quanto grão a companhia ainda pode receber.                      |
|                                                [ Salvar ]        |
+------------------------------------------------------------------+
```

`max-w-2xl`, the Settings template: one section per subject, each with its `h2`, a sentence, and its fields. There are three forms, each with its own "Salvar" (the template's rule): the first holds the two withdrawal settings, which are one record and keep one button as before; "Sócios" and "Prazos de pagamento" each save alone, because they do different things and the API writes only the fields the request changes, so two saves never undo each other. Sections are separated by a `Separator` and `gap-8`. Without permission to change them, the fields are `LabeledValue`s ("R$ 3,00 por saca", "Não definida"; the sócios as a list; "2 dias úteis", "Não informado"), the buttons are absent, and an `Alert` info says "Você pode ver estes valores, mas só um dono da companhia pode alterá-los."

**Page description (`PageHeader`):** on a grain merchant "Valores da retirada, quem são os sócios e os prazos de pagamento."; there is **no farm variant today**: the route is grain merchant only (header of this file, `GrainMerchantOnly`, the sidebar entry lists `grain_merchant`), so a farm never sees this page and its description. The earlier farm text ("Valores da retirada e quem são os sócios.", no payment terms, "Sócios" kept) is parked, not specified: the harvest position uses the sócios on both kinds, so whether a farm needs a way to set them is a product decision (see the report of 2026-11-03). The code still carries an unreachable `descriptionFarm`; it can be removed with no visible change.

When the address has `#socios`, `#fazendas-dos-socios` or `#prazos` the page scrolls to that section and moves focus to its `h2` (`tabindex="-1"`): the panel, the position and the sócio's position link here.

## Components

`PageHeader`, `FieldGroup`, `Field`, `MoneyInput`, `PartnerCombobox` (6.12, to add a sócio), `Select` (the sócio of a farm), `Input` (the three terms), `InputGroup` (the suffix "dias úteis"), `LabeledValue`, `Alert`, `ConfirmDialog` (`simple`), `Button`, `Separator`, `Skeleton`, `Spinner`, `RequirePermission` (owner).

## Fields

### Retirada (unchanged)

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Taxa de secagem e limpeza (por saca) | `MoneyInput` with the addon "por saca", zero allowed; the saved value is selected on the first click or tap, so what is typed replaces it (2026-12-24) | no | the current value; empty when not set, with the placeholder "Não definida" | "Informe um valor de R$ 0,00 em diante." | `drying_cleaning_fee_per_sack` (cents) |
| Acréscimo na compra para retirada (por saca) | `MoneyInput` with the addon "por saca", zero allowed; the saved value is selected on the first click or tap, so what is typed replaces it (2026-12-24) | yes | the current value (R$ 10,00 at first) | "Informe o acréscimo. Use R$ 0,00 se não houver." | `withdrawal_markup_per_sack` (cents) |

### Sócios

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Sócios (the list) | a list of rows, each with the partner's name and the button "Remover" (its accessible name is "Remover o sócio {nome}"); empty is valid | no | the stored sócios | none | `shareholder_ids` (the whole list of partner ids; `[]` empties it) |
| Adicionar sócio | `PartnerCombobox` (any type of partner; the search is "Buscar parceiro"); choosing one adds it to the list and clears the field; a partner already in the list is shown disabled with the second line "Já é sócio" | no | empty | none | adds to `shareholder_ids` |

- **The list is edited in the form and sent whole on "Salvar".** Add and remove only change the page until then; a line in `text-muted-foreground` says "Mudanças ainda não salvas." while the list differs from the stored one, and "Salvar" is disabled while it does not.
- **Whose names:** `GET` and `PATCH /finance/settings` answer `shareholders`, each with `partner_id` and `partner_name`, ordered by name; the page sends the ids back as `shareholder_ids`. A partner that no longer exists (`partner_name` is `null` for a caller who may see names) reads "Parceiro removido" in `text-muted-foreground`, and "Remover" takes it off.
- **At most 50 sócios.** At 50 the combobox is disabled and the line under the list says "Informe no máximo 50 sócios." (`text-muted-foreground`; `text-destructive` with `role="alert"` if the API answers 422 `invalid` on `shareholder_ids`). A partner chosen twice is kept once by the API; the picker prevents it.
- **Names the member may not see.** `partner_name` is `null` also for a caller without `partner:read` and `receiving_capacity:read` who is not an owner (the API fills the names only for those). That reader sees the sócios as a read-only list in which each row reads "Sócio (nome não disponível)" in `text-muted-foreground`, in the API's order; the page does not call it "Parceiro removido". A reader with `partner:read` or `receiving_capacity:read` (and an owner) keeps "Parceiro removido" for a `null`. The empty list is unaffected ("Nenhum sócio informado.").
- **Needs `partner:read`** to search; an owner always has it. A non-owner never edits.
- **Empty list** (every company at first): the section's sentence adds "Nenhum sócio informado: todo o grão guardado para outras pessoas conta como de terceiros." in `text-muted-foreground`.

**Confirmation when the list is saved (`simple`).** Changing who is a sócio changes what the panel says the company owes, so the page says it first. Title "Mudar os sócios?"; text: "Entram: {nomes}." and "Saem: {nomes}." (each line only when it applies; "Entra:" and "Sai:" for one name), then "O grão de quem entra passa a contar como da casa. O grão de quem sai passa a contar como de terceiros: entra na conta do que a companhia deve aos produtores e na linha Terceiros do fechamento de safra. Os fechamentos de safra que já foram feitos não mudam." On a farm both this text and the sentence of the section say "posição da safra" instead of "fechamento de safra", and this text leaves out "na conta do que a companhia deve aos produtores e". With no one leaving, only the first sentence of that paragraph stays. Buttons "Cancelar" and "Mudar sócios" (`default`, pending "Salvando…"). Success: toast "Alterações salvas." and the list shows the stored one.

**Retiradas de sócios (#123; user, 2026-12-29):** no switch; the section "Sócios" ends with the sentence of `shareholder-withdrawal-exemption.md`, section 1.

### Fazendas dos sócios (cerealista; the owner's answer 9 of 2026-12-30)

Drawn between "Sócios" and "Prazos de pagamento", only for an owner and only while the list of sócios has somebody: anyone else, and a company without sócios, has no section and makes no request. One line per farm of `GET /shareholder-farms` (the API answers only the farms where he reads contas), with its name, whose it is, and the button "Escolher sócio" (accessible name "Escolher sócio de {fazenda}"). It has no "Salvar" of its own: each farm is saved in its dialog.

| The owner's choice | The CPF says | The line says |
|---|---|---|
| none | João | "De João, pelo CPF." |
| none | nobody (`by_cpf_reason`) | `other_cpf` "Não ligada a nenhum sócio pelo CPF."; `several_partners` "Não ligada: tem o CPF de um sócio, mas tem mais de um sócio nas Configurações dela."; `other_partner` "Não ligada: tem o CPF de um sócio, mas o sócio nas Configurações dela não tem esse CPF no cadastro." |
| Maria | Maria, or nobody | "De Maria. Escolha de Ana em 30/12/2026." (without the name of who chose: "Escolha feita em 30/12/2026.") |
| Maria | João | the same, and "Pelo CPF seria de João." |
| Maria, who left the list (`in_force: false`) | João, or nobody | "A escolha não vale: Maria não está mais na lista de sócios." (her record removed: "A escolha não vale: o cadastro do sócio escolhido foi removido.") and what the CPF says. Back on the list, the choice counts again |

**The dialog** "De quem é esta fazenda?", described by the farm's name and the text of its line. One field, "Sócio" (`Select`): "Pelo CPF (João)", or "Pelo CPF (nenhum sócio)", and then the sócios of the list, without the removed records; it starts on the choice that counts, or on the CPF. Under it, always: "Vale para tudo o que a fazenda deve hoje, também o que é antigo. Não muda saldo, taxa de retirada nem fechamento de safra." Buttons "Cancelar" and "Salvar" (pending "Salvando…"). Success: toast "Alterações salvas.", the line shows the new choice, and the positions of the sócios are read again.

- **What is sent:** the farm, the sócio (`null` for "Pelo CPF") and the choice that the dialog showed when it opened (`current_partner_id`), not one read behind it.
- **409 `conflict`** (another owner chose meanwhile): the dialog stays, with what was picked, shows the choice as it is now, and says "Outra pessoa mudou esta escolha. Veja como ficou e salve de novo."
- **422 `not_a_shareholder`** (the sócio has just left the list): the API's message under the field, which goes back to "Escolha o sócio", and the list is read again. It comes also when that choice is already stored: the dialog then shows it as no longer counting, and the next choice replaces it.
- **No answer:** the message in the dialog; the same choice sent again is accepted, also when the first one was saved, while its sócio is on the list.
- Nothing here changes a balance, a fee, a closing or a report: the line is worked out each time a position opens.

### Prazos de pagamento (cerealista)

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Prazo do comprador | `Input` with `inputMode="numeric"`, digits only, up to 3, inside an `InputGroup` with the suffix "dias úteis"; placeholder "Não informado" | no | the stored value; empty when not set | "Informe um número inteiro de 0 a 365." | `buyer_payment_business_days` (integer 0 to 365; `null` clears it) |
| Prazo do produtor | the same | no | the stored value; empty when not set | "Informe um número inteiro de 0 a 365." | `producer_payment_business_days` (the same) |
| Prazo da cobrança de isenção (#84 Q-W12, decided 2026-12-01 17:40) | the same; helper "Proposto como vencimento quando o financeiro aprova uma taxa de secagem e limpeza a cobrar (isenção excedida). Em branco, vence no dia da aprovação." | no | the stored value; empty when not set | "Informe um número inteiro de 0 a 365." | `shortfall_charge_term_business_days` (`service-contract-waiver.md`, section 5) |

- **Emptying a field and saving clears the term** (the API takes `null`). Under each of the first two, what an empty field means ("Em branco, vence no dia da venda."; "…da compra."); under the third, "Deixe em branco para limpar." The terms are saved by themselves, with no confirmation: they only count for what comes next; no conta that exists changes.
- **Both are needed for the folga:** while either is empty the receiving capacity has no folga (`receiving-capacity.md`).
- **Business days skip the national holidays:** the section says "Contam de segunda a sexta, sem os feriados nacionais (inclusive Carnaval, Sexta-feira Santa e Corpus Christi)." under its title, in `text-muted-foreground` (the layout shows its first half; the helper may wrap).
- **Where they count** (FIN-02, user, 2026-12-29; `default-term.md`) is always in the section: "Os prazos do comprador e do produtor valem para as próximas compras e vendas sem contrato, e dá para mudar a data em cada uma. Se o preço vier dias depois, o prazo conta do dia do preço. Contas que já existem não mudam. Contratos e retiradas não usam estes prazos. O assistente também os usa para dizer quanto grão a companhia ainda pode receber."
- A value outside 0 to 365 is also refused by the API with 422 `invalid` on the field; the screen's message is the same.

## Actions

| Action | What it does | Call |
|---|---|---|
| Salvar (retirada) | sends only the fields that changed; toast "Alterações salvas."; the page shows the new values (the answer is the settings as stored). When the fee goes from "Não definida" to a value and retiradas are waiting, the confirmation below comes first | `PATCH /finance/settings` with `drying_cleaning_fee_per_sack` and/or `withdrawal_markup_per_sack` (cents); owner only (`finance_settings_update`) |
| Salvar (sócios) | the confirmation above, then sends the whole list | `PATCH /finance/settings` with `shareholder_ids`; the audit record keeps the sócios before and after |
| Escolher sócio (a farm) | the dialog above; toast "Alterações salvas." | `PUT /shareholder-farms` with `farm_company_id`, `partner_id` and `current_partner_id`; owner only; the audit record names both sócios |
| Salvar (prazos) | sends only the terms that changed, `null` for a cleared one; toast "Alterações salvas." | `PATCH /finance/settings` with `buyer_payment_business_days`, `producer_payment_business_days` and/or `shortfall_charge_term_business_days` |
| Open the page | loads the settings (the defaults while nothing was saved: a markup of R$ 10,00, no fee, no sócios, no terms) | `GET /finance/settings` (`finance_settings_get`; any member) |

Any field outside this list is a 400 `bad_request`; an unknown partner id is a 404 `not_found`.

**Confirmation when the fee is set for the first time and retiradas are waiting (`simple`):** title "Definir a taxa de {R$ 3,00} por saca?"; text "{n} retiradas estão sem taxa. Ao definir, cada uma é cobrada com essa taxa e gera uma conta a receber do produtor." (singular: "1 retirada está sem taxa. Ao definir, ela é cobrada com essa taxa e gera uma conta a receber do produtor."); buttons "Cancelar" and "Definir taxa" (pending "Salvando…"; the button is `default`, not destructive). Success: toast "Taxa definida." (with the acréscimo changed too: "Alterações salvas."). Without waiting retiradas, or when only the acréscimo changed, there is no confirmation.

- **The fee can be changed to R$ 0,00 but not cleared once set:** the API's `PATCH` takes a number or nothing for `drying_cleaning_fee_per_sack`, with no `null` to say "not set" again, so the helper under the field says "Use R$ 0,00 para não cobrar." When it was never set the field is empty and optional.
- **A change of the fee is explained under the field** when the company has no fee yet and retiradas wait: "{n} retiradas estão esperando a taxa. Ao salvar, elas são cobradas com essa taxa." ("1 retirada está esperando a taxa. Ao salvar, ela é cobrada com essa taxa."). The count is `GET /withdrawals?status=pending&per_page=1`, with `withdrawal:read`; without that permission the line is "As retiradas que estão esperando serão cobradas com essa taxa." With no retirada waiting there is no line.
- **The old values stay where they were used:** the sentence at the end of the first section says so (`backend/docs/production-data.md`: rules change forward).

## States and texts

| State | What the user sees |
|---|---|
| Loading | skeleton of the sections under the real title |
| Loaded | as in the layout |
| Fee not set | the field is empty, with the placeholder "Não definida"; an `Alert` (warning) above the first section: "A taxa de secagem e limpeza ainda não foi definida. As retiradas esperam por ela." |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| Farms loading, or that can't be read | a skeleton, or the `Alert` with the API's message and "Tentar de novo", only in that section |
| No farm that he opens | "Você não vê as contas de nenhuma fazenda." |
| Saving | "Salvando…" on the button of that section, its fields disabled; the other sections stay usable |
| 422 `invalid` (a negative value; a term outside 0 to 365) | the API's message under the field in `field` |
| 404 `not_found` on the sócios (a partner was removed meanwhile) | an `Alert` destructive in the section with the API's message and the line "Tire da lista quem não está mais no cadastro e salve de novo."; the settings are read again, and the removed partner reads "Parceiro removido" |
| 409 `conflict` (a waiting retirada changed at the same time) | toast with the API's message; the page reads the settings again and the person saves again |
| 403 `forbidden` | toast with the API's message ("Você não tem permissão para esta ação."); the member's permissions are refreshed (section 8) |
| Read-only (not an owner) | as described above (the sócios without names for a reader who lacks `partner:read` and `receiving_capacity:read`); the "Fee not set" `Alert` shows here too, and each value reads "R$ 3,00 por saca", "Não definida", "2 dias úteis", "Não informado"; the sócios as a list or "Nenhum sócio informado." |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| Success | the toasts above |

## Responsive

360 px: single column; the fields are full width at 44 px; each "Salvar" is full width; each sócio's row is the name with "Remover" at 44 px under or beside it (wrapping), and so is each farm's with "Escolher sócio"; the combobox opens as a bottom sheet (6.12). The confirmations are full-width dialogs with a stacked footer.

## Accessibility

- `h1` "Configurações do financeiro"; each setting of the first section is an `h2` with its sentence tied to the field by `aria-describedby`; "Sócios", "Fazendas dos sócios" and "Prazos de pagamento" are `h2` too; the addon "por saca" is in the field's accessible name: the labels are hidden (the `h2` is the visible one) and read "Taxa de secagem e limpeza por saca" and "Acréscimo na compra para retirada por saca".
- The three "Salvar" buttons keep the visible word and add hidden words for the name: "Salvar retirada", "Salvar sócios", "Salvar prazos".
- The sócios are a real `ul`; the remove buttons are named "Remover o sócio {nome}"; after a removal, focus goes to the next row's button or, for the last one, to the combobox; a polite status says "{nome} saiu da lista. Falta salvar." and "{nome} entrou na lista. Falta salvar."
- The three term fields have visible labels ("Prazo do comprador", "Prazo do produtor", "Prazo da cobrança de isenção") and the suffix "dias úteis" in the accessible name ("Prazo do comprador em dias úteis"); their helpers are tied with `aria-describedby`.
- The waiting count and the not-set alert are plain text; the alert is `role="status"`. The "Mudanças ainda não salvas." line is `role="status"` and polite.

## Acceptance criteria covered

From `docs/product/features/receiving-capacity-panel.md`:

| AC | Where |
|---|---|
| AC-12 (the terms; a term outside 0 to 365 is 422 `invalid`) | the section "Prazos de pagamento" and its message |
| AC-13 (the owner sets the sócios; an unknown partner is 404; a member who is not the owner can't, 403; the audit names the sócios before and after) | the section "Sócios": only an owner edits; the 404 row of the states |
| AC-2 (taking a sócio off makes his grain count as third parties') | the confirmation of the sócios names this consequence |

From `docs/product/features/harvest-position.md` (slice 2): the groups "Da casa" and "Terceiros" depend on the sócios; the position links here.

None for the first section (no feature spec). Derived from `Settings`: one per company, created with the defaults on the first read; any member reads it; only an owner updates it; setting `drying_cleaning_fee_per_sack` values the withdrawals that were Pending; `withdrawal_markup_per_sack` is zero or more and starts at R$ 10,00; `shareholder_ids` is sent whole; the two terms are 0 to 365 or `null`.

## Open points

- The fee cannot be cleared again after it was set: the API's body has no `null` for it; the form does not offer it.
- The number of waiting retiradas in the confirmation depends on `withdrawal:read`; an owner always has it.
- The settings answer carries the sócios as `shareholders` (`partner_id`, `partner_name`) and takes them as `shareholder_ids` (the module's doc settles it); the generated `schema.ts` confirms the names when the backend is built.
- The menu entry "Configurações" shows to members who read sales or withdrawals; the panel and the position send only owners here, so the entry's rule does not change.
