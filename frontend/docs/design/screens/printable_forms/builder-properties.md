# Construtor: the properties of each block and field type, and the validation per block

Part of `builder.md` (same route, the right pane "Propriedades"). Rules: `docs/product/features/printable-forms.md` AC-8 to AC-20, AC-14, AC-22; ADR 0035 D2 (the definition), D4 (validation: hard 422 vs warning), `docs/adr/0035-printable-forms.openapi.yaml` (`Field`, `Block`, `TemplateLimits`).

Numbers like 40, 60, 200 below are **today's `GET /printable-forms/limits`** (D-19, initial values): the screen reads them, never writes them. In the tables "(limit: `x`)" names the key of `TemplateLimits` the control reads.

## Anatomy of the pane

```
+----------------------------------------+
| Propriedades: Linha de campos (bloco 3)|
| ---------------------------------------|
| Colunas da linha                       |
| [ 1 ] [ 2 ] [ 3 ]                      |
|                                        |
| Campos                                 |
| Coluna 1: TRATORISTA:    [<][>] [Campo]|
| Coluna 2: Q/BOMBA:       [<][>] [Campo]|
|                                        |
| Campo: TRATORISTA:                     |
| Rótulo        [TRATORISTA:______] 11/40|
| Legenda (opcional) [nome de quem aplicou] 20/60 |
| Tipo          [Lista do sistema     v] |
| Lista         [Funcionários atuais  v] |
| Aceitar texto livre            (on)    |
| Obrigatório para emitir        (off)   |
| Limpar ao duplicar             (off)   |
| [ Remover campo ]                      |
+----------------------------------------+
```

