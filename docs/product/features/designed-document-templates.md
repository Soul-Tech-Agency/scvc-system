# Designed document templates (modelos de documento com visual)

**Status:** specified, **v4 (2026-12-24)**, for review (v3 and v4 fold two rounds of the three reviews and the user's four answers; no criterion was removed). Whoever wrote it does not approve it. No code starts before the review of this spec and of ADR 0035 Amendment 3; the image upload and the assistant part also wait for QA [Security] (see "Gates"). R-1 (ADR 0035 A3.10) is in code since 2026-12-31: it meets no criterion yet and changes nothing on the screen · **Track:** Full · **Backlog:** #87, item 7 of the [improvement round of 2026-12-24](improvement-round-2026-12-24.md) · **Modules:** `printable_forms`; `shared_kernel` (`typeset`); `party` (the company logo, ADR 0035 D14); `backend/mcp`; `app`; frontend.

**Base:** [printable-forms](printable-forms.md) v6. Its criteria apply as written unless this spec says otherwise. The numbering continues from AC-77. **Design:** [ADR 0035](../../adr/0035-printable-forms.md), Amendment 3.

## Problem

A document template today is plain text: headings, paragraphs, lists, variables and signatures. The user wants the document to come out designed (logo, colors, a summary table, images), to edit it on the page itself, and to ask Claude for changes such as "put the logo here". The result is the PDF the system already issues.

## Decided by the user

| # | Decision | Replaces |
|---|---|---|
| T-1 | Documents gain a header with logo, a footer with the company's data, images, tables, and a style | M-3's ban on images, colors, fonts and tables |
| T-2 | Claude reads templates and creates and edits **drafts**, with preview and confirmation. Publishing and issuing stay with the user on the screen | D-13's "the assistant is out", for document templates only |
| T-3 | The content stays structured data, never HTML. Issued documents are immutable. Published versions render as they did | nothing: kept |
| T-4 | A template is not an uploaded PDF with fields on top: in a fixed PDF a long name covers the text and the clauses don't move down | nothing |
| T-5 | The three fonts of AC-87 are enough | nothing |
| T-6 | The company's register gains no phone field; the typed line in the footer is enough | nothing |
| T-7 | Whoever edits templates may delete for good, after a confirmation, an image that no version uses, published or draft | D-35, which kept every logo sent |
| T-8 | Claude may change a draft another person was editing, showing who and when before the confirmation | nothing |

## Read by the PO, for review

These readings let the design go on. Each can change before the slice that builds it.

| # | Reading |
|---|---|
| R-1 | The header prints on the first page only and has no number (AC-73). The footer prints on every page. |
| R-2 | A color is one accent color per template. The body text stays near-black. There is no color per word. |
| R-3 | One font per template. There is no font size choice; "Espaçamento" covers a tighter or looser page. |
| R-4 | Tables are typed by the user. They don't grow with the records of a contract, have no merged cells and compute nothing. |
| R-5 | "Section boxes" means that each Título and the text under it, up to the next Título, can print inside a frame. |
| R-6 | Fichas (`kind: form`) are not changed. |

## User stories

- **US-17** As an owner, I want my contract to carry my logo, colors and company data, so that it looks like a document of my company.
- **US-18** As an office user, I want the contract's main terms in a table at the top, filled by the system, so that both parties see them at a glance.
- **US-19** As a template author, I want to edit on the page as it prints, so that I don't guess the result.
- **US-20** As a template author, I want to ask Claude to change the template and see exactly what changes before it saves, so that I don't need to learn the editor.
- **US-21** As an owner, I want what was already published and issued to stay exactly the same, so that the signed paper and the system never differ.

## Acceptance criteria

Ana has `printable_form_template:manage` in Cerealista Rio Verde, a fictitious company.

### Header and footer

- **AC-78** **Header:** in "Cabeçalho", Ana turns the header on and chooses the logo (AC-39's three choices), a title (required, up to 60 characters) and a subtitle (optional, up to 120). It prints above the text on the first page (AC-73). A title that doesn't fit one line wraps and pushes the text down; it never covers the logo. The company logo follows AC-46 and AC-47.
- **AC-79** **Footer with the company's data:** in "Rodapé", Ana turns on any of "Nome da companhia", "CPF/CNPJ", "Inscrição estadual" and "Endereço", and may type one line of up to 120 characters ("Texto do rodapé"), for example a phone number. They print on every page, above "Nº 0001" and "Página 1 de 3", which always print (AC-64). A data item missing in the register is left out, with no blank line; the issue preview lists it under "Em branco no cadastro" (AC-61). A long address wraps, and the space for the text shrinks by the same height, so the footer never covers the text.

### Images

- **AC-80** **Insert:** "Inserir imagem" puts an image between two blocks, from a new file or from "Imagens já enviadas". Ana sets the width (10 to 160 mm, the text's width) and the alignment (Esquerda, Centro, Direita). The proportions never change. An image taller than the page's text area is printed smaller, to fit. An image that doesn't fit the rest of a page goes whole to the next one. Text doesn't flow beside an image.
- **AC-81** **Upload:** PNG or JPEG, checked by content, up to 5 MB and 4096 × 4096 pixels. The hidden data (place, date, camera) is removed. Any other file, SVG, WebP and PDF included, is refused. The logo keeps AC-46's 1 MB. A photo larger than needed is reduced before it is kept.
- **AC-82** **Library:** a sent image has a name ("Nome da imagem", up to 60 characters, filled from the file's name) and stays in the company's library, seen only by that company's members with `printable_form_template:manage`. A document holds up to 10 images besides the logo. The company keeps up to 200 images and logos of templates in all (this replaces D-35's 50). Ana may delete for good, after a confirmation, an image or logo that no version of any template uses, published or draft (T-7); one in use is refused. If someone is putting it in a draft at that moment, either the deletion is refused or that save answers "Imagem não encontrada. Envie a imagem de novo."; a saved draft never points to a deleted image. Claude and integration keys can't delete. A logo is offered only in the header and an image only in the text.

### Tables

- **AC-83** **Insert:** "Inserir tabela" asks for columns (1 to 6) and rows (1 to 60), up to 200 cells per table and 400 per document. Each cell accepts text, bold, italic, underline, line breaks, variables and free fields. Ana sets each column's width and alignment, whether the first row is a header, and one of three looks: "Linhas", "Grade", "Faixas". The header row uses the accent color and is repeated on each page the table reaches.
- **AC-84** **Quadro resumo:** "Inserir quadro resumo" puts a ready table of two columns (item and value) after the header, with the variables of the template's data source. For "Contrato de compra": the seller's name and CPF/CNPJ, and the contract's product, harvest, quantity, price per sack, total, payment condition and delivery period, all from today's catalog. It is an ordinary table afterwards.
- **AC-85** **Nothing is cut:** given a partner whose name has 120 characters, one of its words with 60 letters and no space, and an address of 200 characters, when the document is issued with them in a table cell, a paragraph and the footer, then every character is readable inside its own cell or margin. The row grows; a row that fits on a page is not split; a row taller than a page continues on the next. The text after it moves down.

### Style

- **AC-86** **Ready-made styles:** "Estilo" offers "Clássico" (today's look), "Moderno", "Campo" and "Formal". Choosing one fills accent color, font, section look, table look and spacing, and changes no text. Ana may then adjust each one; the screen shows "Estilo ajustado". Changing a ready-made style in a later release never changes an existing template.
- **AC-87** **Adjustments:** accent color from eight colors or "Outra cor"; font from "DejaVu Sans", "Liberation Sans" and "Liberation Serif"; "Títulos de seção" as "Simples", "Com linha" or "Em caixa" (R-5); "Espaçamento" as "Compacto", "Normal" or "Amplo". An accent color too light to read on white paper is refused (contrast below 4,5:1). Information is never given by color alone.

### Editing on the page

- **AC-88** **The page is the editor:** Ana types on an A4 page with the template's own font, sizes, colors, header, footer, images and tables. Variables and free fields are highlighted and show their names. The place where each page ends is drawn from the last render of the printing engine: between two blocks, or beside the block that crosses the page. "Ver como imprime" shows the engine's pages in the same place, without leaving the screen. What the engine shows is what prints; when the editor and the engine break a line at a different word, the engine is right. A draft still in the old layout (AC-99) opens on the same page, in the old layout's look, with "Cabeçalho", "Rodapé", "Estilo", images and tables offered as actions that ask AC-99's question first. "Ver como imprime" shows the pages of the old layout's engine.
- **AC-89** **Keyboard and phone:** every action on images and tables works by keyboard and has a name for screen readers. On a phone, the page fits the width and the settings open in a sheet. Text, style and the size of an image can be edited; column widths can be changed by typing the number.
- **AC-90** **Paste:** pasting keeps cleaning (M-19). A pasted table now becomes a table, up to AC-83's limits, with only the text; pasted images, colors and fonts are left out, with a notice.

### Claude

- **AC-91** **What Claude can do:** with a connection of a user who has `printable_form_template:manage`, Claude lists and reads document templates, versions, variables, limits and the library's image names; creates a document template, with its data source; opens a draft; moves it to the new layout (AC-99, with the same sentence in the preview); and changes it. A connection of "Somente consultar" sees only the list, the variables and the limits. It can't publish, issue, preview an issue, archive, reactivate, rename, copy, delete or discard, can't delete an image, and can't read issued documents or their PDFs. The API refuses these itself, not only the assistant's tools.
- **AC-92** **Preview and confirmation:** every change shows, in pt-BR, what enters, what leaves and what changes, block by block, with the whole text of what enters and of what leaves. Nothing is saved before Ana confirms. A change whose list doesn't fit the preview whole is refused with "São mudanças demais para conferir de uma vez. Peça em partes.", never shortened; a single text too long for the preview is changed on the screen. When the draft was last changed by another person, the preview says who and when.
- **AC-93** **No lost work:** if the draft changed after the preview, the confirmation is refused and nothing is saved; Claude reads it again and shows a new preview. If Ana has the editor open when Claude saves, her next save gets AC-1's "Este rascunho foi alterado por outra pessoa. Recarregue para ver a versão atual.", and her text stays on the screen until she reloads.
- **AC-94** **Marked:** a draft Claude changed shows "Este rascunho tem mudanças feitas pelo Claude. Confira as páginas antes de publicar." in the editor and in the publish dialog, until it is published. A copy of that draft shows it too. The change appears in the audit "via assistente".
- **AC-95** **Sending an image to Claude:** asked to use an image that isn't in the library, Claude answers with a link to a page of the system. The page asks for the login, shows the company and the template, and receives the image (AC-81). The link stores nothing, holds no secret and gives no access by itself. Afterwards Claude finds the image by its name in the library and proposes where to put it. The file never passes through the chat.
- **AC-96** **Content is data:** an instruction written inside a template, a cell or an image's name is never followed by Claude as an order. An image's content is never sent to Claude. A template with an employee's name or CPF typed in it isn't available to Claude at all; the screen still works.

### What doesn't change

- **AC-97** **Published versions:** every version published before this feature gives the same bytes after the release for the same data, number and moment: the pages of the issue preview and the PDF of a new issue.
- **AC-98** **Issued documents:** the stored PDF of every issued document keeps its bytes. No release step reads it to write it again.
- **AC-99** **Old drafts:** a draft or a new version made from an old template opens as it was and keeps printing in the old layout. It moves to the new layout only when Ana adds the first design item, after "Este modelo vai usar o novo visual. As versões já publicadas e os documentos emitidos não mudam."; "Desfazer" goes back while the editor is open.
- **AC-100** **Export and purge:** the company's export includes the template images and the definitions with the new parts; the company's purge deletes the images.

### Acceptance test

- **AC-101** Given a purchase-contract template in Modelos made before this feature, with a published version and one issued document:
  1. Ana adds the logo, a colored quadro resumo and an image by hand, checks "Ver como imprime", publishes and issues for the partner of AC-85. The issued PDF has the same pages as the issue preview, except the number.
  2. From a copy of the same old template, Ana asks Claude for the same three things, sending the image by the link. After her confirmations the draft has them; she publishes it on the screen.
  3. In both, nothing is cut. The document issued before is byte-identical, and the old version still renders the same bytes.

## Going back to the previous release

If the system has to return to an earlier release, a template **published** in the new layout may be unable to issue until the newer release is back; the user would use a template in the old layout or wait. A template published in the old layout keeps issuing, even with a designed draft, which can't be opened meanwhile. Every document already issued can still be opened and reprinted. The first of these releases changes the database and can't be undone; it changes nothing on the screen. The deploy note tells the user all this before each deploy (ADR 0035 A3.10).

## Limits

Initial values, changeable without a new ADR (D-19). The limits of the template never apply to a published version. The page limit applies at issue, with the values of the version's own layout, which never get lower.

| Item | Limit |
|---|---|
| Images per document | 10, besides the logo |
| Images and logos of templates per company | 200 that exist (a deleted one frees its place) |
| Documents issued | 60 per company in 10 minutes |
| Image upload | 5 MB, 4096 × 4096 px, 20 per hour per user (AC-46's count) |
| Images of one document, after reduction | 6 MB in all, logo included |
| Tables | 6 columns, 60 rows, 200 cells per table; 400 cells per document |
| Changes in one request of Claude | 30 |
| Pages, characters, variables, free fields | as today: 10 pages, 50.000 characters, 300 chips, 30 free fields; cells, header and footer count |

## Permissions and personal data

- Images, style, header, footer and tables: `printable_form_template:manage`. The company logo: owner or `company:update` (D-27). No new permission.
- A variable in a cell needs the same permissions as in the text (AC-67).
- An image may show a person or a signature. The upload page and the editor say who sees it. Hidden data is removed (AC-81). It leaves when someone deletes it unused (T-7) or with the company's purge; backups keep it until they expire.
- Claude reads templates, not issued values. A template may hold a person's data typed by hand in its text; the connection's user already sees it on the screen. Names and CPF of employees are never sent to it (AC-96).

## Screen texts, for the user's approval

One list, all in pt-BR. Texts that exist today and don't change are not repeated.

1. Cabeçalho · Rodapé · Estilo · Mostrar cabeçalho · Mostrar dados da companhia no rodapé
2. Nome da companhia · CPF/CNPJ · Inscrição estadual · Endereço · Texto do rodapé
3. Inserir imagem · Imagens já enviadas · Enviar imagem · Nome da imagem · Largura (mm) · Alinhamento · Esquerda · Centro · Direita · Remover imagem do documento
4. Inserir tabela · Inserir quadro resumo · Colunas · Linhas · Primeira linha é cabeçalho · Aparência da tabela · Linhas · Grade · Faixas · Adicionar linha · Adicionar coluna · Remover linha · Remover coluna · Remover tabela
5. Clássico · Moderno · Campo · Formal · Estilo ajustado · Cor de destaque · Outra cor · Fonte · Títulos de seção · Simples · Com linha · Em caixa · Espaçamento · Compacto · Normal · Amplo
6. Ver como imprime · Voltar a editar · Fim da página {n}
7. Este modelo vai usar o novo visual. As versões já publicadas e os documentos emitidos não mudam. · Continuar
8. Este rascunho tem mudanças feitas pelo Claude. Confira as páginas antes de publicar.
9. Colado só com o texto e as tabelas. Fontes, cores e imagens ficaram de fora.
10. A imagem deve ter no máximo 5 MB.
11. A companhia já tem o máximo de {n} imagens de modelos. Use uma das já enviadas ou exclua uma que nenhum modelo usa.
12. Imagem não encontrada. Envie a imagem de novo.
13. O documento pode ter no máximo {n} imagens.
14. A tabela pode ter no máximo {n} colunas. · A tabela pode ter no máximo {n} linhas. · O documento pode ter no máximo {n} células de tabela.
15. Esta cor é clara demais para ler no papel. Escolha uma cor mais escura.
16. Escreva o título do cabeçalho.
17. A largura da imagem deve ficar entre 10 e 160 mm.
18. Enviar imagem para o modelo (title of the link's page) · Quem edita os modelos desta companhia poderá ver esta imagem. · Imagem enviada. Volte à conversa e diga ao Claude onde colocar.
19. Link incompleto. Peça um novo link ao assistente. (as in the attach page)
20. Abra o link, envie a imagem e volte aqui. O arquivo não passa pelo chat. (Claude's answer)
21. São mudanças demais para conferir de uma vez. Peça em partes. (Claude's answer)
22. Rascunho alterado por {nome} em {data}. (Claude's preview)
23. As imagens do documento passam do limite de 6 MB no total. Remova uma imagem ou use uma menor.
24. Coluna estreita demais para {campo}. Aumente a largura.
25. Excluir imagem · Excluir esta imagem para sempre? Nenhum modelo usa esta imagem. As cópias de segurança guardam o arquivo até vencerem. · Imagem excluída.
26. Esta imagem está em um modelo e não pode ser excluída.
27. O Claude pode ler os textos dos modelos e os nomes das imagens. (editor and the link's page)
28. Este texto é grande demais para conferir aqui. Mude na tela do modelo. (Claude's answer)
29. O assistente não publica nem emite documentos. Faça isso na tela do modelo. (Claude's answer)

## Gates

1. The user approves the texts, shown together with the designed screens. The four questions are answered.
2. After the user approves the pilot of item 8, the designer specifies, in its style, the editor, the style panel and the link's page. The user approves the four ready-made styles from rendered PDF pages, not from drawings.
3. **QA [Security] reviews the image upload and the assistant part of Amendment 3 before any of their code** (A3.13).
4. The old-layout reference files of A3.11 are merged before any change to the renderer.

## Slices

A3.12 of the ADR has the build order. Slices 1 and 2 prepare the API and appear on the screen with slice 3.

| # | Delivers | AC |
|---|---|---|
| 1 | proof of the old layout; the new layout with style, tables, header (without the logo) and footer | the API's part of 78, 79, 83 to 87, 99; 97 and 98 whole |
| 2 | images, the library and the logos | 78 (logo), 80 to 82, 100 |
| 3 | editing on the page | 88 to 90, and the screens of 78 to 87 and 99 |
| 4 | Claude | 91 to 96 |
| 5 | the whole acceptance test | 101 |

## Out of scope

- An uploaded PDF or Word file as a template; a Word download.
- Free positioning, text beside images, images inside cells, backgrounds and watermarks, side-by-side columns of text.
- Merged cells, tables inside tables, formulas, rows repeated from records.
- Font size, color or font per word; fonts sent by the user.
- Landscape or another paper size; a header on every page; a different footer per page.
- Claude publishing, issuing, or reading issued documents. Claude creating an image.
- Changes to fichas, and the rest of slice 2 of #87 (AC-74 to AC-77).

## Questions for the user

None open. The four of v1 were answered on 2026-12-24, all as recommended: T-5 to T-8.
