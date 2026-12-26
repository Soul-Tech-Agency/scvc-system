# Estorno automático da balança (a seção da página da balança)

**Route:** a section of `/balanca/balancas/{id}` (edit mode; `scale-form.md`) · **Layout:** App · **Users:** the owner (turns it on and off), the manager and the clerk (read it) · **Permission to open the page:** owner or `scale:read`; **to change the switch: owner only** (AC-68; it is not a permission that can be handed out) · **Company kind:** grain merchant only

Rules: `docs/product/features/scale-app.md` (AC-62, AC-75, AC-76, AC-77; decisions of 2026-12-03, answers 5 and 10), `docs/adr/0008-ticket-removed-at-scale.md` (Delta 1 §2, §R1, §R3, §R10: `auto_resolve_since`, the three time gates, the cap formula). Patterns: `design-system.md` 6.3, 6.5, 6.8, 8, 9. The page is `scale-form.md`; this file adds one section to it.

## Purpose

Let the owner decide whether the system may reverse, by itself, the stock of a ticket that was deleted or had its weight changed at the scale, and show the safety limit it works under. It is **off** by default. The section says, in plain words, what turning it on does and what it never does, because it moves stock without a person.

## Layout

Edit mode of the scale, below the form (Name, Responsible) and above "Para a automação da balança". The section is outside the `<form>`: its switch acts at once and has its own call, so the form's "Salvar" never carries it (5.1: a `Switch` never lives inside a form with a save button).

```
+------------------------------------------------------------------+
| Estorno automático                                               |
|                                                                  |
| [ o-- ] Estornar automaticamente os tickets excluídos ou com     |
|         peso alterado na balança                                 |
|         Vale para o que for detectado a partir de agora. O que   |
|         já foi detectado vai para revisão.                       |
|                                                                  |
| Ligado desde 03/12/2026 10:55, por Usuário Exemplo.              |
|                                                                  |
| Limite por dia          3 estornos automáticos                   |
| Usados nas últimas 24 h 1 de 3                                   |
| O limite é 10% da média de tickets por dia com pesagem desta     |
| balança nos últimos 30 dias, com no mínimo 3 e no máximo 20.     |
| Passou do limite, o ticket vai para revisão e os donos recebem   |
| um aviso.                                                        |
|                                                                  |
| Como funciona                                                    |
|  - Só estorna sozinho quando nada está ligado ao ticket, por     |
|    exemplo NF-e, venda com contrato, fixação ou título, título   |
|    da taxa, frete, contrato de serviço, fechamento de safra,     |
|    safra fechada ou grão já consumido (saldo negativo).          |
|  - Peso ou desconto alterado: o sistema estorna, aplica o valor  |
|    da balança e relança no estoque.                              |
|  - Produtor, produto, cliente e entrada ou saída trocados vão    |
|    sempre para revisão.                                          |
|  - Nenhum ticket é apagado. Tudo fica no histórico do ticket.    |
|  - O responsável da balança, quando há um, recebe todo dia um    |
|    resumo do que foi estornado sozinho.                          |
+------------------------------------------------------------------+
```

`max-w-2xl` like the page. The section is an `h2` "Estorno automático" with a `Separator` above it. Phone (360 px): the switch above its label's second line (the label wraps, the switch is 44 px), the two figures stacked, the explanation as a list of short items; nothing scrolls sideways.

## Components

`Switch` (shadcn, with its label as `FieldLabel` and the help as `FieldDescription`), `LabeledValue`, `DateTime`, `ConfirmDialog` (`simple`), `Alert`, `Skeleton`, `Spinner`, `Button`, a list (`ul`), `RequirePermission` (owner-only: `useIsOwner()`).

## Fields

| Label | Type | Default | API field |
|---|---|---|---|
| Estornar automaticamente os tickets excluídos ou com peso alterado na balança | `Switch`, applies at once (owner only) | off | `auto_reversal.enabled` |
| Ligado desde | read-only line, shown only when on: "Ligado desde {data hora}, por {nome}." ("por um ex-membro" when the name is `null`) | none | `auto_reversal.since`, `auto_reversal.enabled_by_name` |
| Limite por dia | read-only: "{n} estornos automáticos" ("1 estorno automático" when 1) | the scale's cap now | `auto_reversal.daily_cap` |
| Usados nas últimas 24 h | read-only: "{n} de {cap}", only when on | 0 | `auto_reversal.used_last_24h` |

The cap is **shown, not edited**: the formula decides (`min(20, max(3, ceil(10 % × the 30-day average per day with a weighing)))`, 3 at the moment at the pilot scale, AC-77), and a per-scale value is only an option the user may approve later (ADR §R3). The "Usados" figure counts removals and changes together over a rolling 24 hours. When it reaches the cap, an `Alert` `warning` (`TriangleAlert`) appears under the figures: "O limite das últimas 24 horas foi atingido. Os próximos tickets excluídos ou alterados vão para revisão." (and it disappears when the 24-hour count falls).

