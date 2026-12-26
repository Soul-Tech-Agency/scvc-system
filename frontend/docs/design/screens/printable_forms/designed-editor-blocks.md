# Designed document editor: tables (V-8b) and images (V-8c)

Part of `designed-editor.md`. **Covers:** AC-80 to AC-85, AC-89, AC-90. Limits come from `GET /printable-forms/limits`, never hard-coded; the numbers below are today's values. A new block goes after the block with the cursor; on an empty body, at the start.

# Tables (V-8b)

## Insert

"Inserir tabela" opens a `Dialog`, which comes from the bottom on phones:

| Label | Type | Default | Message | API field |
|---|---|---|---|---|
| Colunas | integer `Input` | 2 | "Use de 1 a 6 colunas." | `columns` |
| Linhas | integer `Input` | 3 | "Use de 1 a 60 linhas." | `rows` |
| Primeira linha é cabeçalho | `Switch` | on | | `header_row` |

"Cancelar" / "Inserir". The cursor lands in the first cell.

**"Inserir quadro resumo"** inserts at the start of the body, with no dialog, a table of 2 columns (widths 1 and 2), header row "Item" / "Informação", in the style's look:

Vendedor · CPF/CNPJ · Produto · Safra · Quantidade · Preço por saca · Valor total · Condição de pagamento · Período de entrega

Each value cell holds the matching chip of the catalog. On a sale contract the first two rows use the Comprador. One constant, `SUMMARY_SOURCES`, says which data sources offer it; a contract source left out of it hides the item. With "Nenhum registro" or "Um parceiro" the menu item is disabled with "O quadro resumo usa os dados de um contrato." It is an ordinary table afterwards. Toast: "Quadro resumo inserido."

## In the cell

