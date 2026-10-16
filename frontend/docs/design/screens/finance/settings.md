# Configurações do financeiro

**Route:** `/financeiro/configuracoes` · **Layout:** App · **Users:** the owner (sets the fee and the acréscimo), the grain buyer and the clerk (see them); every member may open it · **Permission to open:** any member of the company (the module lets any member read the settings); only an owner changes them · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/board-price-and-settings.md` (Settings, BoardPrice and Settings usecases), `backend/crates/finance/docs/purchases-sales-withdrawals.md` (Withdrawal), `backend/crates/finance/docs/stock-and-pricing.md` (Applying a movement, Pricing). Contract: `src/infra/http/settings.rs` (`finance_settings_get`, `finance_settings_update`). Patterns: `design-system.md` 3.5 (Settings), 6.3, 6.5, 7.1, 8, 9.

## Purpose

Two numbers the company sets once and the finance module uses on every retirada and every sale to a producer:

- **Taxa de secagem e limpeza:** what a producer pays per saca when he takes his own grain out. While it is not set, retiradas wait without a fee.
- **Acréscimo na compra para retirada:** what a producer pays over the lousa, per saca, for the grain he buys from the company when he wants to withdraw more than he has. It starts at R$ 10,00.

The page says what each number does and what saving it will cause, because setting the fee turns every retirada that was waiting into a conta a receber.

## Layout

```
+------------------------------------------------------------------+
| Configurações do financeiro                                      |
| Valores que a companhia cobra do produtor na retirada do grão.   |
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
|                                                                  |
|                                                [ Salvar ]        |
+------------------------------------------------------------------+
```

`max-w-2xl`, the Settings template: one section per setting, each with an `h2`, a sentence, and its field; a single "Salvar" at the end because the two values are one record. Without permission to change them, the fields are `LabeledValue`s ("R$ 3,00 por saca", "Não definida"; the word "por saca" follows the value), the button is absent, and an `Alert` info says "Você pode ver estes valores, mas só um dono da companhia pode alterá-los."

## Components

`PageHeader`, `FieldGroup`, `Field`, `MoneyInput`, `LabeledValue`, `Alert`, `ConfirmDialog` (`simple`), `Button`, `Skeleton`, `Spinner`, `RequirePermission` (owner).

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Taxa de secagem e limpeza (por saca) | `MoneyInput` with the addon "por saca", zero allowed | no | the current value; empty when not set, with the placeholder "Não definida" | "Informe um valor de R$ 0,00 em diante." | `drying_cleaning_fee_per_sack` (cents) |
| Acréscimo na compra para retirada (por saca) | `MoneyInput` with the addon "por saca", zero allowed | yes | the current value (R$ 10,00 at first) | "Informe o acréscimo. Use R$ 0,00 se não houver." | `withdrawal_markup_per_sack` (cents) |

- **The fee can be changed to R$ 0,00 but not cleared once set:** the API's `PATCH` takes a number or nothing for `drying_cleaning_fee_per_sack`, with no `null` to say "not set" again, so the helper under the field says "Use R$ 0,00 para não cobrar." When it was never set the field is empty and optional.
- **A change of the fee is explained under the field** when the company has no fee yet and retiradas wait: "{n} retiradas estão esperando a taxa. Ao salvar, elas são cobradas com essa taxa." ("1 retirada está esperando a taxa. Ao salvar, ela é cobrada com essa taxa."; "essa taxa" and not "ela" twice, because the second "ela" would read as the retirada again). The count is `GET /withdrawals?status=pending&per_page=1`, with `withdrawal:read`; without that permission the line is "As retiradas que estão esperando serão cobradas com essa taxa." With no retirada waiting there is no line.
- **The old values stay where they were used:** the sentence at the end says so (`backend/docs/production-data.md`: rules change forward).

## Actions

| Action | What it does | Call |
|---|---|---|
| Salvar | sends only the fields that changed; toast "Alterações salvas."; the page shows the new values (the answer is the settings as stored). When the fee goes from "Não definida" to a value and retiradas are waiting, the confirmation below comes first | `PATCH /finance/settings` with `drying_cleaning_fee_per_sack` and/or `withdrawal_markup_per_sack` (cents); any other field is a 400; owner only (`finance_settings_update`) |
| Open the page | loads the settings (the defaults while nothing was saved: a markup of R$ 10,00 and no fee) | `GET /finance/settings` (`finance_settings_get`; any member) |

**Confirmation when the fee is set for the first time and retiradas are waiting (`simple`):** title "Definir a taxa de {R$ 3,00} por saca?"; text "{n} retiradas estão sem taxa. Ao definir, cada uma é cobrada com essa taxa e gera uma conta a receber do produtor." (singular: "1 retirada está sem taxa. Ao definir, ela é cobrada com essa taxa e gera uma conta a receber do produtor."); buttons "Cancelar" and "Definir taxa" (pending "Salvando…"; the button is `default`, not destructive). Success: toast "Taxa definida." (with the acréscimo changed too: "Alterações salvas."). Without waiting retiradas, or when only the acréscimo changed, there is no confirmation.

## States and texts

| State | What the user sees |
|---|---|
| Loading | skeleton of the two sections under the real title |
| Loaded | as in the layout |
| Fee not set | the field is empty, with the placeholder "Não definida"; an `Alert` (warning) above the first section: "A taxa de secagem e limpeza ainda não foi definida. As retiradas esperam por ela." |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| Saving | "Salvando…" on the button, the fields disabled |
| 422 `invalid` (a negative value) | the API's message under the field in `field` |
| 409 `conflict` (a waiting retirada changed at the same time) | toast with the API's message; the page reads the settings again and the person saves again |
| 403 `forbidden` | toast with the API's message ("Você não tem permissão para esta ação."); the member's permissions are refreshed (section 8) |
| Read-only (not an owner) | as described above; the "Fee not set" `Alert` shows here too, and each value reads "R$ 3,00 por saca" or "Não definida" |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| Success | the toasts above |

## Responsive

360 px: single column; the fields are full width at 44 px; "Salvar" is full width. The confirmation is a full-width dialog with a stacked footer.

## Accessibility

- `h1` "Configurações do financeiro"; each setting is an `h2` with its sentence tied to the field by `aria-describedby`; the addon "por saca" is in the field's accessible name: the labels are hidden (the `h2` is the visible one) and read "Taxa de secagem e limpeza por saca" and "Acréscimo na compra para retirada por saca".
- The waiting count and the not-set alert are plain text; the alert is `role="status"`.

## Acceptance criteria covered

None (no feature spec). Derived from `Settings`: one per company, created with the defaults on the first read; any member reads it; only an owner updates it; setting `drying_cleaning_fee_per_sack` values the withdrawals that were Pending; `withdrawal_markup_per_sack` is zero or more and starts at R$ 10,00.

## Open points

- The fee cannot be cleared again after it was set: the API's body has no `null` for it; the form does not offer it.
- The number of waiting retiradas in the confirmation depends on `withdrawal:read`; an owner always has it.
