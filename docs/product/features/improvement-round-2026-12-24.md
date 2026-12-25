# SCVC Sistemas: improvement round of 2026-12-24

You are the Maestro of `Soul-Tech-Agency/scvc-system`. Below is a set of changes requested by the user on 2026-12-24. Turn them into tasks for the agents, following `CLAUDE.md` and `docs/ops/delivery-and-resources.md`.

The facts about the code were checked on `main` at `3d4a4e2` (2026-12-24). Check them again if `main` has moved.

## Ground rules

- Talk to the user in Brazilian Portuguese, in short messages. Screen texts are in pt-BR; code and docs are in English.
- Record each decision below in `docs/delivery/decisions.md` (date 2026-12-24) and update the module docs in the same change. Where it reverses an earlier decision, say which one.
- **No data is lost.** Removing a screen never drops a table, a column, or a record. Anything that drops or narrows the database needs the user's explicit approval first.
- Production recalculations, data corrections, and deploys wait for the user's "pode aplicar".
- The repository is public: no real names, documents, card numbers, prices, or supplier links in specs, fixtures, or commits.
- Items marked **[default]** were a reading of the request; the user confirmed them all on 2026-12-24.
- Do only what is asked here. Put other ideas in the report, not in the code.

## Order of delivery

| Batch | Items | Why here |
|---|---|---|
| 1 | 1 Observações bug, 2 screen removals, 3 remembered filters, 9 shortcut to Claude | small, visible at once |
| 2 | 4 cards and bills | money: Full track |
| 3 | 5 tasks, 6 time clock on the phone | daily work of the farm |
| 4 | 7 designed document templates | extends #87 |
| 5 | 8 app-style layout | approve a pilot first, then roll out |

Each batch goes out on its own. Don't hold a finished batch for the next one. The design pilot of item 8 may start in parallel with batch 1, so that new screens in batches 2 to 4 are born in the approved style.

---

## 1. Bug: "Observações" shows "Requisição inválida."

**Symptom:** `/tarefas/observacoes` fails as soon as it opens, with the default filter "Últimos 7 dias".

**Cause (confirmed):** `frontend/src/features/tasks/components/observations-page.tsx:159` uses `period.apiParams(today)`, which sends `from` and `to` as timestamps (`2026-12-18T00:00:00.000-03:00`). `GET /observations` expects plain dates and answers 400. The same API call with `2026-12-18` works.

**Fix:** use `periodDateParams(period.value, today)`, as `tasks-page.tsx` does.

**Accept when:**
- The page opens with the default filter, and every period option works, "Personalizado" included.
- A test asserts that the request sends `YYYY-MM-DD`. The existing tests let this through, so also check that the mock API rejects a timestamp on a `date` parameter.
- Every other caller of `apiParams`/`periodApiParams` was checked against `openapi.json`: only routes whose `from`/`to` are `date-time` may use it.

## 2. Remove screens that are no longer useful

Remove the menu entry, the page, and every link to it, for both company kinds. An old address redirects to the closest living screen instead of a 404. Keep the data, the export, and any backend read that something else uses.

