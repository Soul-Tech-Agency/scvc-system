# A ticket enters only with the scale's own weight: the end of "Enviar mesmo assim" (backlog #179, number proposed)

**Status:** built (2026-12-30), waits for the next version of the scale program; no question for the owner · **Track:** Full (the weight is the producer's grain) · **Module:** the scale program (`desktop/scale-app`); the site changes nothing · **Company kinds:** grain merchant · **Input:** user, 2026-12-29 (BAL-13), and item 58 of the list of 2026-12-30 · **Completes:** [scale-app](scale-app.md), slices 1 and 2 (#62) · **Rules:** [Queue and answers](../../../desktop/scale-app/docs/queue.md), [Reading the scale's database](../../../desktop/scale-app/docs/bj-source.md)

All names and figures here are invented. 1 sc = 60 kg.

## Problem

Ticket 48213: net weight 30.000 kg, discounts of 1.500 kg, so 28.500 kg. Someone changed a discount at the scale, and the final weight there is 28.400 kg. The program holds the ticket, which is right. But next to it there is "Enviar mesmo assim": one click, without a question, and the site gets 28.500 kg. The producer has 100 kg (1,67 sc) that the scale doesn't show, and nobody on the site can tell.

## What he answered

| The rule he read (BAL-13) | His answer |
|---|---|
| A difference above 1 kg holds the ticket "até corrigir ou escolher 'Enviar mesmo assim'" | "Gostei, faz sentido, mas eu gostaria que estivesse sempre IGUAL a balança" |

**Reading taken.** He likes the hold and wants the weight always equal, so a button that lets another weight in has to go. He doesn't name the button; item 58 of the list he has now does ("O botão acaba: o peso precisa ser igual ao da balança"), under "vou seguir assim, se você não disser nada".

## What the program does

| | Installed at the scale (0.1.1) | In the code before this | With this spec |
|---|---|---|---|
| Difference that passes by itself | up to 1 kg, and a setting takes it from 0 to 100 kg | less than 1 gram, no setting (built) | the same |
| Bigger difference | held in "Retidos (peso final)" | the same | the same |
| "Enviar mesmo assim" on the row | sends | sends | doesn't exist |
| "Reenviar o ticket nº", typing the number of a held ticket | sends | sends | refuses |

Taking away only the button would leave the second door open: both go through the same code.

## What is held, and how it gets out

| At the scale | Way out |
|---|---|
| The final weight isn't the net weight less the discounts | fix the ticket at the scale: it enters by itself |
| The same discount typed twice | take one out at the scale |
| Final weight below zero | fix or cancel the ticket at the scale |
| A discount of a kind the program doesn't know (it knows five) | the scale is right, so nothing is fixed there: a new version of the program. Until then the load can be typed on the site ("Novo ticket manual"), and the scale's ticket, when it comes with the same plate, direction and day, waits as "Possível duplicado" |

Not held, as today: an exit (it has no discounts), a ticket whose final weight is still empty ("Aguardando a balança"), and one weighed before the exact weight was installed, which keeps the 1 kg.

## User stories

- **US-1** As the owner, I want no way to let in a weight that isn't the scale's, so that the producer's balance is the paper's.
- **US-2** As the scale operator, I want to read what to fix, so that the truck's ticket enters without calling anyone.

## Acceptance criteria