- `h2` of the pane: "Propriedades: {tipo do bloco} (bloco {n})". Sections inside are `h3`, separated by `Separator`, not cards (6.3).
- Controls apply **at once** (they feed the autosave): no "Salvar" button, so `Switch` is the on/off control (5.1 allows it when a change applies at once), `ToggleGroup` for a short exclusive choice, `Select` for up to 7 options, `Input` with a counter for text. Every text has a counter "{n}/{máx}" at the right of its label from 80% of the limit; **never `maxLength`** (a silent cut is refused by 6.3): over the limit the field is invalid with "O texto passa do limite de {n} caracteres." (AC-23's message, reused for every text the builder asks).
- Text typed in the pane follows AC-23's character rule: a control character, a bidi or zero-width character, or one the fonts cannot draw (an emoji) is refused with "O texto tem caracteres que não podem ser impressos." under the field. Pasting text with a line break into a one-line field turns each break into a space (the field never holds a break); the text box block is the only place for a break (AC-12).
- The first control of the pane takes the focus when a block is added; when a block is selected by the list, focus stays in the list.

## Header (AC-8, AC-39)

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Logotipo | `RadioGroup` of three rows: "Logotipo da companhia", "Logotipo próprio do modelo", "Sem logotipo" (each with a one-line hint and, for the first, the company logo's thumbnail or "A companhia não tem logotipo.") | yes | "Logotipo da companhia" | the 422 of a logo not found: "Logotipo não encontrado. Envie o logotipo de novo." | `logo` (`{ source: company }`, `{ source: template, logo_id }`, `{ source: none }`) |
| (own logo) | the thumbnail, "Trocar logotipo" and "Escolher entre os já enviados" (`builder-header-logo.md`) | when "próprio" is chosen: yes | none | "Escolha ou envie o logotipo do modelo." (new; an incompleteness, warning) | `logo.logo_id` |
| Título | text, counter | yes | the template's name (AC-1) | "Informe o título da ficha." (new) · the 60-character message | `title` (limit: `lengths.title`) |
| Subtítulo (opcional) | text, counter | no | empty | the 120-character message | `subtitle` (limit: `lengths.subtitle`) |

Hints of the three logo rows: "O logotipo que a companhia cadastrou. Se a companhia trocar o logotipo, as próximas fichas saem com o novo. As fichas já emitidas não mudam." · "Um logotipo só deste modelo." · "A ficha sai sem logotipo." The page shows "Nº ____" under the title and the subtitle by itself; no control for it.

## Field row (AC-9, AC-14)

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Colunas da linha | `ToggleGroup` 1, 2, 3 (names "1 coluna", "2 colunas", "3 colunas") | yes | 1 | none | `columns` (limit: `row_columns`) |

Cells: a list of the row's cells, one row of controls each: "Coluna {k}: {rótulo}" or "Coluna {k}: vazia"; the button "Adicionar campo" on an empty cell (it creates a **Texto** field with an empty label and selects it) or "Editar campo" on a filled one; "Mover para a esquerda" / "Mover para a direita" (icon buttons; they swap two cells, an empty cell included, with the polite status "Campo movido para a coluna {k}."). Reducing the columns when the dropped cells hold fields opens a `ConfirmDialog` simple "Mudar para {n} colunas?" with the body "{Rótulo} sai da linha. Esta ação não pode ser desfeita." for one field and "{Rótulos} saem da linha. Esta ação não pode ser desfeita." for more and "Cancelar" / "Mudar"; a dropped field that a computed column uses refuses the change with "Este campo é usado no cálculo de {coluna}." (an inline `Alert`, the control stays). Increasing adds empty cells. A time range makes the row two lines tall on the page: a helper under "Tipo" says "Um horário com início e fim ocupa duas linhas na página." (new; D3).

Each cell's field uses "Common field properties" and its type's settings, below. A cell has "Remover campo" (empties the cell, no confirmation for an unfinished field, `ConfirmDialog` simple "Remover o campo {rótulo}?" for one with a label; refused with the computed message above when used).

## Common field properties (a field row's cell, a table column, a text box)

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Rótulo | text, counter | none | yes | empty | "Informe o rótulo do campo." (new; "…da coluna." in a table, "…da caixa." in a text box) · the 40-character message (30 for a column) | `label` (limit: `lengths.label`, `lengths.column_label`) |
| Legenda (opcional) | text, counter | none | no | empty | the 60-character message (40 for a column) | `caption` (limit: `lengths.caption`, `lengths.column_caption`) |
| Tipo | `Select`: Texto, Número, Número com medida, Data, Hora, Horário com início e fim, Lista de opções, Lista do sistema | none | yes | Texto (the first control of a new field) | none | `type` = `text`, `number`, `quantity`, `date`, `time`, `time_range`, `choice`, `system_list` |
| Obrigatório para emitir | `Switch` | none | no | off | none | `required` |
| Limpar ao duplicar | `Switch` | none | no | **on for Data and Hora, off for the others**; it follows the type until the member touches it | none | `clear_on_duplicate` |

Helpers: under "Rótulo" "Sai impresso como você digitar, por exemplo TALHÃO:." (a column: "Sai impresso no alto da coluna."); under "Legenda" "Um texto pequeno embaixo do rótulo, por exemplo nome do talhão."; under "Obrigatório para emitir" "A ficha só sai se este campo estiver preenchido. Na ficha em branco isso não vale." (a column: "Vale para cada linha preenchida. A tabela pode sair vazia."); under "Limpar ao duplicar" "Ao duplicar uma ficha emitida, este campo volta vazio."

**Changing the type of a field** creates **a new field id** (the ADR never reuses an id for another type; D2) and resets the type's settings to their defaults, keeping the label, the caption, and "Obrigatório para emitir". The `Select` says so in its helper: "Mudar o tipo apaga as configurações do tipo anterior." And, for a field that exists in the newest published version (the builder holds both definitions): "Este campo já está na versão publicada. Se você mudar o tipo, as fichas antigas não levam o valor dele ao duplicar." (new). A field a computed column uses cannot change to a type that column does not accept: the `Select` keeps the old type and the inline `Alert` says "Este campo é usado no cálculo de {coluna}."

## Settings of each field type (AC-15 to AC-20)

### Texto (`text`)

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Limite de caracteres | integer `Input`, `inputMode="numeric"` | yes | 60 (limit: `text_max_chars.default`) | "Use de {min} a {max} caracteres." (new; 1 to 200) | `max_chars` |

### Número (`number`)

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Casas decimais | `Select` 0, 1, 2, 3 | none | yes | 2 | none | `decimals` (limit: `number.max_decimals`) |
| Valor mínimo (opcional) | `DecimalInput` | decimal comma | no | empty = "maior que 0" | "Use um valor até {máx}." (new) · "O mínimo não pode ser maior que o máximo." (new) | `min` (empty sends `min_exclusive: "0"`) |
| Valor máximo (opcional) | `DecimalInput` | decimal comma | no | empty = "até 9.999.999" | "Use um valor até 9.999.999." (the value from `number.default_max`) | `max` |
| Texto depois do valor (opcional) | text, counter | none | no | empty | the 10-character message | `suffix` (limit: `lengths.suffix`) |

Helpers: minimum "Sem valor, a ficha só aceita números maiores que 0."; maximum "Sem valor, vale até 9.999.999."; suffix "Sai impresso depois do número, como alq em “10 alq”. Não muda o valor."

### Número com medida (`quantity`)

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Medidas aceitas | a `fieldset` of five `Checkbox`: ml, L, g, kg, un (fixed order) | yes, at least one | none checked on a new field (see below) | "Escolha pelo menos uma medida." (new) | `units` |
| Medida inicial | `Select` of the checked ones; shown only when two or more are checked | yes | the first checked | none | the first of `units` |
| Casas decimais | `Select` 0 to 3 | yes | 3 | none | `decimals` |
| Valor mínimo, Valor máximo | as Número | no | "maior que 0", "até 9.999" (limit: `quantity.default_max`) | as Número | `min`, `max` |

Default of "Medidas aceitas": **none checked** on a new field, so the member decides; the field is "Incompleto" until one is checked (warning, not a block on saving). The helper under the group says "O ml e o L medem volume; o g e o kg, peso; o un conta unidades. Quem preenche escolhe a medida de cada valor." (new). An "Em uma coluna calculada" helper is under "Coluna calculada" (below).

### Data, Hora (`date`, `time`)

No settings. Helpers: Data "Qualquer data, inclusive futura. Sai como dd/mm/aaaa." · Hora "Sai como HH:MM."

### Horário com início e fim (`time_range`)

No settings. Helper: "Sai como “das HH:MM às HH:MM”. Quem preenche pode deixar um dos lados em branco."

### Lista de opções (`choice`, AC-18)

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Opções | `ReorderableRows`: a text `Input` per option (counter), "Subir a opção {n}", "Descer a opção {n}", "Remover a opção {n}" | 2 to 20 (limit: `choice_options`), each up to 40 characters | two empty options | "Informe o texto da opção." (new) · "Já existe uma opção com este texto." (new) · "A lista precisa de pelo menos 2 opções." · the 40-character message | `options[].label` (`id` created by the builder) |
| (button) | "Adicionar opção" (disabled at the limit, `choice_options.max`, 20 today, with the line "A lista pode ter no máximo {máx} opções.", new) | | | | |

Under the group a **fit line**: "As opções são impressas todas na mesma linha, cada uma com uma caixa. Quem preenche marca uma." (helper); and **the fit warning** from the preview `details` for this path, as an `Alert` `warning` inside the pane (role `status`), the API's text in a field row "As opções não cabem na largura do campo. Use menos opções, textos mais curtos ou menos colunas nesta linha." and in a table column "As opções não cabem na largura da coluna. Use menos opções, textos mais curtos ou uma coluna mais larga." It is a warning while editing (the draft saves, AC-18) and **blocks the publish** with the same text (AC-2).

### Lista do sistema (`system_list`, AC-19)

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Lista | `Select`: "Talhões" (**only on a farm**), "Funcionários atuais", "Insumos" | yes | none (the field is "Incompleto" until chosen) | "Escolha a lista." (new) | `list` = `fields`, `current_employees`, `inputs` |
| Aceitar texto livre | `Switch` | no | **on** | none | `free_text` |

Hints under "Lista": Talhões "Os talhões cadastrados e não removidos. Se dois tiverem o mesmo nome, sai também a propriedade." · Funcionários atuais "Quem trabalha na companhia e não foi desligado." · Insumos "Os produtos cadastrados que não são grão." Hint under the switch, on: "Se o nome não estiver no cadastro, quem preenche pode digitar." and off: "Só vale quem está no cadastro. Se faltar alguém, cadastre antes."

## Section title (AC-10)

| Label | Type | Required | Validation message | API field |
|---|---|---|---|---|
| Texto | text, counter | yes | "Informe o texto do título." (new) · 60-character message | `text` (limit: `lengths.section_title`) |
| Observação ao lado (opcional) | text, counter | no | 120-character message | `side_note` (limit: `lengths.side_note`) |

A table's title is the section title block above it; the table has no title of its own.

## Static note (AC-10)

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Texto | `Textarea` (3 rows, the **Enter key does nothing** and pasted breaks become spaces, as the one-line fields), counter | yes | empty | "Informe o texto da nota." (new) · "O texto passa do limite de 300 caracteres." | `text` (limit: `lengths.static_note`) |
| Estilo | `RadioGroup`: "Normal", "Pequeno em itálico" | yes | Normal | none | `style` = `normal`, `small_italic` |

## Table (AC-11, AC-20)

```
Linhas  [ - ] [ 13 ] [ + ]            (1 a 30)
Colunas  (1 a 6)
 1  PRODUTO     Lista do sistema   largura 4   [Editar] [↑] [↓] [Remover]
 2  L. ALQ      Número com medida  largura 1   [Editar] [↑] [↓] [Remover]
 3  L. BOMBA    Número com medida  largura 1   [Editar] [↑] [↓] [Remover]   calculada
[ + Adicionar coluna ]
```

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Linhas | stepper `Input` (− and +, 44 px on phones) | yes | 5 | "Use de {min} a {max} linhas." (new; 1 to 30; limit: `table_rows`) | `rows` |
| Colunas | `ReorderableRows` of the columns: the label, the type, the width, "Editar coluna", "Subir a coluna {n}" (named "Mover a coluna {n} para a esquerda" in the polite status), "Descer a coluna {n}", "Remover a coluna {n}" | 1 to 6 (limit: `table_columns`) | two text columns on a new table | "A tabela pode ter no máximo {n} colunas." (new) | `columns` |

A column opens "Common field properties" plus the type's settings, and these two:

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Largura | `Select` 1 to 6 (names "1 parte" … "6 partes") | yes | 1 | none | `width` (limit: `column_width_parts`) |
| (line) | "Esta coluna ocupa {p}% da largura." — the share of the page width, from the sum of all widths | | | | |

Widths are **parts** of the page width split among the columns (a column of 4 with two of 1 takes 67%). The label limit of a column is 30 and its caption 40 (not the field row's 40 and 60). A "Lista de opções" or "Lista do sistema" column follows the type's rules above.

**Removing or moving a column:** a column that a computed column uses cannot be removed: the "Remover a coluna {n}" button is `aria-disabled` and the visible line under the row says "Esta coluna é usada no cálculo de {coluna}." (AC-20). The same line shows when the member changes its type to one the calculation does not accept.

### Coluna calculada (AC-20, AC-35, AC-36)

Shown on a column of type **Número** or **Número com medida** only.

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Coluna calculada | `Switch` | no | off | none | `computed` (`null` when off) |
| Multiplicar a coluna | `Select` of the other columns of the same table that are Número or Número com medida and not calculated | yes, when on | none | "Escolha uma coluna de número e um campo de número do cabeçalho." | `computed.source` |
| pelo campo do cabeçalho | `Select` of the fields of type **Número** in the template's field rows, each as "{rótulo} (bloco {n})" | yes, when on | none | the same message | `computed.factor` |
| Permitir alterar à mão | `Switch` | no | on | none | `overridable` |

```
[x] Coluna calculada
    L. BOMBA = [ L. ALQ v ] × [ Q/BOMBA (bloco 3) v ]
    [x] Permitir alterar à mão
```

- The formula reads back as one line, "L. BOMBA = L. ALQ × Q/BOMBA", in `tabular-nums`, tied to the `Select`s by `aria-describedby`; it is also the column's summary in the list ("calculada").
- "O resultado sai na medida mais legível: 1.000 ml viram 1 L, 1.000 g viram 1 kg. A medida acompanha a da coluna {origem}." (helper, from AC-35 and AC-20). **Units are decided (ADR 0035 Amendment 1, item 6):** on a calculated "Número com medida" column the builder does not choose the units: "Medidas aceitas" is shown **read-only** (the units as plain text with the line "A medida da coluna calculada segue a de {coluna}."), copied from the source column and **copied again whenever the source's units change**. They are what an override may type (AC-36). The API refuses at publish a calculated column whose units differ from its source's, on `blocks.<t>.columns.<f>.units`, with the same sentence. Turning the switch off gives the column editable units again.
- Under "Obrigatório para emitir" of a calculated column: "Se a coluna de origem ou o campo do cabeçalho estiver vazio, esta coluna sai em branco para preencher à mão." (new; from the ADR).
- **No candidates** (no other number column, or no Número field in the field rows): the two `Select`s are disabled and an `Alert` `info` says "Para calcular, a tabela precisa de outra coluna de número e o modelo de um campo de número em uma linha de campos." (new). The Switch stays on and the column is "Incompleto".
- A field used as the factor cannot be removed or change type: "Este campo é usado no cálculo de {coluna}." (shown where it is removed, see "Field row").
- The member never types a formula: only the two `Select`s. Nothing chained (a calculated column is not offered as a source), no other function (D-13).

## Text box (AC-12)

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Rótulo | text, counter | yes | "OBS:" | "Informe o rótulo da caixa." (new) · the 40-character message | `field.label` |
| Altura (linhas) | stepper `Input` | yes | 6 | "Use de 2 a 20 linhas." (new; limit: `text_box_lines`) | `lines` |
| Limite de caracteres | integer `Input` | yes | 1.000 (limit: `text_box_max_chars`) | "Use de 1 a 1.000 caracteres." (new) | `field.max_chars` |
| Obrigatório para emitir | `Switch` | no | off | none | `field.required` |
| Limpar ao duplicar | `Switch` | no | off | none | `field.clear_on_duplicate` |

Helpers: "Quem preenche pode pular linha. O texto que não couber na caixa impede a emissão da ficha." (AC-12, AC-27). At most **3** text boxes (limit: `text_boxes`).

## Signature lines (AC-13)

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Linhas de assinatura | `ReorderableRows`: per line a "Rótulo" and a "Legenda (opcional)"; "Subir a linha {n}", "Descer a linha {n}", "Remover a linha {n}", "Adicionar linha" | 1 to 4 (limit: `signature_lines`) | one empty line | "Informe o rótulo da assinatura." (new) · the 40-character and the 60-character messages · "Use de 1 a 4 linhas de assinatura." (new, at the ends) | `lines[].label`, `lines[].caption` (limit: `lengths.label`, `lengths.caption`) |

Helper: "As linhas ficam lado a lado e ninguém as preenche no sistema: a pessoa assina no papel." The block may sit anywhere in the order (usually last); one per template (limit: `signature_blocks`).

## Validation per block: when, and how it shows

Two levels, as the API has (ADR D4): **hard** (a limit or a safety rule: refused with a 422 on the save and on the preview; the screen avoids sending it) and **incomplete** (a warning on the preview, saved with the draft, refused only by "Publicar").

| Block | Rule | Level | When it shows | Message | Path (API) |
|---|---|---|---|---|---|
| Template | more fields, tables, text boxes, or blocks than the limit | hard (prevented) | the menu item is disabled with the reason; the API's message if sent | "O modelo pode ter no máximo {n} {campos \| tabelas \| caixas de texto \| blocos}." | `blocks` |
| Template | the blank page passes one A4 page | incomplete | the preview at once | "O modelo passa de uma página." (page) · publish: "O modelo passa de uma página. Remova blocos ou diminua linhas antes de publicar." | `block`, `excess_mm` (publish), `fits` (preview) |
| Any text | over its length | hard | on typing (counter and message) | "O texto passa do limite de {n} caracteres." | the field's path |
| Any text | an unprintable character | hard | on typing, on paste | "O texto tem caracteres que não podem ser impressos." | the field's path |
| Header | empty title | incomplete | on blur, in the list ("Incompleto"), and at publish | "Informe o título da ficha." | `blocks.<id>.title` |
| Header | an unknown or another company's logo | hard | on save, publish, preview | "Logotipo não encontrado. Envie o logotipo de novo." | `blocks.<id>.logo` |
| Header | "Logotipo próprio" without a logo chosen | incomplete | on the choice, at publish | "Escolha ou envie o logotipo do modelo." | `blocks.<id>.logo` |
| Header | the company has no logo | notice (not a rule) | the preview's `company_logo: false` | "A companhia não tem logotipo. Cadastre-o nas configurações da companhia." | none |
| Field | empty label | incomplete | on blur, at publish | "Informe o rótulo do campo." | `...<field>.label` |
| Field | a "Lista do sistema" without a list | incomplete | at publish | "Escolha a lista." | `...<field>.list` |
| Field | a "Número com medida" without a unit | incomplete | at publish | "Escolha pelo menos uma medida." | `...<field>.units` |
| Número | min above max | hard | on typing | "O mínimo não pode ser maior que o máximo." | `...<field>.min` |
| Lista de opções | fewer than 2 options | incomplete | at publish and in the preview's details | "A lista precisa de pelo menos 2 opções." | `...<field>.options` |
| Lista de opções | an empty option | incomplete | on blur, at publish | "Informe o texto da opção." | `...<field>.options` |
| Lista de opções | a repeated option label | incomplete: the draft saves and **publish refuses**; the screen also prevents it by marking the second one on typing | on blur, at publish | "Já existe uma opção com este texto." | `...<field>.options` |
| Tabela | a calculated column whose units differ from its source's | incomplete (publish refuses; the screen copies the units, so it only happens when the source changed meanwhile) | at publish | "A medida da coluna calculada segue a de {coluna}." | `blocks.<t>.columns.<f>.units` |
| Título de seção, Nota fixa | empty text | incomplete | on blur, at publish | "Informe o texto do título." · "Informe o texto da nota." | `blocks.<b>.text` |
| Lista de opções | options do not fit one line | incomplete (warning, publish refuses) | the preview's details | the two fit messages above | `blocks.<row>.cells.<field>.options`, `blocks.<table>.columns.<field>.options` |
| Table | a computed column without source or factor | incomplete | the preview's details, at publish | "Escolha uma coluna de número e um campo de número do cabeçalho." | `blocks.<id>.columns.<field>.computed` |
| Table | removing a column or field a calculation uses | prevented | where the remove is | "Esta coluna é usada no cálculo de {coluna}." (a field: "Este campo é usado no cálculo de {coluna}.") | none (the screen refuses) |
| Table, Text box | rows or lines out of range | hard (prevented by the stepper) | on typing | "Use de {min} a {max} linhas." | `blocks.<id>.rows`, `blocks.<id>.lines` |
| Signatures | a second block | prevented | the menu | "O modelo já tem linhas de assinatura. Edite o bloco que existe." | none |
| Signatures | empty label of a line | incomplete | on blur, at publish | "Informe o rótulo da assinatura." | `blocks.<id>.lines.<i>.label` |

**When the problems show.** While the member types, only the rules that can be known at once (length, characters, min over max) mark the field, after the field is touched. Incompleteness is **not** shown in red while the member is still building: the block shows the word "Incompleto" in the list (and the field's reason when it is selected, in `text-muted-foreground` with `TriangleAlert`), and turns into an error (the field's `FieldError`) after the first "Publicar" try, which brings all of them at once (`builder.md`, Publish).

### Drafts that are not finished

**Confirmed (ADR 0035 Amendment 1, item 5):** the draft saves half-built blocks: an empty label, option label, title, column label, signature label, section-title text or static-note text; a list with fewer than two options or none; repeated option labels; a system list with no list chosen; a "Número com medida" with no unit; a header on "Logotipo próprio do modelo" with no logo chosen. They come back in the preview's `details` on their path and **only "Publicar" refuses them**. Only a text over its length, a count over its limit, characters, ids, and a `logo_id` unknown or of another company are a hard 422 on save. A new block starts with empty required texts (a default like "Novo campo" would reach the paper).

### Paths: how the screen finds the field of an error

`details[].path` and `PathMessage.path` are read as:

| Path | Where the screen puts it |
|---|---|
| `name` | the template's name (the rename dialog) |
| `blocks` | the counters line and the "Adicionar bloco" menu (also a header missing or not first) |
| `blocks.<b>` | the block as a whole (for example the block of `template_overflow`) |
| `blocks.<b>.cells.<f>` or `.columns.<f>` with no property | the field as a whole (for example an id reused with another type) |
| `values.<f>`, `values.<t>.<row>.<f>`, `values.<t>` | the fill screen (`fill.md`); `<t>` alone is the table as a whole |
| `blocks.<b>.title`, `.subtitle`, `.text`, `.side_note`, `.style`, `.rows`, `.lines` | the block `<b>`, the property of that name |
| `blocks.<b>.logo` | the header's "Logotipo" group |
| `blocks.<b>.cells.<f>.<prop>` | the block `<b>`, the cell with field id `<f>`, the property (`label`, `caption`, `max_chars`, `decimals`, `min`, `max`, `suffix`, `units`, `options`, `list`, `free_text`, `width`, `required`, `type`, `min_exclusive`, `computed`; an empty slot has no path) |
| `blocks.<b>.columns.<f>.<prop>` | the same, in a table's column |
| `blocks.<b>.field.<prop>` | the text box's field |
| `blocks.<b>.lines.<i>.label`, `.caption` | the i-th signature line (0-based) |
| a path the screen does not know | the block (the first two segments), or the `Alert` at the top of the pane with the API's message |

A selected block with problems opens its pane with the first problem's field in view; a problem in a non-selected block is only the mark in the list.

## States of the pane

| State | What the user sees |
|---|---|
| Nothing selected | `Empty`-style text "Escolha um bloco na lista ou na página para mudar as propriedades." |
| Block loaded | the sections above |
| A field of the block has a problem | `FieldError` under it after blur or after a publish try; the block has "Corrigir" or "Incompleto" in the list |
| A limit reached | the control stops at the limit with its line ("A lista pode ter no máximo {máx} opções.") |
| Archived template | every control disabled (Q-D2) |

## Responsive

The pane is 340–380 px wide on desktop. Below 1024 px it is the "Propriedades" tab; below 768 px every control is 44 px high, the steppers' buttons 44 px, the options and columns rows stack (the text, then the three buttons on a second line, each 44 px), and the `Select`s open as bottom `Sheet`s (5.1).

## Accessibility

- Every control has a visible label (6.3); the hidden labels of the repeated rows follow 6.21: "Texto da opção {n}", "Rótulo da coluna {n}", "Tipo da coluna {n}", "Largura da coluna {n}", "Rótulo da assinatura {n}", "Legenda da assinatura {n}".
- `ReorderableRows` uses the names and the polite statuses of 6.21: "Subir a opção {n}", "Descer a opção {n}", "Remover a opção {n}", "Opção {n} movida para a posição {m} de {total}.", "Opção {n} removida. {k} opções." The same for "coluna" and "linha de assinatura".
- A field's type change, a column that appears or goes away (the settings of the type), and the computed controls announce politely "Configurações de {tipo} mostradas" / "Configurações de {tipo} ocultas" (6.3).
- `FieldError`s are tied by `aria-describedby`; the incompleteness reason (not yet an error) is also tied, and its icon is `aria-hidden` beside the words.
- The `Switch`es have the visible label as the name and the helper as the description; the state is the switch's own (and the words "ligado/desligado" are not repeated).
- The counters are plain text tied by `aria-describedby`; they update politely at most once a second and only near the limit.

## Acceptance criteria covered

AC-8, AC-9, AC-10, AC-11, AC-12, AC-13, AC-14 (the limits are read and enforced), AC-15, AC-16, AC-17, AC-18 (fit warning), AC-19, AC-20 (the two `Select`s and the removals), AC-22 and AC-2 (what blocks the publish), AC-23's character rule for builder texts, AC-39 (the header's three choices).
