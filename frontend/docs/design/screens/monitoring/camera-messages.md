# Câmeras: errors, texts for the user's OK, and open questions

The register of the camera screens (#85 slice 1): where each API code goes, every text written for the screens (provisional until the user approves them; the spec's AC texts and the module's provisional messages are marked where they come from), and the questions for the user. The screens: `cameras.md`, `camera.md`, `camera-form.md`, `live-player.md`.

## API codes and where they go

Every camera route can also answer 401 (9: to `/entrar`), 400 `company_required` (the picker), 400 `bad_request` (a defect: toast), and 503 (the API's timeout: the generic error of the place, toast on an action, the error `Alert` on a load).

| Route (operationId) | Status / code | Where |
|---|---|---|
| `GET /cameras` (`monitoring_camera_list`) | 403 `forbidden` | `ForbiddenState` |
| | 404 `not_found` (a served kind) | `CamerasUnavailableState`, "As câmeras ainda não estão ligadas" (`cameras.md`, INFO-1) |
| | 422 `invalid` (page) | a defect: reset `page` to 1 and read again |
| `GET /cameras/{id}` (`monitoring_camera_get`) | 404 `not_found` | Not found, or `CamerasUnavailableState` after `GET /cameras?per_page=1` also answers 404 (`camera.md`) |
| | 403 | `ForbiddenState` |
| `POST /cameras` (`monitoring_camera_register`) | 422 `invalid` on `name`, `location` | under the field |
| | 409 `camera_name_in_use` | under "Nome da câmera" |
| | 409 `conflict` | `Alert` at the top of the form, "Tentar de novo" |
| | 404 `not_found` | `CamerasUnavailableState` |
| | 403 | toast (8) |
| `PATCH /cameras/{id}` (`monitoring_camera_update`) | 422, 409 `camera_name_in_use` | as register |
| | 409 `conflict` | `Alert` with "Atualizar" |
| | 404 | Not found (`camera.md`) |
| `POST /cameras/{id}/rotate-key` (`monitoring_camera_rotate_key`) | 409 `conflict` | `Alert` inside `RotateKeyDialog` with "Atualizar" |
| | 404 | the dialog closes, toast "Essa câmera foi removida." |
| `DELETE /cameras/{id}` (`monitoring_camera_remove`) | 404 | the dialog closes, info toast "Essa câmera já tinha sido removida." |
| | 409 `conflict` | `Alert` inside `RemoveCameraDialog` with "Atualizar" |
| `POST /cameras/{id}/viewer-tokens` (`monitoring_camera_issue_viewer_token`) | 403 | the player's "sem permissão" state |
| | 404 | the page's Not found |
| | 422 `invalid` on `action` | cannot happen (the player always sends `read`); if it does, the "não foi possível abrir" state with the API's message |
| | 500 `internal` (the view start was not recorded) | the "não foi possível abrir" state with the API's message and "Reconectar" |

## Texts waiting for the user's OK

From the spec (AC-2, AC-8) or the module docs (provisional, "owned by UX"), kept as written unless marked "new":

| Where | Text | Source |
|---|---|---|
| `PublishUrlDialog`, warning | "Esta URL aparece só agora. Guarde-a ou gere uma nova chave depois." | AC-2 |
| player, offline | "Câmera offline. A imagem volta sozinha quando a câmera reconectar." | AC-8 |
| grid and player, offline | "Offline há {duração}" ("25 min", "2 h 5 min", "3 dias") | AC-8, durations new |
| camera's page, microphone | "Microfone ligado: o áudio é descartado; desligue o microfone na câmera." | `docs/media-access.md` |
| camera's page, codec refused | "A câmera está enviando {codec}. Configure o fluxo extra em H.264." | `docs/media-access.md` (the H.264 variant only, Q171) |
| the other URL form | "Alguns modelos não aceitam o endereço acima. Use este outro formato:" | `docs/cameras.md` ("se a câmera não aceitar o endereço acima"), reworded, new |
| field checklist and LGPD reminders | the spec's Field setup checklist; step 2's codec line "fluxo extra em H.264, até 720p, a 512 kbps;" (Q171); step 3 "cole a URL acima" | spec, adapted |
| API messages shown as they come | "Informe o nome da câmera.", "O nome tem caracteres inválidos.", "O nome pode ter até 100 caracteres.", "O local pode ter até 100 caracteres.", "Já existe uma câmera com este nome nesta companhia.", "Ação inválida." | `docs/cameras.md`, `docs/media-access.md` (the API's, provisional) |

New texts:

| Where | Text |
|---|---|
| sidebar | group "Monitoramento", entry "Câmeras" (Q161) |
| grid | "Câmeras"; "O status de cada câmera atualiza sozinho."; "Cadastrar câmera"; "Assistir"; "Mais ações da câmera {nome}"; "Configuração" / "Ver configuração"; "Gerar nova chave"; "Remover câmera" |
| badges | "Online", "Offline", "Status desconhecido" |
| status lines | "Online desde {HH:mm}", "Online desde {dd/MM} às {HH:mm}", "Ainda não conectou.", "Nunca conectou" (the detail) |
| grid notices | "Envio recusado: {codec}", "Envio recusado: chave errada", "Envio recusado", "Microfone ligado" |
| grid, empty | "Nenhuma câmera cadastrada" · "Cadastre uma câmera para ver a imagem dela ao vivo aqui. O sistema mostra a URL para colar no painel da câmera." · without `camera:create`: "Nenhuma câmera foi cadastrada nesta companhia ainda." |
| grid, background read | "Não foi possível atualizar o status. Tentando de novo…", "Atualizado às {HH:mm}" |
| not configured | "As câmeras ainda não estão ligadas" · "O servidor de vídeo deste sistema ainda não foi configurado. Avise quem cuida do sistema." · "Voltar ao início" |
| register | "Cadastrar câmera" · "Depois de cadastrar, o sistema mostra a URL para colar no painel da câmera." · "Nome da câmera" ("Ex.: Portaria") · "Local (opcional)" ("Ex.: Silo 2, entrada do barracão"; "Onde a câmera está. Ajuda a achar a câmera na lista.") · "Cadastrando câmera…" |
| `PublishUrlDialog` | "Câmera cadastrada" / "Nova chave gerada" · "A URL antiga já não funciona. Cole esta na câmera para ela voltar a enviar imagens." · "URL para colar na câmera" · "Copiar URL" / "Copiado" · "URL copiada." · "Não foi possível copiar. Selecione a URL e copie." · "A câmera pede “servidor” e “chave” separados?" · "Servidor" · "Chave de transmissão" · "Cole cada parte no campo com o mesmo nome no painel da câmera." · "A câmera não aceitou a URL?" · "Como configurar a câmera no local" · "Avisos sobre a filmagem (LGPD)" · "Guardei a URL em um lugar seguro" · "Concluir" |
| tab "Configuração" | "Dados da câmera" · "Chave da câmera" · "A URL colada na câmera tem uma chave. Ela só aparece quando a câmera é cadastrada ou quando uma nova chave é gerada." · step 3 on the tab: "… cole a URL que o sistema mostrou ao cadastrar a câmera. Se você não tem mais a URL, gere uma nova chave." · "A câmera sai da lista e para de enviar imagens na hora." |
| new key | "Gerar nova chave para {nome}?" · "A URL que está na câmera para de funcionar na hora e a câmera desconecta. Para ela voltar a enviar imagens, você vai colar a nova URL no painel da câmera." · "Gerando chave…" · toast "Nova chave gerada." · "Essa câmera foi removida." |
| removal | "Remover a câmera {nome}?" · "Ela sai da lista e para de enviar imagens na hora. A URL colada nela deixa de funcionar. Esta ação não pode ser desfeita." · "Removendo…" · toast "Câmera removida." · info toast "Essa câmera já tinha sido removida." |
| camera's page | "Páginas da câmera" · "Ao vivo" · "Configuração" · "Transmissão" · "Status" · "Codec que chega" · "(última conexão)" · "Áudio" · "Sem áudio" · "Você pode ver o status desta câmera, mas não pode assistir." · "Peça a um dono da companhia para liberar «Assistir às câmeras ao vivo»." · "Envio recusado em {dd/MM} às {HH:mm}" · "A câmera tentou enviar imagens com uma chave errada. Confira se a URL colada na câmera é a mais nova. Se você não tem mais a URL, gere uma nova chave." · "A câmera tentou enviar imagens e o envio foi recusado." · "A câmera ficou online." / "A câmera ficou offline." · "Esta câmera foi removida." |
| player | "Ao vivo" · "Ao vivo · modo compatível" · "A imagem pode chegar alguns segundos atrasada." · "Sem áudio" · "Tela cheia" / "Sair da tela cheia" · "Conectando à câmera…" · "A conexão direta não abriu. Tentando um modo compatível." · "A conexão caiu. Reconectando…" · "Câmera offline" · "A câmera voltou. Conectando." · "Vídeo pausado" · "O vídeo pausa quando você sai da tela." · "A sessão de vídeo terminou" · "Toque em Reconectar para continuar assistindo." · "Reconectar" · "Você não pode mais assistir esta câmera" · "Não foi possível abrir o vídeo" · "Sem conexão com o servidor" · "Não foi possível conectar ao servidor de vídeo" · "Tente de novo em instantes. Se continuar, avise quem cuida do sistema." · "Servidor de vídeo não configurado" · "Este navegador não mostra o vídeo" · "Use o Chrome, o Edge ou o Safari atualizados." · "Este navegador não mostra o vídeo desta câmera" · "A câmera envia {codec}, que este navegador não abre. …" · region "Vídeo ao vivo da câmera {nome}" |
| permissions matrix (6.10) | resource "Câmeras"; hint "Editar também gera uma nova chave para a câmera."; the extra permission "Assistir às câmeras ao vivo", "Abre o vídeo ao vivo das câmeras. Dê também Ver em Câmeras." (Q163) |
| audit (`screens/audit/change-records.md`) | "Câmera", "Evento da transmissão", "Nova chave de câmera", "Limpeza dos eventos da transmissão" |

## Questions for the user

Numbered as the design system's open questions (`system/decisions-open-2.md`, Q161 to Q172); each screen is designed with the recommendation.

| # | Question | Options | Recommendation (designed so) |
|---|---|---|---|
| Q161 | Where "Câmeras" sits in the menu | A) a new group "Monitoramento" (icon `Cctv`) with the entry "Câmeras", after Equipe and before Cadastros · B) the entry "Câmeras" inside the group Companhia · C) a group "Câmeras" with the one entry | A: the module will hold other devices (GPS trackers, A2), and placed late it never becomes the landing page of a manager who has other work (4, the home redirect) |
| Q162 | Should the grid and the live view be **phone-first** (6.22: designed at 360 px first, one column on every screen)? | A) no: desktop first, with the phone layout specified (the player full width, 44 px buttons, full screen in landscape) · B) yes, phone-first | A: phone-first's single column would waste a desktop's width in the office (the grain merchant watching the farm); the phone layout is already designed for the owner |
| Q163 | `camera:watch` without `camera:read` gives no way to find the camera (the grid needs `camera:read`) | A) the matrix checks "Ver" in Câmeras when "Assistir" is checked, and says so · B) the backend makes `camera:watch` imply reading the list · C) nothing: the hint "Dê também Ver em Câmeras." only | C designed (a UI-only rule would be a business rule invented here); A or B if the user wants it automatic |
| Q164 | With `FEATURE_CAMERAS` on and no `MEDIA_*` (QA [Security] INFO-1), the camera permissions are offered and the menu shows "Câmeras", but the routes answer 404 | A) the backend leaves the `camera:*` codes out of `GET /permissions` unless the routes are mounted, so the menu and the matrix hide them · B) the routes answer a distinct code (`cameras_unavailable`) · C) nothing: the screens show "As câmeras ainda não estão ligadas" | A (the root cause; one change in `app`); the screens already handle C, so nothing breaks while it waits |
| Q165 | Show "Dias de gravação guardados" (`retention_days`, 1 to 30, default 7) in slice 1? | A) no: it arrives with the recordings of slice 2 · B) yes, already now | A: in slice 1 nothing is recorded, so the field would promise recordings that do not exist |
| Q166 | A "Gravações" tab before slice 2 | A) none · B) a disabled tab "Gravações (em breve)" | A: the spec asks for no placeholder; a disabled tab is a promise the screen cannot keep yet |
| Q167 | Stop the video when the tab or the phone's screen is hidden for 60 s, and resume by itself when it is back | A) yes · B) no, keep playing until the 15-minute session ends | A: it saves the media server's traffic and battery; resuming makes a new view-start record in the audit, which is a true view |
| Q168 | The block "A câmera pede “servidor” e “chave” separados?" (the URL split in two) before the A9 field test | A) include it now, closed by default · B) wait for the field test to say whether the camera splits it | A: it costs nothing when unused, and the operator in the field cannot call anyone; removed if the test shows no camera needs it |
| Q169 | The grid's order | A) the API's (newest first) · B) offline cameras first | A: B needs the order from the API (the list is paged) and a camera never connected would always be first; revisit with slice 3's alerts |
| Q170 | Where "Concluir" goes after registering | A) the camera's live page, to see it turn Online (checklist step 5) · B) back to the grid | A |
| Q171 | The codec in the checklist ("fluxo extra em …") and in the refusal message, before the Q7 field test | A) H.264 in both until the test; the checklist changes to "H.265 ou H.264" only if the test enables H.265 · B) "o codec indicado na tela da câmera" as the spec's draft | A: the screen does not know `MEDIA_H265_ENABLED`, and H.264 is always accepted, so the instruction is always right |
| Q172 | The field checklist (without the URL) also on the tab "Configuração" | A) yes, in a closed `Collapsible` · B) only in the dialog after registering | A: the person installs the camera days later, and the checklist and the LGPD reminders hold no secret |

Not questions (facts for the Maestro):

- The user's decision of 2026-11-29 says the camera screens wait for Phase 1 to close; this design was dispatched on 2026-11-30 and is docs only.
- `secret_rotated_at` is not in `CameraData`; the screens do without it (`camera-form.md`, Open points).
- `NEXT_PUBLIC_MEDIA_URL` is a second public variable (ADR D15); `frontend/CLAUDE.md` says there is one, so S1-F updates that line (not a design change).
