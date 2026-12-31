# Notas fiscais de uma operação e Emitir nota fiscal

**Route:** none of its own: the block "Notas fiscais" (`OperationInvoices`) on the pages of a sale, a purchase of grain, a purchase of supplies, and a freight, and the dialog `IssueInvoiceDialog` it opens from a sale · **Layout:** App · **Users:** the office clerk (issues the note of a sale, attaches a received one), the owner or manager · **Permission:** the block needs owner or `invoice:read`; "Emitir nota fiscal" and "Anexar nota" need owner or `invoice:create`; the page that hosts it needs the permission of its own record · **Company kinds:** farm and grain merchant

Rules: `backend/crates/fiscal/docs/tax-rules.md` (Choosing a note's tax rule), `backend/crates/fiscal/docs/issuing.md` (Issuing a note for a sale, Usecases: invoice issue / retry, Routes, Errors), `backend/crates/fiscal/docs/profile-and-certificate.md` (Homologation first), `backend/crates/fiscal/docs/invoices.md` (Usecases: invoice list). Contract: `src/infra/http/invoice.rs` (`fiscal_invoice_issue`, `fiscal_invoice_list`). Feature: `docs/product/features/tax-rules.md` (AC-5, AC-7: the user never picks the rule). Patterns: `design-system.md` 6.4, 6.9 (fiscal), 6.13, 8, 9.

## Purpose

Issuing a note is something the clerk does **from the sale**: the sale already knows the buyer, the product, the quantity, the price, the freight, and the installments, so the note takes everything from it and the clerk types nothing but, optionally, an extra line of text. The same block lists the notes received about any operation and attaches one, on a sale too: its note may have been issued outside the system.

Two parts, both in `components/shared` because finance pages and the fiscal module meet here (as `ReverseMovementDialog` does):

1. **`OperationInvoices`:** the block "Notas fiscais" of an operation's page. Props: the operation (`sale`, `purchase`, `input_purchase`, `freight`), its id, and, for a sale, what the dialog needs to describe it (the buyer's id and name, the product, the quantity text, and whether the sale is Precificada).
2. **`IssueInvoiceDialog`:** opened from the block of a sale. One field, and then the result of SEFAZ.

The user never picks a tax rule: the system chooses it from the buyer's customer profile, the destination, and the product's NCM. If there is no rule, the note is not issued and no number is taken (AC-7).

```mermaid
flowchart TD
    A["Venda precificada: Emitir nota fiscal"] --> N{"Já tem nota emitida fora do sistema?"}
    N -->|"Não"| B["Diálogo: informações adicionais (opcional)"]
    N -->|"Sim"| Q["Emitir outra nota para esta venda?"]
    Q -->|"Emitir outra nota"| B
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
                                                          [ Anexar nota ]
```

The block is an `h2` "Notas fiscais" with a small table of the sale's notes, the ones issued here and the ones issued outside the system and linked to it (`GET /invoices?operation=sale&operation_id={id}`), newest first. Columns: Nota (the number as a link to `/fiscal/notas/{id}`), Situação (badge, plus "Homologação"; a note issued outside the system has no badge: "Emitida fora do sistema", with who issued it under it), Data, Total, and the row menu ("Ver nota", "Baixar DANFE (PDF)" on an Autorizada one). The menu button is named "Ações da nota {número}" (hidden header "Ações"). On a phone each note is a list item (the link "Nota {número}", the situation badges, "{data} · {total}", and the menu button at its right).

When a note that was Processando settles, or the dialog's answer is Autorizada, a polite status says "Situação da nota {número}: {situação}." (for example "Situação da nota 12: Autorizada."), without a second toast.

