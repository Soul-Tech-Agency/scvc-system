# Máquinas

**Route:** `/lavoura/maquinas` · **Layout:** App · **Users:** the owner and the farm manager · **Permission to open:** owner or `field:read`; the actions need `field:create` and `field:update` · **Company kind:** farm only

Rules: `backend/crates/farming/docs/machines.md`. The page follows `properties.md` (a list with a dialog).

## Purpose

The register of the farm's machines (FAZ-32). An application may name the machine that did it (`application-form.md`), and a conta a pagar the one it was spent on (`finance/title-form.md`).

## List

`PageHeader` "Máquinas" with the count ("1 máquina", "2 máquinas"), the text "Os tratores, colheitadeiras e outras máquinas da fazenda." and "Nova máquina" (`field:create`; full width on the phone). The order is the API's (`name, id`).

| Filter | Label / placeholder | URL | API parameter |
|---|---|---|---|
| Search | "Buscar pelo nome ou pela placa"; hidden label "Buscar máquinas" | `busca` | `search` |
| Situação | "Ativas", "Inativas"; all by default | `ativa` (`true`, `false`), remembered | `active` |

| Column | Content |
|---|---|
| Nome | the name, plain text |
| Tipo | "Trator", "Colheitadeira", "Pulverizador", "Plantadeira", "Caminhão", "Outra" |
| Placa ou número de série | as typed; "—" without one |
| Situação | badge "Ativa" or "Inativa" |
| (Ações) | "Ações da máquina {nome}": "Editar", "Desativar" or "Ativar" (`field:update`), "Ver contas desta máquina" (`title:read`: the contas a pagar with this machine, in any situation), "Ver histórico" (`change_record:read`); no button without any of them |

Phone (360 px): the name, the type with the plate, the badge, and the actions button at the top right.

## Dialog: Nova máquina, Editar a máquina {nome}

Text "Use o nome que vocês usam no dia a dia. Exemplo: Trator azul.". Buttons "Cancelar" and "Cadastrar máquina" or "Salvar". Toasts "Máquina cadastrada." and "Alterações salvas.".

| Label | Type | Required | Message | API field |
|---|---|---|---|---|
| Nome | text, autofocus, at most 200 characters | yes | "Informe o nome da máquina."; from the API, `machine_name_in_use` | `name` |
| Tipo | `Select`, placeholder "Escolha o tipo" | yes | "Escolha o tipo da máquina." | `kind` |
| Placa ou número de série | text, at most 200 characters | no | "Use no máximo 200 caracteres." | `identification` (null when blank) |

## Desativar, Ativar (`ConfirmDialog`, default)

- "Desativar a máquina {nome}?": "Ela continua na lista como inativa, e o histórico dela não muda. Você pode ativar de novo quando quiser." Toast "Máquina desativada.".
- "Ativar a máquina {nome}?": "Ela volta a aparecer entre as máquinas ativas." Toast "Máquina ativada.".

There is no "Remover": a machine is never deleted.

## States

| State | What the user sees |
|---|---|
| Empty, none yet | icon `Tractor`, "Nenhuma máquina cadastrada", "Cadastre as máquinas da fazenda com o nome que vocês usam no dia a dia.", button "Cadastrar máquina" (`field:create`) |
| Empty, filtered | "Nada encontrado", "Nenhuma máquina corresponde à busca e à situação escolhidas.", "Limpar filtros" |
| Loading, error, 403, grain merchant | as in `properties.md` |

## Accessibility

Table `caption` "Lista de máquinas". The dialogs return the focus to what opened them.