- **AC-1** Given 48213, then it isn't sent. "Retidos (peso final)" shows today's sentence, "Ticket 48213: o peso final não bate com o da balança (sistema 28500 kg, balança 28400 kg).", and under it "Não entra no sistema enquanto o peso não for igual ao da balança. Corrija o ticket na balança: o aplicativo confere de novo sozinho. Se ele não sair desta lista, use Reenviar o ticket nº." The only button is "Copiar".
- **AC-2** Given 48213 typed in "Reenviar o ticket nº", then it is refused with the first sentence of AC-1, and nothing goes to the queue.
- **AC-3** Given the ticket is fixed at the scale, then within 5 minutes with the internet working, and without anyone pressing anything, it enters with 28.400 kg and leaves "Retidos". One weighed more than 30 days ago may not be read by itself: "Reenviar o ticket nº" sends it, now that the weights are equal.
- **AC-4** Given a ticket the site already has, sent anyway by an older version, then nothing changes: it isn't held again, it stays in "Enviados", and its "Reenviar" works as today. If it changes at the scale, AC-1 holds for the new content, and the second sentence starts with "O sistema continua com o que já recebeu deste ticket: a mudança só entra quando o peso for igual ao da balança." (a driver or carrier that only starts to be read isn't a change: #180, AC-4).
- **AC-5** Given a ticket sent anyway that was still waiting for the internet when the new version started, then it never leaves: it is in "Retidos" from the start, and the next read adds the two weights, as in AC-1.
- **AC-6** Given a discount the program doesn't know, then the second sentence is another one, so that nobody changes a right ticket to make it pass: "A balança usa um desconto que o aplicativo ainda não conhece (código 6). Antes de mudar o ticket, fale com o suporte."
- **AC-7** Given any ticket held, then, as today, the icon by the clock stays in "Atenção", the count is on the screen, and "Tudo em dia." never shows.

## Who does what, and the scale on the old version

| Side | Part |
|---|---|
| Scale program | everything |
| Site | nothing. The scale's final weight isn't sent, so the site can't refuse a ticket sent anyway, nor say which ones were |

While the scale runs 0.1.1, the button and the 1 kg are there, and only asking people not to press it avoids it. The program updates itself: it looks 2 minutes after starting and every 24 hours, and installs when nothing waits in the queue, or on "Reiniciar agora". The site and the program can go out in any order. Going back to an older version brings the button back and loses nothing.

**One version, not two:** the exact weight was never published, so it goes out together with this, and with [ticket-driver-carrier](ticket-driver-carrier.md) (#180) if that is ready. After the big publication: only then does the site hold a ticket typed by hand and its copy from the scale (last line of "What is held"). If the answer to question 88 is yes, the new address for updates goes in the same version.

## Notes for the Architect

- `crates/core/src/engine.rs`: in `SourceRead::Held` (`:594`) the `if manual` block goes; the call for content already sent (`:615`) has to pass `manual` on, or "Reenviar" on a ticket of AC-4 would answer that it wasn't found; `can_resend` (`:228`) is false for `ListKind::Held`. `resend` and `resend_code` need nothing else.
- `crates/core/src/store.rs`: `held_passes` (`:588`) looks only at `last_sent_fp`, and `override_hold` goes. The column `held_override_fp` stays in the local file: an older version reads it, and the start of this one takes out of the queue what it marks (AC-5).
- AC-6 comes from the note `DiscountNotSent`, which the held ticket already carries, but only when that discount is above 0%: the note comes for 0% too (`crates/source-bj/src/mapping.rs:157`). `app/ui/src/status.ts:434-474` loses the two texts and the label of the button.
- Docs in the same change: `scale-app.md` AC-18a and SA-13; `queue.md:48,50,52`; `design/status.md:112,191,195`, which closes both open points; `bj-source.md:55`.
- The Windows jobs don't run by themselves (CI is manual since 2026-12-03): start them before the tag, and tell the owner the result. A tag asks for two approvals ([release](../../../desktop/scale-app/docs/release.md)).

## Slices (each at most a day; no migration)

| # | What goes live | Module | Depends on |
|---|---|---|---|
| 1 | The end of the button and of the send by number, with the new texts (AC-1 to AC-7) | `desktop/scale-app` | nothing |

It reaches the scale only when the owner approves a new version of the program.

**Out of scope:** showing on the site what is held at the scale (today only that computer shows it); finding the tickets already sent anyway (the program still keeps which ones, so a list is possible if he asks); comparing the weight of an exit.
