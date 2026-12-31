# Configurações dos pedidos de compra

**Route:** `/comercial/compras/pedidos/configuracoes` (a page below the tab "Pedidos de compra" of "Compras", reached from the "Configurações" button of that list) · **Layout:** App · **Users:** the owner (decides whether purchases need approval); every member may see the rule · **Permission to open:** any member of the company (the module lets any member read the settings); only an owner changes them · **Company kinds:** farm and grain merchant

Rules: `backend/crates/procurement/docs/choosing-and-buying.md` (Settings, Approval). Feature: `docs/product/features/purchase-requests-and-quotes.md`. Contract: `procurement_settings_get`, `procurement_settings_update`. Patterns: `design-system.md` 3.5 (Settings), 6.3, 8, 9.

## Purpose

One decision: **does a purchase need someone's approval before it is bought?** Off by default. While it is on, a request is approved ("Aprovado" or "Não aprovado") before the buyer marks the purchase: every one, or only those from an amount on, inclusive, when the owner types it (user, 2026-12-29).

While approval is on, the system tells people **in the bell**, with a toast and the sound, and nothing goes by WhatsApp or e-mail (user, 2026-12-29, BAL-52; `system/app-shell.md` 3.3, rows 8a to 8c): who has “Aprovação de compras” sees the requests that wait, except the ones he chose himself, and who can buy sees the ones approved and not approved. Both need to be able to see the requests (`purchase_request:read`), and the option's text says so, because the owner gives each permission by itself.

The page reaches it from the list's "Configurações" button and says, in the buyer's and the approver's words, what each answer changes, so the owner decides without having to try it.

## Layout

```
+------------------------------------------------------------------+
| Configurações dos pedidos de compra                               |
| Como os pedidos de compra são aprovados.                         |
|                                                                  |
| Aprovação das compras                                            |
| Escolha como a companhia compra.                                 |
|                                                                  |
| (•) Não exigir aprovação                                         |
|     O comprador escolhe a loja e marca a compra direto.          |
|                                                                  |
| ( ) Exigir aprovação                                             |
|     O comprador escolhe a loja e o pedido espera a aprovação de  |
|     quem tem a permissão “Aprovação de compras”. Só depois de    |
|     aprovado a compra pode ser marcada. O pedido que espera      |
|     aparece no sininho do sistema para quem aprova, menos para   |
|     quem escolheu a loja. Depois da decisão, aparece para quem   |
|     pode comprar. Nos dois casos, a pessoa precisa poder ver os  |
|     pedidos de compra.                                           |
|                                                                  |
| Exigir a partir de                                               |
| [ R$                500,00 ]                                     |
| Com um valor, só a compra desse valor para cima espera a         |
| aprovação. Conta o total da cotação, com mão de obra e frete.    |
| Deixe vazio para exigir em toda compra.                          |
|                                                                  |
| A mudança vale daqui em diante. Os pedidos que já esperam        |
| aprovação, ou já foram aprovados, continuam como estão: quem     |
| aprova ainda pode decidir, ou o comprador desfaz a escolha e     |
| compra direto. A regra vale também para a compra sem cotação.    |
| Quem aprova? O dono e os membros com a permissão “Aprovação de   |
| compras”. Ver membros                                            |
|                                                                  |
|                                                    [ Salvar ]    |
+------------------------------------------------------------------+
```

`max-w-2xl`, the Settings template, with the breadcrumb "Pedidos de compra / Configurações" (the first item goes to `/comercial/compras/pedidos`; below 640 px a single link "Pedidos de compra"). The two options are a `RadioGroup` of bordered large rows (5.1: one option shown as a large card), each with its sentence tied by `aria-describedby`. A `Switch` is not used: this page has a "Salvar" button (5.1), and two sentences explain a rule better than an on/off label. The link "Ver membros" goes to `/membros` and is shown to an owner (or `member:read`).

Without permission to change it (not an owner) the radios are replaced by a `LabeledValue` ("Aprovação das compras": "Exigida", "Exigida a partir de R$ 500,00" or "Não exigida"), the button is absent, and an `Alert` (info) says "Você pode ver esta regra, mas só um dono da companhia pode alterá-la."

Phone (360 px): single column, the options full width at 44 px minimum, "Salvar" full width.

## Components

`PageHeader`, `FieldSet`, `FieldLegend`, `RadioGroup` (bordered options), `MoneyInput`, `FieldDescription`, `LabeledValue`, `Alert`, `Button`, `Skeleton`, `Spinner`, `RequirePermission` (owner).

## Fields

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Aprovação das compras | `RadioGroup`: "Não exigir aprovação" (`false`), "Exigir aprovação" (`true`) | yes | the current value (`false` until the owner first saves) | none (a value is always chosen) | `approval_required` |
| Exigir a partir de | `MoneyInput`, shown only with "Exigir aprovação" | no | the current value; empty while every purchase needs approval | "Informe um valor maior que zero, ou deixe vazio." (R$ 0,00) | `approval_from` (cents; `null` when empty) |

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the rule (the default while nothing was saved: `false`) | `GET /procurement/settings` (`procurement_settings_get`; any member) |
| Salvar | sends `approval_required` and `approval_from` (with the approval off, the amount already saved is kept, for when it is turned on again); toast "Alterações salvas."; the page shows the answer. Nothing changed: no call, and a polite status says "Nenhuma mudança para salvar." | `PATCH /procurement/settings` with both; owner only (`procurement_settings_update`) |

The rule is read when a store is chosen or bought, so it applies from the next action of every request, in every open page after they read it again (the request's page reads the rule on opening and after each action; a request page that was left open meets `approval_required` or `approval_not_required` and recovers, see `choose-buy-dialog.md`).

## States and texts

| State | What the user sees |
|---|---|
| Loading | the real title, then the skeleton of the two options |
| Loaded | as in the layout |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| Saving | "Salvando…" on the button, the options disabled |
| 403 `forbidden` (a member who is not an owner reached the call) | toast with the API's message ("Você não tem permissão para esta ação."); the permissions are refreshed (section 8) |
| Read-only (not an owner) | as described above |
| Amount refused | the message under "Exigir a partir de", which takes the focus; nothing is sent. A 422 on `approval_from` goes to the same place |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was chosen stays |
| Success | toast "Alterações salvas." |

## Responsive

360 px as above.

## Accessibility

- `h1` "Configurações dos pedidos de compra"; the section is an `h2`/`legend` "Aprovação das compras"; each radio has its sentence as a description; the group is a `fieldset` with a legend.
- The chosen option is a filled radio and a border, never color alone.

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-9 (the owner turns on "Exigir aprovação"; a member who is not the owner gets 403) | the form is owner only; the 403 state |
| AC-11 (turning it off leaves the requests already waiting or approved as they are) | the sentence under the options |

## Open points

- Who approves is not chosen here: it is the permission “Aprovação de compras” in the member's matrix (`patterns-permissions-matrix.md`, with its hint), so the same place that gives every other permission gives this one.
