# Accounts and transactions (contas e lançamentos)

## Purpose, users, route

- **Purpose:** the company's bank accounts and cash (caixa) with their balances, every money in and out of each (lançamentos: manual ones, the ones baixas create, and transfers between accounts), and the transfer between two accounts.
- **Users:** the owner (balances), the office clerk (registers bank fees, deposits, cash spending; transfers; checks the statement against the bank).
- **Routes:** accounts `/financeiro/contas`; one account's transactions `/financeiro/contas/[id]`; all transactions `/financeiro/contas/lancamentos`. Assumed, A2. Menu: Financeiro > Contas e lançamentos, owner or `account:read` (the transactions tab also needs `transaction:read`). Both company kinds.
- **API:** `GET /accounts?page&per_page` (ordered by name), `POST /accounts`, `GET/PATCH/DELETE /accounts/{id}`, `POST /accounts/{id}/transfer` (`to_account_id`, `amount`, `occurred_on`, `description`); `GET /transactions?page&per_page&account_id&from&to&direction&category_id` (dates, inclusive), `POST /transactions`, `GET/DELETE /transactions/{id}`. `POST /accounts/{id}/purge` (owner only, account without transactions; 200 with the purged `AccountData`): "Apagar definitivamente" (Q49, decided U-B 2026-11-23).
- `AccountData`: `id`, `name`, `kind` (`bank`, `cash`), `bank` (`bank_code`, `branch`, `number`; null for cash), `opening_balance`, `opening_on`, `balance` (computed), `created_at`, `deleted_at`. `TransactionData`: `id`, `account_id`, `direction` (`in`, `out`), `amount`, `occurred_on`, `description`, `origin` (`manual`, `settlement`, `transfer`), `origin_id`, `category_id` (manual only), `created_at`, `deleted_at`.

## Accounts `/financeiro/contas`

```
Contas e lançamentos                         [Transferir] [+ Nova conta]
[ Contas | Lançamentos ]                                              (Tabs)
+-----------------------------------------------------------------------+
| Conta                      Tipo     Banco / agência / conta   Saldo (R$)   [..]|
| Banco do Brasil c/c        [Banco]  001 · 1234-5 · 98765-0    52.300,00        |
| Caixa da fazenda           [Caixa]  –                         1.250,00         |
| Sicredi                    [Banco]  748 · 0101 · 12345-6      -3.120,00        |
+-----------------------------------------------------------------------+
| Total                                                         50.430,00        |
+-----------------------------------------------------------------------+
```

- A short list (few accounts): fetched with `per_page=100`, no pagination bar while `total` ≤ 100; the footer "Total" sums all balances (whole list on the client is the whole set, so this is a real total).
- **Columns:** Conta (link to `/financeiro/contas/[id]`), Tipo (badge), Banco / agência / conta (`bank_code · branch · number`, monospace digits; `–` for cash), Saldo (R$) (`balance`; negative in `text-destructive` with the minus sign), row actions.
- **Row actions:** "Ver lançamentos", "Novo lançamento" (`transaction:create`), "Transferir desta conta" (`transaction:create`), "Editar" (`account:update`), "Excluir" (`account:delete`, destructive), "Apagar definitivamente" (owner only, destructive; only for an account without transactions, see below).
- **`base`:** cards: name, kind badge, balance `text-lg`.

### Account form (`ResponsiveDialog`, 28rem)

| Label | Component | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Tipo | `RadioGroup` Banco / Caixa | yes | Banco | "Escolha o tipo." | `kind` |
| Nome | `Input` | yes | empty | "Informe o nome." Help: "Ex.: Banco do Brasil c/c, Caixa da fazenda." | `name` |
| Código do banco | `Input inputmode="numeric"`, 3 digits (banco only) | yes for Banco | empty | "Informe o código do banco com 3 números (ex.: 001)." | `bank.bank_code` |
| Agência | `Input` (banco only) | yes for Banco | empty | "Informe a agência." | `bank.branch` |
| Conta | `Input` (banco only) | yes for Banco | empty | "Informe o número da conta." | `bank.number` |
| Saldo inicial | `MoneyInput` accepting a minus sign | yes | R$ 0,00 | "Informe o saldo inicial. Pode ser zero ou negativo." | `opening_balance` |
| Data do saldo inicial | `DateInput` | yes | today | "Informe a data." Help: "Lançamentos não podem ter data anterior a esta." | `opening_on` |