| The sale and its notes | What the block shows |
|---|---|
| Not Precificada | the text "A nota só é emitida para uma venda precificada." and the button "Emitir nota fiscal" disabled, with that reason as visible text |
| Precificada, no note | "Esta venda ainda não tem nota fiscal." and the button "Emitir nota fiscal" (`default` when the sale has no other primary action; `outline` otherwise) |
| A note Processando or Autorizada | the table; the button is not shown (the module refuses a second one: `sale_already_invoiced`) |
| A note Rejeitada | the table and an `Alert` (warning): "A nota {n} foi rejeitada pela SEFAZ. Corrija o que ela apontou e reenvie a mesma nota." with the button "Abrir a nota". The button "Emitir nota fiscal" is not shown: a new note would take a new number and leave the rejected one as a hole in the numbering (Q50). When the buyer has several CNPJs and the sale is Precificada, who has `invoice:create` also gets "Emitir para outro CNPJ" (#139, below). With another note Processando or Autorizada the `Alert` goes away: the module refuses to send the rejected one again |
| Only Denegada or Cancelada notes | the table and the button "Emitir nota fiscal" ("Emitir nova nota" is not used: it is the same action) |
| A note issued outside the system (imported, or attached, and linked to the sale), and none of the three rows above | the table and the button "Emitir nota fiscal", always `outline`, which asks first |

**"Anexar nota"** (owner or `invoice:create`, `outline`, after "Emitir nota fiscal") is on every sale, whatever its situation and its notes, and goes to `/fiscal/notas/anexar?operacao=sale&operacao_id={id}&retorno={path}`: a note issued outside the system reaches its sale from here, also when the sale is not among the 50 newest of the attach form. It shows once the list was read, together with the other button.

**The question before a second note.** The module refuses it until the yes (`sale_has_outside_note`), so the block asks first: a `ConfirmDialog` (`default`), "Emitir outra nota para esta venda?", with "Esta venda já tem a nota 1203, emitida fora do sistema por {emitente}. Se emitir outra, a venda fica com duas notas. Se a nota 1203 foi cancelada na SEFAZ, remova-a antes, na página dela." or, with several, "Esta venda já tem as notas 1203 e 1204, emitidas fora do sistema. Se emitir outra, a venda fica com mais uma nota. Se alguma delas foi cancelada na SEFAZ, remova-a antes, na página dela." Without `invoice:delete`, the last sentence ends with "peça a quem pode remover notas que a remova antes." The system never knows that a received note was canceled, so it counts until somebody removes it. "Voltar" changes nothing; "Emitir outra nota" opens the dialog below, which sends the yes (`confirm_second_note`) with the preview and with the issue. A member who can't read the notes isn't asked here, because the screen doesn't know about them: the dialog asks, when the module refuses.

A member with `invoice:create` and no `invoice:read` sees only the buttons, without the table; one with only `invoice:read` sees the table, or "Esta venda ainda não tem nota fiscal.", without the buttons.

### The block on a purchase, a purchase of supplies, and a freight

```
Notas fiscais
Nenhuma nota anexada a esta compra.                     [ Anexar nota ]
```

The table lists the received notes linked to the operation (`GET /invoices?operation={kind}&operation_id={id}&direction=received`) with the same columns plus "Emitente" (who issued it). "Anexar nota" (owner or `invoice:create`, `outline`) goes to `/fiscal/notas/anexar?operacao={kind}&operacao_id={id}&retorno={path}` (`invoice-attach-form.md`). The producer issues the note of what he sells and not every purchase has one, so an empty block is normal and says only "Nenhuma nota anexada a esta compra." (a purchase of grain or of supplies) or "Nenhuma nota anexada a este frete." (a freight), not a warning. A page that knows more passes what to say instead (`empty`; `null` says nothing): the page of a purchase of grain says that the note is on the bill (`screens/finance/purchase.md`). A page that knows which note is on its way passes it too (`expected`, a purchase registered from a note): while the list doesn't have it, the block says "Ligando a nota 4821…" (`role="status"`) in place of the empty text and reads the list again every 3 seconds, up to 40 times; then "A nota 4821 ainda não apareceu aqui.", "Atualizar" and "Abrir a nota". When it arrives, "Nota ligada à compra." is announced politely. On a phone the received notes also show the issuer's name under the link, and no situation: they have none, and a "—" without the column's heading says nothing. The hidden caption of the table (the label of the list on a phone) is "Notas fiscais desta compra", "Notas fiscais desta compra" (supplies), or "Notas fiscais deste frete".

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
| As bases de cálculo do PIS, da COFINS, do IBS e da CBS ainda |
| precisam ser confirmadas pelo contador.                      |
|                                                              |
|                        [ Cancelar ] [ Emitir nota ]          |
+--------------------------------------------------------------+
```

`sm:max-w-lg`. The sentence about the bases stays until the accountant answers which ones to use (2026-12-29). The environment alert is drawn only for an owner, because only the owner can read the fiscal profile (Q53); for anyone else the environment shows on the note once it exists.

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
| Informações adicionais (opcional) | `Textarea`, 3 rows, `autocomplete="off"`, max 5.000 characters (the NF-e's limit, which the rule's own legal text shares: the API refuses a total over it with `nfe_not_buildable`, naming the text and the limit) | no | empty | the API's message when it refuses the text | `additional_info` |

The dialog has no other field, but for the plates and the buyer's CNPJ below: the sale is the one the dialog was opened from (`sale_id` or the sale in the route).

**Delta #104 (plates on the NF-e; texts approved by the user 2026-12-16; in the dialog since 2026-12-29; supersedes the earlier line "A placa do caminhão ainda não vai na nota.").** When the sale came from a ticket that has plates **and has a freight**, the dialog gets the block "Placas do caminhão" between "Informações adicionais" and the line about the tax rule. A sale without a ticket carries no plates (decided, Q-10/Q-11), and a sale without freight carries none until the accountant answers (decided, 20): in both cases there is no block and nothing else changes. One UF per plate (decided).

```
| Placas do caminhão                                           |
| Cada placa vai na nota com a UF do veículo. Informe a UF     |
| de cada uma.                                                 |
|  ABC1D23   UF [ SP v ]  UF da última nota com esta placa.    |
|  XYZ-9876  UF [ UF v ]  Informe a UF da placa XYZ-9876.      |
```

- One row per plate, in the ticket's order. The plate is read-only text in the font of codes, shown as the ticket has it (the module normalizes it for the XML). Fixing a wrong plate means correcting the ticket; the dialog has no way to edit or leave out a plate (user, N-104 (a)).
- The UF is a `Select` with the 27 states (a long fixed list searched by typing, as the UF of `AddressFields`; on phones it opens as a bottom `Sheet`, 6.12), narrow (`max-w-32`, patterns-forms), no default but the suggestion.
- The suggestion is `suggested_uf` of the plate in the preview answer (`POST /invoices/issue/preview`), the last UF used with that plate on a note of the company. It pre-fills the select and a hint says where it came from; the clerk can change it. The hint goes away when the clerk changes the value. Without a suggestion, the select is empty with the placeholder "UF".
- The dialog calls the preview when it opens, to read the plates and the suggestions; while it loads, the block shows one `Skeleton` row per plate and "Emitir nota" stays disabled. If the preview fails, the block shows an `Alert` with the API's message and "Tentar de novo"; "Emitir nota" stays disabled, since the plates cannot be sent without it. The exception is 422 `vehicle_plate_invalid` (the issue and retry previews refuse with it before they return `vehicles`, when a ticket plate is blank or does not normalize to 7 characters): the `Alert` (destructive, `role="alert"`) shows the API's message (F-9 or F-11) and **no** "Tentar de novo", which cannot fix it; instead it offers the link "Corrigir o ticket" (F-12, approved 2026-12-16) to `/balanca/tickets/{id}/corrigir` (`screens/weighing/ticket-correction.md`), only with `ticket:update`. Without the permission the message stays and the line is F-13 below (approved 2026-12-16). "Emitir nota" stays disabled; when the clerk comes back and reopens the dialog, the preview runs again.
- Submit: with any empty UF, no call is made; focus goes to the first empty select and each shows its error (F-3), tied by `aria-describedby`. The submit announces F-8 in the polite status. The error of a row clears when its UF is chosen.
- The issue sends `vehicles: [{ plate, uf }]`, one item per row, in the same order. If the API still refuses, 422 `vehicle_uf_missing` (field `vehicles`) shows as the refusal `Alert` F-7 at the top, with no number taken, and the block marks the empty rows. Two more refusals, both 422 `invalid`, field `vehicles`, shown the same way with the rows marked: a UF that is not a Brazilian state shows F-10, and a plate that does not normalize to 7 characters shows F-11 (the clerk corrects the ticket).
- A plate that is blank on the ticket (F-9), or one that does not normalize to 7 characters (F-11), comes as the preview's 422 `vehicle_plate_invalid`: no rows are drawn, the `Alert` and the link "Corrigir o ticket" described above replace the block, and "Emitir nota" stays disabled until the ticket is corrected. F-11 at the issue (when the preview was skipped) keeps the behavior above.
- Limits of the API (approved texts, shown as they come): more than 20 plates answers F-14 and a plate over 20 characters answers F-15, both as the `Alert` at the top; the fix is again the ticket's correction.

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| UF da placa {placa} | `Select`, 27 states | none | yes, for every plate | `suggested_uf` or empty | F-3 | `vehicles[].uf` |
| Placa | read-only text | as on the ticket | n/a | from the ticket | none | `vehicles[].plate` |

States of the block: loading (skeleton rows), ready, suggested (hint F-4), error in a row (F-3), refused by the API (F-7), plate invalid in the preview (`vehicle_plate_invalid`: the API's message, the link "Corrigir o ticket", no "Tentar de novo"), other preview error (the API's message and "Tentar de novo").

Texts approved by the user 2026-12-16: F-12 link "Corrigir o ticket"; F-13 for a member without `ticket:update`: "Peça a quem corrige tickets para ajustar a placa."; F-14 (API) "Informe no máximo 20 placas."; F-15 (API) "Uma placa informada passa de 20 caracteres."

Responsive and accessibility: at 360 px each row stacks (plate above, UF select full width at 44 px, the hint and error under it). The select is named "UF da placa {placa}" (F-6); the block is a `fieldset` with `legend` "Placas do caminhão" (F-1); the hint is plain text, not color; the first error takes focus; the refusal is `role="alert"`. On retry of a rejected note there is no new screen: the UFs of the first issue are kept (backend default).

Texts, all approved by the user on 2026-12-16: F-1 "Placas do caminhão"; F-2 "Cada placa vai na nota com a UF do veículo. Informe a UF de cada uma."; F-3 "Informe a UF da placa {placa}."; F-4 "UF da última nota com esta placa."; F-5 placeholder "UF"; F-6 "UF da placa {placa}"; F-7 "A placa {placa} está sem UF. Informe a UF do veículo antes de emitir a nota."; F-8 "Falta informar a UF de 1 placa." / "Falta informar a UF de {n} placas."; F-9 "A placa do ticket está em branco. Corrija o ticket antes de emitir a nota."; F-10 "A UF da placa {placa} não é uma UF do Brasil."; F-11 "A placa {placa} não está no formato da nota (7 letras e números)."

**Delta #139, slice 4 (which of the buyer's CNPJs; `docs/product/features/customer-branches.md`, AC-6 to AC-10; ADR 0044, Revision 2).** Only a buyer with several CNPJs gets the field "CNPJ do comprador", the first of the form, above "Informações adicionais". With one, the dialog has no field, line or request more: the API's 422 `recipient_document_required` is what tells the screen that there are several. It comes with the preview when the dialog opens (a sale from a ticket), or with "Emitir nota" (any other sale, which has no preview; no number is taken and the text stays).

```
| CNPJ do comprador                                            |
| ( ) Filial Norte                                             |
|     11.222.333/0002-62                                       |
| ( ) Filial Sul                                               |
|     11.222.333/0003-43 · Falta endereço                      |
| ( ) Sem nome                                                 |
|     11.222.333/0001-81                                       |
```

- `RadioField` over `GET /invoices/issue/recipients?sale_id=` (`invoice:create`; no `partner:read` needed: names, CNPJs and the missing address, nothing else of the customer). Nothing is marked, also when a reread leaves only one, and then the focus goes to the first option, unless the person is already in "Informações adicionais". More than 6 scroll inside the field. A polite status says "Escolha o CNPJ do comprador para esta nota." when the list shows up.
- The choice goes as `recipient_document_id` in the preview and in the issue. Changing it runs the preview again; the text and the UFs chosen stay.

| Case | What the user sees |
|---|---|
| "Emitir nota" with none chosen | nothing is sent; "Escolha o CNPJ do comprador para esta nota." under the field, focus on the first option |
| refused at the issue, on a sale without a preview | the same sentence, the API's, in the `Alert` at the top, and the field, with the focus on its first option; the `Alert` goes away with the choice |
| branch without an address chosen | the refusal `recipient_incomplete` of the table below, naming the branch; another branch can be chosen |
| the CNPJ left the registration (404 `not_found`, `field: recipient_document_id`) | the API's "Este CNPJ não está mais no cadastro. Escolha outro." under the field; the choice is cleared, the list read again, and the focus goes to its first option. Any other 404 keeps "Conferir as notas" |
| loading the list | a `Skeleton`; "Emitir nota" disabled |
| list not read | `Alert`: "Não foi possível carregar os CNPJs do comprador." with "Tentar de novo"; "Emitir nota" disabled |
| the buyer has no CNPJ left | `Alert`: "Não é possível emitir NF-e: o destinatário {nome} está sem CPF/CNPJ." with the fix of `recipient_incomplete` and "Tentar de novo"; "Emitir nota" disabled |

**"Emitir para outro CNPJ" (AC-9).** The resend goes to the same branch, so changing it takes a new note, with a new number; the rejected number is voided later in "Inutilizar números". The button is in the rejected note's `Alert`, beside "Abrir a nota", only when `GET /invoices/issue/recipients` (read only for a sale with a rejected note) answers more than one CNPJ. It opens this dialog with the field already there, after the question about a note issued outside the system, when there is one. The focus goes to the first option when the list is read (to the dialog until then), and the polite status is said then. The CNPJ of the rejected note says "CNPJ da nota rejeitada" after its number, and can still be chosen. Closing it returns the focus to the button, or to the block's heading when the button is gone.

A carrier refused for having several CNPJs (`carrier_incomplete`, "… tem mais de um CNPJ, e a nota leva um só.") gets only the message: completing his registration doesn't fix it. The resend asks nothing (`invoice.md`).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the block | lists the notes of the operation | `GET /invoices?operation=&operation_id=`, with `direction=received` except on a sale (`fiscal_invoice_list`; `operation_id` without `operation` is a 422) |
| Emitir nota fiscal | opens the dialog, after the question when the sale has a note issued outside the system | none |
| Emitir nota (submit; Enter in the text is a new line, the button submits) | the module builds the note, takes the next number, signs it, and sends it to SEFAZ in the same request, so it can take several seconds: the button shows "Enviando para a SEFAZ…" with `Spinner`, and the dialog cannot be closed (no `X`, no Esc, the buttons disabled) while it runs. On the answer: see below | `POST /invoices/issue` `{ sale_id, additional_info }` (`fiscal_invoice_issue`; `POST /invoices` is the attach of a received note). The answer is 201 with the note whatever SEFAZ said: its `issue.status` is `authorized`, `rejected`, `denied`, or `processing` |
| Abrir a nota | goes to the rejected note | none |
| Emitir para outro CNPJ | opens the dialog to choose another CNPJ of the buyer | `GET /invoices/issue/recipients?sale_id=` |
| Anexar nota | goes to the attach form with the link set | none |

**By the answer:**

| Answer | What happens |
|---|---|
| `Authorized` | the dialog closes, toast "Nota autorizada.", the block lists the note and a polite status says it; focus goes to the block's heading |
| `Processing` | the dialog closes, toast "Nota enviada. Aguardando a SEFAZ."; the block lists the note as Processando and follows it as 6.13 says (every 3 seconds, up to 40 times); when it settles a polite status says it, without a second toast |
| `Rejected` | the result view above, with SEFAZ's code and message; "Ver nota" goes to the note, "Fechar" closes; the block shows the rejected note and its alert |
| `Denied` | the same view with the title "A SEFAZ denegou a nota" and the sentence "Esta nota não pode ser enviada de novo, e o número {n} não volta. Fale com o seu contador." |

## Refusals before a number is taken

**Delta #79:** `recipient_incomplete` also answers "Não é possível emitir NF-e: o destinatário {nome} está sem CPF/CNPJ.", and the new `carrier_incomplete` answers "Não é possível emitir NF-e: o transportador {nome} está sem CPF/CNPJ."; the fix for each is in `screens/party/partner-incomplete.md` 8 (the carrier's never points to the buyer).

The module checks, in order, and the first failure answers 422 with a code and a message in pt-BR. The dialog stays open, shows the message in an `Alert` (destructive, `role="alert"`) at the top, and offers the place where the cause is fixed, only to a member who may open it. No number was taken, and nothing needs to be undone. The messages are the API's, shown as they come; the table gives their wording so the specs and the tests know them.

| Code | Message | What the dialog offers |
|---|---|---|
| `fiscal_profile_incomplete` | "Para emitir notas, complete o perfil fiscal e envie um certificado digital válido." | for an owner, the link "Abrir o perfil fiscal" (`/fiscal/perfil`); for anyone else, the line "Peça a um dono da companhia para completar o perfil fiscal ou enviar um novo certificado." |
| `sale_not_priced` | "A nota só é emitida para uma venda com todo o preço definido. Esta venda está {sem preço / cancelada / estornada / com preço parcial}." | no link: the block lives on the sale's own page, whose status block already says what is missing (`sale.md`). The dialog closes with the button "Atualizar a venda", which reads the sale again so the page shows its real situation |
| `sale_already_invoiced` | "Esta venda já tem uma nota emitida em processamento ou autorizada." | the link "Ver a nota" (the block refreshes and shows it) |
| `sale_has_outside_note` | "Esta venda já tem a nota {n}, emitida fora do sistema. Confirme para emitir outra." (several: "as notas {n}, {n} e {n}, emitidas") | the button "Emitir outra nota": it only records the yes. The message goes away, focus goes to the text, the plates are read again, and "Emitir nota" sends the yes. Beside the plates there is no "Tentar de novo" |
| `recipient_incomplete` | "O cadastro do cliente está incompleto: {o que falta}. Complete-o antes de emitir a nota." | the link "Completar o cadastro de {comprador}" (`/parceiros/{id}`, with `partner:update`); without the permission, the line "Peça a quem cadastra parceiros para completar o nome, o documento e o endereço do comprador." |
| `product_without_ncm` | "O produto da venda não tem NCM. Informe os dados fiscais do produto." | the link "Informar o NCM do produto" (`/fiscal/produtos`, with `product_tax:update`); without it, "Peça a quem cuida dos dados fiscais para informar o NCM do produto." |
| `tax_rule_missing` | "Não há regra fiscal para {operação} a {perfil} {dentro do estado / fora do estado}. Cadastre-a com o seu contador." | the link "Abrir as regras fiscais" (`/fiscal/regras`, with `tax_rule:read`); the empty cell in the grid shows the missing rule |
| `nfe_data_pending` | one sentence per missing item, each on its own line, in this order (all **approved** 2026-12-17): "Falta preencher os impostos na regra fiscal {regra}. Preencha em Fiscal > Regras fiscais." · "Falta preencher o meio de pagamento das parcelas. Preencha no Perfil fiscal." · "Falta preencher a série da nota fiscal. Preencha no Perfil fiscal." · "Falta preencher o número da última nota emitida em {produção / homologação}. Preencha no Perfil fiscal." (only the environment the note is built for) | each line that points to the Perfil fiscal gets, for an owner, the link "Abrir o perfil fiscal" (`/fiscal/perfil`), once for the whole `Alert`; for anyone else, "Peça a um dono da companhia para preencher o perfil fiscal." (**proposed**, as the `fiscal_profile_incomplete` line). The line about a rule gets the link "Abrir as regras fiscais" (`/fiscal/regras`, with `tax_rule:read`). The dialog shows the API's message split at the line breaks, one `li` per sentence. It comes **before** a number is taken, so no number is lost; a retry of a note already numbered is never refused for the series or the number |
| `nfe_not_buildable` | one of: "O {texto} passa de {n} caracteres, o limite da NF-e. Corrija antes de emitir a nota." (the API names the text and its limit: the client's name or address, the product's name or unit, the natureza da operação, the additional information); "O motor de NF-e ainda não emite pelo regime MEI (CRT 4)."; "Não foi possível montar a nota com estes dados." | for the first, the link to where the text lives (the buyer's cadastro, the product, the rule, or the field of this dialog, by what the message names; without the permission, "Peça a quem cuida desse cadastro para corrigir."); for the MEI sentence and the generic one, no link ("Fale com o seu contador" for the MEI one) |
| `vehicle_uf_missing` (#104) | F-7: "A placa {placa} está sem UF. Informe a UF do veículo antes de emitir a nota." | no link: the dialog's own block marks the empty rows |
| `series_exhausted` | "A série chegou ao último número. Mude a série no perfil fiscal." | for an owner, the link "Abrir o perfil fiscal"; for anyone else, "Peça a um dono da companhia para mudar a série no perfil fiscal." |

Other answers: 404 `not_found` (the sale, the product, or the profile was not found) is an `Alert` with the API's message and the button "Conferir as notas"; 409 `conflict` (another note took the number three times in a row) is an `Alert` with the API's message and, under it, the line "Tente de novo.", and the button stays enabled; 502 `gateway_error` (finance, party, inventory, or weighing could not be read, or the note could not be signed) is the same case as a network failure below, because a note already numbered stays Processando and is signed again by the module's 5-minute check.

The dialog does not guess which rule would have been chosen, and, but for the yes to a second note, it does not offer a way around a refusal.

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
| Dialog, network failure, timeout, or 502 | `Alert` (destructive): "Não sabemos se a nota foi enviada. Confira as notas desta venda antes de tentar de novo." and the button "Conferir as notas" (refreshes the block and closes the dialog). The module never issues a second note for a sale with one Processando or Autorizada, but a Rejeitada one may exist; after a 502 the note may exist as Processando and the 5-minute check will finish it |
| Result | `Authorized` and `Processing` as above; `Rejected` and `Denied` in the result view |

## Responsive

360 px: the block's table becomes list items; the buttons are full width at 44 px. The dialog is full width at the bottom, with rounded top corners and a stacked footer, the confirm on top (6.4). While it sends, the page behind does not move.

## Accessibility

- The block is an `h2` "Notas fiscais"; the table has a hidden `caption` "Notas fiscais desta venda" (the list on a phone has it as its `aria-label`); the situation is a word with an icon. The menu button of a row is named "Ações da nota {número}", and a download from it announces its progress in a hidden `role="status"`. A visually hidden polite status beside the block says "Situação da nota {número}: {situação}." when a note settles.
- The dialog's title and description name the sale. Focus starts on the text field and returns to "Emitir nota fiscal", or to the block's heading when that button is gone; the question before a second note gives the focus back to the same button. While it sends, a visually hidden `aria-live` says "Enviando a nota para a SEFAZ."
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
- The route and body of the issue (`POST /invoices/issue` with `sale_id`, `additional_info`) and the filters `operation` and `operation_id` are the API's as built. A freight has no detail page of its own: its block is in the freight form (edit mode).
- "The sale is not Precificada" is the code `sale_not_priced` (with the state in its message); the block already keeps the button disabled then, so the refusal only shows for a page that was out of date.
- Plates (#104, delta above): Q3, whether a ticket has one plate or several, stays open (the design is written for several). Q-10 and Q-11 are closed: one UF per plate, and a sale without a ticket carries no plates. Decision 20: a sale without freight carries no plates until the accountant answers. The vehicle registry "later" is not designed. `suggested_uf` in the preview and the code `vehicle_uf_missing` are the backend's defaults, to be confirmed.
- The block steers away from a second note while one is Rejeitada, though the API only refuses a second one while another is Processando or Autorizada (Q50). The exception is a buyer with several CNPJs (#139).
