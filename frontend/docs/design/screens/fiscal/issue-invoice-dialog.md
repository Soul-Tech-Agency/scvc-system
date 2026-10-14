# Notas fiscais de uma operação e Emitir nota fiscal

**Route:** none of its own: the block "Notas fiscais" (`OperationInvoices`) on the pages of a sale, a purchase of grain, a purchase of supplies, and a freight, and the dialog `IssueInvoiceDialog` it opens from a sale · **Layout:** App · **Users:** the office clerk (issues the note of a sale, attaches a received one), the owner or manager · **Permission:** the block needs owner or `invoice:read`; "Emitir nota fiscal" and "Anexar nota" need owner or `invoice:create`; the page that hosts it needs the permission of its own record · **Company kinds:** farm and grain merchant

Rules: `backend/crates/fiscal/CLAUDE.md` (Choosing a note's tax rule, Issuing a note for a sale, Homologation first, Usecases: invoice issue / retry / list). Feature: `docs/product/features/tax-rules.md` (AC-5, AC-7: the user never picks the rule). Patterns: `design-system.md` 6.4, 6.9 (fiscal), 6.13, 8, 9.

## Purpose

Issuing a note is something the clerk does **from the sale**: the sale already knows the buyer, the product, the quantity, the price, the freight, and the installments, so the note takes everything from it and the clerk types nothing but, optionally, an extra line of text. The same block, on the other operations, lists the notes received about it and attaches one.

Two parts, both in `components/shared` because finance pages and the fiscal module meet here (as `ReverseMovementDialog` does):

1. **`OperationInvoices`:** the block "Notas fiscais" of an operation's page. Props: the operation (`sale`, `purchase`, `input_purchase`, `freight`), its id, and, for a sale, what the dialog needs to describe it (the buyer's id and name, the product, the quantity text, and whether the sale is Precificada).
2. **`IssueInvoiceDialog`:** opened from the block of a sale. One field, and then the result of SEFAZ.

The user never picks a tax rule: the system chooses it from the buyer's customer profile, the destination, and the product's NCM. If there is no rule, the note is not issued and no number is taken (AC-7).

```mermaid
flowchart TD
    A["Venda precificada: Emitir nota fiscal"] --> B["Diálogo: informações adicionais (opcional)"]
    B -->|"Emitir nota"| C["POST /invoices/issue (síncrono: assina e envia)"]
    C -->|"422 antes de pegar número"| D["Alert com a mensagem e o link para corrigir"]
    D --> B
    C -->|"Autorizada"| E["Fecha; toast; o bloco mostra a nota"]
    C -->|"Processando"| F["Fecha; o bloco mostra Processando e acompanha"]
    C -->|"Rejeitada ou Denegada"| G["Resultado no diálogo: o que a SEFAZ disse; Ver nota"]
    C -->|"sem resposta da rede"| H["Aviso: confira as notas da venda antes de tentar de novo"]
```

## Layout

### The block on a sale

```
Notas fiscais
+--------------------------------------------------------------------------+
| Nota        Situação                  Data        Total            [..]  |
| 12          [Autorizada] [Homologação] 14/10/2026 R$ 78.000,00      [..]  |
+--------------------------------------------------------------------------+
Nenhuma outra nota.                              [ Emitir nota fiscal ]
```

The block is an `h2` "Notas fiscais" with a small table of the sale's issued notes (`GET /invoices?operation=sale&operation_id={id}&direction=issued`), newest first. Columns: Nota (the number as a link to `/fiscal/notas/{id}`), Situação (badge, plus "Homologação"), Data, Total, and the row menu ("Ver nota", "Baixar DANFE (PDF)" on an Autorizada one). On a phone each note is a list item.

| The sale and its notes | What the block shows |
|---|---|
| Not Precificada | the text "Só uma venda precificada recebe nota fiscal." and the button "Emitir nota fiscal" disabled, with that reason as visible text |
| Precificada, no note | "Esta venda ainda não tem nota fiscal." and the button "Emitir nota fiscal" (`default` when the sale has no other primary action; `outline` otherwise) |
| A note Processando or Autorizada | the table; the button is not shown (the module refuses a second one: `sale_already_invoiced`) |
| A note Rejeitada | the table and an `Alert` (warning): "A nota {n} foi rejeitada pela SEFAZ. Corrija o que ela apontou e reenvie a mesma nota." with the button "Abrir a nota". The button "Emitir nota fiscal" is not shown: a new note would take a new number and leave the rejected one as a hole in the numbering (Q50) |
| Only Denegada or Cancelada notes | the table and the button "Emitir nota fiscal" ("Emitir nova nota" is not used: it is the same action) |

A member with `invoice:create` and no `invoice:read` sees only the button, without the table.

