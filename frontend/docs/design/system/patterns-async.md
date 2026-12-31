# Patterns: code confirmation and waiting for another module (sections 6.11, 6.13, 6.19)

### 6.11 Code confirmation (`CodeConfirmation`)

The step where the person types the 6-digit code they received. One component for `/confirmar` (sign-up and login), the contact-change dialog (`screens/party/contact-change.md`), and later the company-purge confirmation (#14), so all of them behave the same. The host (a page or a dialog) owns the title, the description, the submit button, and what happens on success.

```
Código de 6 dígitos
[ ][ ][ ][ ][ ][ ]
Ao digitar o último número, confirmamos sozinhos.      (error text replaces it)

Pedir novo código em 0:45
Corrigir o e-mail                                      (only when the host gives one)
```

- **Field:** `CodeInput` (7.9), label "Código de 6 dígitos", autofocus when the step opens, unless the host puts a field of its own above the code (the contact field of "Já tenho um código", `screens/party/contact-change.md`): then that field is the first control of the step and takes the focus, as 6.4 says ("focus moves to the first control of the new step"). The helper is "Ao digitar o último número, {verbo} sozinhos." with the host's verb ("entramos" on `/confirmar`, "confirmamos" in a contact change). The code submits by itself on the 6th digit and the host also has a visible submit button.
- **Incomplete submit:** "Digite os 6 números do código."
- **Wrong, expired, or unknown (one answer for all, `invalid_code`):** the slots clear, focus returns to the first slot, and `FieldError` shows the API's message, with the fallback "Código incorreto ou vencido. Confira os números ou peça um novo código." After the third wrong attempt in a row, a line is added: "Depois de 5 erros o código deixa de valer. Peça um novo código." After a refusal that took 10 seconds or more, so is this one: "A resposta demora quando há muitas tentativas com código errado. Se o seu código está certo, espere 1 hora ou tente por outra internet, como a do celular."
- **Resend:** a plain-text line "Pedir novo código em 0:45" during the 60 seconds after a code was asked, then the `link` button "Pedir novo código". The countdown is visual (`aria-hidden`) and updates its text every 10 seconds for assistive technology; when it ends a hidden status says "Você já pode pedir um novo código." After a resend: toast "Pedimos um novo código. Ele pode levar alguns instantes para chegar." and, under the field from then on, "Por segurança, enviamos no máximo 5 códigos por hora para o mesmo contato e 20 por dia no mesmo aparelho ou na mesma internet." The component never says a code was "enviado": the API answers 202 even when it sent nothing because a limit was reached (1 per minute and 5 per hour per destination).
- **Back link (optional):** a `link` button the host names ("Corrigir o e-mail"), which leaves the step without asking.
- **429:** `Alert` (destructive) in the step: "Muitas tentativas. Aguarde um minuto." **Network failure:** `Alert` (destructive) "Sem conexão com o servidor. Confira a internet e tente de novo."; the typed code stays.
- **Targets:** the `link` buttons of the step ("Pedir novo código", the host's back link) are `min-h-11` on phones and at least 24 px high elsewhere, with space around them (WCAG 2.5.8).
- **While verifying:** the slots are disabled and the host's button shows `Spinner` and its pending label. The API can hold a refusal back for up to 30 seconds and doesn't say so (ADR 0014, Amendment 1, A3), so the component counts the time of the request, from zero at each try: after 3 seconds, a polite status in the helper's place says "Conferindo o código. Isso pode levar até 30 segundos."
- A paste is never blocked and the browser's or phone's code suggestion works (WCAG 3.3.8).

### 6.13 A record waiting for another module

Some records change their situation a moment after the person acts, because another module answers by event (a ticket sent to the stock, a reversal asked of the stock) or because a job moves them (a ticket whose links were just made). The screen never leaves the person guessing whether something happened.

- **While it waits,** the record shows its transitional badge (6.9) and the page asks for it again every 3 seconds, up to 40 times (2 minutes), paused while the tab is hidden. After a change that a scheduled job picks up (linking a code, which the job takes within about a minute), the window is every 5 seconds for up to 90 seconds. Lists do not poll: they refetch when the window regains focus, as everywhere.
- **When it settles,** a visually hidden polite status says it ("Situação do ticket: No estoque."). No second toast: the person already got one for the action. A refusal is not a toast either: it appears as an `Alert` on the page, with what to do (see the ticket detail).
- **When the time runs out,** the badge stays and a line says "{Módulo} ainda não respondeu. Isso pode levar alguns minutos." with an `outline` `sm` button "Atualizar".
- The wait never blocks the page: the person can read, correct what is free to change, or leave.
- **A purchase of grain just registered** is Precificada at once, but the grain moves a moment later: `inventory` carries it out and can refuse, which cancels the purchase. While the purchase has no movement yet, its status block adds the line "Aguardando o estoque" (not a badge: the purchase's situation is its own) and the page follows the same window as above. When the movement exists the line becomes the link "Ver o movimento"; when the stock refuses, the badge becomes Cancelada and an `Alert` says why (`screens/finance/purchase.md`).
- **A note sent to SEFAZ** is Processando until SEFAZ answers, and follows the same window as above (every 3 seconds, up to 40 times), with the same closing line ("A SEFAZ ainda não respondeu. Isso pode levar alguns minutos.") and button (`screens/fiscal/invoice.md`).
- **A job that takes minutes** (the building of a company's data export) is asked for every 15 seconds, up to 10 minutes, paused while the tab is hidden; a polite status says when it settles (`screens/data_export/company-exports.md`).
- **An application sent to the stock** (`Aguardando o estoque` or `Cancelando no estoque`, 6.9) follows the same window as above, and says "Situação da aplicação: Lançada no estoque." when it settles (`screens/farming/application.md`). **The expense of a purchase request** waits for the finance module's answer in the same way (`screens/procurement/expense-from-request.md`).
- **A harvest closing's sobra técnica** is `Aguardando o estoque` (`Requested`) until the stock records it; the closing's page asks for the closing again every 3 seconds, up to 40 times (2 minutes), paused while the tab is hidden, and says "O estoque ainda não respondeu. Isso pode levar alguns minutos." with "Atualizar" when the time runs out. Hidden polite statuses say when each sobra settles ("Sobra de Soja: lançada no estoque."). The figures of the closing are final from the first second; only the sobra's badge moves (`screens/finance/harvest-closing.md`). Reopening a closing is refused while a sobra is `Requested` (422 `harvest_closing_surplus_pending`); the menu item is disabled with its reason.
- **The refused loads** are the exception to "lists do not poll" and "no second toast": the page asks again only for the ticket it has just sent (every 5 seconds, up to 90), and a toast says the stock's answer, a refusal included, because the load leaves the list when it is sent (`screens/weighing/refused-loads.md`).

### 6.19 Waiting for the effect of a confirmed code

A code confirmed in `auth` is accepted at once (200), but the change itself happens a moment later, when another module handles the event: the new contact (`screens/party/contact-change.md`), the scheduled purge (`screens/party/company-purge.md`). The page never shows the change as done before it is.

1. The host closes or replaces the code step and shows an `Alert` (`info`, `role="status"`, with `Spinner`): "Código confirmado. Estamos {atualizando seu e-mail / registrando o pedido}." The old state stays visible.
2. It reads the record again every 1.5 seconds, up to 10 times (about 15 seconds).
3. When the record shows the change, the alert goes away, the page shows the new state, and a toast says it (it fires when the page really shows it, never before).
4. If it does not change, the alert becomes `warning` with the title "{O pedido / Seu e-mail} ainda não {apareceu / mudou}", the sentence "Confirmamos o código, mas ... Pode ser só uma demora.", and two buttons: "Atualizar" (one more read) and the action that starts over. The host's sentence names the causes the API documents. For a contact change (`POST /auth/contact-changes` answers 200 and the profile changes "a moment later"), there are two: another account took the new contact in the meantime, or a newer request replaced this one before it was applied.

---
