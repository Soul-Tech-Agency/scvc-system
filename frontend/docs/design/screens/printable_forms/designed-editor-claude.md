# Designed document editor: asking Claude, and the page that receives an image (V-10b)

**Covers:** AC-91 to AC-96. Claude changes **drafts only**, shows what enters, leaves and changes, and saves after the person confirms in the conversation. Publishing and issuing stay on the screen. The conversation happens in Claude; this system has no chat.

## "Pedir ao Claude" in the editor

`Button` `outline` in the title row (in "Mais ações do modelo" below 768 px). Drawn where the assistant is enabled for the company, not on an archived or read-only draft. It opens a `Popover` (bottom `Sheet` on phones):

```
Pedir ao Claude
Peça a mudança na conversa. O Claude mostra o que muda
e só salva depois do seu "sim". Só o rascunho muda.
Por exemplo:
 "No modelo {nome}, coloque o logotipo no cabeçalho."   [Copiar]
 "No modelo {nome}, inclua o quadro resumo."            [Copiar]
 "No modelo {nome}, coloque esta imagem no final."      [Copiar]
O Claude pode ler os textos dos modelos e os nomes das imagens.
                                            [Abrir o Claude]
```

- Before opening, the draft is saved. With a failed save, "Abrir o Claude" is disabled: "Salve o rascunho antes de pedir a mudança."
- "Copiar" copies the sentence with the template's name (a long name is shown truncated, copied whole). Toast "Pedido copiado."
- "Abrir o Claude" reuses the shell's shortcut (item 9): new tab, no system data in the address. A member not connected gets that shortcut's "Conectar assistente" step.

## Coming back

On tab focus the draft is read again (`designed-editor.md`, "Saving and conflict"). When it has Claude's changes: polite status and toast "O Claude mudou este rascunho." with "Ver como imprime". If she has unsaved text, the conflict dialog opens instead; her text stays until she reloads. The editor's "Desfazer" does not undo Claude's change.

## The mark (AC-94)

While `edited_by_assistant` is true on the draft, a fixed `Alert` `info` above the page: "Este rascunho tem mudanças feitas pelo Claude. Confira as páginas antes de publicar." with "Ver como imprime". It cannot be dismissed. The publish dialog shows the same sentence above its buttons. It goes when the version is published.

## What Claude answers (texts of the tools, for reference)

| Case | Text |
|---|---|
| Needs an image not in the library | "Abra o link, envie a imagem e volte aqui. O arquivo não passa pelo chat." |
| Too many changes | "São mudanças demais para conferir de uma vez. Peça em partes." |
| One block too long | "Este texto é grande demais para conferir aqui. Mude na tela do modelo." |
| Asked to publish or issue | "O assistente não publica nem emite documentos. Faça isso na tela do modelo." |
| Another person's draft | "Rascunho alterado por {nome} em {data}." |
| Blocked template | "Este registro não está disponível para o assistente." |

## Page "Enviar imagem para o modelo"

**Route:** `/formularios/modelos/{id}/imagens/enviar?empresa={company_id}` · **Permission:** `printable_form_template:manage` in that company · phone first, one column, `max-w-md`. Same structure as `screens/finance/assistant-attach.md`. It never changes the person's active company; each request sends the company of the link.

```
Enviar imagem para o modelo
Companhia:  Cerealista Rio Verde
Modelo:     Contrato de compra de grãos
[ Escolher arquivo ]   PNG ou JPEG, até 5 MB
Nome da imagem [..............................]
Quem edita os modelos desta companhia poderá ver esta imagem.
O Claude pode ler os textos dos modelos e os nomes das imagens.
[            Enviar imagem            ]
```

Fields, validation and upload call as "Enviar imagem" in `designed-editor-blocks.md`, `purpose` `image`. Company and template names wrap whole (no truncation: the person is confirming the destination). Opening the page changes nothing.

| State | Shows |
|---|---|
| Not signed in | the sign-in, then back to the link |
| Loading | `Skeleton`; no file field until company and template are confirmed |
| Missing or malformed parameter | "Link incompleto" · "Peça um novo link ao assistente." · "Ir para o sistema" |
| Template or company not found | "Modelo não encontrado." · "Peça um novo link ao assistente." |
| No permission | `ForbiddenState`: "Você não pode enviar imagens para modelos desta companhia." |
| Archived template | "Este modelo está arquivado. Reative-o para editar." |
| Sending | button "Enviando…", progress, fields locked; leaving asks "Sair sem terminar o envio?" · "O envio da imagem será cancelado." |
| Error | the message under the field; file and name kept; "Tentar de novo" |
| Company at 200 | the limit message of `designed-editor-blocks.md` |
| Success | "Imagem enviada. Volte à conversa e diga ao Claude onde colocar." with the name (and "Copiar nome") and "Enviar outra imagem". Focus on the message |

**Reuse:** the attach page's frame and "Link incompleto" state, `FileInput`, `upload-file-row`, `ConfirmDialog`, `ForbiddenState`, the shell's "Abrir o Claude". New, local: `AskClaudePopover`, `AssistantMarkAlert`.

## As built

- "Pedir ao Claude" is drawn only in the designed editor: while the new layout is off, the server refuses Claude's changes.
- The draft doesn't say who saved it last. "O Claude mudou este rascunho." shows only when the draft had no mark when the editor loaded it and has it in the fresh read; otherwise "Rascunho atualizado.", with "Ver como imprime" when the draft has the mark.
- After a fresh load, the focus goes to the page's heading. A read or a reload that fails keeps the editor and the text that is there.
- While a window with something typed is open (rename, copy, free field, table, image), the draft isn't read on focus: it is read when the window closes.
- The page of the image answers "Modelo não encontrado." for a company the person isn't in, and asks the server nothing.
- The page has the Bare layout of `/anexar`: no menu, and no name of the active company. "Ir para o sistema" is above the title.
