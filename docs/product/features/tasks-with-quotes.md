# Tasks with quotes, files, steps and one timeline

**Status:** the three questions were answered by the user on 2026-12-24, all as recommended; the screen, its texts and rules were approved by the user on the same day (`docs/delivery/decisions.md`, "Three approvals"). Ready for code, S1 first. · **Backlog:** #147 · **Request:** item 5 of [improvement-round-2026-12-24](improvement-round-2026-12-24.md) · **Changes:** [tasks-and-routines](tasks-and-routines.md) (#35), [purchase-requests-and-quotes](purchase-requests-and-quotes.md) (#40) · **Modules:** `tasks`, `procurement`, `shared_kernel` (office files), `data_export`, `app`; `finance` is reused, with one new public query for AC-14c · **Company kinds:** `Farm`, `GrainMerchant` · **Track:** Full (migrations, prices, permissions)

How it is built: [ADR 0054](../../adr/0054-tasks-linked-to-purchase-requests.md) . The module docs change with the code of each slice.

Labels: **[confirmed]** the user asked for it or approved it · **[proposal]** the product owner's reading, stands if the user approves the design and does not change it · **[decided]** a question the user answered on 2026-12-24.

## Problem

Of the 4 tasks registered so far in real use, 3 are quotations. Their description is empty, and the quotes are free text inside an observation: a model, a list of shop links, a price beside each, sometimes the freight. Nothing can be compared, summed or attached, and the purchase is typed again somewhere else. A full purchase request module already exists, and the task does not know it.

## Decisions

