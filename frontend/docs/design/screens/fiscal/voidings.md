# Inutilizações

**Route:** `/fiscal/notas/inutilizacoes` · **Layout:** App · **Users:** the office clerk (voids the numbers left without a note), the owner (explains every number to the accountant) · **Permission to open:** owner or `invoice:read`; voiding needs `invoice:update` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/fiscal/docs/issuing.md` (Voiding unused numbers), spec `docs/product/features/nfe-number-voiding.md` (AC-1 to AC-10).

## Layout

`PageHeader` ("Inutilizações", the count "{n} inutilizações", "Os números de nota que não foram usados e a empresa informou à SEFAZ.", primary button "Inutilizar números" with `CircleSlash`), the tabs of `invoices.md`, and a `DataTable` with the pager, newest first. There are no filters. For a company with a CPF, who has `invoice:update` sees, in place of the button, under the header, "A SEFAZ só aceita inutilizar números de companhia com CNPJ, e esta companhia tem CPF."; who doesn't sees neither.

| Column | Content | API field |
|---|---|---|
| Números | "{de} a {até}", or the number alone; "Série {s}"; the badge "Homologação" for one of homologation | `first_number`, `last_number`, `series`, `environment` |
| Quantidade | right | `count` |
| Situação | the badge "Enviando à SEFAZ" (`info`), "Registrada" (`success`) with "Protocolo {protocolo}", or "Recusada pela SEFAZ" (`destructive`) with "{código} · {mensagem}". While sending, the sentence of the 502 below; after an hour (`late`), "A SEFAZ ainda não confirmou esta inutilização. O sistema continua tentando. Confira no portal da SEFAZ." | `status`, `protocol`, `code`, `message`, `late` |
| Motivo | the text | `reason` |
| Enviada | "{dd/mm/aaaa HH:mm} por {nome}" | `sent_at`, `sent_by_name` |
| (Ações) | "Baixar XML" on a registered one; its accessible name says "do número {n}" or "dos números {de} a {até}", and the series | `GET /number-voidings/{id}/xml` |

On phones each row is a list item with the same content, in this order. **Empty:** "Nenhuma inutilização ainda" and "Quando um número de nota ficar sem uso, inutilize-o aqui para a SEFAZ saber." A company with a CPF sees only the title: SEFAZ refuses its voidings, so nothing invites to void.

## The dialog: Inutilizar números

`sm:max-w-lg`, in two steps, because it can't be undone.

1. **What to void.** "Primeiro número", "Último número" (digits only), and "Motivo da inutilização" (`Textarea`, 3 rows, a counter; curly quotes, long dashes, and the ellipsis become plain ones as in the correction letter). Buttons "Cancelar" and "Conferir" (`POST /number-voidings/preview`).
2. **"Confira antes de inutilizar".** The focus goes to "A inutilização é enviada à SEFAZ e não pode ser desfeita. Estes números não poderão mais ser usados." (for one number, "Este número não poderá mais ser usado.", and the label "Número") Then the environment line ("Ambiente: produção. A inutilização tem valor fiscal." or "Ambiente de homologação: a inutilização é de teste e não tem valor fiscal."), the series, the numbers, how many, the reason, and the list "Notas rejeitadas que passam a Inutilizada" (number, customer, "Ver a venda" with `sale:read`), hidden without notes. Buttons "Voltar" (back to step 1 with what was typed) and "Inutilizar na SEFAZ" (`destructive`; pending "Enviando à SEFAZ…").

- **Success:** the dialog closes, toast "Inutilização registrada na SEFAZ.", and the lists and notes are read again.
- **Refusals** are an `Alert` in step 1, with what was typed kept: `voiding_needs_cnpj`, `production_voiding_closed`, `numbers_in_use`, `numbers_not_skipped`, `numbers_already_voided`, `voiding_preview_changed`, and `fiscal_profile_incomplete` (the API's message; an owner gets "Abrir o perfil fiscal"), and `voiding_rejected` ("A SEFAZ recusou a inutilização: {mensagem}"). `invalid` goes under its field.
- **502 `gateway_error`:** "A SEFAZ ainda não respondeu. O sistema continua tentando. Não é preciso enviar de novo." A lost connection: "Não sabemos se o pedido foi enviado. Veja a aba Inutilizações antes de tentar de novo." In both, only "Fechar" is left.

**From a rejected note** ("Inutilizar este número" in `invoice.md`) step 1 asks only the reason, under the title "Inutilizar este número: {n}". When the note is not among the preview's rejected notes, its series or environment is not the profile's current one: "Esta nota é de uma série ou de um ambiente que não é o atual do perfil fiscal. Só dá para inutilizar números da série e do ambiente atuais." and step 2 doesn't open. After a success the focus goes to the note's situation.