### The block on a purchase, a purchase of supplies, and a freight

```
Notas fiscais
Nenhuma nota anexada a esta compra.                     [ Anexar nota ]
```

The table lists the received notes linked to the operation (`GET /invoices?operation={kind}&operation_id={id}&direction=received`) with the same columns plus "Emitente" (who issued it). "Anexar nota" (owner or `invoice:create`, `outline`) goes to `/fiscal/notas/anexar?operacao={kind}&operacao_id={id}&retorno={path}` (`invoice-attach-form.md`). The producer issues the note of what he sells and not every purchase has one, so an empty block is normal and says only "Nenhuma nota anexada a esta compra." (not a warning).

### The dialog

```
+--------------------------------------------------------------+
| Emitir nota fiscal                                      [x]  |
| Venda de 450,00 sc de Milho para Empresa B.                  |
|                                                              |
| (!) Ambiente de homologação: a nota é de teste e não tem     |
|     valor fiscal.                              (owners only) |
|                                                              |
| Informações adicionais (opcional)                            |
| [__________________________________________________]        |
| [__________________________________________________]        |
| Saem no corpo da nota, junto com o texto legal da regra      |
| fiscal.                                                      |
|                                                              |
| O sistema escolhe a regra fiscal pelo tipo do cliente e pelo |
| destino da venda. Você não precisa escolher.                 |
|                                                              |
|                        [ Cancelar ] [ Emitir nota ]          |
+--------------------------------------------------------------+
```

`sm:max-w-lg`. The environment alert is drawn only for an owner, because only the owner can read the fiscal profile (Q53); for anyone else the environment shows on the note once it exists.

The **result** of a note that SEFAZ rejected or denied replaces the dialog's content (a result the user must read, 6.4):

```
+--------------------------------------------------------------+
| A SEFAZ rejeitou a nota                                 [x]  |
| A nota 12 foi criada, mas não foi autorizada.                |
|                                                              |
| 539 · Duplicidade de NF-e, com diferença na chave de acesso  |
|                                                              |
| O número 12 continua reservado para esta nota. Corrija o que |
| a SEFAZ apontou e reenvie.                                   |
|                                                              |
|                              [ Fechar ] [ Ver nota ]         |
+--------------------------------------------------------------+
```

