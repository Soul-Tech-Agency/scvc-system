# Scales (balanças)

## Purpose, users, route

- **Purpose:** the company's scales, each with its responsible member (who gets the WhatsApp alert about tickets stuck for more than 24 hours) and the code the scale automation needs to send tickets.
- **Users:** the owner (sets up scales once, changes the responsible); rarely the office clerk.
- **Route:** `/balanca/balancas` (assumed, A2). Menu: Balança > Balanças, owner or `scale:read`. **Cerealista only.**
- **API:** `GET /scales?page&per_page` (ordered by name), `POST /scales` (`name`, `responsible_user_id`), `GET /scales/{id}`, `PATCH /scales/{id}` (`name`, `responsible_user_id`), `DELETE /scales/{id}`, `POST /scales/{id}/purge`. Helpers: `GET /members` (responsible), `GET /tickets?scale_id=&per_page=1` (has tickets, last ticket).
- `ScaleData`: `id`, `name`, `responsible_user_id`, `created_at`, `deleted_at`.

## List

```
Balanças                                                [+ Cadastrar balança]
+---------------------------------------------------------------------------+
| Nome               Responsável       Último ticket        Código da balança        [..]|
| Balança da matriz  Maria Souza       21/11/2026 15:05     0193f2...a1  (copy)          |
| Balança filial     João Lima         –                    0193f4...0b  (copy)          |
+---------------------------------------------------------------------------+
```

- **Columns:** Nome (opens the detail `Sheet`, `?balanca=<id>`), Responsável (member name; "Ex-membro" warning badge when the user is no longer a member: the alert then goes to the owners, see below), Último ticket (`second_weighing_at` of `GET /tickets?scale_id=&per_page=1`, `–` when none; a quick health check of the automation), Código da balança (the `id` in monospace, shortened, with a copy button: the automation sends it as `scale_id`), row actions.
- **Row actions** (`DropdownMenu`, "Ações da balança {nome}"): "Ver tickets" (`/balanca/tickets?scale_id=`), "Ver códigos" (`/balanca/codigos?scale_id=`), "Editar" (`scale:update`), "Excluir" (`scale:delete`), "Apagar definitivamente" (owner, only when the scale has no tickets).
- No pagination bar when the total fits one page (a company has few scales); filters none (the API has none).
- **`base`:** cards with name, responsible, last ticket.

## Detail (`Sheet` right, 480 px)

```
Balança da matriz                                  [Editar] [...]
Responsável     Maria Souza
                Recebe pelo WhatsApp o aviso de tickets parados há mais de 24 horas.
Último ticket   21/11/2026 15:05 · Ver tickets
Códigos         12 participantes e 2 produtos sem vínculo · Ver códigos

Conectar a automação da balança
1. Crie uma chave de integração com a permissão "Tickets: Criar".   [Criar chave]
2. Na automação, informe a chave e o código desta balança:
   Código da balança  0193f2c4-....-a1   [Copiar]
3. Os tickets aparecem em Balança > Tickets assim que forem enviados.
```

- "Criar chave" links to `/configuracoes/chaves/nova` (`integration_key:create`; hidden otherwise, the step text stays). Prefilling the key's name and permissions from the link is Q34; until then the user checks "Tickets: Criar" (and "Balanças: Ver" if the automation lists scales; wave 2 contract section 5).
- The full id is shown here (monospace, wraps), with "Copiar" (toast "Copiado.").
- Counters of unlinked codes: `GET /participant-aliases?scale_id=&linked=false&per_page=1` and the product equivalent; shown with the read permissions only.

## Form: register and edit (`ResponsiveDialog`, 28rem)

```
Cadastrar balança
Nome          [Balança da matriz                 ]
Responsável   [Maria Souza                      v]
              Recebe pelo WhatsApp o aviso de tickets parados há mais de 24 horas.
              Precisa ter acesso aos tickets.
[Cancelar]                                [Cadastrar balança]
```

| Label | Component | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Nome | `Input`, trimmed | yes | empty | "Informe o nome." | `name` |
| Responsável | `Combobox` of members (`GET /members`): owners and members holding `ticket:read` are selectable; the others show disabled with "Sem acesso aos tickets" (module doc: the API checks `invalid_responsible`) | yes | the current user if selectable | "Escolha o responsável." | `responsible_user_id` |

- Without `member:read`, the member list can't be read: the field shows only the current user (from `GET /me`) and the help "Para escolher outra pessoa, peça ao dono da empresa." (Q35).
- Edit: title "Editar balança", primary "Salvar"; only changed fields sent (`PATCH`).

| Action | What it does |
|---|---|
| Cadastrar balança | `POST /scales`. 201: toast "Balança cadastrada.", the detail opens on "Conectar a automação". |
| Salvar | `PATCH /scales/{id}`. Toast "Balança salva." |
| Excluir | `ConfirmDialog` level 1: "Excluir a balança {nome}?" / "Ela para de receber tickets da automação. Os tickets e os códigos dela continuam." (module doc) / "Cancelar", "Excluir". `DELETE /scales/{id}`. Toast "Balança excluída." |
| Apagar definitivamente (owner, no tickets) | `ConfirmDialog` level 2, type the scale's name: "Apagar a balança {nome} para sempre?" / "A balança e os códigos dela são apagados. Esta ação não pode ser desfeita." `POST /scales/{id}/purge`. Toast "Balança apagada." For a scale created by mistake. |

## Error mapping

| Status / code | Placement |
|---|---|
| 422 `invalid` + `field` `name`, `responsible_user_id` | under the field |
| 422 `name_in_use` | under Nome |
| 422 `invalid_responsible` | under Responsável |
| 422 `scale_has_tickets` (purge) | toast with the message; the confirm closes |
| 409 `conflict` | `Alert` in the dialog with "Recarregar" |
| 403, 404 | toast with the message; list refetches on 404 |

## States

| State | Text |
|---|---|
| Loading | table skeleton, 3 rows |
| Empty, never had | `Empty` icon `Scale`, "Nenhuma balança ainda", "Cadastre a balança para receber os tickets da automação.", "Cadastrar balança" (`scale:create`) |
| Error | `ErrorState`, "Tentar de novo" |
| No permission | "Você não tem acesso a esta tela" |
| Not available (Fazenda) | "Esta tela não existe para Fazenda." / "Voltar ao início" |

## Responsive and accessibility

- 360 px: cards; dialog as bottom `Drawer`; the detail's setup steps are an ordered list (`<ol>`), the copy button 44 px.
- Copy buttons: `aria-label` "Copiar código da balança"; the toast is the confirmation.
- Disabled members in the combobox have the reason as text, not only greyed out.

## Acceptance criteria covered

No feature spec (#6 rules in `crates/weighing/CLAUDE.md`, Scale): name unique; responsible must read tickets; only name and responsible change; remove stops new tickets and keeps tickets and aliases; purge only without tickets and deletes aliases; alerts go to the responsible, or to the owners when they left.

## Questions

Q34 (prefill a new integration key), Q35 (choosing the responsible without `member:read`), A1.
