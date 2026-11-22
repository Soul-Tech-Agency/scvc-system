# Finance settings (configurações do financeiro)

## Purpose, users, route

- **Purpose:** the company's two finance defaults: the **drying and cleaning fee per saca** charged on withdrawals (while it isn't set, withdrawals wait as pending) and the **markup per saca** a producer pays above the lousa for grain he buys to withdraw (default R$ 10,00).
- **Users:** the owner sets them; any member reads them (the API allows it).
- **Route:** `/financeiro/configuracoes` (assumed, A2; not in the 3.2 nav table: Q51). Menu: Financeiro > Configurações, shown to the owner only (members see the values where they are used: the withdrawal fee dialog, the sale dialog). Both company kinds.
- **API:** `GET /finance/settings` (any member; the first read creates the row), `PATCH /finance/settings` (`drying_cleaning_fee_per_sack`, `withdrawal_markup_per_sack`; owner only).
- `SettingsData`: `drying_cleaning_fee_per_sack` (cents, nullable), `withdrawal_markup_per_sack` (cents).

## Layout (a page with one `Card` form)

```
Configurações do financeiro

Retiradas
Taxa de secagem e limpeza   [ R$ 1,50 ]/sc
                            Cobrada por saca quando o produtor retira o grão dele.
                            Sem taxa, as retiradas ficam pendentes.
Acréscimo para retirada     [ R$ 10,00 ]/sc
                            Somado à lousa quando o produtor compra grão da empresa para retirar mais do que tem.
                                                           [Salvar]
```

| Label | Component | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Taxa de secagem e limpeza | `MoneyInput` "/sc", 0 allowed | no while never set; once set, yes (board question 40) | current value or empty | "A taxa não pode ser negativa." | `drying_cleaning_fee_per_sack` |
| Acréscimo para retirada | `MoneyInput` "/sc", 0 allowed | yes | current value | "Informe o acréscimo. Use 0 para não cobrar." | `withdrawal_markup_per_sack` |

- Sends only changed fields. Toast "Configurações salvas."
- Setting the fee for the first time when there are pending withdrawals: a `ConfirmDialog` first (not destructive, it changes money): "Aplicar a taxa às retiradas pendentes?" / "As {n} retiradas sem taxa passam a ser cobradas a R$ {taxa}/sc e as contas a receber são criadas." / "Cancelar", "Aplicar e salvar" (`n` from `GET /withdrawals?status=pending&per_page=1` `meta.total`). Module doc: setting it values the pending withdrawals.
- Changing either value later: help "Vale para as próximas retiradas e vendas. As já registradas não mudam." (rules change forward, `backend/CLAUDE.md`).
- Non-owners reaching the URL: the values as read-only text and "Só o dono da empresa altera estas configurações."

## Error mapping

| Status / code | Placement |
|---|---|
| 422 `invalid` + `field` | under the field |
| 409 `conflict` (pricing is serialized on this row; a movement priced at the same moment) | `Alert` with the API's message + "Recarregar" |
| 403 | toast |

## States

Loading: card skeleton. Error: `ErrorState`. No permission: not applicable (any member reads). Success: toast.

## Responsive and accessibility

- 360 px: one column, inputs 48 px, "Salvar" fixed at the bottom.
- Each help text is linked by `aria-describedby`.

## Acceptance criteria covered

Follows `crates/finance/CLAUDE.md` Settings: one per company, created on first read; markup default R$ 10,00, ≥ 0; fee ≥ 0, optional, pending withdrawals valued when set; update owner only.

## Questions

Q51 (route and menu), board questions 33 (who may read) and 40 (fee back to empty).
