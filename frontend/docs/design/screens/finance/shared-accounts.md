# Contas entre companhias

**Route:** `/financeiro/contas/entre-companhias` · **Layout:** App · **Users:** an owner (dono) of the active company; nobody else sees the page or a link to it (AC-29) · **Permission to open:** owner only (no permission grants it; a member gets `ForbiddenState`) · **Company kinds:** farm and grain merchant (any pair with a common owner)

Rules: spec `docs/product/features/shared-company-accounts.md` (#78, S1: AC-2, AC-7 to AC-9, AC-29, AC-31; S4: AC-21, AC-22) at `build/po-shared-accounts` @ `6718a4f4`. Contract: ADR 0025 Decision 1, Decision 4, Delta 1 (D1.1, D1.5), Delta 2, and `0025-shared-company-accounts.openapi.yaml` at `build/arch-shared-accounts` @ `0a32f604` (`finance_sharing_link_*`, `finance_account_offer_*`). Patterns: `design-system.md` 6.4, 6.5, 6.7, 7.5, 8; `system/voice-tone.md`. The payment with an offered account, its labels and its estorno: `intercompany-payment.md`.

## Purpose

Two companies of the same owner (a farm and a grain merchant) can pay each other's contas a pagar with an account the other one offers, such as the farm's card paying a part bought by the grain merchant. This page is where an owner:

1. **links** the active company to another company they also own (one link per pair);
2. **offers** accounts of the active company to the linked company (none by default), and withdraws them;
3. sees which accounts the other company offers **to** this one (names only);
4. **undoes** the link.

The other company never sees balances, statements or bank data, only the names of the accounts offered to it (Q4). The page says so where the owner decides.

```mermaid
flowchart TD
    A["Contas e caixa → Contas entre companhias (dono)"] --> B{"Há vínculo?"}
    B -->|"não"| C["Empty: Vincular companhia"]
    C --> D["Dialog: escolher a outra companhia (só as que você é dono)"]
    D -->|"POST /sharing-links"| E["Cartão do vínculo, nenhuma conta oferecida"]
    B -->|"sim"| E
    E --> F["Oferecer / retirar uma conta (Switch por conta)"]
    F -->|"POST · DELETE /sharing-links/{id}/offers"| E
    E --> G["Desfazer vínculo (ConfirmDialog)"]
    G -->|"DELETE /sharing-links/{id}"| B
```

## Entry points

- **"Contas e caixa"** (`accounts.md`): an `outline` button "Contas entre companhias" (`Building2` icon) in the `PageHeader` actions, beside "Nova conta", **only for an owner**. On a phone it goes above "Nova conta", full width.
- **The settlement dialog** never links here (the member who pays may not be an owner).
- No menu item: the page is rare (set once), and the menu stays as it is.

## Layout

Desktop, one link, the active company is the grain merchant:

```
+------------------------------------------------------------------------------+
| Contas e caixa / Contas entre companhias                                     |
| Contas entre companhias                            [ + Vincular companhia ]  |
| Companhias do mesmo dono podem pagar contas a pagar uma da outra com as      |
| contas que cada uma oferece. A outra companhia só vê o nome da conta.       |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | [Building2] Fazenda São Carlos                        Vinculada em 11/11/2026 |
| |                                                                          | |
| | Contas desta companhia que a Fazenda São Carlos pode usar                | |
| | A Fazenda São Carlos vê só o nome. Cada pagamento sai do saldo da conta  | |
| | e cria aqui uma conta a receber da Fazenda São Carlos.                   | |
| |   Sicredi Principal     [Banco]                         [  off ]        | |
| |   Caixa da balança      [Caixa]                         [  off ]        | |
| |   Cartão Pioneiro       [Cartão]                        [ on   ]        | |
| |                                                                          | |
| | Contas da Fazenda São Carlos que esta companhia pode usar                | |
| |   Cartão SCVC                                                            | |
| |                                                                          | |
| |                                              [ Desfazer vínculo ]        | |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

`max-w-3xl`. One `Card` per link, in the API's order (newest first). The header of the card is the other company's **name** (the API never sends its id) with `Building2`, and "Vinculada em {data}" (`created_at`, date only) at the right (under the name on a phone).

## Components

`PageHeader` with `Breadcrumb`, `Card`, `Badge` (Banco, Caixa, Cartão, 6.9), `Switch`, `Dialog`, `Select`, `Field`, `FieldDescription`, `FieldError`, `ConfirmDialog` (`simple`), `Alert`, `Empty`, `Skeleton`, `Spinner`, `Button`, `ForbiddenState`.

## Content

### The link card

| Part | Content | API |
|---|---|---|
| Header | `other_company.name` with `Building2`; "Vinculada em {dd/mm/aaaa}" | `GET /sharing-links` (`finance_sharing_link_list`): `other_company.name`, `created_at` |
| "Contas desta companhia que a {outra} pode usar" | every account of the active company that is not removed, from `GET /accounts?per_page=100`, in its order, each with its kind badge and a `Switch` named "Oferecer {conta} à {outra}". On = the account's id is in `offered_by_us`. Under the heading, the help: "A {outra} vê só o nome. Cada pagamento sai do saldo da conta e cria aqui uma conta a receber da {outra}." With no account: "Esta companhia não tem contas cadastradas." and the link "Cadastrar conta" (`/financeiro/contas/nova`) | `offered_by_us[].account_id`; `GET /accounts` |
| "Contas da {outra} que esta companhia pode usar" | the names of `offered_to_us`, a plain list (no kind, no balance: the API sends none). Under it, `text-muted-foreground`: "Quem dá baixa precisa da permissão Usar conta de outra companhia." Empty: "A {outra} ainda não ofereceu contas. Para oferecer, entre na {outra} e abra esta página." | `offered_to_us[].account_name` |
| Footer | `outline` destructive button "Desfazer vínculo" | — |

- **The balance is not on this page.** The owner sees it in "Contas e caixa"; this page is about consent, not money.
- **No owner in common any more** (`shared_owner: false`, Delta 1 M-1): an `Alert` (warning, `TriangleAlert`) at the top of the card: title "As companhias não têm mais um dono em comum", text "As contas oferecidas não podem ser usadas, nos dois sentidos, até alguém ser dono das duas de novo. Os pagamentos já feitos continuam." The switches are disabled (an offer would be refused with `link_owner_not_shared`); a switch that is on stays on and can still be turned off (withdrawing narrows access). "Desfazer vínculo" stays enabled.

### Vincular companhia (`Dialog`)

```
+--------------------------------------------------------------+
| Vincular companhia                                       [x] |
| Escolha outra companhia de que você também é dono.           |
|                                                              |
| Companhia                                                    |
| [ Fazenda São Carlos                                     v ] |
|                                                              |
| Depois de vincular, cada companhia escolhe quais contas     |
| oferece à outra. Nenhuma conta é oferecida agora.            |
|                                                              |
|                          [ Cancelar ] [ Vincular ]           |
+--------------------------------------------------------------+
```

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Companhia | `Select` of the user's companies from `GET /companies` (the list the company switcher already has) where `membership.role` is `owner`, minus the active one; each item "{nome}" and below "{Fazenda / Cerealista} · {documento mascarado}" | yes | the only one, when there is one | "Escolha a companhia." · 409 `company_link_exists`: "Estas companhias já estão vinculadas." under the field (see the texts note) | `company_id` |

- The list cannot hide the companies already linked: a link answers only the other company's **name**, never its id (Decision 1), and two companies may share a name. A repeat is refused by the API (409) and shown under the field.
- **No other company owned:** the dialog shows, instead of the field, `Alert` (info): "Você não é dono de outra companhia. Para vincular, é preciso ser dono das duas." and only the button "Fechar". The button "Vincular companhia" stays visible (the owner learns why here, not by a missing button).
- Submit: `POST /sharing-links` with `{ company_id }` (`finance_sharing_link_register`). Pending "Vinculando…", both buttons disabled, the dialog stays open until the answer (no double link). 201: the dialog closes, toast "Companhias vinculadas. Agora escolha as contas que a {outra} pode usar.", the list reloads, and the focus goes to the new card's first switch (or to its heading when the company has no account).
- 403 `forbidden` (no longer an owner of the other company, or of this one): `Alert` destructive in the dialog with the API's message; the company list is read again.
- 422 `invalid` on `company_id` (the active company; the screen never offers it): under the field.

### Oferecer e retirar uma conta (`Switch`)

- **Turning on** sends `POST /sharing-links/{id}/offers` with `{ account_id }` (`finance_account_offer_register`). While pending, that switch is disabled with a `Spinner` beside it; the others stay usable. 201: the card takes `offered_by_us` from the answer; toast "A {outra} pode usar a conta {conta}."
- **Turning off** sends `DELETE /sharing-links/{id}/offers/{account_id}` (`finance_account_offer_remove`). No confirmation: it only narrows access and can be turned on again. 204: toast "A {outra} não pode mais usar a conta {conta}. Os pagamentos já feitos continuam."
- **On error the switch goes back** to its previous position and the message is shown:
  - 409 `account_already_offered` (someone offered it meanwhile): no error; the list reloads and the switch shows on.
  - 422 `link_owner_not_shared`: the API's message in a toast, then the list reloads (the card shows the warning above).
  - 404 (the account or the link was removed meanwhile): toast "Esta conta ou este vínculo não existe mais." and the list reloads.
  - 403: the API's message; the member's role is refreshed (section 8) and the page becomes `ForbiddenState` if they are no longer an owner.
  - Network failure: toast "Sem conexão com o servidor. Confira a internet e tente de novo."

### Desfazer vínculo (`ConfirmDialog`, `simple`)

```
+--------------------------------------------------------------+
| Desfazer o vínculo com a Fazenda São Carlos?                 |
| As contas oferecidas deixam de poder ser usadas, nos dois    |
| sentidos. Os pagamentos já feitos continuam nas duas         |
| companhias, com os nomes de quando foram feitos. Para        |
| vincular de novo, as contas precisam ser oferecidas outra    |
| vez.                                                         |
|                                                              |
|                      [ Cancelar ] [ Desfazer vínculo ]       |
+--------------------------------------------------------------+
```

- `DELETE /sharing-links/{id}` (`finance_sharing_link_remove`); any owner of either company may do it (AC-21). Confirm is `destructive`, pending "Desfazendo…", focus starts on "Cancelar" (6.5).
- 204: toast "Vínculo desfeito."; the card leaves the list; focus goes to the page heading. 404 (the other side undid it first): the same toast and the list reloads.
- An inter-company title already open stays open and is settled as any other title (OQ-1 default; `intercompany-payment.md`).

### Acertos com valores diferentes

A read-only section after the links, only when a balance differs between the companies: `settle-both-sides.md` section 4.

## Actions

| Action | Who | Call |
|---|---|---|
| Open the page | owner | `GET /sharing-links` and `GET /accounts?page=1&per_page=100` in parallel; `GET /companies` only when the dialog opens (usually already cached by the company switcher) |
| Vincular companhia | owner of both | `POST /sharing-links` |
| Oferecer / retirar | owner of the active company (the account's) | `POST /sharing-links/{id}/offers`, `DELETE /sharing-links/{id}/offers/{account_id}` |
| Desfazer vínculo | owner of either | `DELETE /sharing-links/{id}` |

The assistant and integration keys cannot do any of these (`closed`); the page is for a person only.

## States and texts

| State | What the user sees |
|---|---|
| Loading | the real header, then one skeleton card |
| Empty (no link) | `Empty` with `Building2`, title "Nenhuma companhia vinculada", text "Se você é dono de outra companhia, vincule as duas para que uma possa pagar contas a pagar da outra com uma conta oferecida, como o cartão da fazenda pagando uma despesa da cerealista.", button "Vincular companhia" |
| Link without offers on either side | the card with every switch off and "A {outra} ainda não ofereceu contas." |
| No owner in common | the warning of the link card |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| Not an owner | `ForbiddenState` (the button in "Contas e caixa" is not drawn either) |
| Success | the toasts above |

There is no "pending" link: the owner of both creates it at once, and no approval from the other company exists in the contract (Decision 1).

## Responsive

360 px: one column; the card's header stacks the name and the date; each account row is the name with its badge on the left and the `Switch` on the right, 44 px high (the whole row is the switch's label, so the touch target is the row); "Vincular companhia" goes under the title, full width; "Desfazer vínculo" is full width at the bottom of the card. No table.

## Accessibility

- Each card is a `section` named by its heading (`h2`, the other company's name). The two lists are `ul`s under `h3` headings.
- Each `Switch` is a `role="switch"` with the name "Oferecer {conta} à {outra}" and its state read as "ligado/desligado"; the help under the heading is tied to the group by `aria-describedby`. Pending: `aria-busy="true"` on that row.
- Keyboard order: "Vincular companhia", then per card: the switches in order, "Desfazer vínculo". Space toggles a switch.
- The toasts are polite; the warning `Alert` is not live (it is there when the page loads).
- The kind badges carry the word (Banco, Caixa, Cartão), not only the icon.

## Acceptance criteria covered

AC-2 (only names cross), AC-8 (link by an owner of both; repeat 409), AC-9 (offer and withdraw, default none; the other side sees names), AC-21 (undo the link, past stays), AC-22 (withdraw one offer, past stays), AC-29 (owners only), AC-31 (the shared-owner warning). AC-7 (audit) is the API's; the audit screen shows the actions with the labels in `intercompany-payment.md`.

## Open points

- **Removing an account that is offered** (S4, AC-22): `accounts.md`'s removal confirmation could add "A {outra} deixa de poder usar esta conta." for an owner. It needs `GET /sharing-links`, owner only; designed when S4 starts.
- **Company removal and purge** (S4, AC-23): their confirmations do not mention the links yet; the past payments stay readable with the names as text.