| # | Topic | Rule | Label |
|---|---|---|---|
| 1 | One quotes model | the task shows `procurement`'s quotes. A quote made in a task is a quote of a purchase request linked to that task, and the same request is in Comercial > Compras > Pedidos de compra | [confirmed] |
| 2 | Item to buy | one purchase request is one need ("Câmera externa, 8 unidades"). Different models that meet the same need are quotes of the same request, each with its model. Two things that will both be bought are two items in the same task | [proposal] |
| 3 | Fields of a quote | store, link, product or model, quantity (the item's, unless the quote says another), unit price, labor (optional, as today), freight, note, files. Total = quantity × (product + labor) + freight, never typed | [confirmed]; the default quantity is a [proposal] |
| 4 | Lowest and chosen | quotes are compared inside the same model: the lowest of each model is marked when it has two quotes or more (Maestro, 2026-12-24); one quote can be marked "Escolhida", with an optional reason. The mark commits nothing and can be moved or taken off | [confirmed] |
| 5 | From the quote to the purchase | "Transformar em compra" on the chosen quote opens today's purchase step already filled. If the company requires approval, it asks for the approval instead. Then "Lançar despesa" opens today's form already filled | [confirmed] |
| 6 | Reason at the purchase | today's rule stays: buying above the lowest total needs a reason. The lowest here is the item's, any model, because it is what makes the purchase cost more (the Maestro's reading of the rule the user approved; it stands unless the user says otherwise). The one typed at the mark is reused; if it was left empty, the purchase asks for it | [decided] Q-2 |
| 7 | Who sees prices in a task | who has `quote:read`, and the responsible in their own task, who also adds and corrects quotes there; buying still needs the permission. So whoever can edit a task can open its prices to someone by naming them a responsible; the user was told and accepted it | [decided] Q-1 |
| 8 | Files | on the task, and on each quote: PDF, photo, Word and Excel. A photo and a PDF open for viewing; Word and Excel are downloaded | [confirmed]; office files only downloaded: [decided] Q-3 |
| 9 | Steps | a simple list with progress ("2 de 5"). Open steps do not block concluding: the screen says how many are left | [proposal] |
| 10 | Timeline | comments, observations, files and status changes in one list, newest first, with author and time. A comment has text only, no situation | [confirmed] |
| 11 | Fix a comment | its author can correct the text, and it shows "Editado". Nobody deletes one, as with observations | [proposal] |
| 12 | Create with a title | only the title is required. The responsible is whoever creates it, the priority is Média, and the area may stay empty ("Sem área") until someone completes it | [confirmed]; the defaults are a [proposal] |
| 13 | Links | a pasted `http` or `https` address is clickable in the description, notes, comments and observations, and opens in another tab. The system never opens the address itself | [confirmed] |
| 14 | Notice | inside the system only. "Nova" until the responsible opens the task; "Vence hoje" and "Atrasada" from the deadline. A count on Minhas tarefas, the entry every member has (AC-30 says Tarefas); the new ones in the bell, with a toast and the sound (BAL-52, user, 2026-12-29); and lines on top of that page for the deadlines. The lines stay out of Resumo: the user removed its "Avisos" block on 2026-12-26. It reverses Q-3 (a) of [tasks-employees](tasks-employees.md) | [confirmed]; the place is a [proposal] |
| 15 | What exists | tasks and observations stay as they are. Quotes typed as text in an observation are not converted | [confirmed] |

## User stories

- As who takes care of a purchase, I want to put each store's price, freight and link in the task, so that I compare totals and not text.
- As an owner, I want to see the lowest total and which one was chosen and why, so that I decide in a glance.
- As the buyer, I want to turn the chosen quote into the purchase and then into the account to pay, so that I type nothing twice.
- As a responsible on the phone, I want to photograph something straight into the task, so that it isn't lost in a chat.
- As a responsible, I want to know that a task was given to me or is due, so that I don't depend on someone telling me.
- As a manager, I want one timeline, so that I understand the task without opening five screens.

## Slices

| Slice | Delivers | Needs |
|---|---|---|
| S1 | quotes in the task, comparison, "Escolhida", from quote to purchase and expense; clickable links | the approved design |
| S2 | files on the task and on the quotes, the camera on the phone | the upload in parts (#81) on `main` |
| S3 | comments, steps, the timeline | — |
| S4 | creating with only a title, the notice | — |

S1 with S2 closes the acceptance example of the request.

## Acceptance criteria

Fictitious data. Today is 24/12/2026. Ana can see and register quotes and buy; João is a responsible with no permission.

### S1: quotes

- **AC-1** Given the task "Cotação das câmeras", when Ana taps "Adicionar cotação" for the first time, then the item comes filled with the task's title, she can change it, and she informs the quantity and the unit. Who asked is her own name, as the request's form does. Saving the first quote creates the purchase request linked to the task, with its own number, in one step: if anything is refused, neither is created. If the answer never comes, the screen reloads the task's items before it lets her send again.
- **AC-2** Given the item "Câmera externa", 8 unidades, and a quote of Loja A with the model "Modelo 1", R$ 250,00 each and R$ 80,00 of freight, then the total is R$ 2.080,00.
- **AC-3** Given a quote for a kit, when Ana informs quantity 2 on that quote at R$ 900,00 with no freight, then its total is R$ 1.800,00, and the item stays 8 unidades.
- **AC-4** Given 7 quotes in 2 models, then the list is ordered by total, the lowest shows "Menor preço", each other one shows how much more it costs, a tie marks every tied one. **The comparison is inside the model:** with a model in the filter, only its quotes are compared; with "Todos os modelos", the lowest of each model is marked "Menor preço do modelo" and each other one shows how much more it costs than the lowest of its own model. A model with one quote has no mark. Quotes without a model are compared among themselves. With a single model, the mark is "Menor preço".
- **AC-5** Given a link that is not `http` or `https`, or that carries a user and password, then 422 `invalid` on `link` ("Cole um endereço que comece com http:// ou https://."). A valid one opens in another tab.
- **AC-6** Given a negative freight, then 422 on `freight` ("O frete não pode ser negativo."). A quote registered before this release has no freight, link, model or note, and its total does not change.
- **AC-7** Given a quote marked "Escolhida", when Ana marks another, then only the new one is marked. Removing the marked quote, or changing its store or its total, takes the mark off, and the screen says to choose again. None of this changes the request's status.
- **AC-8** Given a company without approval, when Ana taps "Transformar em compra" on the chosen quote, then the purchase opens with the store, the total and the reason filled, she confirms the date and who bought, and the request is Comprado.
- **AC-9** Given a chosen quote above the lowest and no reason, then the purchase asks "Informe por que não escolheu o menor preço.", as today. The lowest is the item's, any model: buying the cheapest of a dearer model also asks, and the screen names the cheaper quote (store, model and total), so the question is not a surprise.
- **AC-10** Given a company that requires approval, then the button is "Enviar para aprovação" and the request becomes Aguardando aprovação; after the approval, "Marcar compra" is offered. Rules, notices and errors are those of [choosing and buying](../../../backend/crates/procurement/docs/choosing-and-buying.md).
- **AC-11** Given the bought request, when a member who may register an account to pay taps "Lançar despesa", then the form opens with the description (number, quantity, item and model), the total with freight, the date and the store in the supplier's search. Once saved, the task shows the expense's state (AC-14c) with the link to the account.
- **AC-12** Given an item to buy, then it is also in Pedidos de compra with "Da tarefa nº {n}", and a change made on one screen shows on the other.
- **AC-13** Given a task that is concluded or canceled while an item is not bought, then the purchase request stays as it is, and the confirmation says so.
- **AC-14** Given João, a responsible without `quote:read`, then in his own task he sees, adds and corrects quotes and marks the chosen one, and does not remove, approve, buy or record the expense. In a task that is not his, and in the list of Pedidos de compra, he sees no price. When he stops being a responsible, the access ends.
- **AC-14a** Given João was named a responsible by someone with `task:update`, or by linking his account to an employee who is a responsible, then the audit has who did it and when. Through the assistant he sees the same prices as on the screen, and no others.
- **AC-14b** Given João without the purchase permissions, then a task takes at most 20 items to buy from him, and an item at most 30 quotes. Who has the permissions has no limit, as today.
- **AC-14c** Given a recorded expense, then the task and Pedidos de compra show "Despesa lançada: {valor}" while nothing was paid, "Pago em parte" when part was, and "Pago: {valor}" only when the account is fully paid. What was not charged does not count as paid; what was settled in a troca does. An expense undone keeps "Despesa desfeita". The state is read from the account each time.
- **AC-15** Given a task of another company, then linking a request to it answers 404 `not_found` for who may open tasks, and 403 `forbidden` for who may not.

### S2: files

- **AC-16** Given a task, then who can open it sees its files, and its responsibles and who has `task:update` send PDF, photo (JPG, PNG, WEBP; a HEIC becomes JPEG on the device, #119), DOCX and XLSX, up to 20 files. Sizes are those of the [file storage](file-storage.md): photo 10 MB, the others 20 MB.
- **AC-17** Given a quote, then up to 5 files of the same kinds go on it, and who sees the quote sees them.
- **AC-18** Given a file with macros (DOCM, XLSM), an old format (DOC, XLS) or another type renamed to one of the accepted, then it is refused by its content, with "Envie PDF, foto (JPG, PNG ou WEBP), Word (DOCX) ou Excel (XLSX).". A hostile file (one that expands without limit, or with too many or repeated entries) is refused with the same text, and nothing is stored.
- **AC-19** Given a photo or a PDF, then "Ver" shows it; a Word or Excel file offers only "Baixar". The list shows the name the file had.
- **AC-20** Given a phone, then "Tirar foto" opens the camera, and the photo goes to the task without its location.
- **AC-21** Given a file removed by who sent it or by who has `task:update` (`quote:update` on a quote), then it leaves for good, and from S3 on the timeline keeps "{nome} removeu um arquivo" for a task's file. Who sent it needs to still be able to open the task; after the quote is sent for approval or bought, only `quote:update` removes its files. Who registered a quote also sends files to it with `quote:create`, and removes his own under the same limits (user, 2026-12-26). Sending the same file again to the same place does not repeat it.
- **AC-22** Given an upload that fails, then the other files stay and that one offers "Reenviar".

### S3: comments, steps, timeline

- **AC-23** Given a responsible or a member with `task:update`, when he writes a comment, then it enters the timeline with name and time, with no situation asked.
- **AC-24** Given a comment, then only its author corrects it, while he can still open the task, it shows "Editado", and the audit keeps both texts.
- **AC-25** Given 5 steps with 2 done, then the task shows "2 de 5". A responsible adds and ticks steps; renaming, reordering and removing need `task:update` or being the requester, while he can open the task.
- **AC-26** Given open steps, when the task is concluded, then the confirmation says "Faltam 3 passos." and allows it.
- **AC-27** Given the timeline, then comments, observations, files and status changes come together, newest first, 30 per page, and observations keep their situation, photos and link.
- **AC-28** Given a task created before this release, then its timeline has its observations, its creation without an author and, when concluded, the conclusion's date. Status changes made before are not shown, and the screen does not invent them.

### S4: quick creation and notice

- **AC-29** Given a member with `task:create`, when he saves only the title, then the task exists, he is its responsible, its priority is Média, and its area shows "Sem área". The month's summary has a "Sem área" line while there is one, and it opens those tasks.
- **AC-30** Given João was made responsible by someone else, then he sees "Nova" and the count on Tarefas until he opens the task. A task he gave himself is never "Nova".
- **AC-31** Given his open task due today or late, then the count includes it until it is concluded, canceled or its deadline changes. A task counts once, even if it is new and late.
- **AC-32** Given the release, then no task that already existed shows as "Nova".
- **AC-33** Given an employee without login, then nobody is told, and the form keeps saying so, as today.

### All

Each slice proves AC-34 to AC-36 for what it adds.

- **AC-34** Every write is audited, with comments, steps, notes, models, links and file names as personal fields. The export gains the comments, steps, status changes, the task's files and the quote's new fields and files; the company purge deletes them all.
- **AC-35** The assistant reads and writes the new fields under the same permissions, with preview and confirmation; files' content stays closed to it.
- **AC-36** The screens work at 360 px, by keyboard and with a screen reader; "Menor preço" and "Escolhida" never depend on color alone.

**Closing example:** "Cotação das câmeras" gets 7 links in 2 models, the lowest total is marked, one is chosen, the store's PDF is attached to it, and it becomes a purchase and an account to pay, with no price typed in a free text.

## Out of scope

- Reading price, name or photo from a link: the system never opens the address.
- Asking the stores for a quote, comparing price history, a quote with several items.
- WhatsApp, e-mail or phone notifications of a task; a notification center.
- Converting quotes typed in old observations.
- Videos straight on the task: they stay on observations.
- Mentions, replies and reactions in comments; a responsible or deadline per step.

## Contradictions found

| Between | Reading taken |
|---|---|
| the request ("optional reason") and procurement AC-8 (reason required above the lowest) | optional at the mark, required at the purchase (Q-2, decided) |
| the request (a responsible fills in quotes) and procurement AC-17 (no price without `quote:read`) | an exception for the person's own task only (Q-1, decided) |
| the request (preview of attachments) and the file storage rule that the server never processes a document | photo and PDF are viewed on the device; office files are downloaded (Q-3, decided) |
| #35 (area and responsible required) and "create with only a title" | the area becomes optional, the responsible defaults to who creates |
| #35 "Out of scope: comment threads" and Pending 2 (no messages) | reversed by the request, comments without threads and the notice inside the system |

## Approved by the user with the screen (2026-12-24)

1. The expense's state in words, on both screens (AC-14c, from the Maestro).
2. The mark falls when the chosen quote's store or total changes (AC-7), from the security review.
3. The limits for who has no purchase permission (AC-14b), from the security review.

The user was also told: with item 1, who sees the prices also sees that word, without access to the accounts; and linking an account to an employee who is a responsible also opens that task's prices, as ADR 0021 already makes that person a responsible.

## Questions answered by the user (2026-12-24)

All three as recommended, option (a).

1. **Q-1. Can the responsible of a task see and add prices in that task, even without the purchase permission?** (a) yes, only in their own tasks, and buying still needs the permission (recommended: it is what already happens today in the observations); (b) no, only who has the permission sees prices.
2. **Q-2. When the choice isn't the cheapest, must the person say why?** (a) optional when choosing, required when buying, as it is today in Pedidos de compra (recommended); (b) always optional.
3. **Q-3. Can Word and Excel files be only downloaded, without opening inside the system?** (a) yes, photos and PDF open in the system (recommended: opening them would need an outside service or a heavy converter); (b) no, they must open too.

## Texts

The new texts, for approval with the design, are in [the screen spec](../../../frontend/docs/design/screens/tasks/task-with-quotes.md#new-texts).
