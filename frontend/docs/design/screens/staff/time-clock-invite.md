# Convidar para bater o ponto

**Route:** none of its own: the section "Acesso ao sistema" of `/funcionarios/{id}`, with a `Dialog` and a `ConfirmDialog` · **Users:** the owner and the manager (gestor) · **Permission:** owner, or `employee:read`, `employee:update`, `time_punch:update`, and `member:create` together; without them the section is the one of [employee.md](employee.md) and the state isn't read · **Company kinds:** farm and grain merchant

Rules: `backend/crates/staff/docs/time-clock-invitation.md`. Feature: `docs/product/features/time-clock-invite.md` (AC-9 to AC-18). Texts T-6 to T-11 of that spec.

## The section

Shown for an employee who still works (`status` `active`) and whose person wasn't erased.

| State | Text | Buttons |
|---|---|---|
| `not_invited` | "Sem acesso. Este funcionário não usa o sistema." and the other lines of `employee.md` | "Convidar para bater o ponto" (`default`), "Dar acesso" (`outline`) |
| `invited` | "Convidado em {dd/mm/aaaa}, no celular {celular}. Ainda não criou a conta." | "Convidar de novo", "Dar acesso" (`outline`) |
| `registered` | "Cadastrado. Falta você liberar o ponto." | "Liberar o ponto" (`default`), "Convidar de novo" (`outline`). No "Dar acesso": the name is confirmed first |
| linked to a member | "Pronto para bater ponto, com o celular {celular}." or, with the admission in the future, "Pronto a partir de {dd/mm/aaaa}, com o celular {celular}." It comes from the employee, without reading the state | those of `employee.md` |
| linked, no longer a member | the warning of `employee.md` | "Dar acesso de novo" |

- The state is read when the page opens, when the page gets the focus back, and right after inviting.
- Loading: a `Skeleton`. A failed read: `ErrorAlert` with the retry, and "Dar acesso".
- The state says the employee is linked and the employee read before says otherwise (another manager released first): the employee is read again, with a `Skeleton` meanwhile. If it fails, `ErrorAlert` with the retry.
- The sentence of the state sits in a `role="status"` region that never leaves the page (`empty:sr-only`), so the change after an invitation is announced, the window still open included. It also describes the button "Convidar de novo": WhatsApp opens over the page, and who comes back to that button hears the state.
- The phone never breaks across lines: its space is a non-breaking one, here, in "Liberar o ponto", and in the hint of the invitation.
- After a release the member is added some moments later: the section already shows "Pronto" and reads the employee every 2 seconds, at most 10 times, instead of warning that the account left the company.

## Convidar {nome} para bater o ponto

`Dialog`, `sm:max-w-lg`. Text: "Abrimos o seu WhatsApp com a mensagem pronta. É você quem envia."

- Field "Celular do funcionário" (`PhoneInput`, autofocus), filled with the partner's phone (needs `partner:read`) or, without it, the one of the last invitation. When the two differ, the hint under the field says "O campo mostra o celular do cadastro. O último convite foi para o celular {celular}." (**proposed**), until that phone is the typed one; with a third phone typed, only its second sentence. The register is what people correct after a wrong invitation, and the API doesn't say when it changed. Validation as in "Dar acesso".
- A phone different from the register: `Alert` `warning`, "Este celular é diferente do que está no cadastro de {nome}. Confira antes de enviar. O cadastro não muda." It doesn't block. Without `partner:read` the register's phone isn't known, so there is no warning.
- A mobile with and without the ninth digit is the same number, as on the server, which stores the invitation with it: an old "(14) 8888-7777" in the register gives neither this warning nor the hint above, nor the toast after a 409 of the release. A landline has no ninth digit.
- "Abrir o WhatsApp": an empty tab opens on the tap, the invitation is saved, and the tab goes to `https://wa.me/55{número}?text=…` without an `opener`, with the number the server kept (`phone` of the answer), so a mobile typed without the ninth digit goes with it. If saving fails, the tab closes, the API's message shows in the dialog, and the focus goes back to the button. If the browser blocks the tab, the button becomes a link with the same text, with the focus, and an `Alert` `warning` above it: "O navegador bloqueou o WhatsApp. Toque no botão para abrir." The field keeps the phone, read-only, and "Cancelar" becomes "Fechar": the invitation is already saved.
- Saving stops waiting after 15 seconds, with the timeout message, and the tab closes. While it saves, the dialog doesn't close.
- The message: "Olá, {primeiro nome}! Para bater o ponto da {companhia} no celular, abra {endereço}, toque em «Criar conta» e use este número. O código chega por WhatsApp. Não passe o código a ninguém, nem a mim. Quando terminar, me avise."

## Liberar o ponto para {nome}?

`ConfirmDialog`, `default`. The account's name is asked only on the tap on "Liberar o ponto", and forgotten when the dialog closes; the state is read again right after it, so the warning below is about the invitation there is now. When either can't be read, the message shows above the state and the focus goes back to that button. The dialog closes by itself after 10 minutes, when the name's reference expires, and an `Alert` `warning` says "O tempo para confirmar acabou. Toque em «Liberar o ponto» de novo." until the next tap.

- Text: "A conta do celular {celular} está no nome de {nome na conta}. Confira se é a mesma pessoa. Ela vai ver só o que é dela." The final period of a name that ends with an initial isn't doubled.
- Under the text, by `differs_from_register` of the state (AC-17), for everyone who can release, also without `partner:read`: `true`, `Alert` `warning`, "Este celular é diferente do que está no cadastro de {nome}. Confira com a pessoa antes de liberar."; `null`, `Alert` `info`, "O cadastro de {nome} não tem celular para comparar."; `false`, or a server that doesn't send it, nothing. It is part of the dialog's description for screen readers. It never blocks. The server compares at each reading, so correcting the register takes the warning away.
- Buttons: "Voltar", "É esta pessoa, liberar".
- 409 `conflict` or `employee_account_in_use`: the API's message and only "Fechar"; the state is read again.
- Any failed release reads the employee again. If the employee is already linked, it counts as released, not as a refusal; after a 409, when the linked account's phone is known and isn't the confirmed one, the API's message shows as a toast. The release stops waiting after 15 seconds and is read the same way. 404: the dialog closes.
- After the release the focus goes to the heading "Acesso ao sistema".

## Responsive and accessibility

At 360 px the buttons are full width and 48 px high. The states are sentences, never color alone.
