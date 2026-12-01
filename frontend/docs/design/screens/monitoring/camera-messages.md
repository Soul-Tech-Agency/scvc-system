# Câmeras: errors, texts for the user's OK, and decisions

The register of the camera screens (#85 slice 1): where each API code goes, every text written for the screens (provisional until the user approves them; the spec's AC texts and the module's provisional messages are marked where they come from), and the decisions taken on 2026-11-30. The screens: `cameras.md`, `camera.md`, `camera-form.md`, `live-player.md`.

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

Every text the camera screens show, one row each, for the review page. **Id** is stable (a later change keeps the id and edits the text); **Screen** is the spec that places it; **Context** says where and when it appears; **Text** is the exact pt-BR string, with `{…}` for the values filled in. **Source** says where the text came from: *AC* (the feature spec), *API* (the module's provisional message, shown as the API sends it; changing it is a backend change), *spec* (the spec's Field setup checklist), or *new* (written for these screens). A text in the API's list is shown as it comes and is listed so the user approves it once.

### Navigation and permissions

| Id | Screen | Context | Text | Source |
|---|---|---|---|---|
| CAM-NAV-01 | navigation 4 | sidebar group | Monitoramento | new |
| CAM-NAV-02 | navigation 4 | sidebar entry and page title of the grid | Câmeras | new (A2) |
| CAM-PERM-01 | matrix 6.10 | resource label | Câmeras | new |
| CAM-PERM-02 | matrix 6.10 | hint line under "Câmeras" | Editar também gera uma nova chave para a câmera. | new |
| CAM-PERM-03 | matrix 6.10 | label of the extra permission `camera:watch` | Assistir às câmeras ao vivo | new |
| CAM-PERM-04 | matrix 6.10 | description of `camera:watch` | Abre o vídeo ao vivo das câmeras. Já inclui Ver em Câmeras. | new (Q163) |
| CAM-PERM-05 | matrix 6.10 | tooltip of the locked cell "Ver Câmeras" while Assistir is checked | Incluído em «Assistir às câmeras ao vivo». | new (Q163) |
| CAM-PERM-06 | matrix 6.10 | helper of `camera:watch` while it is checked (the lock's reason as text) | Com Assistir marcado, Ver em Câmeras fica marcado e não pode ser desmarcado. | new (Q163) |
| CAM-PERM-07 | matrix 6.10 | badge beside "Câmeras" and "Assistir às câmeras ao vivo", video server not configured | Ainda não ligadas | new (Q164) |
| CAM-PERM-08 | matrix 6.10 | line under the row's hint, video server not configured | O servidor de vídeo ainda não foi configurado. Você já pode dar estas permissões; as telas de câmeras avisam até elas serem ligadas. | new (Q164) |

### The grid (`cameras.md`)

| Id | Screen | Context | Text | Source |
|---|---|---|---|---|
| CAM-GRID-01 | cameras.md | page description | O status de cada câmera atualiza sozinho. | new |
| CAM-GRID-02 | cameras.md | primary button (also in the empty state) | Cadastrar câmera | new |
| CAM-GRID-03 | cameras.md | tile button | Assistir | new |
| CAM-GRID-04 | cameras.md | accessible name of the tile button | Assistir {nome} | new |
| CAM-GRID-05 | cameras.md | accessible name of the tile menu | Mais ações da câmera {nome} | new |
| CAM-GRID-06 | cameras.md | menu item, with `camera:update` | Configuração | new |
| CAM-GRID-07 | cameras.md | menu item, without `camera:update` | Ver configuração | new |
| CAM-GRID-08 | cameras.md, camera-form.md | menu item and button | Gerar nova chave | new |
| CAM-GRID-09 | cameras.md, camera-form.md | menu item and button | Remover câmera | new |
| CAM-GRID-10 | cameras.md | hidden text of an empty location | local não informado | new |
| CAM-GRID-11 | cameras.md | tile notice, codec refused | Envio recusado: {codec} | new |
| CAM-GRID-12 | cameras.md | tile notice, wrong key | Envio recusado: chave errada | new |
| CAM-GRID-13 | cameras.md | tile notice, any other refusal | Envio recusado | new |
| CAM-GRID-14 | cameras.md | tile notice, microphone on | Microfone ligado | new |
| CAM-GRID-15 | cameras.md | empty state, title | Nenhuma câmera cadastrada | new |
| CAM-GRID-16 | cameras.md | empty state, text, with `camera:create` | Cadastre uma câmera para ver a imagem dela ao vivo aqui. O sistema mostra a URL para colar no painel da câmera. | new |
| CAM-GRID-17 | cameras.md | empty state, text, without `camera:create` | Nenhuma câmera foi cadastrada nesta companhia ainda. | new |
| CAM-GRID-18 | cameras.md | background read failed (above the grid) | Não foi possível atualizar o status. Tentando de novo… | new |
| CAM-GRID-19 | cameras.md, camera.md | time of the last good read | Atualizado às {HH:mm} | new |
| CAM-GRID-20 | cameras.md | accessible name of the grid | Câmeras da companhia | new |

### Status (`cameras.md`, `camera.md`)

| Id | Screen | Context | Text | Source |
|---|---|---|---|---|
| CAM-ST-01 | cameras.md | badge, `online` | Online | new |
| CAM-ST-02 | cameras.md | badge, `offline` | Offline | new |
| CAM-ST-03 | cameras.md | badge, unknown value | Status desconhecido | new |
| CAM-ST-04 | cameras.md | status line, online since today | Online desde {HH:mm} | new |
| CAM-ST-05 | cameras.md | status line, online since another day | Online desde {dd/MM} às {HH:mm} | new |
| CAM-ST-06 | cameras.md, live-player.md | status line, offline (AC-8) | Offline há {duração} | AC-8 |
| CAM-ST-07 | cameras.md | {duração}, under a minute | menos de 1 min | new |
| CAM-ST-08 | cameras.md | {duração}, minutes | {m} min | AC-8 |
| CAM-ST-09 | cameras.md | {duração}, hours | {h} h · {h} h {m} min | new |
| CAM-ST-10 | cameras.md | {duração}, days | 1 dia · {d} dias | new |
| CAM-ST-11 | cameras.md, live-player.md | status line, never connected | Ainda não conectou. | new |
| CAM-ST-12 | camera.md | "Status" in Transmissão, online | Online desde {dd/MM/yyyy} às {HH:mm} | new |
| CAM-ST-13 | camera.md | "Status" in Transmissão, offline | Offline desde {dd/MM/yyyy} às {HH:mm} | new |
| CAM-ST-14 | camera.md | "Status" in Transmissão, never connected | Nunca conectou | new |
| CAM-ST-15 | camera.md | announcement when the status changes | A câmera ficou online. | new |
| CAM-ST-16 | camera.md | announcement when the status changes | A câmera ficou offline. | new |

### Not configured, not found

| Id | Screen | Context | Text | Source |
|---|---|---|---|---|
| CAM-NC-01 | cameras.md | `CamerasUnavailableState`, title | As câmeras ainda não estão ligadas | new |
| CAM-NC-02 | cameras.md | `CamerasUnavailableState`, text | O servidor de vídeo deste sistema ainda não foi configurado. Avise quem cuida do sistema. | new |
| CAM-NC-03 | cameras.md | `CamerasUnavailableState`, button | Voltar ao início | design system 6.7 |
| CAM-NC-04 | camera.md | not found, button | Voltar para câmeras | new (6.7 pattern) |
| CAM-NC-05 | camera.md | announcement, camera removed while open | Esta câmera foi removida. | new |

### Register and edit (`camera-form.md`)

| Id | Screen | Context | Text | Source |
|---|---|---|---|---|
| CAM-FORM-01 | camera-form.md | page title and submit button | Cadastrar câmera | new |
| CAM-FORM-02 | camera-form.md | page description | Depois de cadastrar, o sistema mostra a URL para colar no painel da câmera. | new |
| CAM-FORM-03 | camera-form.md | field label | Nome da câmera | new |
| CAM-FORM-04 | camera-form.md | name placeholder | Ex.: Portaria | new |
| CAM-FORM-05 | camera-form.md | field label (the "(opcional)" is muted) | Local (opcional) | new |
| CAM-FORM-06 | camera-form.md | location placeholder | Ex.: Silo 2, entrada do barracão | new |
| CAM-FORM-07 | camera-form.md | location helper | Onde a câmera está. Ajuda a achar a câmera na lista. | new |
| CAM-FORM-08 | camera-form.md | submit pending | Cadastrando câmera… | new |
| CAM-FORM-09 | camera-form.md | name blank | Informe o nome da câmera. | API |
| CAM-FORM-10 | camera-form.md | name with a control character | O nome tem caracteres inválidos. | API |
| CAM-FORM-11 | camera-form.md | name too long | O nome pode ter até 100 caracteres. | API |
| CAM-FORM-12 | camera-form.md | location too long | O local pode ter até 100 caracteres. | API |
| CAM-FORM-13 | camera-form.md | 409 `camera_name_in_use`, under the name | Já existe uma câmera com este nome nesta companhia. | API |
| CAM-FORM-14 | camera-form.md | toast after "Concluir" | Câmera cadastrada. | new (6.8 pattern) |
| CAM-FORM-15 | camera-form.md | tab Configuração, section heading | Dados da câmera | new |
| CAM-FORM-16 | camera-form.md | tab Configuração, section heading | Chave da câmera | new |
| CAM-FORM-17 | camera-form.md | tab Configuração, "Chave da câmera" text | A URL colada na câmera tem uma chave. Ela só aparece quando a câmera é cadastrada ou quando uma nova chave é gerada. | new |
| CAM-FORM-18 | camera-form.md | tab Configuração, step 3 of the checklist (replaces CAM-CK-06 there) | Rede → RTMP: ative, escolha o fluxo extra e cole a URL que o sistema mostrou ao cadastrar a câmera. Se você não tem mais a URL, gere uma nova chave. | new |
| CAM-FORM-19 | camera-form.md | tab Configuração, "Remover câmera" text | A câmera sai da lista e para de enviar imagens na hora. | new |
| CAM-FORM-20 | camera-form.md | tab Configuração, Collapsible trigger and dialog heading | Como configurar a câmera no local | new |

The read-only mode, "Salvar" / "Salvando…" / "Alterações salvas.", "Cancelar", and "Descartar as alterações?" are the design system's standard strings (6.3, 11) and are not repeated here.

### The URL shown once (`PublishUrlDialog`, `camera-form.md`)

| Id | Screen | Context | Text | Source |
|---|---|---|---|---|
| CAM-URL-01 | camera-form.md | dialog title after registering | Câmera cadastrada | new |
| CAM-URL-02 | camera-form.md | dialog title after a new key | Nova chave gerada | new |
| CAM-URL-03 | camera-form.md | warning `Alert` (AC-2), rewritten 2026-11-30 to say what to do when the URL is lost | Esta URL aparece só agora. Copie e guarde em um lugar seguro. Se perder, abra a câmera, vá em Configuração e gere uma nova chave. | AC-2, rewritten |
| CAM-URL-04 | camera-form.md | second line of the warning, after a new key | A URL antiga já não funciona. Cole esta na câmera para ela voltar a enviar imagens. | new |
| CAM-URL-05 | camera-form.md | label of the URL block | URL para colar na câmera | new |
| CAM-URL-06 | camera-form.md | copy button / its 3-second state | Copiar URL · Copiado | new (6.3 pattern) |
| CAM-URL-07 | camera-form.md | accessible names of the copy buttons | Copiar URL da câmera · Copiar o outro formato da URL | new |
| CAM-URL-08 | camera-form.md | hidden status after a copy | URL copiada. | new |
| CAM-URL-09 | camera-form.md | the browser refused the copy | Não foi possível copiar. Selecione a URL e copie. | new |
| CAM-URL-10 | camera-form.md | Collapsible trigger, URL in two parts | A câmera pede “servidor” e “chave” separados? | new |
| CAM-URL-11 | camera-form.md | the two parts' labels | Servidor · Chave de transmissão | new |
| CAM-URL-12 | camera-form.md | helper of the two parts | Cole cada parte no campo com o mesmo nome no painel da câmera. | new |
| CAM-URL-13 | camera-form.md | Collapsible trigger, the other URL form | A câmera não aceitou a URL? | new |
| CAM-URL-14 | camera-form.md | text of the other URL form | Alguns modelos não aceitam o endereço acima. Use este outro formato: | new (from `docs/cameras.md`) |
| CAM-URL-15 | camera-form.md | heading of the LGPD reminders | Avisos sobre a filmagem (LGPD) | new |
| CAM-URL-16 | camera-form.md | checkbox that enables "Concluir" | Guardei a URL em um lugar seguro | new |
| CAM-URL-17 | camera-form.md | the dialog's only button | Concluir | new |
| CAM-URL-18 | camera-form.md | accessible names of the URL blocks | URL da câmera · Servidor · Chave de transmissão · Outro formato da URL | new |
| CAM-URL-19 | camera-form.md | copy buttons of the two parts (visible text) | Copiar | new (approved by the Maestro 2026-11-30) |
| CAM-URL-20 | camera-form.md | accessible names of the two parts' copy buttons | Copiar Servidor · Copiar Chave de transmissão | new (approved by the Maestro 2026-11-30) |

### The field checklist and the LGPD reminders (`PublishUrlDialog` and the tab Configuração)

| Id | Screen | Context | Text | Source |
|---|---|---|---|---|
| CAM-CK-01 | camera-form.md | step 1 | Ligue a câmera perto do roteador Starlink e conecte-a ao Wi-Fi (app Intelbras SIM Next, ou IP Utility e o painel web da câmera). Crie uma senha forte de administrador e atualize o firmware. | spec |
| CAM-CK-02 | camera-form.md | step 2, heading | Vídeo: | spec |
| CAM-CK-03 | camera-form.md | step 2, first item | fluxo principal em 1080p, gravando no cartão micro SD (use um cartão de alta resistência, “High Endurance”); | spec |
| CAM-CK-04 | camera-form.md | step 2, second item (Q171: H.264 until the Q7 field test) | fluxo extra em H.264, até 720p, a 512 kbps; | spec, adapted |
| CAM-CK-05 | camera-form.md | step 2, third item | microfone desligado. | spec |
| CAM-CK-06 | camera-form.md | step 3, in the dialog | Rede → RTMP: ative, escolha o fluxo extra e cole a URL acima. | spec, adapted |
| CAM-CK-07 | camera-form.md | step 4 | Instale a câmera no lugar definitivo; proteja os conectores do cabo (caixa de passagem ou fita autofusão); confira o sinal do Wi-Fi no ponto final. | spec |
| CAM-CK-08 | camera-form.md | step 5 | Confira no sistema que a câmera aparece Online. | spec |
| CAM-CK-09 | camera-form.md | LGPD reminder (B6) | Coloque uma placa visível na área filmada: Ambiente monitorado por câmeras. | spec |
| CAM-CK-10 | camera-form.md | LGPD reminder (B6) | Entregue aos funcionários um aviso por escrito sobre as câmeras. | spec |

### New key and removal (`camera-form.md`, `camera.md`)

| Id | Screen | Context | Text | Source |
|---|---|---|---|---|
| CAM-KEY-01 | camera-form.md | confirmation title | Gerar nova chave para {nome}? | new |
| CAM-KEY-02 | camera-form.md | confirmation body | A URL que está na câmera para de funcionar na hora e a câmera desconecta. Para ela voltar a enviar imagens, você vai colar a nova URL no painel da câmera. | new |
| CAM-KEY-03 | camera-form.md | confirm button / pending | Gerar nova chave · Gerando chave… | new |
| CAM-KEY-04 | camera-form.md | toast after "Concluir" | Nova chave gerada. | new |
| CAM-KEY-05 | camera-form.md | toast, the camera was removed meanwhile | Essa câmera foi removida. | new |
| CAM-DEL-01 | camera.md | confirmation title | Remover a câmera {nome}? | new |
| CAM-DEL-02 | camera.md | confirmation body | Ela sai da lista e para de enviar imagens na hora. A URL colada nela deixa de funcionar. Esta ação não pode ser desfeita. | new |
| CAM-DEL-03 | camera.md | confirm button / pending | Remover · Removendo… | new (6.5 pattern) |
| CAM-DEL-04 | camera.md | toast | Câmera removida. | new |
| CAM-DEL-05 | camera.md | info toast, already removed | Essa câmera já tinha sido removida. | new |

### The camera's page (`camera.md`)

| Id | Screen | Context | Text | Source |
|---|---|---|---|---|
| CAM-PAGE-01 | camera.md | name of the `SectionNav` | Páginas da câmera | new |
| CAM-PAGE-02 | camera.md | tabs | Ao vivo · Configuração | new |
| CAM-PAGE-03 | camera.md | heading of the details | Transmissão | new |
| CAM-PAGE-04 | camera.md | detail labels | Status · Codec que chega · Áudio | new |
| CAM-PAGE-05 | camera.md | codec of an offline camera, after the value | (última conexão) | new |
| CAM-PAGE-06 | camera.md | hidden text of an empty codec | nenhum ainda | new |
| CAM-PAGE-07 | camera.md | "Áudio" values | Microfone ligado · Sem áudio | new |
| CAM-PAGE-08 | camera.md | no `camera:watch`, in the player's box, first line | Você pode ver o status desta câmera, mas não pode assistir. | new |
| CAM-PAGE-09 | camera.md | no `camera:watch`, second line | Peça a um dono da companhia para liberar «Assistir às câmeras ao vivo». | new |
| CAM-PAGE-10 | camera.md | title of every refusal notice | Envio recusado em {dd/MM} às {HH:mm} | new |
| CAM-PAGE-11 | camera.md | refusal notice, codec (AC-5, B13) | A câmera está enviando {codec}. Configure o fluxo extra em H.264. | API (`docs/media-access.md`), H.264 variant only (Q171) |
| CAM-PAGE-12 | camera.md | refusal notice, wrong key | A câmera tentou enviar imagens com uma chave errada. Confira se a URL colada na câmera é a mais nova. Se você não tem mais a URL, gere uma nova chave. | new |
| CAM-PAGE-13 | camera.md | refusal notice, any other reason | A câmera tentou enviar imagens e o envio foi recusado. | new |
| CAM-PAGE-14 | camera.md | microphone notice (Q6, AC-53) | Microfone ligado: o áudio é descartado; desligue o microfone na câmera. | API (`docs/media-access.md`) |

### The player (`live-player.md`)

| Id | Screen | Context | Text | Source |
|---|---|---|---|---|
| CAM-PL-01 | live-player.md | name of the player region | Vídeo ao vivo da câmera {nome} | new |
| CAM-PL-02 | live-player.md | badge over WebRTC | Ao vivo | new |
| CAM-PL-03 | live-player.md | badge over HLS | Ao vivo · modo compatível | new |
| CAM-PL-04 | live-player.md | line under the player over HLS | A imagem pode chegar alguns segundos atrasada. | new |
| CAM-PL-05 | live-player.md | static label (AC-15) | Sem áudio | new |
| CAM-PL-06 | live-player.md | full-screen button | Tela cheia · Sair da tela cheia | new |
| CAM-PL-07 | live-player.md | connecting | Conectando à câmera… | new |
| CAM-PL-08 | live-player.md | WebRTC timed out, HLS starting | A conexão direta não abriu. Tentando um modo compatível. | new |
| CAM-PL-09 | live-player.md | connection lost, retrying | A conexão caiu. Reconectando… | new |
| CAM-PL-10 | live-player.md | offline, title | Câmera offline | new |
| CAM-PL-11 | live-player.md | offline, text (AC-8) | Câmera offline. A imagem volta sozinha quando a câmera reconectar. | AC-8 |
| CAM-PL-12 | live-player.md | announcement, camera back | A câmera voltou. Conectando. | new |
| CAM-PL-13 | live-player.md | paused after 60 s hidden (Q167), title | Vídeo pausado | new |
| CAM-PL-14 | live-player.md | paused, text | O vídeo pausa quando você sai da tela. | new |
| CAM-PL-15 | live-player.md | session ended, title | A sessão de vídeo terminou | new |
| CAM-PL-16 | live-player.md | session ended, text (phone · desktop) | Toque em Reconectar para continuar assistindo. · Clique em Reconectar para continuar assistindo. | new |
| CAM-PL-17 | live-player.md | button of the errors | Reconectar | new |
| CAM-PL-18 | live-player.md | permission removed, title | Você não pode mais assistir esta câmera | new |
| CAM-PL-19 | live-player.md | permission removed, text | Peça a um dono da companhia para liberar o acesso. | design system 6.7 |
| CAM-PL-20 | live-player.md | token request failed, title (text: the API's message) | Não foi possível abrir o vídeo | new |
| CAM-PL-21 | live-player.md | no response from the API, title · text | Sem conexão com o servidor · Confira a internet e tente de novo. | new |
| CAM-PL-22 | live-player.md | media server unreachable, title | Não foi possível conectar ao servidor de vídeo | new |
| CAM-PL-23 | live-player.md | media server unreachable, text | Tente de novo em instantes. Se continuar, avise quem cuida do sistema. | new |
| CAM-PL-24 | live-player.md | media URL not configured, title · text | Servidor de vídeo não configurado · Avise quem cuida do sistema. | new |
| CAM-PL-25 | live-player.md | browser without WebRTC nor HLS, title | Este navegador não mostra o vídeo | new |
| CAM-PL-26 | live-player.md | browser, text | Use o Chrome, o Edge ou o Safari atualizados. | new |
| CAM-PL-27 | live-player.md | codec not decoded, title | Este navegador não mostra o vídeo desta câmera | new |
| CAM-PL-28 | live-player.md | codec not decoded, text | A câmera envia {codec}, que este navegador não abre. Use o Chrome, o Edge ou o Safari atualizados, ou configure o fluxo extra da câmera em H.264. | new |
| CAM-PL-29 | live-player.md | announcements | Conectando à câmera. · Vídeo ao vivo. · Vídeo ao vivo, em modo compatível, com alguns segundos de atraso. · A conexão caiu. Reconectando. · A câmera está offline. · A sessão de vídeo terminou. | new |
| CAM-PL-30 | live-player.md | 422 `invalid` on `action` (cannot happen), shown as CAM-PL-20's text | Ação inválida. | API |

### Audit labels (`screens/audit/change-records.md`)

| Id | Screen | Context | Text | Source |
|---|---|---|---|---|
| CAM-AUD-01 | change-records.md | entity `camera` | Câmera | new |
| CAM-AUD-02 | change-records.md | entity `camera_stream_event` and action `monitoring.camera_stream_event.register` | Evento da transmissão da câmera | new |
| CAM-AUD-03 | change-records.md | action `monitoring.camera.rotate_key` | Nova chave de câmera | new |
| CAM-AUD-04 | change-records.md | action `monitoring.camera_stream_event.prune` | Limpeza dos eventos da transmissão das câmeras | new |
| CAM-AUD-05 | change-records.md | action `monitoring.company_removed` | Remoção das câmeras da companhia | new |
| CAM-AUD-06 | change-records.md | action `monitoring.company_purged` | Apagamento dos dados das câmeras | new |

The register, update, and remove actions of `camera` use the standard nouns ("Cadastro de câmera", "Alteração de câmera", "Remoção de câmera"; change-records.md).

## Decisions (2026-11-30)

All twelve questions are decided; the screens follow them (`system/decisions-open-2.md`).

| # | Question | Decided |
|---|---|---|
| Q161 | Where "Câmeras" sits in the menu | A, by the Maestro with the recommendation: a group "Monitoramento" (`Cctv`) after Equipe and before Cadastros |
| Q162 | Grid and live view phone-first? | A, by the user: desktop first, with the detailed phone layout |
| Q163 | `camera:watch` without `camera:read` | by the user: the **server** treats `camera:watch` as implying `camera:read`, derived at the authorization check and never stored as a separate grant. The matrix shows Ver checked and locked while Assistir is checked (CAM-PERM-05, CAM-PERM-06); `useCan('camera:read')` is true with `camera:watch` (section 8). The hint-only design is removed. **Needs a backend change** (the derivation in `party`/`monitoring`'s permission check): for `backend-dev` |
| Q164 | Flag on, video server not configured (QA [Security] INFO-1) | by the user: **C plus a badge; A rejected.** The catalog is not coupled to the runtime configuration: the camera permissions stay visible and grantable, with the badge "Ainda não ligadas" (CAM-PERM-07, CAM-PERM-08); admins may grant early, harmless because every camera screen shows "As câmeras ainda não estão ligadas" |
| Q165 | Retention field in slice 1 | A, by the user: none until slice 2 |
| Q166 | "Gravações" tab before slice 2 | A, by the user: none |
| Q167 | Pause after 60 s hidden | A, by the Maestro with the recommendation |
| Q168 | "Servidor" and "Chave de transmissão" before the A9 test | A, by the Maestro with the recommendation: included, closed |
| Q169 | The grid's order | A, by the user: the API's, newest first |
| Q170 | Where "Concluir" goes | A, by the Maestro with the recommendation: the camera's live page |
| Q171 | The codec before the Q7 test | A, by the Maestro with the recommendation: H.264 in the checklist and the refusal text |
| Q172 | The checklist on the tab Configuração | A, by the Maestro with the recommendation: yes, closed |

The warning of the URL dialog was rewritten on the Maestro's request (2026-11-30) to say what to do when the URL is lost: CAM-URL-03.

## Facts for the Maestro

- The user's decision of 2026-11-29 says the camera screens wait for Phase 1 to close; this design was dispatched on 2026-11-30 and is docs only.
- `secret_rotated_at` is not in `CameraData`; the screens do without it (`camera-form.md`, Open points).
- `NEXT_PUBLIC_MEDIA_URL` is a second public variable (ADR D15); `frontend/CLAUDE.md` says there is one, so S1-F updates that line (not a design change).
