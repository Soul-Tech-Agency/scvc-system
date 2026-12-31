# Conferir os cartões antes de converter (slice C6, preview only)

**Route:** `/financeiro/contas/conferir-cartoes` · **Layout:** App · **Users:** the owner, in their own session · **Permission:** owner only (a member, an integration key and the assistant get 403) · **Company kinds:** farm and grain merchant

Rules: AC-37 of `docs/product/features/credit-and-debit-cards.md`, ADR 0053 D12. Call: `POST /card-accounts/preview` (`finance_card_account_preview`).

**This screen only reads.** Nothing is saved and nothing is converted. It has **no button that converts, not even a disabled one**: converting waits for the owner's own go-ahead.

## Purpose

Let the owner say what each old card account is and see how it would look with bills, side by side with today, before deciding.

## Where it is reached from

Contas e caixa (`cards.md`, `accounts.md`): for an owner, when the company has an account of kind Cartão with no bills (`GET /accounts?kind=card`, so on any page of the list), an `Alert` (default, `CreditCard`) under the page header: "Você tem contas de cartão no formato antigo. Veja como ficariam com faturas." with the link button "Conferir cartões" (`outline`). **Off for now, behind `CARD_PREVIEW_NOTICE`:** the user has not decided when it shows. While it is off, the accounts are not asked by kind. Not drawn for anyone else; no menu entry. Breadcrumb: "Contas e caixa / Conferir cartões".

## Layout

```
Contas e caixa / Conferir cartões
Conferir cartões
(i) Isto é só uma simulação. Nada é convertido nem salvo.
    Se você sair desta tela, o que digitou se perde.
Hoje: Saldo das contas R$ 9.600,00 · A pagar em aberto R$ 5.000,00

+ Cartão da fazenda                         Deve R$ 400,00 --------+
| O que é esta conta?                                              |
|  ( ) Cartão de crédito da companhia                              |
|  ( ) Cartão de outra pessoa                                      |
|  ( ) Deixar como está                                            |
| [ fields of the credit card ]                     [ Calcular ]   |
| [ result ]                                                       |
+------------------------------------------------------------------+
+ Cartão antigo ... (next account, by name)
```

With two accounts or more, under the figures: "Duas contas do mesmo cartão físico viram dois cartões, cada um com as suas faturas."

One `Card` per account, all open (there are few). One column, `max-w-3xl`; the bills table may use the full width.

## Each account, before any answer

`LabeledValue`s: "Saldo hoje" ("Deve R$ …" when `balance` is negative, "Tem R$ …" when positive); "Último mês fechado" (`MM/aaaa`, or "Nenhum"); "As faturas começariam em" (`starts_on`). Under them: "Fechar meses antigos antes leva essa data para a frente." with the link "Fechamento".

Then the counts, from `starts_on` on:

| Line | Source |
|---|---|
| "{n} compras · R$ …" | `purchases` |
| "{n} pagamentos de fatura · R$ …" | `payments` |
| "{n} movimentos a decidir · R$ … (entradas menos saídas)", `warning` with icon; drawn only when above 0 | `undecided` |
| "{n} cartões de painel usam o saldo deste cartão e vão pedir ajuste." (singular "1 cartão de painel usa … e vai pedir ajuste."); only above 0; never whose or which | `dashboard_cards` |

### Movimentos a decidir

`Collapsible` "Ver movimentos a decidir": table Data, Descrição, Motivo, Entrada, Saída.

| `reason` | Motivo |
|---|---|
| `income` | Receita lançada à mão |
| `receipt` | Recebimento de uma conta |
| `transfer_out` | Transferência saindo do cartão |
| `transfer_from_card` | Transferência vinda de outro cartão |
| `other` | Outro movimento |

Under it, when `count` passes 200: "Mostrando os 200 primeiros de {n}." Always: "Ver no extrato" (`/financeiro/lancamentos?conta={account_id}&periodo=personalizado&de={starts_on}&ate={until}`, `until` being the later of today and the date of the newest listed movement, which may be in the future), and "O sistema não adivinha o que são. Enquanto houver um deles, este cartão não pode ser convertido."

## The questions

"O que é esta conta?" (`RadioGroup`, nothing chosen at first) → `cards[].kind`.

| Answer | What happens | Figures |
|---|---|---|
| Deixar como está (`keep`) | "Nada muda nesta conta." No call needed | unchanged |
| Cartão de outra pessoa (`other_person`) | "Nada é convertido para este cartão. O que fazer com ele ainda vai ser decidido." No call needed. The counts and the movements to decide are replaced by "{movements} lançamentos desde {starts_on}" | unchanged |
| Cartão de crédito da companhia (`credit`) | the fields below and "Calcular" | before and after |

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Conta que paga a fatura | `AccountSelect`, bank accounts only | yes | the only one, when there is one | "Escolha a conta que paga a fatura." | `credit.bank_account_id` |
| Bandeira | `Input` | yes | empty | "Informe a bandeira do cartão." · "A bandeira não pode ter números." | `credit.brand` |
| 4 últimos dígitos | `Input`, numeric, 4; helper "Nunca digite o número inteiro, o código de segurança nem a validade." | yes | empty | "Informe os 4 últimos dígitos do cartão." | `credit.last_digits` |
| Dia do fechamento | integer `Input` | yes | empty | "Informe um dia de 1 a 31." | `credit.closing_day` |
| Dia do vencimento | integer `Input` | yes | empty | the same | `credit.due_day` |
| Fatura que fecha em (each row) | month `Input`, mm/aaaa | with debt | empty | "Informe o mês." | `credit.opening[].month` |
| Valor (each row) | `MoneyInput` | with debt | empty | "Informe o valor." | `credit.opening[].amount` |