| Remove | Path | Take care of |
|---|---|---|
| The whole **Secagem** menu group (Turnos, Custo da secagem, Secadores e silos) | `/secagem/*` | See the note below |
| **Capacidade de recebimento** | `/comercial/capacidade-de-recebimento` | Also remove the "Ver capacidade de recebimento" button on Tickets. The editable dashboard ("Meu painel", #80) replaces it: keep the backend calculation and the settings its cards use. Release this removal together with or after #80, never before |
| **Posição da safra** | `/comercial/posicao-da-safra` | "Fechamento de safra" is reached only through this screen. Move its entry to Estoque > Safras (list and detail) **before** removing it. Links from stock movements to a closing must keep working. **Changed (user, 2026-12-24):** it leaves only the grain merchant; the farm keeps it until "Produzido", "A vender" and "Saldo na cerealista" exist on another screen |
| **Padrões de classificação** | `/comercial/padroes-de-classificacao` | Remove only the registry screen. The quality items on each sale contract stay as they are, typed on the contract. Contracts already registered don't change. New contracts stop copying a standard the user can no longer see or edit **[default]** |
| **Resumo por categoria** | `/financeiro/resumo-por-categoria` | The categories themselves stay |
| **Relatório de gastos** (and its print page) | `/financeiro/relatorio-de-gastos` | — |

**Note on Secagem [default]:** the request is to remove the drying *screens* (log, cost, dryers, silos). The **drying and cleaning fee** charged to producers, the service contracts that include drying, and the moisture mark on scale discounts are billing rules and stay. This reverses the part of directive R6 (2026-11-26/27) that kept the `drying` module visible; #98 (fee table) stays, without its "drying margin" part.

**Accept when:** no menu entry, button, breadcrumb, dashboard link, or search result leads to a removed screen; permissions that only served those screens no longer show in the permissions matrix; harvest closing works end to end from Safras; existing exports are unchanged.

## 3. Lists remember the last filter

**Request:** if Saldos was left on category "Grãos", it must still be on "Grãos" after a reload, and when coming back later.

**Today:** filters live only in the URL, so opening the screen from the menu starts from zero.

**Behaviour:**
- Applies to **every** list with filters, through one shared solution in `lib/list-params` / `lib/period`, not screen by screen.
- Remembered per user, per company, and per screen, on that device **[default]**.
- Remembers filters, the period, and page size. Does not remember the search text or the page number.
- A relative period is saved as the choice ("Últimos 7 dias"), never as fixed dates. "Personalizado" keeps its dates.
- A link that already carries filters in the URL wins, and does not overwrite what was saved until the user changes a filter.
- "Limpar filtros" also clears what was saved.
- A saved value that no longer exists (a removed product, a harvest) is dropped silently, never an error.
- The active filters are always visible, so nobody mistakes a filtered list for the full one.
- `conventions.test.ts` allows `localStorage` in only two files today: extend that rule on purpose for the new shared file. Store ids and options only, never names or documents. Clear them on logout.

**Accept when:** Saldos filtered by "Grãos" stays that way after a reload, after leaving by the menu and returning, and after closing and reopening the browser; another user or company on the same device does not get that filter.

## 4. Credit and debit cards (Contas e caixa, Contas a pagar, Contas a receber)

**Request:** register credit and debit cards, and have an entry follow reality: "se eu passei no crédito, a conta já foi paga, agora o valor fica pendente na fatura."

**Today:** a `Card` account kind exists (ADR 0025 S2) as an ordinary account with a negative balance. It has no bill, closing day, or due day (backlog #47). The "Expenses" section of `purchase-requests-and-quotes.md` already records related user decisions about cards: read it first and reconcile.

**Card registry** (inside Contas e caixa):

| Field | Credit | Debit |
|---|---|---|
| Name, brand, last 4 digits | yes | yes |
| Bank account | the account that pays the bill | the account the money leaves |
| Closing day, due day | required | — |
| Limit | optional | — |

Never store the full number, the CVV, or the expiry date.

**Rules:**
- **Debit:** paying with it is paying from its bank account, on the same day. The entry shows which card was used. No separate balance.
- **Credit, paying an account:** the original account becomes "Paga", with the mark "Com {nome}" (proposed text). No money leaves the bank. The amount enters the card's open bill.
- **Which bill:** by the purchase date and the closing day. The user can move a purchase to the next bill, because banks differ by a day.
- **Installments:** a purchase in N installments puts one in each of the next N bills; the cents left over go on the first.
- **The bill (fatura):** states Aberta, Fechada, Paga, Parcialmente paga, Vencida. Contas a pagar shows one line per bill, with its due date and the list of purchases inside it.
- **Paying the bill** takes the money from the bank account. It is a transfer of debt, **not a new expense**: the expense counts once, on the original purchase, with its own category.
- Interest, annual fee, and IOF can be added to a bill, each with a category. A refund or reversal is a credit on the bill.
- **Contas a receber:** the same registry is available, and the screen stays consistent **[default: receiving on a customer's card through a card machine, with fees and days to receive, is not in this round; ask the user if they need it]**.
- A purchase in a closed month follows the period-close rules. A card shared between two linked companies follows ADR 0025.
- Money stays append-only: a correction is a reversal plus a new entry.

**Existing card accounts:** propose how each becomes a credit card with bills, as a preview, without changing any balance. Apply only after "pode aplicar".

**Accept when (example):** card closes on day 25, due on day 5. On 20/01 an account of R$ 1.200,00 is paid on it in 3 installments. The account shows as paid; the bank balance does not move; the bills due 05/02, 05/03, and 05/04 each hold R$ 400,00. Paying the first takes R$ 400,00 from the bank. Total expense over the whole period: R$ 1.200,00, once.

## 5. Tasks that are really useful

**Evidence from real use at the farm:** of the 4 tasks registered so far, 3 are quotations. Their description is empty, and the quotes were typed as free text inside an observation: product model, a list of shop links, a price beside each, sometimes freight. Nothing can be compared, summed, or attached to the task.

**What exists:** photos and videos only on *observations*; and a full purchase request module (`procurement`) with quotes per store, choice, approval, and the resulting expense. The task and the purchase request don't know about each other.

**Build:**
1. **Quotes in the task.** A "Cotações" section: store, link, product or model, quantity, unit price, freight, total calculated, note, attachment. Lowest total highlighted; one is marked "Escolhida", with an optional reason. **Reuse `procurement`'s quotes** (a task linked to a purchase request) instead of a second quotes model; the Software Architect decides how.
2. **From quote to purchase.** "Transformar em compra" on the chosen quote takes it to the purchase request, and from there to the account to pay, without typing again.
3. **Attachments on the task itself:** PDF, photos, and common office files (quotes, manuals, invoices), with preview and download. Reuse the shared file storage and its limits and security rules.
4. **Checklist** of simple steps, with progress ("2 de 5").
5. **One timeline** in the task: comments, observations, attachments, and status changes, in order, with author and time. A comment no longer needs a "situação".
6. **Faster to use:** create with only a title, then complete it; pasted links are clickable; from the phone, take a photo straight into the task.
7. **Reminder** to the responsible person when a task is assigned and when it is due **[default: a notice inside the system; WhatsApp only if the user asks]**.

Start with a product-owner spec and one design of the task screen, to be approved by the user before the code. Existing tasks and observations stay as they are.

**Accept when:** a "Cotação das câmeras" task with 7 links in 2 models can be filled in, compared, decided, and turned into a purchase, with the store's PDF attached, without writing prices in a free-text field.

## 6. Employees punch the clock on their own phone

**It already exists:** "Meu ponto" (`/meu-ponto`) has a "Registrar ponto" button designed for the phone, using the server's time. The employee needs an account (phone and WhatsApp code are enough, no e-mail) and that account linked in Funcionários > the employee > "Acesso ao sistema".

**Do:**
1. Test the whole path on a real phone, in production-like conditions: sign-up by WhatsApp, membership, link, login, punch, own month, and the manager's view. Fix what fails.
2. Make the set-up simple: from the employee's page, "Convidar para bater o ponto" sends the link by WhatsApp and shows where they stopped (Convidado, Cadastrado, Pronto para bater ponto).
3. An employee with no other permission lands directly on "Registrar ponto" and sees only what is theirs.
4. Make it installable on the phone's home screen (with item 8).
5. Location and photo at the punch stay out **[default]**. The photo with face check is already specified as slice 2 of `time-clock.md` and depends on a provider and on consent (LGPD).

Give the user a half-page guide in Portuguese to send to employees.

## 7. Contract templates with a real visual design

**Request:** the user likes the contracts area, but imagined a well-designed template: the document's look ready, dynamic fields inside it, editable by them, and easy to ask Claude "put an image here, add the logo", with the PDF as the result.

**Today (#87):** the editor accepts only headings, paragraphs, bold, italic, underline, alignment, lists, variables, and signatures. No logo, image, color, or table (M-3). The assistant can't reach the templates: all `printable_forms_*` operations are `closed`.

**Build, on top of the same "Documento" templates, versions, and variables:**
1. **Header** with logo, title, and subtitle (AC-73, already specified), plus a footer with the company's data.
2. **Images** anywhere between blocks, with size and alignment.
3. **Tables**, with variables inside cells. First use: the contract's summary box (quadro resumo).
4. **Style of the template:** accent color, font from a short list, section boxes, spacing. A few ready-made styles; the user picks one and adjusts.
5. **Editing on the page:** the editor shows the A4 page as it will print, with the dynamic fields highlighted.
6. **Claude can edit it:** open template reading, creating, and editing to the assistant (MCP), with preview and confirmation, always saving a **draft**. Publishing and issuing stay with the user on the screen. Include a way to send an image or logo, by an upload link as in `assistant-document-upload.md`.

This supersedes M-3's ban on images, colors, and tables, and D-13's "the assistant is out". Keep: structured data, never HTML; issued documents are immutable; published versions keep rendering as they did.

**Not a PDF upload with fields on top [default]:** in a fixed PDF, a long name or address overlaps the text and clauses don't move down. The template is edited in the system, and the PDF is its output.

**Accept when:** the purchase contract already drafted in Modelos can be given a logo, a colored summary table, and an image, first by hand and then by asking Claude; the issued PDF matches the preview; nothing is cut with a long partner name and address; old issued documents are identical.

## 8. The look of an app

**Request:** the colors and the general look are good. The user wants it to feel more like an app, in the **style** of Airbnb. **Don't change the colors.**

**Translate the style into rules:**
- Rounder cards and controls, more breathing room, soft shadows instead of borders everywhere, clear hierarchy with fewer lines.
- On the phone: a fixed bottom bar with 4 or 5 destinations chosen by the person's permissions, the rest in "Mais". This replaces the design system's "no bottom tab bar" rule (6.22, rule 10).
- Lists as cards on the phone; filters as pills, opening in a bottom sheet; details and short forms in sheets that slide up.
- One clear main action per screen; large touch areas; smooth, short transitions that respect "reduce motion"; skeletons while loading.
- Installable (PWA): icon, name, full-screen opening. No offline writes; the time clock keeps using the server's time.
- On the desktop, keep the tables dense enough for office work: rounder and lighter, but not fewer rows of information.

**Limits:** every color token in `globals.css` stays exactly the same, in light and dark. No Airbnb logo, icon, font, or copied screen. Contrast and keyboard access stay at the current level.

**How:** change the shared tokens and components, not each screen. First deliver a **pilot** of 4 screens, on phone and desktop, light and dark: Início/Meu painel, Saldos, Contas a pagar, and one task. Roll out only after the user approves it.

## 9. A shortcut that opens Claude

**Decided by the user (2026-12-24):** a shortcut in the layout that opens Claude. The conversation happens in Claude itself, with the person's own account and the MCP connection that already exists. No chat panel, API key, or new cost in the system.

- A visible "Abrir o Claude" button in the layout, on desktop and phone. It opens `https://claude.ai` in a new tab. On a phone with the Claude app installed, let the system open the app when it can.
- Someone who has not connected the assistant yet sees a short step first, with the way to the existing connection screen ("Conectar assistente") and a link to open Claude anyway.
- It shows only where the assistant is enabled for the company. When it is not, the owner sees how to enable it.
- No system data goes in the link.
- The assistant's rules don't change: same permissions, preview and confirmation on every write, employees' data and the time clock out.
- "An AI inside the system's screens" stays out of scope in `mcp-assistant.md`.

**Accept when:** a connected member opens Claude in one click from any screen and can ask about the company's data there; a member who is not connected is shown how to connect.

---

## First report to the user

Before coding batch 2 onwards, answer in Portuguese, in one short message:
1. The batches, with what each one delivers and an estimate.
2. The **[default]** items, each in one line, for "ok" or a change.
3. Any conflict found with an earlier decision that is not already named here.
4. Anything that needs money, an account, or approval for the database.

Batch 1 doesn't wait for this answer, except for releasing the removal of "Capacidade de recebimento", which goes with #80.
