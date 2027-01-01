# Status, bandeja e janela — aplicativo da balança

**Surface:** desktop app (Windows 10, 64-bit): the "Status" view of the app window, the tray icon and its menu · **Entry:** the tray (left click or "Abrir"), or the window itself · **Users:** the scale clerk (looks at it), whoever installs, the owner · **Permissions:** none inside the app (the Windows session is the access control; the key's rights are the system's)

Rules: `docs/product/features/scale-app.md` (AC-13, AC-27 to AC-28, AC-32 to AC-38, AC-35, slice 2: AC-39 to AC-44), `docs/adr/0006-scale-desktop-app.md` (Decisions 2, 5, 9, 10, 11). Sister file: `setup.md` (fields, tests, components and tokens; the same stack note applies: native HTML, shadcn names as the pattern). Texts are pt-BR; code and prose here are English.

Built against the intake mapping; pending scale-computer facts mark an **(assumption)** and are listed in "Open points".

## Window and tray (shared rules)

- **One window** ("Balança · SCVC Sistemas"), minimum 440 × 520 px, default 520 × 680 px, resizable, remembers size and position. Two tabs under the title, `role="tablist"`: **Status** (default after the first run) and **Configurações** (`setup.md`). `Ctrl+1` opens Status, `Ctrl+2` Configurações.
- **Closing the window (X, `Alt+F4`) only hides it**; the app keeps running in the tray (AC-37). The first time, a Windows notification says once: "O aplicativo continua funcionando aqui, na bandeja do Windows." Never again after that.
- **Start with Windows:** the app starts at logon **hidden in the tray**, with no window (AC-37), and reads at once. If it is not configured, the tray icon shows "Não configurado" and the window opens by itself **once** per start, on the setup.
- **One instance** (AC-38): starting it again, or clicking the Start-menu shortcut, shows and focuses the existing window; no second sender.
- **Language and formats:** pt-BR; dates `dd/mm/aaaa`, times `HH:mm` (seconds only in "Última leitura"), the computer's local time (Brasília). Counts use `tabular-nums`.

## Tray icon: states

The icon is the app's mark with a **badge shape in the corner**, so the state is not only a color (the badge also differs by shape, readable at 16 px and in the Windows high-contrast theme). The tooltip (on hover and for screen readers) is the state sentence plus one line of counts. States, from the most urgent:

| State | Badge | Tooltip (first line) | When |
|---|---|---|---|
| Parado | red circle with `X` | "Balança: envio parado — {motivo curto}" | key refused (401/403), scale missing (404), or the setup is invalid; reading continues, nothing is discarded (AC-27) |
| Não configurado | gray circle with `?` | "Balança: não configurado" | first run, setup not saved |
| Pausado | gray circle with two bars | "Balança: envio pausado" | the person chose "Pausar envio" |
| Atenção | amber triangle with `!` | "Balança: sem conexão com o sistema" / "…com o banco da balança" / "…{n} tickets com erro" | the link or the database is down, or there are errors in the list; tickets wait and are not lost |
| Enviando | blue circle with an up arrow | "Balança: enviando {n} tickets" | the queue is being sent; the arrow is static under reduced motion |
| Em dia | green circle with a check | "Balança: tudo em dia · último ticket às {HH:mm}" | nothing waiting, no errors |

If several apply, the most urgent wins (the order above). The tooltip's second line is the counts: "Aguardando: {n} · Com erro: {n}".

**Notifications.** The app shows a Windows notification **only** when it stops for a reason that needs a person: "Balança: envio parado. {motivo}. Abra o aplicativo para ver o que fazer." Once per cause and per start; never for a normal wait, an offline period, or a single ticket in error. Clicking it opens the window on Status.

## Tray menu

Right click (`Shift+F10` or the menu key on the focused icon):

```
Abrir
Configurações
Pausar envio        (becomes "Retomar envio" while paused)
─────────────
Sair
```

Left click and double click on the icon: **Abrir** (shows and focuses the window; a second click while it is open brings it to the front, it does not hide it). The menu header (disabled item) shows "Balança — {estado}". Items follow Windows menu conventions: sentence case, no icons, the default item "Abrir" in bold. `Pausar envio` only stops sending; **reading continues** and tickets queue (**assumption**, ADR Decision 10 names the item, not its effect); the pause survives a restart until "Retomar envio" (**assumption**).

### Sair (confirmation)