- Edit ("Editar conta", "Salvar"): Nome and bank details always; Tipo, Saldo inicial, and Data do saldo inicial only while the account has no transactions (`GET /transactions?account_id=&per_page=1` total 0), else read-only with the lock icon and "Não pode ser alterado depois do primeiro lançamento.".
- Toasts: "Conta cadastrada.", "Conta salva.", "Conta excluída.", "Conta apagada." (purge)
- Excluir: `ConfirmDialog` level 1, "Excluir a conta {nome}?" / "Só é possível excluir uma conta com saldo zero. Os lançamentos continuam no histórico." (**proposed copy**). An account with a non-zero balance hides "Excluir" and shows a muted line in its detail: "Para excluir, zere o saldo com uma transferência."

### Apagar definitivamente (owner, account without transactions; U-B, Q49)

Texts final: approved by the user as written (decisions 2026-11-23, "Account purge texts").

- **Who and when:** only when `role` is `owner` in `GET /me/membership` (no permission grants it), and only for an account without transactions, known by `GET /transactions?account_id={id}&per_page=1` with `total` 0 (the same query as the edit lock above). It is the way to get rid of an account created by mistake with a non-zero opening balance, which "Excluir" can't remove. Hidden otherwise (no disabled twin).
- **Where:** the row menu of `/financeiro/contas` (the transactions count is fetched when the menu opens; while it loads the item shows a spinner and is not clickable) and "Mais ações" on `/financeiro/contas/[id]`.
- **Dialog:** `ConfirmDialog` level 2 (5.5), type the account's name to enable the button:
  - Title: "Apagar a conta {nome} para sempre?"
  - Description: "A conta e o saldo inicial dela são apagados. Use para uma conta cadastrada por engano. Esta ação não pode ser desfeita."
  - Input label: "Digite {nome} para confirmar" (exact match, case and spaces as shown; trimmed).
  - Buttons: "Cancelar" (focused) / "Apagar definitivamente" (`destructive`, disabled until the name matches, then disabled while the request runs). Escape doesn't close it (5.4).