Text, bold, italic, underline, line break (Enter or Shift+Enter), chips. No title, list, image or table inside a cell; those controls are disabled with "Não vale dentro de uma tabela." (visible in the phone's "Mais formatação" and in the "Inserir" menu; `title` and description on the toolbar buttons). Alignment is per column.

## Card "Tabela"

| Label | Type | Default | API field |
|---|---|---|---|
| Aparência da tabela | `ToggleGroup` "Linhas", "Grade", "Faixas" | the style's | `look` |
| Primeira linha é cabeçalho | `Switch` | | `header_row` |
| Coluna {n}: largura | integer `Input` 1 to 12, with "{p}% da linha" beside it | 1 | `columns[].width` |
| Coluna {n}: alinhamento | `Select` "Esquerda", "Centro", "Direita" | Esquerda | `columns[].align` |

Width message: "Use um número de 1 a 12." Help: "A largura é a parte de cada coluna. 1 e 2 dão um terço e dois terços."

Buttons: "Adicionar linha", "Adicionar coluna", "Remover linha", "Remover coluna" (the cursor's), "Mover para cima", "Mover para baixo", "Remover tabela" (`text-destructive`). No confirmation: "Desfazer" restores; toast "Tabela removida." with "Desfazer". The same actions are in a toolbar menu "Tabela", shown while the cursor is in a table.

## Keyboard

Tab and Shift+Tab move between cells. Tab on the last cell leaves the table to the block after it (Shift+Tab on the first, to the one before), where Tab leaves the editor as today: no trap, and Tab never adds rows. When there is no block there, an empty paragraph is created, so text can go before or after a table. Arrows move by line across cells. The hint "Tab muda de célula." is in "Atalhos do teclado". Each cell is announced "Linha {r}, coluna {c}".

## Limits and long content

| Case | Message |
|---|---|
| 7th column | "A tabela pode ter no máximo 6 colunas." |
| 61st row | "A tabela pode ter no máximo 60 linhas." |
| 201st cell in a table | "A tabela pode ter no máximo 200 células." |
| 401st cell in the document | "O documento pode ter no máximo 400 células de tabela." |
| At publish, a column too narrow for a number, date or document | "Coluna estreita demais para {campo}. Aumente a largura." The problem link selects the table and focuses that column's width |
| Last row or column | the remove button is `aria-disabled`, so it keeps the focus: "Para apagar tudo, use Remover tabela." |

Disabled add buttons show the reason as visible text. A long word breaks inside its cell and the row grows.

## Paste (AC-90)

A pasted table becomes a table with only the text. Over the limits it is cut at the limit, with "A tabela colada passou do limite. Confira as últimas linhas e colunas." Merged cells are separated. After a paste that dropped something: "Colado só com o texto e as tabelas. Fontes, cores e imagens ficaram de fora." (replaces today's paste notice).

- Kept: the text, one line per paragraph or line break of the cell, and known variables and free fields. The first row is the header when it is a `thead` or all `th`. Everything else in the cells is dropped; nothing is kept as HTML.
- A table copied from this editor keeps its look, columns and bold, italic and underline too. Cells copied from it keep bold, italic and underline.
- A caption becomes a paragraph before the table.
- A table of one cell only lays the page out: its content goes in as text. A table inside a cell becomes lines of that cell.
- Pasting with the cursor in a cell: text goes into the cell as lines; a table, even with empty paragraphs beside it, fills the cells from the cursor on, and what doesn't fit is left out with the limit's notice. A page break or a picture alone changes nothing in the cells; the picture shows the paste notice.
- In a draft in the old layout, a pasted table becomes paragraphs, with today's notice.

# Images (V-8c)

## Insert

"Inserir imagem" opens a `Dialog` (bottom `Sheet` on phones), title "Inserir imagem", `Tabs` "Enviar imagem" and "Imagens já enviadas".

**Enviar imagem**

| Label | Type | Required | Default | Message | API field |
|---|---|---|---|---|---|
| Arquivo | `FileInput` of design system 6.17, `image/png,image/jpeg` | yes | | "Envie uma imagem PNG ou JPEG." · "A imagem deve ter no máximo 5 MB." (logo: 1 MB) · "A imagem deve ter no máximo 4096 × 4096 pixels." · "O arquivo está vazio." · "Não foi possível ler esta imagem." | `file` |
| Nome da imagem | `Input`, up to 60 | yes | the file's name without extension, cut at 60 | "Escreva o nome da imagem." | `name` |

Help: "Quem edita os modelos desta companhia poderá ver esta imagem. O Claude pode ler o nome, não a imagem." Button "Enviar e inserir" (pending "Enviando…", row of `upload-file-row` with progress). `POST /printable-forms/images` with `purpose`. Success: inserted, selected, toast "Imagem enviada." A failure keeps the file and the name with "Tentar de novo". 429: "Muitas tentativas. Tente novamente mais tarde." Busy: "O sistema está ocupado. Tente de novo em instantes."

**Imagens já enviadas** (`GET /printable-forms/images?purpose=image`): grid of cards (thumbnail, name in up to two lines with the full name in `title`, size in pixels, date), search "Buscar imagem" by name, `RadioGroup` selection, "Usar esta imagem". Each card has a "…" menu with "Excluir imagem".

| State | Shows |
|---|---|
| Loading | 8 `Skeleton` cards |
| Empty | "Nenhuma imagem enviada" · "As imagens que você enviar para os modelos aparecem aqui." · "Enviar imagem" |
| No search result | "Nenhuma imagem com esse nome." |
| Error | "Não foi possível carregar as imagens." and "Tentar de novo" |
| Thumbnail fails | `ImageOff` with the name |

**Excluir imagem:** `ConfirmDialog`, "Excluir imagem {nome}?", "Excluir esta imagem para sempre? Nenhum modelo usa esta imagem. As cópias de segurança guardam o arquivo até vencerem.", "Cancelar" (focus) / "Excluir". `DELETE /printable-forms/images/{id}`. Success "Imagem excluída." 409: "Esta imagem está em um modelo e não pode ser excluída." 404: the list reloads.

## Card "Imagem"

| Label | Type | Default | Message | API field |
|---|---|---|---|---|
| Largura (mm) | integer `Input`, with pills "Pequena" (40), "Média" (80), "Largura toda" (160) | 80 | "A largura da imagem deve ficar entre 10 e 160 mm." | `width_mm` |
| Alinhamento | `ToggleGroup` "Esquerda", "Centro", "Direita" | Centro | | `align` |

Buttons "Trocar imagem", "Mover para cima", "Mover para baixo", "Remover imagem do documento" (toast with "Desfazer"; the file stays in the library). Help: "A proporção não muda. Se não couber no resto da página, a imagem vai inteira para a próxima." The number is the complete way to resize; there is no corner handle. The image's `alt` on screen is its name.

**The page and the print:** `e2e/real-backend-designed-editor.spec.ts` compares the sheet at 150% with the issued PDF: the place of each block on its page, the logo, the images, every column of the tables and signatures, the distances, the footer and the starts of pages, in the four styles and in "Compacto", within 1 pt (2 CSS px at that zoom: a browser rounds baselines and borders to whole pixels). A justified paragraph may break its lines elsewhere, because the engine narrows spaces to fit a word and a browser only widens them; the starts of pages come from the engine, so they stay right. The comparison leaves out the number of lines of justified paragraphs, the borders (their weight, and the box of a section that crosses pages, closed on each page only in print), the colors, the space at a page's start and the looks "Linhas" and "Grade". The measures are the engine's, repeated in `page-surface.css` and `page-surface.tsx`: a change to either side requires this run (`e2e-real-backend.yml`, by hand).

**A draft in the old layout** keeps its own print's distances, among them 6 pt above the place and date and the page number 34 pt from the end of the page. Three differences from its print are known and stay: "Adicionar cabeçalho" takes 39 pt at the top of the sheet; a period at the end of a right-aligned line prints outside the margin, so the text sits 2.7 pt further to the right than on the page; a justified paragraph may break its lines elsewhere, as above. No committed test compares this layout with its PDF.

**As built:** the page uses the engine's measures (width in mm, at most the text's width or the page's height; 8 × spacing above and below). The picture on the page is the thumbnail (`blob:`), so it is less sharp than in print. "Trocar imagem" opens the same dialog, titled "Trocar imagem", with "Enviar e usar"; the width and the alignment stay. An image used in the open document can't be deleted from the library: the menu says why. Names are searched without accents. Cutting or copying text leaves its images out, as pasted images are. Dragging inside the page moves nothing. Backspace at the start of the text after an image, and Delete at the end of the text before one, select the image; the next press removes it. A selected image or page break leaves only by Backspace, Delete, "Desfazer" or, for an image, its remove button: pasting something with no text keeps it. Cutting an image keeps it too, with "Para tirar, use Remover imagem do documento."; a page break can be cut and pasted back, and pasting it over itself adds no second one. For the logo, the same dialog says "logotipo" ("Escolher logotipo", "Logotipos já enviados", "Usar este logotipo").

**Refused by the server** (`body.<i>.image_id` in the preview or at publish): its message shows under the image, in the card and in an `Alert` above the page with "Ir à imagem"; in the list of publish problems it reads "Imagem {nome}: …" and leads to the card. The dashed box appears only when the image itself is gone (404 of the thumbnail).

## Limits

| Case | Message |
|---|---|
| 11th image | "O documento pode ter no máximo 10 imagens." ("Inserir imagem" disabled with this text) |
| Limits without the number of images or their width | no "Inserir imagem" and no image card |
| Over 6 MB together | "As imagens do documento passam do limite de 6 MB no total. Remova uma imagem ou use uma menor." (the server's, shown under the text) |
| Company at 200 | "A companhia já tem o máximo de 200 imagens de modelos. Use uma das já enviadas ou exclua uma que nenhum modelo usa." ("Enviar imagem" disabled with this text once the API says so) |
| Image gone (deleted meanwhile) | the block shows a dashed box "Imagem não encontrada. Envie a imagem de novo." with "Trocar imagem" and "Remover imagem do documento" |

## Reuse

`Dialog`, `Sheet`, `Tabs`, `FileInput`, `upload-file-row`, `ConfirmDialog`, `RadioGroup`, `Empty`, `Skeleton`, `ToggleGroup`, the library pattern of `builder-header-logo.md` (specified there; this is its first build, so build it once for `logo` and `image`). Tables: `prosemirror-tables` 1.8.5 (ADR 0035 A3.8). New, local: `TableCard`, `InsertTableDialog`, `ImageCard`, `ImageLibraryDialog`.