"Sair" (tray or the window's footer link) shows the window if hidden and opens an `AlertDialog` over it:

- Title: "Sair do aplicativo?"
- Text: "Os tickets não serão enviados enquanto o aplicativo estiver fechado." (AC-37). With items waiting, one more sentence: "Há {n} tickets na fila. Eles ficam guardados e saem quando o aplicativo abrir de novo." (one ticket: "Há 1 ticket na fila. Ele fica guardado e sai quando o aplicativo abrir de novo.")
- Buttons: `Cancelar` (`outline`, **initial focus**) and `Sair` (`destructive`). `Esc` = `Cancelar`.
- After `Sair` the app stops reading and sending, finishes the request in progress (up to 5 s), closes the queue cleanly and exits; the tray icon disappears.

## Status screen — purpose and layout

Show, in one glance, whether the tickets are reaching the system, what is waiting, what failed and what to do (US-3). The scale clerk should need no more than reading the top card.

```
+--------------------------------------------------+
| Balança · SCVC Sistemas                          |
| [ Status ] [ Configurações ]                     |
|--------------------------------------------------|
| (✔) Funcionando                                  |
|     Tudo em dia.                                 |
|     Último ticket enviado: 1520 · 14/10 14:30    |
|     Última leitura: 14:32:10                     |
|                          [ Pausar envio ]        |
|                                                  |
|  Aguardando envio      0   Com erro          0   |
|  Retidos (peso final)  1   Aguardando a balança 2 |
|  Ignorados            14   (incompletos)          |
|  (incompletos)             (produto 2)           |
|  Excluídos na balança  1                         |
|                                                  |
| [ Com erro (0) ][ Enviados ][ Ignorados e excluídos ] |
| ------------------------------------------------ |
|  Tudo em dia.                                    |
|                                                  |
|  Reenviar o ticket nº [ 1488 ] [ Reenviar ]      |
|--------------------------------------------------|
| v1.0.3 · Verificar atualização                   |
| [ Copiar diagnóstico ]      Sair do aplicativo   |
+--------------------------------------------------+
```

**Top card (state).** An `Alert` whose variant follows the state: `success` (Funcionando / Tudo em dia), `info` (Enviando), `warning` (Sem conexão…, Atenção), `destructive` (Envio parado), neutral (Pausado, Não configurado). Icon + title + one sentence "o que fazer" + the primary action of that state. It is the only element announced to screen readers when it changes (`role="status"`, polite; `role="alert"` only for "Envio parado").

| State (title) | Sentence under it | Action |
|---|---|---|
| Funcionando | "Tudo em dia." (nothing waiting, no errors, none held, AC-36), "Enviando {n} tickets…" while sending, or "{n} tickets retidos. Veja a lista abaixo." (`warning`) with one held and no error | `Pausar envio` |
| Sem conexão com o sistema | "Os tickets ficam guardados e serão enviados quando a conexão voltar. Confira a internet." (AC-25, AC-34) | `Tentar agora` (checks the link now; disabled while trying) |
| Sem conexão com o banco da balança | "Confira se o programa da balança está aberto." (AC-34) | `Tentar agora` |
| Erro ao ler o banco da balança (the database answers, but a read fails: a query error or a change-log series above the cap; `texts::CHANGE_LOG_FAILED`) | "Erro ao ler o histórico de alterações da balança. Os tickets continuam sendo enviados, mas uma exclusão na balança só será notada mais tarde. Use Copiar diagnóstico e chame o suporte." Never "Sem conexão": the connection works and "abra o programa da balança" would send the clerk to the wrong fix | `Tentar agora` |
| Envio parado: a chave de integração não foi aceita | "Confira em Configurações. O envio volta sozinho depois que você salvar." (AC-27) | `Abrir configurações` |
| Envio parado: a chave de integração não tem permissão (403 on a ticket send or on the scale's presence check) | "Peça ao dono da empresa uma chave com Balanças: Ver e Tickets: Criar, troque em Configurações e o envio volta sozinho." Labels as the system's key screen shows them | `Abrir configurações` |
| Envio parado: a balança não existe ou foi removida no sistema | "Confira o identificador em Configurações." (AC-27) | `Abrir configurações` |
| Envio parado: configuração inválida | the cause in plain words (ADR Decision 5) | `Abrir configurações` |
| Pausado por você | "Os tickets continuam sendo lidos e ficam guardados. Nada é enviado até você retomar." | `Retomar envio` |
| Não configurado | "Preencha as configurações para começar." | `Abrir configurações` |
| Muitos pedidos ao sistema (429) | "O sistema pediu para esperar. O envio volta sozinho em {tempo}." | none (shown as part of Funcionando with `warning`) |

**Counters** (a two-column definition list; the numbers are the AC-32 set, plus the ones deleted at the scale): "Aguardando envio" · "Com erro" · "Retidos (peso final)" (inbound tickets held by the final-weight check, AC-18a and AC-32a; **not an error**; opens the "Retidos" tab) · "Aguardando a balança (incompletos)" (tickets not finished at the scale, not an error, AC-12) · "Ignorados (produto 2)" (AC-13; **the product's name from the scale program is added once known: "Ignorados (produto 2 — {nome})", ADR Q-7; assumption: until SA-3, only "produto 2"**) · "Excluídos na balança" (sent tickets deleted at the scale whose alert is in the system; nothing is removed by the app; a ticket never sent and deleted is not counted, AC-36b and AC-57, ADR Q-8, AC-56; it opens the "Ignorados e excluídos" tab). AC-55: a ticket deleted at both sides is closed and not counted on this screen (user decision 2026-10-29). The first line also shows "Último ticket enviado: {código} · {dd/mm HH:mm}" (AC-32; "Nenhum ticket enviado ainda." before the first) and "Última leitura: {HH:mm:ss}" (with "Ainda não leu o banco." before the first cycle). A counter that is not zero and links to a list is a button (`Com erro` opens the "Com erro" tab).

**Lists (segmented tabs `role="tablist"`: "Com erro (n)", "Retidos (peso final)", "Enviados", "Ignorados e excluídos").** Newest first, 20 per page with `Mostrar mais`; the window scrolls, the header and footer stay.

| Tab | Row | Row actions |
|---|---|---|
| Com erro | "Ticket {código}" · "pesado em {dd/mm/aaaa HH:mm}" · the error text in full (AC-33; examples below) · when blocked, the time of the next automatic try | `Reenviar` · `Copiar` (copies "Ticket {código}: {erro}") |
| Retidos (peso final) | "Ticket {código}" · "pesado em {dd/mm/aaaa HH:mm}" · the warning in full: "o peso final não bate com o da balança (sistema {x} kg, balança {y} kg)." or "peso final negativo na balança ({y} kg)." · under it, in the muted style, "Não entra no sistema enquanto o peso não for igual ao da balança. Corrija o ticket na balança: o aplicativo confere de novo sozinho. Se ele não sair desta lista, use Reenviar o ticket nº."; when the system already has the ticket and it was changed at the scale, the first sentence is "O sistema continua com o que já recebeu deste ticket: a mudança só entra quando o peso for igual ao da balança."; or, with a discount above 0% that the app doesn't know, "A balança usa um desconto que o aplicativo ainda não conhece (código {id}). Antes de mudar o ticket, fale com o suporte." | `Copiar` (both sentences) |
| Enviados | "Ticket {código}" · "enviado às {dd/mm HH:mm}" · "Corrigido" when a later version was sent (not for the driver and the carrier filled in, #180) | `Reenviar` (AC-35) |
| Ignorados e excluídos | "Ticket {código}" · "Produto 2 — ignorado" or "Este ticket foi excluído na balança e continua no sistema. O alerta está na tela de tickets do sistema." (AC-56; only a sent ticket with the alert open: a ticket never sent and deleted is not listed, AC-36b and AC-57, and one removed in the system is closed and not listed, AC-55) · the weighing date | none (there is nothing to resend) |

Empty: "Com erro": "Nenhum ticket com erro." (plus "Tudo em dia." in the card when it is true); "Retidos": "Nenhum ticket retido."; "Enviados": "Nenhum ticket enviado ainda."; "Ignorados e excluídos": "Nenhum ticket ignorado ou excluído.".

**Error texts** (kept as the spec fixed them; the list shows them exactly): "Ticket {código}: o peso líquido não bate com bruto menos tara." · "Ticket {código}: tipo de ticket desconhecido ({valor})." · "Ticket {código}: o sistema recusou ({mensagem})." · "Ticket {código}: já está lançado no estoque. Peça para desfazer o lançamento no sistema e use Reenviar." · "Ticket {código}: foi removido do sistema e não pode ser recebido de novo." · "Ticket {código}: desconto {id} não é enviado." · "Ticket {código}: os descontos passam do peso líquido." A long text wraps; it is never truncated.

**Reenviar ticket nº.** A short form under the lists: `Input` "Reenviar o ticket nº" (the scale's ticket code) and the button `Reenviar`. Validation: required "Digite o número do ticket."; when the code is not found "Não encontramos o ticket {código} na balança."; when the ticket is skipped "O ticket {código} é do produto 2 e não é enviado."; when unfinished "O ticket {código} ainda não foi finalizado na balança.". Used for tickets older than the automatic window (ADR Q-9).

## Actions

| Action | Behavior | Maps to (provisional) |
|---|---|---|
| `Reenviar` (a row) | sends the ticket again **now**, as it is in the scale program, with a **new `event_id`** (AC-35); the button shows `Spinner` and "Reenviando…" and is disabled (all `Reenviar` buttons of the same ticket are disabled); result in the row: "Enviado." (`success`, the row moves to "Enviados") or the new error text; a ticket already in the queue is not duplicated: "Este ticket já está na fila." (AC-35). Focus stays on the row's button | `resend_ticket` |
| `Reenviar` (by number) | same, by code | `resend_ticket_by_code` |
| `Copiar` (a row) | copies the line; toast "Texto copiado." | clipboard |
| `Pausar envio` / `Retomar envio` | immediate, no confirmation (reversible); the state card changes; toast "Envio pausado." / "Envio retomado." | `set_paused` |
| `Tentar agora` | one immediate try of the link or the database; disabled while running | `check_now` |
| `Abrir configurações` | goes to the Configurações tab | none |
| `Copiar diagnóstico` | copies version, settings **without secrets**, queue counts and the last 50 activity lines (ADR Decision 9); toast "Diagnóstico copiado."; never contains the key, the password, names, documents or plates | `copy_diagnostic` |
| `Verificar atualização` | checks now (the app also checks once a day, ADR Q-3); result in place: "Você está na versão mais recente." / "Nova versão {v} encontrada." / "Não foi possível verificar agora. Tente de novo mais tarde." | `check_update` |
| `Sair do aplicativo` | the same as the tray's "Sair" (confirmation above) | `quit` |

**Update.** A signed package is downloaded by itself. When it is ready, an `Alert` `info` appears under the state card: "A versão {v} está pronta. O aplicativo reinicia sozinho quando não houver tickets na fila." with `Reiniciar agora`, which asks `AlertDialog` "Reiniciar agora?" ("Os tickets que estão na fila continuam guardados.", `Cancelar` / `Reiniciar`). A failed or unsigned update is refused, logged and shown as "Não foi possível instalar a atualização. O aplicativo continua na versão {v}." **(assumptions: the automatic restart when idle and the manual restart button; ADR Decision 11 says "installed when the queue is idle", not how it restarts).**

## States of the screen

| State | What the person sees |
|---|---|
| Loading (first paint) | `Skeleton` of the card and the counters for up to 300 ms (the data is local) |
| Ready | as in the layout |
| Empty | "Tudo em dia." and the last reading time (AC-36) |
| Offline / database down | the warning card and the sentence of its state; the lists still work; `Reenviar` queues the ticket and says "Na fila; vai sair quando a conexão voltar." |
| Error reading the app's own state | `Alert` `destructive` "Não foi possível ler o estado do aplicativo." + `Copiar diagnóstico`; the app keeps sending |
| Update ready / failed | as above |
| Many errors | the tab shows "Com erro (n)" with n up to 999+, 20 per page; a ticket in error never blocks the others (AC-28) |
| Long first backlog (first run, and once more when the app starts to read the driver and the carrier, #180) | the card says "Enviando {n} tickets…" with "{feitos} de {total}" in the counters (only "{feitos} enviados" the second time, when most don't go again) while the retroactive import runs, oldest first, after any ticket never sent; the screen stays usable |

## Duplicate submit, recovery and cancellation

- Every action button is disabled while its command runs; `Reenviar` is disabled per ticket; a repeated press is ignored by the command too.
- A command that fails (`resend_ticket` cannot reach the core) shows the row error "Não foi possível reenviar agora. Tente de novo." with `Copiar diagnóstico`.
- Nothing here deletes data: no action removes a ticket from the queue or from the system. `Pausar` and `Sair` are reversible; the queue is durable (AC-23, AC-31).
- Dialogs close with `Esc` or `Cancelar` with no side effect.

## Responsive (small window)

At 440 px: the counters go to one column (label left, number right), the tabs become four equal segments (the label wraps to two lines; `Retidos (peso final)` is shortened to "Retidos" and `Ignorados e excluídos` to "Ignorados", each with the full name as `aria-label`; if four segments do not fit at 440 px at 150% text size, they wrap to two rows of two), the row actions go under the text, and the footer stacks. The window never needs horizontal scroll, also at 200% zoom and with the Windows text-size scale up to 150%.

## Accessibility and keyboard (WCAG 2.2 AA)

- Landmarks: the title as `h1`, the tab content as `main`, the footer as `footer`; tabs follow the WAI-ARIA tabs pattern (arrows, `Home`/`End`; `Ctrl+1/2` between the two main tabs).
- Tab order: top tabs → state card action → counters that are buttons → list tabs → rows (`Reenviar`, `Copiar`) → "Reenviar o ticket nº" → footer. Visible focus 2 px, ≥ 3:1. Dialogs trap focus and return it to the opener; the initial focus is on the safe button.
- Only the state card is a live region; counters and lists do not announce each change (it would read every 10 seconds); the result of `Reenviar` is announced in the row (`role="status"`).
- Colors come from the system tokens: text ≥ 4.5:1 and icons/borders ≥ 3:1 in light, dark and Windows high contrast (`forced-colors`, badges keep their shape and text); no information by color alone (icons and words in every state; tray badges differ by shape).
- Targets ≥ 36 px (44 px for the primary buttons and dialog buttons); body text 14 px minimum; no timing limit on any text; reduced motion removes the spinner and the arrow animation.
- The error list text is selectable and copyable; long codes use `tabular-nums` and wrap.

## Acceptance criteria covered

AC-13 (product 2 counted, never an error), AC-25 and AC-34 (offline text and what to do), AC-27 (stopped states and their texts), AC-28 (a refused ticket does not block), AC-32 (state, last ticket, waiting, errors, ignored, incomplete, last read), AC-33 (error list newest first, copyable), AC-35 (Reenviar, new event id, not duplicated), AC-36 ("Tudo em dia."), AC-37 (tray at logon, close hides, Sair with the asked text), AC-38 (tray states, menu Abrir/Configurações/Sair, one instance), AC-43 and AC-44 (the texts of an edit refused), ADR Decision 10 (Pausar envio, Reenviar by number, Copiar diagnóstico) and Q-7, Q-8 (product 2 named), AC-55 to AC-57 (deleted at the scale shown and counted).

## Open points

1. **Menu.** The spec lists "Abrir, Configurações, Sair"; the ADR lists "Abrir, Pausar envio, Sair". Designed with all four ("Pausar envio" included). The engineer/architect confirm that "Pausar envio" stops sending only and persists across restarts (assumed).
2. **"Sair" in the window footer** is an addition: a tray icon can be hidden in the Windows overflow, and "Sair" would be hard to find. Remove it if the PO prefers the tray only.
3. **Cancelled or deleted tickets** (ADR Q-8): how the scale program marks them is unknown (pending facts), so the counter "Excluídos na balança" and the tab "Ignorados e excluídos" may show nothing for cancelled until the adapter reports them. The adapter must expose them (`Skipped`/`Cancelled` in `ScaleTicket` results); D2 confirms.
4. **Product 2's name** (Q-7) needs SA-3; until then "produto 2".
5. **Automatic restart after an update** and `Reiniciar agora` are assumptions (see Update).
6. **Windows notifications**: one on "Envio parado" per cause and start. Not asked by the spec; remove if the owners find it intrusive.
7. **First-run import progress** ("{feitos} de {total}") needs the core to expose the backlog size; D1/D3 confirm.
8. **Wording of the 429 state** is mine; the spec only says the app waits.

Engineer: Desktop Application Engineer A (D3). QA: desktop QA on a Windows 10 VM (ADR Decision 12): tray states, network off/on, API down, SQL down, sleep and resume, logoff/logon, update N → N+1, two Windows users, 125%/150% display scaling, Windows high contrast. Provisional command names are suggestions; D3 owns the real ones.

## Final-weight check, waiting notice, and presence text (#62 D2b)

- **Held is its own list, not an error.** A ticket held by AC-18a is counted in "Retidos (peso final)", never in "Com erro". The card does not say "Tudo em dia." while any ticket is held. The tray goes to **Atenção** with the first line "Balança: {n} tickets retidos" when nothing worse applies (an error, offline, or a source down wins), because a held ticket never leaves by itself: someone has to look at it. The second tooltip line stays "Aguardando: {n} · Com erro: {n}" (held is the first line only).
- **Nothing sends a held ticket as it is** (user, 2026-12-29, BAL-13; #179). The row has only `Copiar`, and "Reenviar o ticket nº" with its number answers with the row's problem. Fixed at the scale, it enters by itself. One that an older version sent anyway stays in "Enviados", with its `Reenviar`; one it left in the queue is held when the app starts, without the two weights in the text until the next read; a ticket that changes in the scale program is checked again.
- **Entry waiting for the final weight (AC-12, D2b):** under the counters, in the same style as the 20-day notice (`alert` icon, `warning`), only when the count is above zero: "1 ticket de entrada espera o peso final da balança há mais de 24 horas. Confira se ele foi encerrado no programa da balança." / "{n} tickets de entrada esperam o peso final da balança há mais de 24 horas. Confira se eles foram encerrados no programa da balança." The limit (24 h, `CLOSING_WARN_HOURS`) and the text are PROVISIONAL (Maestro; the spec has none). It is a notice, not an error: the ticket stays "Aguardando a balança" and the tray does not change.
- **Presence route not accepted (ADR 0008 amended):** "O sistema não aceitou os avisos de exclusão na balança: ele ainda não recebe esses avisos ou não encontrou esta balança. Confira o identificador em Configurações. O aplicativo tenta de novo a cada hora." Neutral on purpose: the same 404 means an older system or a removed scale. The name of the view is "Configurações" (plural), as everywhere else.
- **Driver and carrier not allowed yet (#180):** in the same place and style, while the scale's database doesn't let the app read the two: "O motorista e a transportadora ainda não são enviados: falta uma permissão no banco da balança. Fale com o suporte." It is a notice, not an error: the tickets go as before and the tray does not change. It goes away when the permission is given and the app starts again.

## Counts and plurals (follow-up of #62)

Every text with a ticket count uses the singular for exactly one and the plural otherwise, with a dot for thousands: "1 ticket", "1 ticket retido", "Enviando 1 ticket…", "2 tickets", "1.200 tickets retidos"; zero is plural ("0 tickets"). It applies to the card, the tray tooltip ("Balança: 1 ticket com erro", "Balança: enviando 1 ticket", "Balança: 1 ticket retido"), the Sair dialog (verb and pronoun agree: "Ele fica guardado e sai" / "Eles ficam guardados e saem"), and the notices under the counters.

## Read error of the scale's database (follow-up of #62)

- **Where it shows:** the top card (`warning`, title "Erro ao ler o banco da balança", the sentence above, `Tentar agora`); the tray tooltip "Balança: erro ao ler o banco da balança" (the connection failure stays "Balança: sem conexão com o banco da balança"); and `Copiar diagnóstico`, which adds the line "Erro de leitura: {texto}" ("-" when none). The text is fixed pt-BR from the app, with no data of the scale or secrets.
- **SQL read errors (pilot follow-up):** a ticket read the SQL Server answers with an error, or a query past 15 s, is a read error too, never "Sem conexão" (only a failed connection is). The sentence summarizes the SQL error by its number, quoting only the table or column name, never the rest of the message, which may carry ticket values:
  - 229: "O usuário do banco não tem permissão para ler a tabela {tabela}. Peça a quem cuida do banco para liberar leitura (SELECT)."
  - 230: "O usuário do banco não tem permissão para ler a coluna {coluna}. Peça a quem cuida do banco para liberar leitura (SELECT)."
  - 207 / 208: "A coluna {coluna}" / "A tabela {tabela}" + " não existe no banco da balança. Confira se este é o banco do programa da balança e chame o suporte."
  - Any other number: "Não foi possível ler o banco da balança (erro {n} do SQL Server). Use Copiar diagnóstico e chame o suporte."
  - Query timeout: "O banco da balança demorou demais para responder à leitura. A leitura tenta de novo em instantes."
  - No number: "Erro ao ler o banco da balança."
- **Why two states:** "Sem conexão" asks the clerk to open the scale program; a read error needs support, so it says so and tells that tickets keep flowing.
- **Recovery** is the support's (manual, with the app closed: `bj-source.md`); the user only sees the card and copies the diagnostic.
