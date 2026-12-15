# Conta por conta do sócio

**Route:** none of its own. It adds a block to the form that registers a conta a pagar (`title-form.md`, `/financeiro/contas-a-pagar/nova`), a section and two dialogs to the conta's page (`title.md`, `/financeiro/contas-a-pagar/{id}`), and a line to the pagamento (`settlement-dialog.md`) · **Layout:** App · **Users:** the office clerk (registers and pays), the owner (decides "Não cobrar", undoes it, removes) · **Permission:** to mark a conta at registration: `title:create` + `shareholder_account:post` (owner always); **"Não cobrar" and its undo: owner only**; to dar baixa: `settlement:create` (the decision to charge was taken at registration); to estornar a baixa or remover a conta that charges a sócio: `settlement:delete`/`title:delete` **and** `shareholder_account:post` · **Company kinds:** `grain_merchant` only · **Status:** proposed

Rules: SA ("Pagamento por conta do sócio: classification"); AC-12, AC-13, AC-14, AC-31; ADR 0047 D3 (D3.1 registration, D3.2 payment, D3.3 undo and corrections, D3.4 reports), D8.1, D8.3. Contract: `POST /titles` + `shareholder` (`finance_title_register`), `finance_shareholder_bill_link_register` (`POST /titles/{id}/shareholder-bill`), `finance_shareholder_bill_link_end` (`POST /shareholder-bill-links/{id}/end`), `GET /titles/{id}` → `shareholder_bill`, `GET /settlements/{id}` → `shareholder_entry_id`. Patterns: `patterns-form-steps.md` (forms), `patterns-dialogs.md`, `patterns-not-charged.md` (words and the "Não cobrado" line), `patterns-badges.md`. Related: `shareholder-position.md` (the older "Pago em nome do sócio" mark of S0, a different thing: a mark on an already paid conta, books unchanged). Texts: all proposto unless *existente*.

## Purpose

A bill of the sócio (energy of his farm) that the company pays: the clerk registers it **already marked as the sócio's**, pays it as any bill, and the amount paid becomes a **debit** in his account. It is **never a company expense**: it takes the system category “Por conta de sócio”, which the category report and the expense report leave out. The owner may decide **not to charge** the sócio (“Não cobrar”): then it is an ordinary company expense with its own category, and the decision and the reason are kept.

Two timings the screens say plainly: **registering debits nothing**; **each payment debits what it paid** (Q-2). An unpaid conta costs the sócio nothing yet.

```mermaid
flowchart TD
    A["Nova conta a pagar"] --> B{"Marcar: conta de um sócio?"}
    B -->|"não"| Z["Conta comum"]
    B -->|"sim, cobrar"| C["Categoria Por conta de sócio, sem talhão"]
    B -->|"sim, Não cobrar (dono, com motivo)"| D["Categoria escolhida; despesa da companhia"]
    C --> E["POST /titles com shareholder.charge=true"]
    D --> F["POST /titles com shareholder.charge=false + reason"]
    E --> G["Dar baixa: cada pagamento debita o sócio"]
    G --> H["Estornar a baixa: o débito é estornado junto"]
    F --> I["Conta paga como qualquer outra; nada debita"]
    D -.->|"dono, só antes de qualquer baixa"| J["Cobrar do sócio (novo lançamento)"]
    J --> C
```

## 1. In the form (`title-form.md`): the block “Conta de sócio”

Drawn only for a **new manual conta a pagar** in a `grain_merchant`, to a member with `shareholder_account:post` (and `title:create`). Not drawn when editing (the link is not edited here), nor for a conta from a nota fiscal or from the assistant: the API refuses `shareholder` there ("Lance a conta por conta do sócio na tela.").

Place: after the category and before the observations. A `Checkbox` "Esta conta é de um sócio" opens the block (closed by default).

