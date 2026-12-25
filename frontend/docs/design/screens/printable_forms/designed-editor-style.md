# Designed document editor: the style panel (V-8a)

Part of `designed-editor.md`: the tab "Estilo" of the side panel (a `Sheet` below 1024 px). **Covers:** AC-86, AC-87. A change shows on the page at once and autosaves; there is no "Aplicar".

```
Estilo
( Clássico ) ( Moderno )        four cards in a 2 x 2 grid, each with a
( Campo )    ( Formal )         small drawing of a title and a table
Estilo ajustado   [Voltar ao estilo Campo]
Cor de destaque
 (o)(o)(o)(o)(o)(o)(o)(o)  [Outra cor]     Verde
Fonte                [ DejaVu Sans v ]
Títulos de seção     [ Simples | Com linha | Em caixa ]
Espaçamento          [ Compacto | Normal | Amplo ]
```

## Ready-made styles (initial values, to be approved from rendered PDF pages)

| Style | Accent | Font | Títulos de seção | Table look | Espaçamento |
|---|---|---|---|---|---|
| Clássico | Preto | DejaVu Sans | Simples | Linhas | Normal |
| Moderno | Azul | Liberation Sans | Com linha | Faixas | Normal |
| Campo | Verde | DejaVu Sans | Em caixa | Faixas | Normal |
| Formal | Vinho | Liberation Serif | Com linha | Grade | Amplo |

Choosing a style fills the five values, sets every table's look, and becomes the look of new tables. It changes no text. It needs no confirmation: "Desfazer" goes back.

## Fields

| Label | Type | Default | API field |
|---|---|---|---|
| Estilo | `RadioGroup` as cards | "Clássico" | `style.preset` |
| Cor de destaque | `RadioGroup` of 8 swatches, each named; the chosen one has a check mark and its name in text | the style's | `style.accent` (`#RRGGBB`, upper case) |
| Outra cor | `Popover`: native color input and `Input` "#RRGGBB", "Usar esta cor" | | `style.accent` |
| Fonte | `Select`: "DejaVu Sans", "Liberation Sans (parecida com Arial)", "Liberation Serif (parecida com Times)" | the style's | `style.font` |
| Títulos de seção | `ToggleGroup` single, always one on | the style's | `style.section` (`plain`, `ruled`, `boxed`) |
| Espaçamento | `ToggleGroup` single | the style's | `style.spacing` (`compact`, `normal`, `wide`) |

Swatches: Preto `#1A1A1A`, Cinza `#4B5563`, Verde `#1F6B3A`, Azul `#1F4E8C`, Petróleo `#0F5E66`, Vinho `#7A1F35`, Marrom `#6B4423`, Roxo `#4C3A8C`. These are colors of the printed document, not theme tokens.

- Contrast below 4,5:1 on white: the color is not applied; under the field, "Esta cor é clara demais para ler no papel. Escolha uma cor mais escura." A malformed code: "Escreva a cor como #1F6B3A."
- "Estilo ajustado" (with "Voltar ao estilo {nome}") shows when any value, or a table's look, differs from the chosen style.
- Help under "Títulos de seção": "Vale para cada Título e o texto até o próximo." When there is no Título: "O texto ainda não tem Título."
- Section frames follow ADR 0035 A3.3: they close before the next Título, a page break and the signatures.
- On a template in the old layout, any change here asks the AC-99 question first.
- Read-only (archived, conflict, no permission): every control disabled.

**Accessibility:** each group is a `fieldset` with a visible legend; arrows move inside a group; a style card's accessible name is "{nome}: {cor}, {fonte}" and its drawing is `aria-hidden`; targets 44 px on phones.

**Components:** `Tabs`, `RadioGroup`, `ToggleGroup`, `Select`, `Popover`, `Input`, `Button`. New, local: `StylePanel`, `StylePresetCard`, `AccentPicker`.