- `POST /accounts/{id}/purge`. 200: toast "Conta apagada."; accounts and transactions queries invalidated; from the account page, go to `/financeiro/contas`.
- 422 `account_has_transactions` (a transaction exists, even one already removed, which the list doesn't show): `Alert` in the dialog with the API's message, "A conta tem lançamentos e não pode ser apagada.", plus the line "Para tirá-la da lista, use Excluir com o saldo zerado."; the button stays disabled.

## Transactions `/financeiro/contas/[id]` and the "Lançamentos" tab

```
< Contas e lançamentos
Banco do Brasil c/c   [Banco]   Saldo R$ 52.300,00           [Transferir] [+ Novo lançamento]
001 · 1234-5 · 98765-0 · saldo inicial R$ 10.000,00 em 01/11/2026
+-------------------------------------------------------------------------------+
| [Tipo: Todos v] [Categoria v] [De 01/11/2026] [Até 21/11/2026] [Limpar]      |
+-------------------------------------------------------------------------------+
| Data        Descrição                                   Categoria       Origem          Valor (R$)   [..]|
| 21/11/2026  Baixa: Energia novembro · Copel             Energia         Baixa (link)    -1.252,40        |
| 20/11/2026  Transferência para Caixa da fazenda         –               Transferência   -2.000,00        |
| 18/11/2026  Tarifa bancária                             Outras despesas Manual          -45,90           |
+-------------------------------------------------------------------------------+
| Total da página: entradas +R$ 0,00 · saídas -R$ 3.298,30                       |
+-------------------------------------------------------------------------------+
```

- The tab "Lançamentos" on `/financeiro/contas` is the same table for all accounts, with a Conta column and a Conta filter (`account_id`).
- **Columns:** Data (`occurred_on`), Descrição, Categoria (manual: its category; baixa: the title's category, which needs the title (Q43), shown as `–` until then; transfer: `–`), Origem (Manual; Baixa linking to the title; Transferência showing the other account "para/de {conta}" when resolvable), Valor (signed by `direction`), row actions.
- **Order:** the API's (`occurred_on` desc). No running balance per row (Q45).
- **Filters** (URL): `direction` (`Select` Todos, Entradas, Saídas), `category_id` (`Select`, all categories grouped Despesas/Receitas), `from`/`to` (date mode, inclusive; default **Este mês**, chip), `account_id` (all-accounts tab only).
- **Row actions:** "Excluir lançamento" (`transaction:delete`): manual → `ConfirmDialog` "Excluir o lançamento {descrição}?" / "O saldo da conta é recalculado."; transfer side → "Excluir esta transferência?" / "Os dois lados são excluídos: a saída de {conta A} e a entrada em {conta B}."; baixa → hidden, the row menu shows "Estornar baixa" instead (links to `settlements.md` estorno), since the API answers `transaction_from_settlement`. Toast "Lançamento excluído." / "Transferência excluída."
- **`base`:** cards: date, description, signed value `text-lg`, origin muted.

### New transaction (`ResponsiveDialog`, 28rem)

| Label | Component | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Tipo | `RadioGroup` Entrada / Saída | yes | Saída | "Escolha entrada ou saída." | `direction` |
| Conta | `Select` accounts | yes | the account of the page | "Escolha a conta." | `account_id` |
| Valor | `MoneyInput` | yes | empty | "Informe um valor maior que zero." | `amount` |
| Data | `DateInput` | yes | today | "Informe a data." | `occurred_on` |
| Descrição | `Input` | yes | empty | "Informe a descrição." | `description` |
| Categoria | `Select` of Receita categories for Entrada, Despesa for Saída (switching Tipo clears it) | yes | none | "Escolha a categoria." | `category_id` |

Primary "Registrar lançamento"; secondary "Registrar e adicionar outro" (keeps Conta, Tipo, Data). Toast "Lançamento registrado." Help under the title: "Para pagar ou receber uma conta, use Dar baixa em Contas a pagar e a receber."

### Transfer between accounts (`ResponsiveDialog`, 28rem)

| Label | Component | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| De | `Select` accounts (with balance) | yes | the page's account | "Escolha a conta de origem." | path `{id}` |
| Para | `Select` accounts except De | yes | none | "Escolha a conta de destino." / "Escolha uma conta diferente da origem." | `to_account_id` |
| Valor | `MoneyInput` | yes | empty | "Informe um valor maior que zero." | `amount` |
| Data | `DateInput` | yes | today | "Informe a data." | `occurred_on` |
| Descrição | `Input` | yes | "Transferência para {Para}" (filled when Para is chosen, editable) | "Informe a descrição." | `description` |

`POST /accounts/{De}/transfer`. Toast "Transferência registrada." Warning (not a block) when De's balance goes negative.

## Error mapping

| Status / code | Placement |
|---|---|
| 422 `invalid` + `field` (`name`, `kind`, `bank.bank_code`, `bank.branch`, `bank.number`, `opening_balance`, `opening_on`, `account_id`, `to_account_id`, `amount`, `occurred_on`, `description`, `direction`, `category_id`) | under the field |
| 422 `name_in_use` | under Nome |
| 422 `account_has_balance` (remove) | toast with the message |
| 422 `account_has_transactions` (purge) | `Alert` in the purge dialog (above) |
| 422 `transaction_before_opening` | under Data |
| 422 `category_kind_mismatch` | under Categoria |
| 422 `transaction_from_settlement` | toast + action "Ver baixa" |
| 404 | toast; refetch |
| 409 `conflict` | `Alert` "Recarregar" |
| 403 | toast |

## States

| State | Text |
|---|---|
| Loading | table skeleton; header skeleton on the account page |
| Empty, never had | `Empty` icon `Landmark`, "Nenhuma conta ainda", "Cadastre as contas do banco e o caixa para registrar pagamentos e recebimentos.", "Nova conta" (`account:create`) |
| Account without transactions | "Nenhum lançamento nesta conta" / "Pagamentos, recebimentos e transferências aparecem aqui." / "Novo lançamento" |
| Empty in the default period | "Nenhum lançamento neste mês" / "Ver todos os períodos" |
| Empty, filtered | "Nada encontrado" / "Limpar filtros" |
| Error | `ErrorState` |
| No permission | "Você não tem acesso a esta tela"; with `account:read` but not `transaction:read`, the Lançamentos tab and the account page table are replaced by "Você não tem acesso aos lançamentos." |
| Not found | "Não encontramos esta conta" / "Voltar para a lista" |

## Responsive and accessibility

- 360 px: cards; dialogs as bottom `Drawer`; "Transferir" and "Nova conta" in the header as icon+text buttons.
- Balances and values carry the sign as text; negative balance also `text-destructive`.
- Bank digits read as numbers; table captions "Contas", "Lançamentos de {conta} de {De} a {Até}".

## Acceptance criteria covered

No feature spec. Follows `crates/finance/CLAUDE.md` Account and Transaction: name unique; bank details only for Banco; balance computed; kind, opening balance, and opening date fixed after the first transaction; remove only with zero balance; purge by the owner only, for an account without transactions (U-B); transfer as two transactions; a manual transaction has a category of its direction's kind; not before `opening_on`; a baixa's transaction is removed only with the baixa; a transfer side removes both.

## Questions

Q43 (category of a baixa's transaction), Q45 (running balance / statement), board question 34 (descriptions as personal data). Q49 decided (U-B, 2026-11-23): purge of accounts, above.