(the code and message are SEFAZ's, shown as they come; the example is only a shape).

## Components

`OperationInvoices`: `Table` (`DataTable` is not needed: at most a few rows), `Badge` (6.9, fiscal), `Money`, `DateTime`, `DropdownMenu`, `Alert`, `Button`, `Skeleton`, `RequirePermission`. `IssueInvoiceDialog`: `Dialog`, `Field`, `Textarea`, `Alert`, `Button`, `Spinner`.

## Fields

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Informações adicionais (opcional) | `Textarea`, 3 rows, `autocomplete="off"` | no | empty | the API's message when it refuses the text | `additional_info` |

The dialog has no other field: the sale is the one the dialog was opened from (`sale_id` or the sale in the route).

## Actions

Routes follow the API's standard and are assumed until `openapi.json` has them.

| Action | What it does | Call |
|---|---|---|
| Open the block | lists the notes of the operation | `GET /invoices?operation=&operation_id=&direction=` (fiscal, invoice list) |
| Emitir nota fiscal | opens the dialog | none |
| Emitir nota (submit; Enter in the text is a new line, the button submits) | the module builds the note, takes the next number, signs it, and sends it to SEFAZ in the same request, so it can take several seconds: the button shows "Enviando para a SEFAZ…" with `Spinner`, and the dialog cannot be closed (no `X`, no Esc, the buttons disabled) while it runs. On the answer: see below | `POST /invoices/issue` `{ sale_id, additional_info }` (fiscal, invoice issue; assumed route and body: `POST /invoices` is the attach of a received note) |
| Abrir a nota | goes to the rejected note | none |
| Anexar nota | goes to the attach form with the link set | none |

**By the answer:**

| Answer | What happens |
|---|---|
| `Authorized` | the dialog closes, toast "Nota autorizada.", the block lists the note and a polite status says it; focus goes to the block's heading |
| `Processing` | the dialog closes, toast "Nota enviada. Aguardando a SEFAZ."; the block lists the note as Processando and follows it as 6.13 says (every 3 seconds, up to 40 times); when it settles a polite status says it, without a second toast |
| `Rejected` | the result view above, with SEFAZ's code and message; "Ver nota" goes to the note, "Fechar" closes; the block shows the rejected note and its alert |
| `Denied` | the same view with the title "A SEFAZ denegou a nota" and the sentence "Esta nota não pode ser enviada de novo, e o número {n} não volta. Fale com o seu contador." |

## Refusals before a number is taken

The module checks, in order, and the first failure answers 422 with a code and a message in pt-BR. The dialog stays open, shows the message in an `Alert` (destructive, `role="alert"`) at the top, and offers the place where the cause is fixed, only to a member who may open it. No number was taken, and nothing needs to be undone.

| Code | Message (the API's; the fixed one is in the module) | What the dialog offers |
|---|---|---|
| `fiscal_profile_incomplete` | the API's message | for an owner, the link "Abrir o perfil fiscal" (`/fiscal/perfil`); for anyone else, the line "Peça a um dono da companhia para completar o perfil fiscal ou enviar um novo certificado." |
| `sale_already_invoiced` | the API's message | the link "Ver a nota" (the block refreshes and shows it) |
| `recipient_incomplete` | the API's message | the link "Completar o cadastro de {comprador}" (`/parceiros/{id}`, with `partner:update`); without the permission, the line "Peça a quem cadastra parceiros para completar o nome, o documento e o endereço do comprador." |
| `product_without_ncm` | the API's message | the link "Informar o NCM do produto" (`/fiscal/produtos`, with `product_tax:update`); without it, "Peça a quem cuida dos dados fiscais para informar o NCM do produto." |
| `tax_rule_missing` | "Não há regra fiscal para {operação} a {perfil} {dentro do estado / fora do estado}. Cadastre-a com o seu contador." (the module's text) | the link "Abrir as regras fiscais" (`/fiscal/regras`, with `tax_rule:read`); the empty cell in the grid shows the missing rule |

The dialog does not guess which rule would have been chosen, and it does not offer a way around a refusal.

## States and texts

| State | What the user sees |
|---|---|
| Block, loading | a `Skeleton` of the table under the real heading |
| Block, error | `Alert` destructive with the API's message and "Tentar de novo" |
| Block, no permission to read notes | only the button, when the member may issue or attach |
| Dialog, ready | as in the layout |
| Dialog, sending | "Enviando para a SEFAZ…"; nothing can be closed |
| Dialog, refusal | the `Alert` above and the fix link; the button "Emitir nota" stays enabled to try again |
| Dialog, 403 | toast with the API's message; the dialog closes |
| Dialog, network failure or timeout | `Alert` (destructive): "Não sabemos se a nota foi enviada. Confira as notas desta venda antes de tentar de novo." and the button "Conferir as notas" (refreshes the block and closes the dialog). The module never issues a second note for a sale with one Processando or Autorizada, but a Rejeitada one may exist |
| Result | `Authorized` and `Processing` as above; `Rejected` and `Denied` in the result view |

## Responsive

360 px: the block's table becomes list items; the buttons are full width at 44 px. The dialog is full width with 16 px margins and a stacked footer, the confirm on top (6.4). While it sends, the page behind does not move.

## Accessibility

- The block is an `h2` "Notas fiscais"; the table has a hidden `caption` "Notas fiscais desta venda"; the situation is a word with an icon.
- The dialog's title and description name the sale. Focus starts on the text field and returns to "Emitir nota fiscal", or to the block's heading when that button is gone. While it sends, a visually hidden `aria-live` says "Enviando a nota para a SEFAZ."
- Refusals are `role="alert"`; the result of a rejected note is announced when the view replaces the form, and focus goes to its title.
- The disabled "Emitir nota fiscal" keeps its reason as visible text tied to the button.

## Acceptance criteria covered

From `docs/product/features/tax-rules.md`:

| AC | Where |
|---|---|
| AC-5 (a sale of corn to a rural producer in the issuer's state is issued with the rule's CFOP and taxes, without the user picking a rule) | the dialog has no rule field and says the system chooses |
| AC-7 (no rule: 422 `tax_rule_missing` with the message, and no number is taken) | the refusal table; "nenhum número foi tomado" |
| AC-9 (`indIEDest` comes from the state registration) | no interface: the dialog sends nothing about it |

Derived from the module: the sale must exist and be Priced; no issued note Processing or Authorized (`sale_already_invoiced`); the buyer needs a name, a document, and an address (`recipient_incomplete`); the product needs an NCM (`product_without_ncm`); a SEFAZ call is never inside a database transaction, so the note exists even when SEFAZ rejects it.

## Open points

- The environment and the certificate's validity are not visible to a member who is not an owner (Q53).
- The route and body of the issue (`POST /invoices/issue` with `sale_id`, `additional_info`) and the filters `operation` and `operation_id` are assumed. A freight has no detail page of its own: its block is in the freight form (edit mode).
- The code for "the sale is not Precificada" is not in the module's docs; the dialog is not offered then, and the API's message would show if the screen were opened anyway.
- The block steers away from a second note while one is Rejeitada, though the API only refuses a second one while another is Processando or Autorizada (Q50).