```
[x] Esta conta é de um sócio
    Sócio *                   [ Marco Antônio Martins Ramos        v ]
    O que fazer com esta conta *
    (o) Cobrar do sócio
        Cada pagamento vira débito na conta corrente dele. A conta não entra nos
        relatórios de gastos.
    ( ) Não cobrar   (só o dono)
        Fica como despesa da companhia, na categoria que você escolher.
    Motivo *   (only with "Não cobrar")
    [                                                          ]     0/200
    Obrigatório. Escreva com as suas palavras, pelo menos 10 caracteres.
    Fica registrado com o seu nome.
```

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Esta conta é de um sócio | `Checkbox` | no | off | — | presence of `shareholder` |
| Sócio | `Select` of the **current** sócios; needs `shareholder_account:read` to list them (else the block says "Peça a um dono para liberar “Ver conta corrente de sócios”." and stays closed) | yes when open | the only sócio when exactly one | "Escolha o sócio." | `shareholder.partner_id` |
| O que fazer com esta conta | `RadioGroup`: "Cobrar do sócio" and "Não cobrar" (the second is drawn only for the owner; a non-owner sees only "Cobrar do sócio" as a sentence, no choice) | yes | "Cobrar do sócio" (never "Não cobrar" preselected) | "Escolha uma opção." | `shareholder.charge` (`true` / `false`) |
| Motivo | `Textarea` as the Não cobrar reason of `patterns-not-charged.md`: 10 to 200 characters, one paragraph, counter, trimmed; not in toasts, URL or drafts | yes, only with "Não cobrar" | empty | "Escreva o motivo para não cobrar (pelo menos 10 caracteres)." *(existente)* · "Use no máximo 200 caracteres." | `shareholder.reason` |

**Effects on the rest of the form**

- With **"Cobrar do sócio"**: the **Categoria** field becomes read-only, showing “Por conta de sócio” with the helper "A categoria de uma conta por conta do sócio não muda." (the API refuses any other); the **Talhão/plantio** field is hidden (a conta do sócio is not a cost of a plot; the API says "Uma conta por conta do sócio não é custo de talhão."). Nothing else changes.
- With **"Não cobrar"**: the Categoria and Talhão fields are as in any conta; the block says under the radio: "A conta fica como despesa da companhia." (`Info` text, not an alert).
- **Payroll is refused**: a payee that is a funcionário, a payroll category, or a payroll conta cannot be marked. The block does not guess; the API answers 422 `shareholder_bill_payroll` ("Pagamentos de pessoal não entram na conta corrente do sócio.") shown as an `Alert` destructive above the block, and the block stays open.
- Submit is the form's own ("Registrar conta"): `POST /titles` with `shareholder: { partner_id, charge: true }` or `{ partner_id, charge: false, reason }`. A non-owner who somehow sends `charge: false` gets 403 and **nothing is written, not even the conta**; the screen shows "Só o dono da companhia pode não cobrar." as an `Alert` and keeps the form.

Errors of the block (under its fields, the form keeps everything typed):

| Answer | Where | Text |
|---|---|---|
| 422 `not_a_shareholder` | `Alert` in the block; sócios read again | "Só um sócio cadastrado nas configurações tem conta corrente." *(existente)* |
| 422 `invalid` on `category_id` | under Categoria | "Uma conta por conta do sócio usa a categoria “Por conta de sócio”." |
| 422 `invalid` on `planting_id` | under Talhão | "Uma conta por conta do sócio não é custo de talhão." |
| 422 `invalid` on `shareholder` (a farm, a nota, the assistant) | `Alert` | "Conta corrente de sócio é só da cerealista." / "Lance a conta por conta do sócio na tela." |
| 422 `invalid` on `reason` | under Motivo | the API's message |
| 403 | `Alert` | "Só o dono da companhia pode não cobrar." / "Você não tem permissão para esta ação." |

## 2. On the conta's page (`title.md`)

### The row in “A conta” and the section “Por conta do sócio”

When `shareholder_bill` is not `null` (filled only for the owner or `shareholder_account:read`; for anyone else the page is the ordinary one and **does not even say a link exists**), the "A conta" block gains a `LabeledValue` "Por conta do sócio": “{nome do sócio}” with a `Badge` and a link "Ver a conta corrente" (`/financeiro/conta-corrente-de-socios/{partner_id}`, needs `shareholder_account:read`). Below the "Baixas" and before "Documentos", a section (`h2`, `id="por-conta-do-socio"`):

