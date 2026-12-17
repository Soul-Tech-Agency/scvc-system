# Não cobrar entre companhias (#140, N2 and N2-FE)

**Route:** none of its own. It adds a dialog to the conta's page and the lists for a conta of origin `intercompany_receivable` or `intercompany_payable` ("Acerto entre companhias", #78) · **Layout:** App · **Users:** an **owner** who meets the W-3 policy (recommended: owner of both companies) · **Permission:** no permission grants it; anyone else does not see the action · **Company kinds:** farm and grain merchant

Feature: `docs/product/features/waive-charges.md` rev 3 (AC-11 to AC-15, AC-34; W-3 open). Contract: ADR 0042 amendment #140 section A3 and its `.openapi.yaml` (`finance_intercompany_settlement_preview`, `_register`, `_reverse`). Pattern and shared texts: `system/patterns-not-charged.md` (6.29). Same flow as `not-charged-dialog.md`; this file says only what is different. Related: `intercompany-payment.md` (the titles' own screens).

## Purpose

An owner of both companies gives up an inter-company balance **in both companies at once**: one confirmation closes the receivable of the company that paid and the payable of the one that owes, no account moves, the expense stays where it was (D-8). Undoing it reopens both at once.

Rules that shape the screen:

- Never a single-company path: on these contas the single-company "Não cobrar" does not exist (`offset_title_intercompany`, AC-15). The menu item opens **this** dialog.
- **Never the other company's figure in an error.** An error says "nesta companhia" or "na outra companhia", never a number of the other side. The **preview** is the one place both sides' figures show (AC-5, the amendment's `PairSide`), and only after the person is allowed to do the action.
- **No id of the other company** is ever typed or sent: the request carries only this company's `title_id`.

## 1. Where the action is

| Screen | Where | Visible when |
|---|---|---|
| Conta's page (`title.md`) and list menu (`titles.md`) | "Mais ações" > **Não cobrar** (same word, icon `CircleSlash`), on a conta whose origin is `intercompany_receivable` or `intercompany_payable` | owner of the active company; `open_amount` above 0; **and** the member meets the W-3 policy (see Shared change A) |
| Not drawn | for a member who is not an owner; for an owner who fails the W-3 policy (when the API tells it) | |

Until the API says whether the caller meets the policy, the item shows for every owner of the active company and the API's 403 answers the rest (section 5). That is the fallback, not the target (Shared change A).

## 2. The dialog

`Dialog` `sm:max-w-md` in step 1 and `sm:max-w-2xl` in step 2 (two columns from 768 px, stacked below). Two steps as in the pattern: "Preencher" then "Conferir".

### Step 1: "Não cobrar entre companhias"

```
+--------------------------------------------------------------+
| Não cobrar entre companhias                             [x]  |
| Acerto entre companhias · Fazenda São Carlos · em aberto     |
| R$ 8.000,00                                                  |
|                                                              |
| (i) Vale para as duas companhias ao mesmo tempo. A conta     |
|     aqui e a conta da Fazenda São Carlos deixam de ser       |
|     cobradas. Nenhum saldo bancário muda.                    |
|                                                              |
| Valor que não será cobrado                                   |
| [ R$ 8.000,00 ]                              [ Tudo ]        |
| Em aberto nesta companhia: R$ 8.000,00.                      |
|                                                              |
| Data                                                         |
| [ __/__/____ ] [cal]                         [ Hoje ]        |
|                                                              |
| Motivo                                                       |
| [                                                          ] |
| Obrigatório, pelo menos 10 caracteres.              0/200    |
|                                                              |
|                      [ Cancelar ] [ Conferir ]               |
+--------------------------------------------------------------+
```

- Fields, defaults and messages: `patterns-not-charged.md` section 3 (same three fields). The helper under the amount names **only this company's** open amount: "Em aberto nesta companhia: {R$}."
- The notice is an `Alert` `info` with `Building2`, static, tied to the dialog's description; it names the other company (its name is allowed, from `counterpart_company_name`): "Vale para as duas companhias ao mesmo tempo. A conta aqui e a conta da {outra companhia} deixam de ser cobradas. Nenhum saldo bancário muda." (approved, 2026-12-17; the last sentence replaced "Nenhuma conta do banco é mexida.").
- "Conferir" calls `POST /intercompany-settlements/preview` with `{ kind: "not_charged", title_id, amount, settled_on, reason, version }`.

### Step 2: "Confira antes de confirmar" (both sides)

```
+--------------------------------------------------------------------------+
| Confira antes de confirmar                                          [x]  |
| Vale para as duas companhias ao mesmo tempo.                             |
|                                                                          |
|   Não cobrado                                                            |
|   R$ 8.000,00                                                            |
|                                                                          |
| +-------------------------------+  +-----------------------------------+ |
| | Nesta companhia               |  | Na outra companhia                | |
| | Cerealista Pioneiro           |  | Fazenda São Carlos                | |
| | A receber                     |  | A pagar                           | |
| | Acerto entre companhias       |  | Acerto entre companhias           | |
| | Valor da conta  R$ 8.000,00   |  | Valor da conta      R$ 8.000,00   | |
| | Em aberto agora R$ 8.000,00   |  | Em aberto agora     R$ 8.000,00   | |
| | Fica em aberto  R$ 0,00       |  | Fica em aberto      R$ 0,00       | |
| +-------------------------------+  +-----------------------------------+ |
|                                                                          |
| Data       14/12/2026                                                    |
| Motivo     Despesa da Fazenda que a Cerealista não vai cobrar.           |
|                                                                          |
| A despesa continua na companhia que a usou: os relatórios dela e o custo |
| do plantio não mudam. Para estornar depois, é preciso ser dono das duas  |
| companhias.                                                              |
|                                                                          |
|                                         [ Voltar ] [ Confirmar ]         |
+--------------------------------------------------------------------------+
```

- Source: `data.this_company` and `data.other_company` (`company_name`, `title_kind`, `description`, `amount`, `open_amount`, `open_after`), `data.amount`, `settled_on`, `reason`. The kind badge reads "A receber" or "A pagar" from `title_kind`. The two blocks are `section`s with the company name as their heading; the amount appears once, above them, because it is the same on both sides.
- The last sentence is W-3 (a), decided: "Para estornar depois, é preciso ser dono das duas companhias." (approved, 2026-12-17). It is a plain sentence in the step, not a tooltip: the user must know the consequence (AC-14).
- "Confirmar" (`destructive`; pending "Confirmando…") calls `POST /intercompany-settlements` with the same body plus `preview_token`. On 201 the dialog closes, toast "Não cobrado registrado nas duas companhias." (approved, 2026-12-17), the page reads the conta again (this company's side only), focus on the "Não cobrado" section heading.

## 3. How it shows after (this company's side)

On the conta's page (`title.md`) and in the list, exactly as `not-charged-dialog.md` sections 3 and 4, with these differences:

- The status and the selo are the same words (status "Não cobrado" or selo "Não cobrado: R$ x").
- The line in "Não cobrado" has the prefix "Não cobrado entre companhias: R$ 8.000,00 · {motivo} · {quem}, {data}" and the muted second line "Feito junto com a {outra companhia}." (approved, 2026-12-17). `not_charged[].purpose` is `intercompany_not_charged`.
- The line's "Estornar" (owner who meets the policy) opens the pair estorno of section 4 and calls the **pair** route, never `/offsets/{id}/reverse`.
- The other company's own page shows its own line, with its own ids, and names this company; neither page shows the other's reason separately: the reason is the one typed, stored in each company's record.
- The expense reports and the plantio cost do not change (the inter-company titles are outside them, #78); nothing here draws a report.

## 4. Estornar entre companhias

A `Dialog` (a field), `sm:max-w-md`, opened by "Estornar" on a line of purpose `intercompany_not_charged`.

```
+--------------------------------------------------------------+
| Estornar o Não cobrar nas duas companhias?                [x]|
| Acerto entre companhias · R$ 8.000,00 · 14/12/2026           |
|                                                              |
| As duas contas voltam a ficar em aberto em R$ 8.000,00: a    |
| daqui e a da Fazenda São Carlos. O Não cobrado continua no   |
| histórico das duas, com o estorno.                           |
|                                                              |
| Motivo do estorno                                            |
| [                                                          ] |
| Obrigatório, pelo menos 10 caracteres.              0/200    |
|                                                              |
|                  [ Cancelar ] [ Estornar nas duas ]          |
+--------------------------------------------------------------+
```

- Field and messages: as the single-company estorno (`patterns-not-charged.md` section 6). Call: `POST /intercompany-settlements/{pair_id}/reverse` `{ reason, version }` (Shared change B: the line must carry the pair's id). Works from either company.
- Success: toast "Não cobrado estornado nas duas companhias." (approved, 2026-12-17); the page reads again; focus on the section heading.
- Errors: 404 "Este Não cobrado já foi estornado." (toast, dialog closes); 409 `conflict` with `Atualizar`; 403: the API's message in an `Alert` (it is the same for every caller who may not, with no hint about the other company); 422 `intercompany_payment_side_purged` / `intercompany_settlement_side_purged`: `Alert` with the API's message ("A outra companhia foi excluída; …") and only "Fechar".

## 5. Errors of the register (and of the preview)

| Answer | Where | Text |
|---|---|---|
| 422 `settlement_exceeds_installment` **this side** | under "Valor" | "O valor passa do que está em aberto nesta companhia." (approved, 2026-12-17) |
| 422 `settlement_exceeds_installment` **the other side** | under "Valor" | "O valor passa do que está em aberto na outra companhia." (approved, 2026-12-17) |
| 422 `invalid` (amount, date, reason) | under the field | the same texts as N1 |
| 422 `intercompany_settlement_titles` (not a valid pair, or one side already closed) | `Alert` destructive | the API's message; "Atualizar" |
| 422 `intercompany_payment_side_purged`, `intercompany_settlement_side_purged` | `Alert` destructive, only "Fechar" | the API's message ("A outra companhia foi excluída; …") |
| 409 `conflict`, 409 `preview_stale`, 404, network | as N1 (`patterns-not-charged.md` section 3); `preview_stale` also covers a change on the other side without saying which |  |
| 403 `forbidden` | `Alert` destructive; permissions are refreshed and the item disappears | the API's message. Same text for a non-owner and for an owner who fails the policy. Text if the API sends none: "Só quem é dono das duas companhias pode não cobrar um acerto entre companhias." (W-3 (a), decided; approved, 2026-12-17) |

The screen never writes a figure of the other company in an error, never repeats the other side's open amount to explain a refusal, and never says whether the other company "has" the title.

## 6. States, responsive, accessibility

- States: as `not-charged-dialog.md` section 5. Step 2 loading is the pending "Conferindo…" of step 1.
- 360 px: the two sides stack, "Nesta companhia" first; the display figure above both; the footer stacked with "Confirmar" on top.
- Accessibility: each side is a `section` named by its heading ("Nesta companhia, Cerealista Pioneiro"); the `Alert` of step 1 is in the described region; the kind ("A receber", "A pagar") is text; `Building2` always sits beside a word. Focus rules as N1 (step 2 on "Voltar").
- The word "companhia" everywhere ("nesta companhia", "na outra companhia"), never "empresa", as `intercompany-payment.md`.

## 7. Acceptance criteria covered

AC-11 (one operation, both titles, the preview of both sides), AC-12 (partial valid; the side named in the error, no figure of the other), AC-13 (the action not drawn for who does not meet the policy; the same 403), AC-14 (both reversed together; the consequence written in the preview), AC-15 (single-company dialog never offered on these contas; its refusal text is mapped), AC-34 (audit labels `finance.intercompany_settlement.create` "Não cobrado entre companhias" and `.reverse` "Estorno de não cobrado entre companhias", each company with its own record).

## 8. Shared changes and questions for the contract

- **A. Capability.** The title (or the membership) needs a flag `can_not_charge_pair` (true only when the W-3 policy holds), so the action is hidden instead of refused (AC-13). It must not reveal anything about the other company.
- **B. The line.** `not_charged[]` needs `intercompany_settlement_id` and the purpose value `intercompany_not_charged` (the fragment's enum lists only `not_charged` and `creditor_forgave`).
- **C. W-3 (a) is decided.** The caller must own both companies; the texts above are final once approved. A pair has no commission question (an inter-company title has no commission).
