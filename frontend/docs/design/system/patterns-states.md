# Patterns: empty, loading, error, and page-level states, and messages (sections 6.6 to 6.8)

### 6.6 Empty, loading, and error states

Every view has all of them. Texts are in each screen's spec; the forms are fixed here.

| State | Look | Rule |
|---|---|---|
| **Loading, first load** | `Skeleton` shaped like the final content: 8 table rows (or 5 list rows below 768 px), the form's field blocks, the settings sections. The page header shows its real title at once | no spinners on pages; no layout shift when data arrives |
| **Loading, again** | old content at `opacity-60`, `aria-busy="true"` | |
| **Empty, nothing yet** | `Empty` inside the table's container: a 24 px icon in `EmptyMedia`, a title ("Nenhum parceiro cadastrado"), one sentence that says what the list is for, and the primary action ("Cadastrar parceiro") if the member may create | the member without permission to create sees the sentence and no button |
| **Empty, filtered** | `Empty` with title "Nada encontrado", the sentence names the search or filters, and a `Limpar filtros` button | |
| **Error loading** | `Alert` (destructive) in the content area with the API's message (or the network text), and a `Tentar de novo` button; for a whole page `error.tsx` renders `ErrorState` with the same elements | a retry never reloads the whole page |
| **Success** | a toast (6.8), plus the new state in the page | |

### 6.7 Page-level states

| State | Where | Text |
|---|---|---|
| **No permission** (`ForbiddenState`) | a page the member may not open (a 403 on its first query, or a deep link to it) | icon `Lock`, title "Sem permissão para ver esta página", text "Peça a um dono da companhia para liberar o acesso.", button "Voltar ao início" |
| **Not found** | an id that does not exist in the company (404) | icon `SearchX`, title "Registro não encontrado", text "Ele pode ter sido removido. Volte para a lista e tente de novo.", button "Voltar para {lista}" |
| **Not available** (`NotAvailableState`) | a module's route that the company's kind does not serve (404 on a module route); also a page whose navigation row narrows the kinds below its group's (the cerealista-only rows of `finance`, listed in the Kinds column of 4: receiving capacity, Lousa, Retiradas, grain purchases, Impostos retidos, Configurações, harvest closing, and purchase contracts): shown without calling the API when the API itself answers both kinds | icon `Ban`, title "Esta área não existe para a sua companhia", text "Ela não faz parte do tipo de companhia que você usa.", button "Voltar ao início" |
| **Unknown route** | `not-found.tsx` | icon `SearchX`, title "Página não encontrada", text "Confira o endereço ou volte ao início.", button "Ir para o início" |
| **Server error** | `error.tsx` | icon `TriangleAlert`, title "Não foi possível carregar", text "Tente de novo. Se continuar, avise quem cuida do sistema.", button "Tentar de novo" |

### 6.8 Messages: toasts and alerts

- **Toast** (`sonner`): the result of an action that left the user on the same page or took them elsewhere. Position bottom right; below 768 px full width at the bottom, lifted above the sticky bar (`mobileOffset` 80 px). Success toasts last 5 seconds. **Error toasts stay until dismissed** and have a close button, so a field worker who looked away does not miss them. Only one toast per action. The toast region is labelled "Notificações" and a toast's close button "Fechar" for screen readers. A toast never carries an essential instruction (use an `Alert` for that), and never carries personal data beyond a record's name.
- **Info toast** (`sonner` `info`, icon `Info`): a neutral notice that nothing failed and nothing was lost, because what the person asked for already holds ("Essa sessão já tinha terminado." when the session they ended was over). Same place and 5 seconds as a success toast; it is not used for errors or for instructions.
- **Success text:** the object and the participle of the verb the button used: "Parceiro cadastrado.", "Membro adicionado.", "Companhia criada.", "Chave criada.", "Parceiro removido.", "Chave revogada.", "Alterações salvas." (the neutral one, for every edit); the examples of each module ("Tarefa concluída.", "Marcação incluída.", "Compra marcada.", "Safra fechada.", "Leitura salva.") are in the standard strings of section 11. Short, a period at the end, no exclamation mark. A phone-first screen whose action must not be missed also shows the result in the page, not only in a toast (6.22, rule 11).
- **Alert** (`Alert`) is for a message tied to the page or to a form that must stay visible: a form-level error, an explanation, a notice. It has an icon, an optional title (`AlertTitle`), and a description. Variants: `destructive` (error), `warning`, `info`, `success`. `role="alert"` for errors that appear after a submit; `role="status"` for the others.
- **A `notice` line above a preview** (a page the server draws, `PagePreview`, `screens/printable_forms/index.md` rule 3): when an update fails (a hard 422, 429, 503, no connection, 413) the last image stays at `opacity-60` and one line **above** the page (never over it) says why, with an icon and the API's own message; `role="status"` for 429 and 503, `role="alert"` for 422 and no connection; the ghost button "Atualizar a prévia" is always there. It is never color alone.
- Error messages from the API (`message`) are already in pt-BR and are shown as they come.