**Starting debt** ("O que já era devido antes de {starts_on}: R$ {starting_debt}"), only when `starting_debt` is above 0: rows as in the credit card form, "Adicionar fatura", "Remover". A live line: "Falta informar R$ …", "Passou R$ …" or "Tudo informado." (`role="status"`, said on blur, not on each key). It does not block "Calcular". With `starting_debt` 0, no rows. Below 0: "Esta conta começou com R$ {valor} a favor." and no rows.

**"Calcular"** (`default`, pending "Calculando…"): sends **only this account** (`{ cards: [one] }`), so a refusal belongs to it. One request at a time; the other blocks' "Calcular" is disabled meanwhile. Results of other accounts stay. Changing a field after a result, or a new reading where the account's figures or the two totals differ, dims it with "Os dados mudaram. Calcule de novo."

## The result

**Convertible** (`convertible: true`):

`Alert` `success`: "Este cartão pode ser convertido. Nada foi mudado."

| | Hoje | Com faturas |
|---|---|---|
| Saldo das contas | `accounts_balance` | `accounts_balance_after` |
| A pagar em aberto | `open_payables` | `open_payables_after` |

A real table (also on a phone: three narrow columns, values may wrap under the label). Under it: "O cartão deixa de diminuir o saldo das contas e passa a aparecer em A pagar, nas faturas. Esta conta mostra só o efeito deste cartão." The screen never adds or subtracts figures itself.

Then "Faturas que seriam criadas" ("{n} faturas · {entries} lançamentos"), table: Fecha em, Vence em, Total, Pago, Em aberto; a credit shows under the total: "Crédito recebido R$ …" (`credit_in`), "Sobra para a próxima R$ …" (`credit_out`). Then "Pagamentos": Data, Valor, "Pagaria a fatura de {MM/aaaa}". "Compras entram em 1 parcela, porque o sistema nunca registrou parcelas." A phone shows both tables as list rows.

**Blocked**: `Alert` `warning` "Este cartão ainda não pode ser convertido. Nada foi mudado." with every blocker as a list item:

| `blockers` | Text |
|---|---|
| `undecided` | "Há {n} movimentos a decidir." and "Ver movimentos" (opens the list and focuses it) |
| `starting_credit` | "A conta começou com dinheiro a favor." |
| `credit_left` | "Este cartão está com crédito de R$ {credit_left}. Ele pode ser convertido depois que o crédito for usado." |
| `difference` | "As faturas não fecham com o saldo: diferença de R$ {difference}. Confira o que já era devido." and "Conferir" (focus on the first row). With `starting_debt` 0 or below, only the first sentence |
| any other | "Há um impedimento que esta tela não reconhece. Fale com o suporte." |

When blocked, **the Hoje / Com faturas table is not drawn** (the figures would mislead). Bills and payments show under "Prévia incompleta".

## Where the conversion will go

Not now. After the owner's go-ahead, a button "Converter este cartão" goes at the foot of a convertible account's result, with its own confirmation and its own spec. No placeholder, hint or "em breve" on the screen today.

## Errors and states

| State | What shows |
|---|---|
| Loading (`{}`) | header and notice, `Skeleton` of two account blocks; after 5 s "Ainda lendo. Cartões com muitos anos demoram um pouco." |
| Empty (`accounts: []`) | `Empty`: "Nenhum cartão para conferir" · "Não há contas de cartão no formato antigo." · "Voltar para Contas e caixa" |
| Load failed or lost answer | `Alert` `destructive` "Não foi possível carregar os cartões." and "Tentar de novo" |
| "Calcular" failed or lost | in the block: "Não foi possível calcular. Nada foi mudado." and "Tentar de novo". Safe to repeat: it only reads. What was typed stays |
| 403 | `ForbiddenState` "Só o dono da companhia pode ver esta tela." |
| 404 on "Calcular" | "Esta conta mudou ou foi removida. Atualize a lista." and "Atualizar" (reads again, keeps the answers of accounts still listed). If it was the bank account, under its field, and the list is read again |
| 422 `invalid` (`cards.<account_id>.<field>`) | under the field named; `name`: in the block, "O nome desta conta parece ter o número do cartão. Mude o nome antes." with "Editar conta"; `credit`, `kind`, `account_id`: in the block, the API's message |
| Another company chosen | the screen starts again, answers dropped |
| Leaving with typed data | no dialog; the notice already says it is lost. Nothing goes to the URL or to `sessionStorage` |

## Phone (360 px)

One column, fields stacked, 44 px targets, "Calcular" full width, not sticky (there is one per account). Names wrap.

## Keyboard and screen reader

- Each account is a `section` named by its `h2`; the radios are a `fieldset` with the question as legend.
- Enter in a field runs that account's "Calcular". After the answer, focus goes to the result's heading, which reads the outcome; on a field error, to the field.
- Table captions: "Hoje e com faturas", "Faturas que seriam criadas", "Pagamentos", "Movimentos a decidir".
- Negative values read "menos"; blockers and warnings have icon and words.

## Components

`PageHeader`, `Alert`, `Card`, `RadioGroup`, `AccountSelect`, `Input`, `MoneyInput`, `Button`, `Collapsible`, `DataTable` (simple), `LabeledValue`, `Empty`, `ForbiddenState`, `Skeleton`. No new component.

## What the server lacks

1. No figure for **all** cards converted together; each block shows only its own. Enough for deciding one by one; a total needs a server field.
2. The lists of undecided movements and of payments stop at 200, each with "Mostrando os 200 primeiros de {n}." under it; the rest is seen in the extrato.
3. Nothing says which closing months are valid for the starting debt, so a wrong month is only found on "Calcular" (422 `opening`). Whether that message says which row was not checked.
