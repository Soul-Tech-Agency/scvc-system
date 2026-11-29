# Acceptance walkthrough: the Ficha de Aplicação recreated with the builder alone (AC-45, D-12)

Not a screen: the path a user takes in `builder.md`, `builder-properties.md`, `fill.md`, and `issued-form.md` to rebuild the reference, written as the script of the end-to-end test (ADR 0035 D9: "the acceptance test proper is a frontend e2e") and as the check that **the builder can express the reference with no special case**. Every control below exists in the specs; if one is missing, the specs are wrong, not the test.

Inputs: `docs/product/features/printable-forms.md` AC-45 (steps 1 to 12), `docs/adr/0035-printable-forms-reference-layout.txt` (the positions to match, ±2 pt), the reference PDFs and `logo-scvc.png`.

## Before

| Step | Who | Screen | What |
|---|---|---|---|
| 0 | Owner | `/companhia#logotipo` | "Enviar logotipo" with `logo-scvc.png`, "Salvar logotipo" (`company-logo.md`) |
| 0 | Owner | `/formularios/modelos` | the company is a farm (the list "Talhões" exists) |

## Build (Ana, `printable_form_template:manage`)

| AC-45 step | Builder action | Settings typed or chosen |
|---|---|---|
| (create) | "Novo modelo" › name "Ficha de Aplicação" › "Criar modelo" | the builder opens with the header: title "Ficha de Aplicação" (the name), logo "Logotipo da companhia" |
| 1 Header | select block 1 | **Título** "FICHA DE APLICAÇÃO"; **Subtítulo** "Preencher no campo · entregar no escritório ao terminar o talhão" (typed with the symbol helper for "·", see "Characters" below); logo stays "Logotipo da companhia" |
| 2 Field row, 1 column | "Adicionar bloco" › "Linha de campos"; "Adicionar campo" in column 1 | Rótulo "TALHÃO:", Legenda "nome do talhão", Tipo "Lista do sistema", Lista "Talhões", "Aceitar texto livre" **off**, "Limpar ao duplicar" **on** |
| 3 Field row, 2 columns | "Adicionar bloco" › "Linha de campos"; Colunas "2 colunas" | col 1: "TRATORISTA:" / "nome de quem aplicou", "Lista do sistema", "Funcionários atuais", texto livre **on**; col 2: "Q/BOMBA:" / "alqueires por bomba", "Número", Casas decimais 2, Valor mínimo empty (greater than 0), Valor máximo "999,99", Texto depois do valor "alq" |
| 4 Field row, 2 columns | same | col 1: "D.i:" / "data de início", "Data"; col 2: "HORA INÍCIO:" / "hora que começou a aplicar", "Hora" |
| 5 Field row, 2 columns | same | col 1: "D.f:" / "data de fim", "Data"; col 2: "HORA TÉRMINO:" / "hora que terminou", "Hora" |
| 6 Section title | "Adicionar bloco" › "Título de seção" | Texto "HORÁRIOS BONS PARA APLICAR"; Observação ao lado "Ideal: temp. abaixo de 30 °C · umidade acima de 55% · vento de 3 a 10 km/h" |
| 7 Field row, 3 columns | "Linha de campos", "3 colunas" | "MANHÃ:", "TARDE:", "NOITE:", each "Horário com início e fim" |
| 8 Section title | "Título de seção" | Texto "PRODUTOS" |
| 9 Table, 13 rows | "Adicionar bloco" › "Tabela"; Linhas 13 (the new table has 2 columns: add a third with "Adicionar coluna") | col 1 "PRODUTO", "Lista do sistema", "Insumos", texto livre **on**, Largura 4 · col 2 "L. ALQ" / "dose por alqueire", "Número com medida", Medidas ml, L, g, kg, un (inicial ml), casas decimais 3 (default), Largura 1 · col 3 "L. BOMBA" / "quanto vai na bomba", "Número com medida", the same five units, Largura 1, **Coluna calculada** on: "L. ALQ" × "Q/BOMBA (bloco 3)", **Permitir alterar à mão** on |
| 10 Static note | "Adicionar bloco" › "Nota fixa" | Texto "Exemplo: Off Road 6 L/alq × 10 alq por bomba = 60 L na bomba.", Estilo "Pequeno em itálico" |
| 11 Text box | "Adicionar bloco" › "Caixa de texto" | Rótulo "OBS:", Altura 6 linhas (the ADR's fixture; the final height is the reference box's, tuned in the golden test), limit 1.000 |
| 12 Signatures | "Adicionar bloco" › "Linhas de assinatura"; "Adicionar linha" twice | "ASSINATURA DO TRATORISTA" / "quem aplicou"; "ASSINATURA DE QUEM FEZ A FOLHA" / "quem preencheu produtos e doses"; "RECEBIDO NA ENTREGA" / "assinatura e data" |

