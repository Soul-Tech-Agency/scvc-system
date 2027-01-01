# Pagar com a conta de outra companhia

**Route:** none of its own. It changes screens that exist: the settlement dialog (`settlement-dialog.md`), the conta's page (`title.md`), the contas lists (`titles.md`), the extrato (`transactions.md`), the title form (`title-form.md`), and the permissions matrix (`system/patterns-permissions-matrix.md`) · **Layout:** App · **Users:** the financial clerk and the owner of the company whose expense it is (B, the paying company); the owner of the company whose account pays (A) · **Permission:** pay: owner, or `settlement:create` **and** `shared_account:use` in B; estorno in B: owner, or `settlement:delete` **and** `shared_account:use` in B; estorno in A: an **owner** of A only · **Company kinds:** farm and grain merchant

Rules: spec `docs/product/features/shared-company-accounts.md` (#78, S1: AC-1, AC-3 to AC-6, AC-10 to AC-13, AC-28, AC-30 to AC-37; S3: AC-18, AC-19) at `build/po-shared-accounts` @ `7b0da643`. Contract: ADR 0025 Decisions 3 and 4, Delta 1 (D1.4 to D1.7), Delta 2 (D2.2), and the YAML at `build/arch-shared-accounts` @ `0a32f604` (`finance_intercompany_payment_*`, `finance_offered_account_list`, `SettlementDataDelta`, `TransactionDataDelta`, `TitleDataDelta`). The link and the offers: `shared-accounts.md`.

Names used below: **B** is the active company whose conta a pagar is being paid (the expense's company); **A** is the other company, which offered the account. Example: B = Cerealista Pioneiro, A = Fazenda São Carlos, account "Cartão SCVC".

## Purpose

The clerk of B gives a baixa on a conta a pagar of B, choosing an account that A offered (the farm's card). The money leaves A's account; B's expense counts in B. So the two companies do not lose track, the baixa creates a debt between them: a conta a pagar in B to A, and a conta a receber in A from B (the "acerto entre companhias"). Both sides read who paid what, and either side can undo it (B as the payer; an owner of A for their own books).

Only **contas a pagar** (U-1: payments only). A conta a receber is never received into another company's account in this delivery.

```mermaid
flowchart TD
    A["Dar baixa numa conta a pagar de B"] --> B{"Membro é dono ou tem Usar conta de outra companhia?"}
    B -->|"não"| C["Seletor só com as contas de B (como hoje)"]
    B -->|"sim"| D["Seletor: Desta companhia · De outras companhias"]
    D -->|"conta de B"| E["POST /settlements (como hoje)"]
    D -->|"conta oferecida por A"| F["Aviso: sai da conta da A; cria o acerto"]
    F -->|"Dar baixa"| G["POST /intercompany-payments"]
    G -->|"201"| H["toast; baixa 'Paga com a conta Cartão SCVC da Fazenda São Carlos'; conta a pagar à A criada"]
    G -->|"422 account_not_offered"| I["erro no campo Conta; lista de contas oferecidas lida de novo"]
```

## 1. The account picker in the settlement dialog (AC-12)

`AccountSelect` gains an optional second group, **only** when all of these hold:

- the dialog is for a **conta a pagar** (not a receber, U-1);
- the conta is **not** itself an inter-company title (origin `intercompany_payable`: it is paid with B's own accounts, `intercompany_title_own_account`);
- the member is an owner or holds `shared_account:use` (the screen reads it from the membership, section 8);
- `GET /offered-accounts` (`finance_offered_account_list`) answers at least one account.

Anywhere else an account is chosen (a lançamento, a transfer, "Já foi pago" in a purchase of inputs, filters, the extrato) the picker has only the company's own accounts, as today: those routes take only an own account (Decision 3, D1.6).

```
Pagar com
[ Escolha a conta                                          v ]
  +--------------------------------------------------------+
  | Desta companhia                                        |
  |   Sicredi Principal                      R$ 120.000,00 |
  |   Banco 748 · Ag. 0101 · 12345-6                       |
  |   Cartão Pioneiro                         −R$ 2.300,00 |
  |   Cartão                                               |
  | De outras companhias                                   |
  |   Cartão SCVC                                          |
  |   Fazenda São Carlos                                   |
  +--------------------------------------------------------+
```

- Two `SelectGroup`s with `SelectLabel`s "Desta companhia" and "De outras companhias". Without the second group no group label is drawn (the picker looks as today).
- An offered item: the account's name, and below, in `text-muted-foreground` with `Building2`, the other company's name. **No balance, kind or bank** (the API sends none, Q4). Order: the API's (company, then account).
- The trigger, once chosen: "Cartão SCVC · Fazenda São Carlos".
- **Default:** as today (the only own account is preselected). An offered account is **never** preselected: using another company's money is always a choice.
- **Autofocus:** the account field when the picker has more than one option in total.
- **Loading** of the second group: the own group is usable at once; while `GET /offered-accounts` loads, the second group shows one disabled item "Carregando contas de outras companhias…".
- **Error** of the second group: one disabled item "Não foi possível carregar as contas de outras companhias." The list is read again the next time the picker opens. The own group is unaffected.
- **403** on `GET /offered-accounts`: the group is not drawn and the member's permissions are refreshed (section 8).
- **Empty** (no offer, or the companies no longer share an owner, D1.1): the group is not drawn. The picker never advertises a feature the member cannot use.

## 2. Dar baixa with an offered account (AC-4 to AC-6, AC-13, AC-34)

When the chosen account is an offered one, the dialog changes in three places; everything else (parcela, valor, data, juros/multa/desconto, keyboard, 360 px) is `settlement-dialog.md`.

```
+--------------------------------------------------------------+
| Dar baixa em Peças do secador                           [x]  |
| Auto Peças Rio · conta a pagar                               |
|                                                              |
| Pagar com                                                    |
| [ Cartão SCVC · Fazenda São Carlos                       v ] |
|                                                              |
| (i) Conta de outra companhia                                 |
|     O valor sai da conta Cartão SCVC da Fazenda São Carlos,  |
|     não desta companhia. Com a baixa, esta companhia fica    |
|     devendo R$ 1.250,00 à Fazenda São Carlos: uma conta a    |
|     pagar é criada aqui e uma conta a receber lá.            |
|                                                              |
| Valor pago                        Data da baixa              |
| [ R$ 1.250,00 ]                   [ 11/11/2026 ]  [cal]      |
|                                                              |
| > Juros, multa ou desconto (opcional)                        |
|                                                              |
| Sai da conta Cartão SCVC da Fazenda São Carlos: R$ 1.250,00  |
|                                                              |
|                         [ Cancelar ] [ Dar baixa ]           |
+--------------------------------------------------------------+
```

1. **The notice** (`Alert`, default/info variant with `Building2`, not destructive: nothing is wrong) right under the account field: title "Conta de outra companhia"; text "O valor sai da conta {conta} da {A}, não desta companhia. Com a baixa, esta companhia fica devendo R$ {líquido} à {A}: uma conta a pagar é criada aqui e uma conta a receber lá." `{líquido}` is `valor + juros e multa − desconto`, the same number as the "Sai da conta" line. It appears when an offered account is chosen and goes away when an own account is chosen. Its paragraph is tied to the account field by `aria-describedby`; it is not a live region (the "Sai da conta" status already announces the amount).
2. **The "Sai da conta" line** names both: "Sai da conta {conta} da {A}: R$ …".
3. **The description of the conta goes to A** (D1.7 I-1): under the notice, `text-sm text-muted-foreground`: "A {A} vê a descrição desta conta: “{descrição}”." It is said here because the clerk cannot change it in the dialog; it is the title's description.

**Submit** (`Dar baixa`, Enter): `POST /intercompany-payments` (`finance_intercompany_payment_register`) with `title_id`, `installment_number`, `account_id` (the offered one), `amount`, `interest`, `discount`, `settled_on`, and the conta's `version`, instead of `POST /settlements`. Pending "Dando baixa…", every field and both buttons disabled, the dialog stays until the answer (no double payment; a second request with the same `version` gets 409, AC-13).

**Success (201):** the dialog closes; toast "Baixa registrada. A conta a pagar à {A} foi criada."; the conta and the lists are read again. Focus as in `settlement-dialog.md`.

**Errors**, in the order the API checks them (D1.5), each leaving what was typed:

| Answer | Where | Text |
|---|---|---|
| 403 `forbidden` | `Alert` destructive at the top | the API's message; the member's permissions are refreshed; if `shared_account:use` is gone, the second group disappears and the account field is cleared |
| 404 `not_found` | the conta is read again. If it is gone, `settlement-dialog.md`'s 404. If not, the account was never offered (a stale or forged choice) | under "Pagar com": "Esta conta não está disponível para esta companhia."; the offered list is read again; focus on the field |
| 422 `account_not_offered` (withdrawn, link undone, account removed, or no owner in common any more) | under "Pagar com" | the API's message ("Esta conta não está disponível para esta companhia.", see the texts note); the offered list is read again, so the account leaves the picker; focus on the field |
| 422 `invalid` on `settled_on` | under "Data da baixa" | the API's message, "A data é anterior à abertura desta conta." (**no** date of A's account: the screen never shows one, AC-34) |
| 422 `settlement_exceeds_installment`, 409 `conflict` | as in `settlement-dialog.md` | as there |
| 422 `intercompany_payable_only`, `intercompany_title_own_account` | `Alert` destructive at the top | the API's message (the picker never offers this case; it is a stale screen) |
| Lost answer, 200, 422 `idempotency_key_reused` and `idempotency_record_removed` | as in `settlement-dialog.md`, "Sending again" | as there |

## 3. How B (the expense's company) shows it

### The conta's page, "Baixas" table (`title.md`)

A baixa of kind `intercompany` (`kind`, `intercompany: { payment_id, account_name, company_name }`):

| Column | Content |
|---|---|
| Conta | "Paga com a conta {account_name} da {company_name}" (AC-11), `Building2` before it (`aria-hidden`). **Plain text, no link**: B cannot read A's extrato (Q4) |
| Saiu da conta | the `net`, as for any baixa (it left A's account) |
| (Ações) | "Estornar" (`outline`, `sm`), named "Estornar a baixa de {data}", for an owner or a member with `settlement:delete` **and** `shared_account:use`; absent otherwise |

The names are those of when the payment was made (snapshots, Q-5); a later rename does not change them. After A is purged, the same text stays (the name kept as text, AC-23) and "Estornar" is not drawn (AC-28; the API would refuse it).

Under the table, only when the conta has such a baixa: "Uma baixa paga com a conta de outra companhia criou uma conta a pagar a ela." with the link "Ver o acerto" → `/financeiro/contas-a-pagar?origem=intercompany_payable&origem_id={payment_id}` (with `title:read`). With several, the link goes to the filter by origin only.

**Correction in place** (ADR 0022) does not exist for this baixa: the row has no "Corrigir" item; the API refuses it (`settlement_intercompany`). **Comprovante (AC-36, AC-37):** B's inter-company baixa is an ordinary baixa of B for receipts: the "Comprovante" line of the Baixas table, "Anexar comprovante", the upload and the result view of `settlement-dialog.md`, and the types Comprovante, Recibo and Outro, all exactly as `document-attachments.md` (same permission: owner or `settlement:create`; nothing new). It **counts** in B's indicators and filters like any active baixa: the conta reads "Sem comprovante" while this baixa has none, and is in "Com comprovante" when every active baixa has one (AC-18/AC-49; only a troca compensation is excluded). Once estornada (B's estorno or A's owner's), its receipts stay in B's "Documentos" with "Baixa estornada" and leave the count (AC-25). If the API refuses an upload, its message shows in the upload dialog's `Alert`.

### Estornar in B (`ConfirmDialog`, `simple`, AC-10)

```
+--------------------------------------------------------------+
| Estornar a baixa de 11/11/2026?                              |
| A baixa é desfeita e o lançamento sai da conta Cartão SCVC   |
| da Fazenda São Carlos. O acerto entre as companhias (a conta |
| a pagar aqui e a conta a receber lá) é removido. A parcela 1 |
| volta a ficar em aberto. As duas companhias registram o      |
| estorno.                                                     |
|                                                              |
|                      [ Cancelar ] [ Estornar baixa ]         |
+--------------------------------------------------------------+
```

- `DELETE /intercompany-payments/{payment_id}` (`finance_intercompany_payment_remove`), not `DELETE /settlements/{id}` (which answers `settlement_intercompany`). It asks for "Motivo do estorno" and sends it as `reason` (`settlement-dialog.md`), on both companies' sides; with `refund_proof_required`, also what happened with the money ("O que aconteceu com o dinheiro", there). Destructive confirm, pending "Estornando…", focus starts on "Cancelar".
- 204: toast "Baixa estornada."; the conta reloads; focus to the "Baixas" heading.
- 404 (already estornada, here or by A): close, toast "Essa baixa não existe mais.", reload.
- 422 `intercompany_title_has_settlements`: `Alert` destructive in the dialog with the API's message ("O acerto entre as companhias já tem baixas. Estorne-as antes.") and the link "Ver o acerto" (as above).
- 422 `account_not_offered` (B's side, no owner in common any more, AC-31): `Alert` in the dialog with the API's message and the line "Um dono da {A} ainda pode estornar este pagamento, pela {A}."
- 422 `intercompany_payment_side_purged`: `Alert` with the API's message; the dialog offers only "Fechar".
- 403: `Alert` with the API's message; permissions refreshed.

### The inter-company conta a pagar (origin `intercompany_payable`)

On `title.md` and `titles.md`, a title with `counterpart_company_name`:

| Where | Content |
|---|---|
| `titles.md`, first column, second line | "{counterpart_company_name} · {categoria}" with `Building2` before the name and the hidden text "companhia" (it is not a parceiro, U-4) |
| `titles.md`, filter "Origem" | a new option "Acerto entre companhias" (`intercompany_payable` for a pagar, `intercompany_receivable` for a receber); the chip "Só esta origem: Acerto entre companhias" |
| `titles.md`, filter "Parceiro" | these titles have no parceiro: they show under "Todos os parceiros" only |
| `title.md`, "Pagar a" | the company's name as plain text with `Building2` and the line "Outra companhia" in `text-muted-foreground` (no link, no "Como pagar": there is no parceiro) |
| `title.md`, "Origem" | "Acerto entre companhias" as plain text; under it, from `GET /intercompany-payments/{origin_id}`: "Pagamento de “{descrição}” com a conta {conta} da {A} em {data}" with the link "Ver a conta paga" → `/financeiro/contas-a-pagar/{expense.title_id}` (B's side only) |
| `title.md`, "Categoria" | the system category, with "Do sistema" (6.9) |
| `title-form.md` (edit) | "Categoria" is a `LabeledValue` with the line "A categoria do acerto entre companhias não muda." (`title_category_fixed`); the total is locked as for any generated conta; description and due date stay editable while unsettled |
| "Dar baixa" on it | own accounts only (section 1); an ordinary `POST /settlements` |
| "Remover" | not offered (generated, as today) |

It counts in no revenue or expense total (AC-5, AC-19): the reports already leave the system category out; nothing to draw.

## 4. How A (the account's company) shows it

### The extrato (`transactions.md`)

A lançamento with `origin: intercompany` and `intercompany: { payment_id, company_name }`:

- **Descrição:** "Pagamento da {company_name}: {description}" (AC-11).
- **Origin line** (under it, `text-muted-foreground`): "Pago para a {company_name} · cria uma conta a receber" with the link "Ver a conta a receber" → `/financeiro/contas-a-receber?origem=intercompany_receivable&origem_id={payment_id}` (with `title:read`).
- **Saída:** the amount, as any saída; the balance after follows (AC-18).
- **Row menu:**
  - "Estornar pagamento" — **owner of A only** (U-6 b, AC-30), `text-destructive`, after a `Separator`. Not drawn after B was purged.
  - "Estornar" is disabled for everyone, second line "Vem de um pagamento da {company_name}: use Estornar pagamento." (owner) or "Vem de um pagamento da {company_name}: só um dono desta companhia ou a {company_name} pode estornar." (others). The API refuses it (`transaction_from_intercompany_payment`).
  - "Corrigir" (ADR 0022) is not drawn.

### Estornar pagamento in A (`ConfirmDialog`, `simple`, AC-30)

```
+--------------------------------------------------------------+
| Estornar o pagamento da Cerealista Pioneiro?                 |
| O lançamento de R$ 1.250,00 sai desta conta e a conta a      |
| receber da Cerealista Pioneiro é removida. Na Cerealista     |
| Pioneiro, a baixa é desfeita e a conta a pagar volta a ficar |
| em aberto. As duas companhias registram o estorno.           |
|                                                              |
|                  [ Cancelar ] [ Estornar pagamento ]         |
+--------------------------------------------------------------+
```

- `DELETE /intercompany-payments/{payment_id}` from A. It works even when the companies no longer share an owner (no shared-owner check on A's side, D2.2) and after the offer was withdrawn.
- 204: toast "Pagamento estornado."; the extrato reloads; focus to the page heading.
- 404 (B estornou first): close, toast "Este pagamento já foi estornado.", reload.
- 422 `refund_proof_required`: `Alert` with the API's message (the proof goes in the baixa, in the other company), and the three radios of `settlement-dialog.md` appear, without the file field: "Foi digitado por engano…" sends `no_money_moved: true`, "O pagamento existe, lancei com dado errado" sends `wrong_data: true`.
- 422 `intercompany_title_has_settlements`: `Alert` with the API's message and the link "Ver a conta a receber".
- 422 `intercompany_payment_side_purged`: `Alert` with the API's message, only "Fechar".
- 403 (no longer an owner): `Alert` with the API's message; the role is refreshed and the item disappears.

### The inter-company conta a receber (origin `intercompany_receivable`)

As B's payable in section 3, mirrored: "Receber de" is the company's name; "Origem" "Acerto entre companhias" with "Pagamento de “{descrição}” da {B} com a conta {conta} em {data}" and the link "Ver no extrato" → `/financeiro/lancamentos?conta={account.account_id}` (A's own account). A sees B's title **description only** (no link into B). **B's receipts are never shown in A (AC-37):** A's receivable, A's transaction in the extrato, A's lists, filters and exports have no comprovante line, no document count, no "Ver vínculos" target and no text that hints a receipt exists in B; nothing changes when B attaches or removes one. A attaches **its own** documents to this receivable exactly as to any title of A (`document-attachments.md`, target "title", the conta's "Documentos" section); A's indicators count only A's documents and A's baixas.

## 5. The permission "Usar conta de outra companhia" (`shared_account:use`, AC-3, AC-32)

**Where.** Only in the member form (`screens/party/member-form.md`): in add mode, step 2 "Permissões"; in edit mode, the section "Permissões". It is the owner-granted `Checkbox` of `patterns-permissions-matrix.md` (6.10), inside the `FieldSet` "Permissões", **below the matrix and its helper line**. There is **no invitation flow** in the product (`add-member.md`: "A pessoa já precisa ter conta"; the Architect confirmed the ADR's word "invitation" names no flow), so the member form is the only place. Components: `FieldSet`, `Separator`, `Field` (horizontal), `Checkbox`, `FieldLabel`, `FieldDescription`; nothing new.

```
+---------------------------------------------------------------+
| (matriz de permissões)                                        |
| Você só pode liberar permissões que você mesmo tem.           |
| ------------------------------------------------------------- |
| [ ] Usar conta de outra companhia                             |
|     Dar baixa em contas a pagar desta companhia com uma conta |
|     que outra companhia do mesmo dono ofereceu. Dê junto      |
|     Criar e Remover em Baixas.                                |
|     Só um dono pode dar esta permissão.   (non-owner editor) |
+---------------------------------------------------------------+
```

**Rules**

1. **Label:** "Usar conta de outra companhia". **Help (one line of meaning):** "Dar baixa em contas a pagar desta companhia com uma conta que outra companhia do mesmo dono ofereceu. Dê junto Criar e Remover em Baixas." ("Dê junto" is advice; the screen enforces nothing.)
2. **Role "Dono":** the matrix is replaced by "Donos têm todas as permissões." and the checkbox is **not drawn** (an owner holds it); its value stays in the form state like the matrix's and is not sent for an owner.
3. **Editor is an owner:** enabled.
4. **Editor is not an owner** (has `member:create` or `member:update`): **visible, not hidden.** Unchecked: unavailable, and a second `FieldDescription` line "Só um dono pode dar esta permissão." (always visible text, joined to the checkbox by `aria-describedby`). Checked: **enabled**, to remove it (removing narrows access, D1.2); no reason line.
5. **No link (AC-35):** the checkbox is shown and works the same; the grant is never blocked for want of a link or of an offered account. If the company's links are known to be none (the list `GET /sharing-links`, read only for an owner, best effort), a line is added under the help, final text: "Esta companhia ainda não tem vínculo com outra companhia. A permissão só vale quando houver vínculo e uma conta oferecida a esta companhia." If the links cannot be read (non-owner or error), or a link exists (with or without offered accounts), the line is left out. Removing a link or an offer never changes the checkbox: members keep the permission (the form shows it checked as saved).
6. **Only in the paying company:** the help says "desta companhia"; nothing is asked of the account's company (U-3 a).
7. "Marcar tudo", "Limpar", row and column buttons never touch it. **Integration keys:** not drawn (keys refuse it, 422). Shown only when `GET /permissions` lists it.
8. **Read-only member view and list:** the `Permissões` `dl` shows it as **its own line after the resource lines**, only the label, "Usar conta de outra companhia" (no colon, no actions); an owner still reads "Todas". In the members list it counts as one permission in "{n} permissões".
9. **Save refused** (403 `forbidden`, a stale role): the API's message in the form's destructive `Alert`; the matrix and the checkbox are read again from the server (as `member-form.md`).
10. **Duplicate submit, cancel:** the form's own (the submit button disabled while pending; "Cancelar" leaves the form unchanged).

**Keyboard and screen reader.** Tab order: the role cards → "Marcar tudo" → "Limpar" → the matrix cells row by row → **"Usar conta de outra companhia"** → the form's buttons. Space toggles. Accessible name "Usar conta de outra companhia" (the `FieldLabel`, by `htmlFor`); description = help (+ reason, + no-link line) by `aria-describedby`; role `checkbox`, state checked/unchecked; when unavailable, `aria-disabled="true"` and the reason is read with it. The change is not announced further (the state is the checkbox's own). Focus ring and 44 px target as the other checkboxes.

**320 px (reflow, 1.4.10).** The `Field` stays horizontal: the checkbox with a 44 px row, the label and the descriptions wrap (`wrap-anywhere`), no horizontal scroll; the matrix keeps its own below-768 block layout above it.

## 6. Texts

- **"Companhia", not "empresa."** The glossary (`system/voice-tone.md`) uses "companhia" for the user's companies. The screens of this feature write "companhia" ("Usar conta de outra companhia", "Contas entre companhias", "Acerto entre companhias"). The API's messages as written in the YAML say "empresa"; the screens show API messages verbatim, so those messages should change to "companhia" before the build (list in the report and below). Until then, the screens' own texts are as here and an API message may say "empresa".

  | Code | Message now | Message asked |
  |---|---|---|
  | `account_not_offered` | Esta conta não está disponível para esta empresa. | Esta conta não está disponível para esta companhia. |
  | `company_link_exists` | Estas empresas já estão vinculadas. | Estas companhias já estão vinculadas. |
  | `link_owner_not_shared` | As empresas não têm mais um dono em comum. | As companhias não têm mais um dono em comum. |
  | `intercompany_payable_only` | Só contas a pagar podem ser pagas com a conta de outra empresa. | … de outra companhia. |
  | `intercompany_title_own_account` | Dê baixa no acerto entre as empresas com uma conta da própria empresa. | Dê baixa no acerto entre as companhias com uma conta da própria companhia. |
  | `intercompany_title_has_settlements` | O acerto entre as empresas já tem baixas. Estorne-as antes. | O acerto entre as companhias já tem baixas. Estorne-as antes. |
  | `intercompany_payment_side_purged` | A outra empresa foi excluída; este pagamento não pode mais ser estornado. | A outra companhia foi excluída; … |
  | `settlement_intercompany` | Esta baixa foi paga com a conta de outra empresa. Estorne pelo pagamento. | … de outra companhia. … |
  | `transaction_from_intercompany_payment` | Este lançamento é de um pagamento para outra empresa: o estorno é feito na empresa da despesa. | Este lançamento é de um pagamento para outra companhia: estorne pelo pagamento. (A's owner may estornar too, U-6 b) |
  | `title_category_fixed` | A categoria do acerto entre empresas não muda. | A categoria do acerto entre companhias não muda. |
  | permission label | Usar conta de outra empresa | Usar conta de outra companhia |
  | system categories | "Acerto entre empresas (a receber)" / "(a pagar)" (ADR example) | "Acerto entre companhias (a receber)" / "Acerto entre companhias (a pagar)" |

- **Labels of the two sides** (AC-11): B "Paga com a conta {conta} da {A}"; A "Pagamento da {B}: {descrição}". The article "da" is used for every company name (the spec's wording); a name that reads better with "do" is not handled.
- **Audit actions** (`/auditoria/alteracoes`), labels for the action map: `finance.sharing_link.create` "Vinculou companhia", `.remove` "Desfez vínculo com companhia"; `finance.account_offer.create` "Ofereceu conta a outra companhia", `.remove` "Retirou conta oferecida"; `finance.intercompany_payment.create` "Pagou com conta de outra companhia" (B) / "Pagamento para outra companhia" (A); `.remove` "Estornou pagamento com conta de outra companhia", and, by `side`, the line "Estornado pela {outra}" when the actor's side is the other company's. The actor of A's copy may not be a member of A: their name only (D1.7 I-2).

## Responsive

The dialog, the tables and the lists keep their own rules (360 px: full-width dialog, 44-px fields, stacked footer). The notice wraps; the offered item in the picker is two lines (name, company). In the "Baixas" blocks on a phone, the "Conta" line reads "Paga com a conta {conta} da {A}" in full (wraps between words).

## Accessibility

- The picker's groups are real `SelectGroup`s with labels, so a screen reader says "De outras companhias" before the items; each offered item's accessible name is "{conta}, da {A}".
- The notice is a static `Alert` tied to the account field; the amount is announced by the existing "Sai da conta" `role="status"`.
- The two estorno dialogs start on "Cancelar"; their names are the titles. Menu items say the full action ("Estornar pagamento").
- `Building2` is always beside the word (company name or "companhia"), never alone.

## Acceptance criteria covered

AC-1 (no account of a non-linked company appears: the group comes only from `GET /offered-accounts`), AC-3 (the permission gates the group and the estorno), AC-4 (one action, the notice names what is created), AC-5 (the titles name the company, no parceiro), AC-6 and AC-34 (refusals shown without A's data), AC-10 and AC-30 (estorno from B and from an owner of A), AC-11 (labels), AC-12 (grouped picker), AC-13 (no double submit; 409), AC-18 and AC-19 (where each side sees it), AC-28 (no estorno after a purge), AC-31 (the B-side refusal points to A's owner), AC-32 (owner-only grant), AC-35 (grant with no link; the no-link line; the permission survives an unlink), AC-36 (B's baixa takes receipts and counts in "Sem/Com comprovante"), AC-37 (A never shows B's receipt; A attaches its own to its receivable). AC-7 is the API's (audit labels above). S5 (assistant) previews are the MCP's (ADR 0025 Decision 9).

## Open points

- **Closed (2026-11-13):** Q1 → AC-35 (section 5, rule 5); Q2 → AC-36 and AC-37 (sections 3 and 4); Q3 → no invitation flow (Architect).
- **Backend gap (AC-36, not design):** the current S1-B code counts only settlements of kind `payment` for "Sem/Com comprovante"; until the Architect/backend fix it, an inter-company baixa without receipt may be missing from "Sem comprovante". The screen shows what the API returns; the frontend turns the comprovante row **on** for this baixa now (it was kept off by Esquadro pending Q2).
- **The texts in "empresa"** (section 6): the API messages, the permission label and the system category names, for the Architect and the PO to change before S1-A/S1-B are built.
- **The "da" article** in the labels assumes feminine names ("da Fazenda", "da Cerealista"); a company named "Sítio …" reads "da Sítio". Left as the spec wrote it.
- **OQ-1 / U-5 (open):** the acerto is paid by ordinary baixas in each company. If the user asks for one action that settles both, it is S7 and a new screen.