The explanation under the switch has the user's texts (AC-75, proposals approved by the brief): the label, "Vale para o que for detectado a partir de agora. O que já foi detectado vai para revisão." The "Como funciona" list is the designer's plain-language summary of AC-62, AC-65, AC-76, ADR §R2 and §R10; every line says what the system does or never does. A person who reads only the switch and its help knows the one thing that matters: it works forward only.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | the scale's response gains `auto_reversal` | `GET /scales/{id}` (`weighing_scale_get`) → `{ ..., auto_reversal: { enabled, since, enabled_by_user_id, enabled_by_name, daily_cap, used_last_24h } }` (ADR 0008 §R12) |
| Turn on (the switch) | opens the confirmation below; the switch stays off until the call succeeds | none until confirmed |
| Ligar estorno automático (the confirm) | the owner turns it on: the server sets `auto_resolve_since` to its own `now` (never a past date); pending "Ligando…"; success closes the dialog, the switch turns on, toast "Estorno automático ligado nesta balança." | `PUT /scales/{id}/auto-reversal` `{ enabled: true }` (ADR 0008 §R11: owner only; repeating the current state changes nothing, 200) → 200 with the scale |
| Turn off (the switch) | acts at once, no confirmation: turning it off is the safe direction. Pending: the switch is disabled with a `Spinner`; success: toast "Estorno automático desligado. O que for detectado agora vai para revisão." What was already reversed stays reversed | `PUT /scales/{id}/auto-reversal` `{ enabled: false }` |

### Confirmation (`ConfirmDialog`, `simple`)

```
+--------------------------------------------------------------+
| Ligar o estorno automático nesta balança?                    |
| A partir de agora, o sistema estorna sozinho o estoque dos   |
| tickets da balança Balança da matriz que forem excluídos ou  |
| tiverem o peso alterado, quando nada estiver ligado a eles.  |
| O que já foi detectado antes continua indo para revisão.     |
| Você pode desligar quando quiser.                            |
|                                                              |
|            [ Cancelar ] [ Ligar estorno automático ]         |
+--------------------------------------------------------------+
```

The confirm is `default` (the action is the owner's deliberate choice, not a destructive step: it enables a rule). Pending "Ligando…". Errors: 403 `forbidden` toast with the API's message and the switch stays off; 409 `conflict` `Alert` inside the dialog with the API's message and "Atualizar"; any other error a toast over the open dialog.

## States and texts

| State | What the user sees |
|---|---|
| Loading | the section's heading and a `Skeleton` for the switch row and the two figures |
| Off | the switch off, the help, the cap line "Limite por dia (quando ligado): {n} estornos automáticos", the "Como funciona" list; no "Ligado desde" and no "Usados" |
| On | the switch on, "Ligado desde...", the two figures, the "Como funciona" list |
| Cap reached | the `Alert` above under the figures |
| Pending | the switch disabled with `Spinner`, `aria-busy` |
| Not the owner (`scale:read` or `scale:update`) | the switch is replaced by `LabeledValue` "Estorno automático: Ligado desde {data hora}" or "Desligado", and the line "Só um dono da companhia liga ou desliga." The cap and the list show |
| 404 `not_found` (the scale was removed) | the not-found state of the page |
| Error loading | the page's `Alert` with "Tentar de novo" |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; the switch goes back to its state |
| No permission, farm | as the page |
| Success | the toasts above |

## Responsive

360 px as in Layout. The confirmation stays in the center, 16 px from the edges, with a stacked footer, the confirm on top.

## Accessibility

- The switch is a `role="switch"` with the label as its name and the help tied by `aria-describedby`; its state is "ligado" or "desligado" announced by the role, and the line "Ligado desde..." is text beside it, so the state is not only a position.
- The `Alert` of the cap uses `role="status"`. A toast after the switch also moves a polite status: "Estorno automático ligado." or "Estorno automático desligado."
- Focus returns to the switch after the dialog closes. The dialog's first focus is "Cancelar" (an `AlertDialog`).
- The list "Como funciona" is a real `ul`; figures have their words and units ("3 estornos automáticos", "1 de 3").

## Acceptance criteria covered

From `docs/product/features/scale-app.md`:

| AC | Where |
|---|---|
| AC-75 (off by default; only the owner; forward only; the proposed label and help) | the switch, the help, the confirmation |
| AC-77 (the daily cap and its formula; the owners' message when exceeded) | the cap lines and the `Alert` |
| AC-62, AC-76 (what it covers and what it never does: the linked items, the first load) | "Como funciona" |
| AC-68 (the switch is the owner's) | owner-only |

## Open points

- **The route and the shape** (`PUT /scales/{id}/auto-reversal`, `auto_reversal` in the scale) are the ADR 0008 Revision 4 contract (§R11, §R12); the backend is not built.
- **"Usados nas últimas 24 h"** needs the count from the server (the cap's own counter); if the Architect prefers not to expose it, the line goes and the `Alert` keeps working from `used_last_24h >= daily_cap`.
- **Turning off without a confirmation** is the designer's call; if the user wants to ask there too, add a `ConfirmDialog` with "O que for detectado agora vai para revisão."
- **The per-scale cap** (a setting) is not on screen because it is not approved (ADR §R3); the line "Limite por dia" is read-only.