- **Charged** (`charge` true): `Badge` `secondary` with `Handshake` "Cobrado do sócio". Text: "Cada pagamento desta conta vira débito na conta corrente de {nome}. Esta conta não aparece nos relatórios de gastos." and a muted line "Debitado até agora: R$ {x}" — the sum of the live `on_behalf_payment` of this conta's baixas (from `shareholder_entry_id` of each baixa; the conta's page may show it only when all baixas answer; otherwise the line is omitted).
- **Não cobrado** (`charge` false): `NotChargedLine`-style, **live and never struck through**: "Não cobrado do sócio · {motivo} · {quem}, {dd/MM/yyyy}" with `Badge` `secondary` `CircleSlash` "Não cobrado" (the record) and the line "A conta é despesa da companhia." Reason visible to everyone who can see the conta (as `patterns-not-charged.md`). Never a "Remover" for the decision.
- Button **"Cobrar do sócio"** (`outline`, owner only), drawn only on a **Não cobrado** link and only while the conta **has no live baixa** → `ChargeBillDialog` (below). With a live baixa the button is replaced by the muted text "Esta conta já foi paga sem cobrar do sócio; a decisão fica como está." (the API's 422 `shareholder_bill_paid` text).
- The "Pago em nome do sócio" item of S0 (`shareholder-position.md`) is **hidden** on a conta with a live link: the API refuses it ("Esta conta já está na conta corrente do sócio."); and the S0 mark and this link never coexist.

### `ChargeBillDialog` (“Cobrar do sócio”, undo of Não cobrar: a new launch, never an edit)

A `Dialog` (field), `sm:max-w-md`. Owner only.

```
+--------------------------------------------------------------+
| Cobrar do sócio?                                        [x]  |
| Energia fazenda · Copel · R$ 2.400,00                        |
| Marco Antônio Martins Ramos                                  |
|                                                              |
| A conta passa a ser dele: cada pagamento vira débito na      |
| conta corrente e a categoria muda para “Por conta de sócio”. |
| A conta sai dos relatórios de gastos. O Não cobrado          |
| continua no histórico.                                       |
|                                                              |
| Motivo *                                                     |
| [                                                          ] |
| Obrigatório, pelo menos 10 caracteres.              0/200    |
|                                                              |
|                  [ Cancelar ] [ Cobrar do sócio ]            |
+--------------------------------------------------------------+
```

Field: Motivo (same rules as above; message "Escreva o motivo (pelo menos 10 caracteres)." proposto; API `reason`, the ADR's "why the sócio is now charged"). Confirm "Cobrar do sócio" (pending "Cobrando…"): `POST /titles/{id}/shareholder-bill` `{ partner_id, charge: true, reason, version }`. 201: closes; toast "Conta passou a ser cobrada do sócio."; the conta is read again; focus to the section heading. Errors: 422 `shareholder_bill_paid` (a baixa appeared meanwhile) `Alert` "Esta conta já foi paga sem cobrar do sócio; a decisão fica como está."; 422 `not_a_shareholder`; 409 `conflict` "Esta conta mudou desde que você abriu. Atualize e tente de novo." + "Atualizar"; 403 "Só o dono da companhia pode cobrar do sócio uma conta que ficou como Não cobrado."; network text.

### Editing and removing the conta with a live link

| Where | Behavior |
|---|---|
| "Editar" (category, plot) of a conta with a **live link** | the Categoria and Talhão fields are disabled with the second line "A categoria de uma conta por conta do sócio não muda." (API 422 `title_category_shareholder`). The API's rule applies to any live link, a **Não cobrado** one too, so the same line shows there |
| "Remover" a conta with a live `charge: true` link | needs `title:delete` **and** `shareholder_account:post`; otherwise the item is disabled with "Só quem pode lançar na conta corrente de sócios remove esta conta." (and the API answers 403, nothing written). When allowed, the confirmation adds: "Esta conta estava marcada para {nome}. A marcação termina junto." |
| "Remover" with a live baixa | as today ("Estorne as baixas antes.") |
| Purge of a conta in a ledger | `purge_title` answers 422 `title_in_shareholder_account` ("Esta conta está na conta corrente de um sócio e não pode ser excluída definitivamente."); the purge screen shows it |

## 3. Pagamento (`settlement-dialog.md`) and estorno

**Dar baixa.** For a conta with a live link `charge: true` and kinds `payment` and `intercompany` (and the encontro of #126 when built), the dialog shows, under the amount block and in the "Conferir" step, an `Alert` info: “Esta baixa entra como débito de R$ {x} na conta corrente de {nome}.” The figure is `amount + interest − discount` of the baixa, **computed by the screen from what is typed** as a preview and replaced by the real one after (the `shareholder_entry_id` of the answer). With a **Não cobrado** link: "Esta conta não é cobrada do sócio: nada entra na conta corrente." For an *intercompany* baixa the same line applies. A baixa of kind `not_charged` or “Perdoado pelo credor” on a charged bill: "Esta baixa não debita o sócio." No new field and no new permission: `settlement:create` as always; the assistant is refused on such a conta (422 "Dê baixa desta conta na tela.").

**Estornar a baixa** (the existing confirmation on the conta's page and in the baixas table): for a baixa with a live debit, the confirmation gains a paragraph "O débito de R$ {x} na conta corrente de {nome} também é estornado, hoje." and the confirm button is **disabled** (second line "Só quem pode lançar na conta corrente de sócios estorna esta baixa.") for a member without `shareholder_account:post` (the API answers 403 and writes nothing). The reversal appears in the statement as "Estorno" of the "Pagamento por conta do sócio" on **today's date**, even if the baixa is old (ADR 0047 D3.3); the dialog says so: "O estorno do débito entra no extrato de hoje, {dd/MM/yyyy}." If today's month is closed the API refuses with `period_closed` (shown as the estorno's `Alert`).

**Corrigir uma baixa** (`PATCH /settlements/{id}`) of a baixa with a live debit is not offered: "Editar a baixa" is disabled with "Esta baixa lançou na conta corrente do sócio: estorne a baixa e lance de novo." (API `settlement_in_shareholder_account`).

## 4. Reports (D3.4)

The category report and the expense report leave out every conta of the category “Por conta de sócio” with every amount (as the intercompany categories). The reports' screens (`category-report.md`, `expense-report.md`) show one muted footnote when the period has such contas (proposto): "Contas por conta do sócio não entram neste relatório." A **Não cobrado** conta keeps its own category and stays in both, as an ordinary expense. Nothing here changes `title.md`'s totals.

## 5. States

| State | What the user sees |
|---|---|
| Block in the form: no `shareholder_account:post` | not drawn |
| Block: no `shareholder_account:read` (can post, cannot list sócios) | closed, with "Peça a um dono para liberar “Ver conta corrente de sócios”." |
| Block: no sócios in Settings | the checkbox is disabled with "Nenhum sócio cadastrado. Escolha os sócios nas configurações." |
| Conta without a link | no row, no section; the page as today |
| Link ended (`ended_reason`) | the section lists the old decision as a closed line: "Marcação encerrada · {motivo}" (history is kept) |
| Loading, errors, no permission | as `title.md` |
| Success | toasts: "Conta registrada." (the form's), "Conta passou a ser cobrada do sócio.", baixa and estorno toasts as today; focus per section |

## 6. Responsive and accessibility

- 360 px: the block's radio options stack, the "Motivo" `Textarea` is full width, the section's buttons are full width at 44 px; the dialog footer stacks with the confirm on top.
- The checkbox opens the block with `aria-expanded`/`aria-controls`; the radio group has a legend "O que fazer com esta conta"; helpers are tied by `aria-describedby`; the "Não cobrado" status is text with `CircleSlash`, "Cobrado do sócio" text with `Handshake`: never colour alone. Focus after the dialog goes to the section heading (the button that opened it may be gone). The reason is shown to everyone who can see the conta and is never in a toast.

## Acceptance criteria covered

AC-12 (register marked, pay, debit = amount paid, registering debits nothing, each partial payment debits what it paid), AC-13 (category “Por conta de sócio”, out of both reports), AC-14 (the estorno da baixa reverses the debit), AC-31 (“Não cobrar” at launch with a required reason, owner only; the conta stays a company expense; undoing is a new launch), AC-11 (a former sócio cannot be chosen), AC-9 (writes audited by the API; the conta's own records carry only ids).

## Contract gaps and questions

1. **Owner-only decision on a screen of a non-owner.** `shareholder_bill` is `null` for a member without `shareholder_account:read`: the conta's page then shows the ordinary page; but "Remover"/"Estornar a baixa" can still be refused with 403 because of the link. The screen cannot know it. **Architect:** answer a boolean `shareholder_bill_present` (no sócio data) to anyone who reads the conta, so the buttons can be disabled with the text above instead of a 403.
2. **Debitado até agora** needs the entry ids of the baixas (`shareholder_entry_id` on `GET /titles/{id}`'s baixas) or a sum; otherwise the line is omitted.
3. **Q-UX-3 (usuário): ending a charged link.** The API has `POST /shareholder-bill-links/{id}/end` for a live link with no baixa, but the ADR only uses it to undo “Não cobrar”. Is there a case for turning a charged conta, still unpaid, back into an ordinary company expense (the sócio will not owe it after all)? Recomendado: **não** oferecer na tela agora (a conta pode ser removida enquanto não tem baixa). Alternativa: o dono encerra a cobrança com motivo e escolhe a nova categoria.
4. **Q-UX-4 (usuário): textos do bloco.** “Cobrar do sócio” (recomendado) em vez de “Por conta do sócio”, que fica como nome da categoria e da seção. Alternativa: “Pagar por conta do sócio”.
