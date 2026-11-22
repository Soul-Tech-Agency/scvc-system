# Removed companies and their purge (empresas apagadas)

## Purpose, users, route

- **Purpose:** an owner of a company that was removed asks for its **definitive deletion**: the owner who asks receives a .zip with all the company's data, and only then is everything deleted. A code confirms the request, and any owner can cancel it for 24 hours.
- **Users:** owners only (the list shows only removed companies the user owns).
- **Route:** `/conta/empresas-apagadas` (assumed, A2). Reached from "Minha conta > Empresas" and from the company switcher item "Empresas apagadas" (design-system 3.3). Account layout, no active company needed (a removed company can't be active).
- **Depends on the backend (not in `openapi.json` yet, Q12):** `GET /companies?removed=true`, `POST /companies/{id}/purge` (202), `POST /companies/{id}/purge/cancel`, `POST /auth/company-purge-confirmations`. Assumed shapes, from the party and auth docs:
  - list items are `CompanyData` plus `deleted_at` and a nullable `purge_request`: `{ id, status: awaiting_code | scheduled | exporting, purge_at?, requested_by }`;
  - `POST /companies/{id}/purge { channel: "email" | "whatsapp" }` answers 202 with the request (its `id` is the `purge_request_id`);
  - `POST /auth/company-purge-confirmations { purge_request_id, code }`.
- The same flow for the **active** company (`POST /company/purge`, `/company/purge/cancel`) belongs to the company settings screen (Q11); this spec's dialogs are written as shared components (`PurgeRequestDialog`, `PurgeCodeStep`) so that screen reuses them.

## Flow

```mermaid
flowchart TD
  L[List: removed company, no request] -->|Pedir exclusão definitiva| A[Dialog step 1: warning and channel]
  A -->|Enviar código: POST purge 202| B[Dialog step 2: CodeStep]
  B -->|POST company-purge-confirmations ok| C[Scheduled: 24 hours to cancel]
  B -->|422 invalid_code| B
  B -->|Reenviar: POST purge again, replaces the AwaitingCode request| B
  A -->|422 purge_already_scheduled| C
  C -->|Cancelar exclusão: POST purge/cancel| L
  C -->|24 h pass| E[Exporting: building the .zip, cannot cancel]
  E -->|.zip saved| F[Company purged: row disappears; owner who asked downloads the .zip]
  L2[AwaitingCode, code not typed yet] -->|Informar código| B
  L2 -->|Cancelar pedido| L
```

## Layout

```
Empresas apagadas
Empresas que você removeu. Peça a exclusão definitiva para apagar os dados de vez.
+-----------------------------------------------------------------------+
| Fazenda Velha            [Fazenda]   12.345.678/0001-90               |
| Apagada em 02/11/2026                                                 |
| Nenhum pedido de exclusão.                    [Pedir exclusão definitiva]|
+-----------------------------------------------------------------------+
| Cerealista Antiga        [Cerealista] 98.765.432/0001-10              |
| (clock) Será apagada em 22/11/2026 às 14:30.        [Cancelar exclusão]|
| Antes disso você recebe um arquivo .zip com todos os dados.           |
+-----------------------------------------------------------------------+
```

The subtitle says nothing about freeing the CPF/CNPJ: the docs don't state when it is freed.

List as `Card` rows (not a table: few items, each with a status and an action). Order: API's.

## Components

`Card`, `Badge`, `Alert`, `Button`, `Dialog`/`ResponsiveDialog`, `RadioGroup`, `CodeStep` (`InputOTP`), `AlertDialog`, `Skeleton`, `Empty`, `sonner`.

## Row status and what the row offers

| Request state | Row text | Badge (icon + text) | Action |
|---|---|---|---|
| none or canceled | "Nenhum pedido de exclusão." | none | "Pedir exclusão definitiva" |
| `awaiting_code` | "Falta confirmar o pedido com o código." | `warning` "Aguardando código" (`Hourglass`) | "Informar código", "Cancelar pedido" (`ghost`; cancels without a message to owners) |
| `scheduled` | "Será apagada em {dd/MM/yyyy} às {HH:mm}. Antes disso você recebe um arquivo .zip com todos os dados." | `info` "Exclusão agendada" (`Clock`) | "Cancelar exclusão" (any owner) |
| `exporting` | "Estamos gerando o arquivo com os dados da empresa. Não dá mais para cancelar." | `info` "Gerando arquivo" (`Loader`, static under reduced motion) | none |
| purged | the row disappears (the company no longer exists) | | |

The text "Antes disso você recebe um arquivo .zip" is derived from the export feature (the owner who asked downloads it in the app, logged in, for 30 days); where the download lives is outside this spec (a later screen of feature `company-data-export`). If the user is **not** the one who asked (another owner), `scheduled` rows say "Pedido por {nome}." and the same "Cancelar exclusão".

## Dialog: ask for the deletion (two steps, `ResponsiveDialog`)

Step 1, "Apagar {empresa} de vez?":
- Warning `Alert` (destructive): "Você vai receber um arquivo .zip com todos os dados da empresa. Depois disso, tudo é apagado e não dá para voltar."
- Text: "Você tem 24 horas, depois de confirmar, para cancelar o pedido. Qualquer dono da empresa pode cancelar."
- Field "Onde você quer receber o código?" (`RadioGroup`: "E-mail", with the user's masked e-mail; "WhatsApp", with the user's masked phone; default E-mail) → `channel`. The destination is always the owner's own contact (the API decides), so it is only displayed.
- Buttons: "Cancelar" (focus), "Enviar código" (`destructive`). The call: `POST /companies/{id}/purge { channel }` (202).

Step 2, "Confirme com o código": `CodeStep` ("Enviamos um código para {destino mascarado}. Vale por 10 minutos."). On the 6th digit: `POST /auth/company-purge-confirmations { purge_request_id, code }`. Success: dialog closes, toast "Pedido confirmado. A empresa será apagada em 24 horas." (the exact date appears on the row as soon as the list refetches; refetch every 2 s up to 10 s because scheduling follows an event).

Cancel dialog (`ConfirmDialog` level 1): "Cancelar a exclusão de {empresa}?" "A empresa continua removida, mas os dados não são apagados." / "Voltar" / "Cancelar exclusão". `POST /companies/{id}/purge/cancel`. Toast "Exclusão cancelada."

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Onde você quer receber o código? | `RadioGroup` E-mail / WhatsApp | none | yes | E-mail | "Escolha onde receber o código." | `channel` (`email`, `whatsapp`) |
| Código de 6 dígitos | `InputOTP` | 6 digits | yes | empty | "Digite os 6 números do código." | `code` |

## Error mapping

| Status / code | Placement |
|---|---|
| 422 `purge_already_scheduled` | `Alert` in step 1: "Já existe um pedido para apagar esta empresa."; the list refetches and the row shows the scheduled state |
| 422 `invalid_code` | under the slots (API text, Q17); cleared and refocused |
| 403 `forbidden` (not an owner) | toast; the list refetches |
| 404 `not_found` (company already purged) | toast; the list refetches |
| 409 `conflict` | `Alert` in the dialog with "Recarregar" |
| 429 | `Alert`: "Muitas tentativas. Aguarde um minuto." |
| 502 `gateway_error` (code not sent) | toast with the API message and "Tentar de novo" |

## States

| State | Text |
|---|---|
| Loading | 2 card skeletons |
| Empty | `Empty` icon `Archive`, "Nenhuma empresa apagada", "As empresas que você removeu aparecem aqui. Só donos veem esta lista." No action. |
| Error | `ErrorState` |
| Not available yet (endpoint missing) | the account page hides the link "Empresas apagadas" until the endpoint exists |
| Success | toasts above |

## Responsive and accessibility

- 360 px: each company is a card; the action button is full width under the text; dialogs are bottom drawers; the code slots are 44 px wide.
- The warning uses the alert icon plus text, not color alone; the scheduled clock uses text with the date and time (Brasília time), also read by screen readers as written.
- The destructive "Enviar código" button is not the default focus. After the code is accepted, focus returns to the row's new action ("Cancelar exclusão").
- `role="status"` for the "Gerando arquivo" row updates.

## Acceptance criteria covered (feature `company-data-export.md`)

AC-1 (request with the channel, 202, code to the owner's own contact), AC-3 (the code schedules for 24 h; the row shows the date), AC-5 (any owner can cancel; the banner for members is in the shell, design-system 3.3), AC-10 (purged company disappears; the owner who asked is told elsewhere). The other ACs are backend.

## Questions

Q11 (the active company's settings screen: remove, request purge there), Q12 (endpoints, list shape, where the .zip is downloaded), Q17.
