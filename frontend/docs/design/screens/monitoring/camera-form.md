# Cadastrar ou editar câmera, a URL da câmera, gerar nova chave

**Routes:** `/cameras/nova` (register) and `/cameras/{id}/configuracao` (the tab "Configuração" of the camera's page: edit, or read-only) · **Layout:** App · **Users:** the owner, members with `camera:create` or `camera:update`; `camera:read` sees the configuration read-only · **Permission to open:** `/cameras/nova`: owner or `camera:create`; `/cameras/{id}/configuracao`: owner or `camera:read` · **Slice:** #85 slice 1, decisions taken 2026-11-30; **texts provisional until the user approves them** (`camera-messages.md`)

Rules: `docs/product/features/live-cameras.md` (US-1 to US-3; AC-1 to AC-3, AC-6, AC-14, AC-16; the Field setup checklist; A6, A9, B1, B4, B6, Q1, Q-P2), `backend/crates/monitoring/docs/cameras.md` (Camera, Publish secret, Key rotation, Routes, Errors). Patterns: `design-system.md` 6.3, 6.4, 6.5, 6.7, 8, 9; the result dialog is the one of `screens/auth/integration-key-form.md` (a secret shown once), adapted.

## Purpose

Give a camera a name and a place, and hand the person the **URL to paste in the camera's panel**, which carries the camera's key and is shown **only this once** (AC-1, AC-2, Q1). The URL cannot be shown again: a lost URL is replaced by generating a new key (AC-3), which also cuts off whoever had the old one.

Two fields, so one page (6.3; fewer than 6 questions). One primary action: "Cadastrar câmera" (or "Salvar").

## Flow (register)

```mermaid
flowchart TD
    A["/cameras/nova"] --> B["Nome e Local"]
    B -->|"POST /cameras (201: data e publish)"| C["PublishUrlDialog: Câmera cadastrada (a URL aparece uma vez)"]
    B -->|"409 camera_name_in_use"| G["erro no campo Nome"]
    G --> B
    B -->|"404 not_found"| U["CamerasUnavailableState"]
    C -->|"Copiar URL"| D["a URL vai para a área de transferência"]
    D --> E["marca: Guardei a URL ..."]
    C --> E
    E -->|"Concluir"| F["toast Câmera cadastrada. e vai para /cameras/{id} (Ao vivo)"]
```

## Layout: register (`/cameras/nova`)

```
+------------------------------------------------------------------+
| Câmeras / Cadastrar câmera                                       |
|                                                                  |
| Cadastrar câmera                                                 |
| Depois de cadastrar, o sistema mostra a URL para colar no painel |
| da câmera.                                                       |
|                                                                  |
| Nome da câmera                                                   |
| [____________________________________________]                   |
| Ex.: Portaria                                                    |
|                                                                  |
| Local (opcional)                                                 |
| [____________________________________________]                   |
| Onde a câmera está. Ex.: Silo 2, entrada do barracão.            |
|                                                                  |
|                       [ Cancelar ] [ Cadastrar câmera ]          |
+------------------------------------------------------------------+
```

`max-w-2xl`. Phone: one column, `FormActions` sticky at the bottom (6.3).

## Layout: the tab "Configuração" (`/cameras/{id}/configuracao`)

Inside the camera's page (`camera.md`: the `PageHeader` with the name and status, and the `SectionNav` "Ao vivo" | "Configuração"). Sections divided by `h2` and a `Separator` (6.3):

```
+------------------------------------------------------------------+
| Dados da câmera                                                  |
| Nome da câmera   [Portaria_____________________]                 |
| Local (opcional) [Entrada da fazenda___________]                 |
|                                          [ Cancelar ] [ Salvar ] |
| ---------------------------------------------------------------- |
| Chave da câmera                                                  |
| A URL colada na câmera tem uma chave. Ela só aparece quando a    |
| câmera é cadastrada ou quando uma nova chave é gerada.           |
| Última chave gerada em 28/11/2026 às 09:40.  (see Open points)   |
| [ (key) Gerar nova chave ]                                       |
| ---------------------------------------------------------------- |
| > Como configurar a câmera no local          (Collapsible, closed)|
|   1. ... 5.  (the checklist, without the URL)                    |
| ---------------------------------------------------------------- |
| Remover câmera                                                   |
| A câmera sai da lista e para de enviar imagens na hora.          |
| [ (trash) Remover câmera ]                    (outline destructive)|
+------------------------------------------------------------------+
```

- "Salvar" and "Cancelar" belong to the "Dados da câmera" section only (`FormActions` under its fields; sticky on a phone only while that form is dirty, so it does not cover the other sections).
- "Chave da câmera": shown to everyone who opens the tab; the button only to the owner or `camera:update`. The line "Última chave gerada em …" is not drawn: `secret_rotated_at` is not in `CameraData` (Open points).
- "Como configurar a câmera no local": the checklist of `PublishUrlDialog` below (steps 1 to 5 and the two LGPD reminders), with step 3 reading "Rede → RTMP: ative, escolha o **fluxo extra** e cole a URL que o sistema mostrou ao cadastrar a câmera. Se você não tem mais a URL, gere uma nova chave." (Q172, decided 2026-11-30).
- "Remover câmera": only to the owner or `camera:delete`; the confirmation is in `camera.md`.
- **Read-only** (no `camera:update`): "Dados da câmera" as `LabeledValue`s ("Nome da câmera", "Local") with the `Alert` `info` "Você pode ver estes dados, mas não pode alterá-los." (6.3); no `FormActions`; the "Chave da câmera" text without the button.

## Fields

| Label | Type | Required | Default | Validation (client, mirrors the API) | API field |
|---|---|---|---|---|---|
| Nome da câmera | text; placeholder "Ex.: Portaria"; `maxLength` 100; `autocomplete="off"` | yes | empty, autofocus (register); the camera's name (edit) | trimmed blank → "Informe o nome da câmera."; over 100 → "O nome pode ter até 100 caracteres."; a control character → "O nome tem caracteres inválidos." | `name` |
| Local (opcional) | text; placeholder "Ex.: Silo 2, entrada do barracão"; helper "Onde a câmera está. Ajuda a achar a câmera na lista."; `maxLength` 100; `autocomplete="off"` | no | empty; the camera's location (edit) | over 100 → "O local pode ter até 100 caracteres." | `location`; trimmed; blank → not sent on register, `null` on edit (clears it) |

- **No retention field in slice 1** (Q165, decided 2026-11-30): `retention_days` is stored from slice 1 but used only by the recordings of slice 2; the register sends none (the API's default, 7) and the edit never sends it. It arrives with the tab "Gravações" of slice 2.
- **No codec field** (Q-P2): the codec is set in the camera's own panel; the camera's page shows which one arrives (`camera.md`).
- The name is unique among the company's cameras not removed (exact text); the screen does not check it, the API's 409 does.

## Actions

| Action | What it does | Call |
|---|---|---|
| Cadastrar câmera (submit) | on 201 opens `PublishUrlDialog` with `publish` of the response; the form behind stays disabled | `POST /cameras` `{ name, location? }` (`monitoring_camera_register`) → 201 `{ data: CameraData, publish: { url, path_form_url } }`, `Cache-Control: no-store` |
| Concluir (in the dialog) | closes the dialog, toast "Câmera cadastrada.", goes to `/cameras/{data.id}` (the tab "Ao vivo", where the person sees the camera turn Online: checklist step 5; Q170, decided 2026-11-30) | none |
| Salvar (edit) | sends only what changed; nothing changed → no request, toast "Alterações salvas."; on 200 the camera's queries take the new `data` | `PATCH /cameras/{id}` `{ name?, location? }` (`monitoring_camera_update`) → 200 `{ data }` |
| Cancelar | register: back to `/cameras`; edit: resets the section's fields; with unsaved changes, asks "Descartar as alterações?" (6.3) | none |
| Gerar nova chave | the confirmation below, then `PublishUrlDialog` | `POST /cameras/{id}/rotate-key` (`monitoring_camera_rotate_key`), no body → 200 `{ data, publish }`, `no-store` |
| Open the tab (edit) | the camera's query of the page (`camera.md`) | `GET /cameras/{id}` (`monitoring_camera_get`) |

**The secret's handling (AC-6, Q1).** `publish` lives only in the dialog's component state: never in the query cache (the mutation's result is read in `onSuccess`, and the cache gets only `data`, by `setQueryData` on the detail and an invalidation of the list), never in the URL, a toast, a log, `localStorage`, `sessionStorage`, nor an error report. When the dialog closes, the state is dropped. The screen never asks the API for it again (there is no route). The form is not a step form, so no draft is kept (6.20 does not apply).

## `PublishUrlDialog` (the URL shown once)

Used after a register (title "Câmera cadastrada") and after a new key (title "Nova chave gerada"). A `Dialog` (6.4: a result the person must read) that **closes only through "Concluir"**: no close button, Esc and a click outside do nothing. While it is open, closing or reloading the tab triggers the browser's warning (`beforeunload`). The browser's back button cannot be blocked: the warning text is the protection.

Desktop: `max-w-2xl`, the body scrolls inside (`max-h-[85dvh]`) with the header and the footer fixed. Phone (below 640 px): full screen (`h-dvh`, no margins), the same fixed header and footer.

```
+------------------------------------------------------------------+
| Câmera cadastrada                                                |
| Portaria · Entrada da fazenda                                    |
|                                                                  |
| [!] Esta URL aparece só agora. Copie e guarde em um lugar seguro.|
|     Se perder, abra a câmera, vá em Configuração e gere uma nova |
|     chave.                                          (Alert warning)|
|                                                                  |
| URL para colar na câmera                                         |
| +--------------------------------------------------------------+ |
| | rtmp://media.exemplo.com.br:1935/in/0a00…0001?user=scvc&pass=| |
| | q8Zk…                                                        | |  font-mono, break-all
| +--------------------------------------------------------------+ |
| [ (copy) Copiar URL ]                                            |
|                                                                  |
| > A câmera pede "servidor" e "chave" separados?   (Collapsible)  |
|     Servidor  [rtmp://media.exemplo.com.br:1935/in ] [Copiar]    |
|     Chave de transmissão [0a00…0001?user=scvc&pass=q8Zk…] [Copiar]|
| > A câmera não aceitou a URL?                     (Collapsible)  |
|     Use este outro formato:                                      |
|     [rtmp://media.exemplo.com.br:1935/in/0a00…0001/q8Zk…] [Copiar]|
|                                                                  |
| Como configurar a câmera no local                         (h3)   |
| 1. Ligue a câmera perto do roteador Starlink ...                 |
| 2. Vídeo: ...                                                    |
| 3. Rede → RTMP: ...                                              |
| 4. Instale a câmera no lugar definitivo ...                      |
| 5. Confira no sistema que a câmera aparece Online.               |
|                                                                  |
| Avisos sobre a filmagem (LGPD)                            (h3)   |
| • Coloque uma placa visível na área filmada: ...                 |
| • Entregue aos funcionários um aviso por escrito ...             |
|------------------------------------------------------------------|
| [ ] Guardei a URL em um lugar seguro                             |
|                                                    [ Concluir ]  |
+------------------------------------------------------------------+
```

**Content, top to bottom:**

1. `DialogTitle` "Câmera cadastrada" (register) or "Nova chave gerada" (rotate); `DialogDescription`: the camera's name and, when set, " · {local}".
2. `Alert` `warning` (`TriangleAlert`), the AC-2 warning, rewritten to say what to do when the URL is lost (Maestro, 2026-11-30; CAM-URL-03): "Esta URL aparece só agora. Copie e guarde em um lugar seguro. Se perder, abra a câmera, vá em Configuração e gere uma nova chave." After a rotation, a second line in the same `Alert`: "A URL antiga já não funciona. Cole esta na câmera para ela voltar a enviar imagens."
3. **"URL para colar na câmera"**: a read-only block (`font-mono text-sm`, `break-all`, `select-all`, `rounded-md border bg-muted p-3`, minimum height 56 px on a phone) with `publish.url` (the query form, the default whenever the camera accepts it; A9). Under it the copy button "Copiar URL" (6.3 copy button: "Copiado" with `Check` for 3 s; accessible name "Copiar URL da câmera"; hidden polite status "URL copiada."). If the browser refuses the copy: the text "Não foi possível copiar. Selecione a URL e copie." under the block, and the block stays selectable.
4. **Collapsible "A câmera pede “servidor” e “chave” separados?"** (closed; Q168, decided 2026-11-30). Some panels split the RTMP address into two fields. Two read-only rows, each with its own copy button:
   - "Servidor": `publish.url` up to and including `/in` (the text before the last `/` that precedes the camera's id);
   - "Chave de transmissão": the rest, from the camera's id to the end (`{id}?user=scvc&pass={segredo}`).
   - Helper: "Cole cada parte no campo com o mesmo nome no painel da câmera." The split is done by the screen from `publish.url`; if `publish.url` does not contain `/in/{data.id}`, this Collapsible is not drawn.
5. **Collapsible "A câmera não aceitou a URL?"** (closed): "Alguns modelos não aceitam o endereço acima. Use este outro formato:" and `publish.path_form_url` in the same read-only block with "Copiar URL" (accessible name "Copiar o outro formato da URL"). Shown as the fallback, never as the first choice (A9; `docs/cameras.md`, the path form).
6. **"Como configurar a câmera no local"** (`h3`), an ordered list, the spec's Field setup checklist:
   1. "Ligue a câmera perto do roteador Starlink e conecte-a ao Wi-Fi (app Intelbras SIM Next, ou IP Utility e o painel web da câmera). Crie uma senha forte de administrador e atualize o firmware."
   2. "Vídeo:" with three sub-items: "fluxo principal em 1080p, gravando no cartão micro SD (use um cartão de alta resistência, “High Endurance”);" · "fluxo extra em H.264, até 720p, a 512 kbps;" (Q171, decided 2026-11-30: H.264 until the Q7 field test; the line changes only if the test enables H.265) · "microfone desligado."
   3. "Rede → RTMP: ative, escolha o **fluxo extra** e cole a URL acima."
   4. "Instale a câmera no lugar definitivo; proteja os conectores do cabo (caixa de passagem ou fita autofusão); confira o sinal do Wi-Fi no ponto final."
   5. "Confira no sistema que a câmera aparece **Online**."
7. **"Avisos sobre a filmagem (LGPD)"** (`h3`), a list (B6): "Coloque uma placa visível na área filmada: Ambiente monitorado por câmeras." · "Entregue aos funcionários um aviso por escrito sobre as câmeras."
8. Footer (fixed): `Checkbox` "Guardei a URL em um lugar seguro" and the button "Concluir" (`default`), disabled until the box is checked. On a phone both full width, the checkbox row 44 px high, "Concluir" `h-11`.

## Generating a new key (AC-3)

From the tab "Configuração" ("Gerar nova chave") and the grid's "Mais ações". `RotateKeyDialog`: a `simple` `ConfirmDialog` (6.5) with a destructive confirm:

- Title: "Gerar nova chave para {nome}?"
- Body: "A URL que está na câmera para de funcionar na hora e a câmera desconecta. Para ela voltar a enviar imagens, você vai colar a nova URL no painel da câmera." No "Esta ação não pode ser desfeita." line: the old key is gone, but a new one can always be made.
- Buttons: "Cancelar" (initial focus, Radix default) and "Gerar nova chave" (`destructive`); pending "Gerando chave…", both disabled.
- **Success:** the confirmation closes and `PublishUrlDialog` opens in its place ("Nova chave gerada"; 6.4: a dialog never opens another, so the first closes before the second opens, and focus goes to "Copiar URL"). After "Concluir": toast "Nova chave gerada." and the person stays where they were. The camera's queries take `data`; the camera usually turns Offline within 30 s (AC-8), which is expected.
- **Errors (the dialog stays open, 6.5):** 409 `conflict` ("the camera changed meanwhile"): `Alert` destructive inside the dialog with the API's message and the button "Atualizar", which reads the camera again and closes the dialog; 404 `not_found` (removed meanwhile): the dialog closes, toast "Essa câmera foi removida.", the grid is read again (on the camera's page: the not-found state); 403: toast (8); others: toast with the API's message.

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | the camera's page skeleton (`camera.md`); the section's two field blocks |
| Submitting | "Cadastrando câmera…" or "Salvando…"; the form's `fieldset` disabled |
| 422 `invalid` (`name`, `location`) | the API's message under that field, with the focus on it |
| 422 `invalid` on `retention_days` | cannot happen (never sent); if it does, the form's `Alert` with the API's message |
| 409 `camera_name_in_use` (no `field`) | under "Nome da câmera", with the focus on it: the API's message, "Já existe uma câmera com este nome nesta companhia." (9, the duplicate-name row) |
| 409 `conflict` (register: two at once; edit: changed meanwhile) | `Alert` destructive at the top of the form with the API's message and "Atualizar" (edit: reads the camera again; register: "Tentar de novo") |
| 404 `not_found` on register | `CamerasUnavailableState` (`cameras.md`): on a served kind, the register route answers 404 only when the cameras are not configured |
| 404 `not_found` on the edit's first read | `camera.md` tells "not found" from "not configured" |
| 403 `forbidden` | the page: `ForbiddenState`; an action: toast (8) |
| Read-only | above |
| Success | toasts "Câmera cadastrada.", "Alterações salvas.", "Nova chave gerada." |

## Responsive

360 px: one column; `FormActions` sticky (register always; edit while dirty); `PublishUrlDialog` full screen with its footer fixed, the URL wrapping in its block, every copy button full width at 44 px; the checklist's text 16 px; "Gerar nova chave" and "Remover câmera" full width at 44 px.

## Accessibility

- `PublishUrlDialog`: `role="dialog"`, `aria-labelledby` the title, `aria-describedby` the warning `Alert`; initial focus on "Copiar URL"; focus returns, after "Concluir", to the page heading of `/cameras/{id}` (register) or to the button that opened the rotation (rotate). The URL blocks are read-only text with `aria-label` "URL da câmera", "Servidor", "Chave de transmissão", "Outro formato da URL", so they can be read and selected; the secret is not announced by any live region (the status says only "URL copiada.").
- "Concluir" disabled until the box is checked has its reason in the box's label itself; it uses `aria-disabled` (focusable) so a screen-reader user hears it and finds the box before it.
- Each Collapsible trigger is a `button` with `aria-expanded`; its content is announced when opened.
- The checklist is a real `ol` (with a nested `ul` in step 2), so its numbering is read.
- The rotation's destructive button is not the initial focus.

## Acceptance criteria covered

US-1, US-2, US-3; AC-1 (register, the URL in the query form by default, shown once), AC-2 (the URL with a copy button, the warning, the checklist), AC-3 (a new key confirmed with an `AlertDialog`, the new URL shown once, the old one stops at once), AC-6 (the secret only in that one response, never cached or logged by the screen), AC-14 (an integration key cannot register: the matrix never offers camera permissions to keys, 6.10), B1, B4, B6 (the LGPD reminders), A6 (a free-text place), Q-P2 (no codec field).

## Open points

- `secret_rotated_at` is not in `CameraData`, so the tab cannot say when the last key was made. Not needed by any AC; if the user wants the line, the API adds the field (a contract change for `backend-dev`).
- Q165, Q168, Q170, Q171, Q172: decided 2026-11-30 as designed (`camera-messages.md`).