Order of the blocks on the list at the end: **12 blocks** and **14 fields** (10 in field rows, 3 table columns, 1 text box), well under the limits of 30 blocks, 40 fields, 2 tables, and 3 text boxes:

`1 Cabeçalho · 2 Linha (TALHÃO) · 3 Linha (TRATORISTA, Q/BOMBA) · 4 Linha (D.i, HORA INÍCIO) · 5 Linha (D.f, HORA TÉRMINO) · 6 Título (HORÁRIOS BONS PARA APLICAR) · 7 Linha (MANHÃ, TARDE, NOITE) · 8 Título (PRODUTOS) · 9 Tabela · 10 Nota fixa · 11 Caixa de texto (OBS:) · 12 Assinaturas`

Checks while building (the e2e asserts them):

- The preview shows one page ("O modelo passa de uma página." never appears) after block 12; the first four blocks' `top_mm` rise in the order above.
- No block is "Incompleto" at the end; "Publicar" is enabled.
- The autosave shows "Salvo às HH:MM" and the stored definition equals the fixture of ADR D9 **apart from the ids** (AC-45).
- The computed column's formula reads "L. BOMBA = L. ALQ × Q/BOMBA (bloco 3)".

## Publish

"Publicar" › the dialog "Publicar a versão 1 de Ficha de Aplicação?" › "Publicar": toast "Modelo publicado."; the list shows `Publicado`, `v1`, "Preencher".

## Fill and issue (Bruno, `issue` and `read`)

"Preencher" › the fill page. Values of AC-45:

| Field | Typed or chosen |
|---|---|
| TALHÃO | search "A", choose "A" |
| TRATORISTA | search "Jef…": the free text "Jeferson" (or the registered employee) |
| Q/BOMBA | `10` (the field shows the suffix "alq") |
| MANHÃ | das `06:00` às `10:00` |
| TARDE | das `15:00` às `19:00` |
| NOITE | empty |
| Produtos | Disperse `100` ml; Ubifol Zn + Multimicros `600` g; Galil `1` L; Match `500` ml; Miravis Pro `1,7` L; Abamectina `200` ml; Aureo `400` ml |

Checks: the **L. BOMBA** column fills as **1 L, 6 kg, 10 L, 5 L, 17 L, 2 L, 4 L** while he types; the page shows the values in blue ink and "Nº ____"; "Emitir" is enabled (no overflow, no required missing) › the ficha page opens "Ficha Nº 0001 emitida." › "Imprimir".

Then: the PDF is one A4 page with the reference's texts, fonts, sizes, and colors, "Nº 0001" top right under the title, and every text run within ±2 pt (`0035-printable-forms-reference-layout.txt`); the blank print ("Imprimir em branco" in the list) matches the blank reference the same way, with "Nº ____". The user approves the pages side by side once; they become the golden test (ADR D9).

Additional paths the same fixture covers: a duplicate of Nº 0001 (`?duplicar=`) with a talhão that was removed (the notice "Não estão mais cadastrados e ficaram em branco: TALHÃO."); the override of one computed cell ("Alterado à mão", then "Voltar ao cálculo"); a required PRODUTO column (AC-49) with an empty row 2 and a row 3 missing the product ("Preencha PRODUTO na linha 3.").

## Characters

The reference uses `·` (U+00B7) in two places, `×` (U+00D7) and `°` (U+00B0) in the note and the side note. A Brazilian keyboard does not have `·` or `×` without Alt codes, so **the walkthrough needs a way to type them**: the recommended `SymbolMenu` (a small button "Inserir símbolo" beside the subtitle, the side note, and the static note's field, listing `·`, `×`, `°`, `–`, `±`, `≤`, `≥`, `%`, each inserting at the cursor and announced "Símbolo inserido: {nome}"; all characters are inside what DejaVu Sans draws). It is optional and is question 9 of the report; the e2e types the characters directly and does not depend on it. Without it, the user copies and pastes them from the reference.
