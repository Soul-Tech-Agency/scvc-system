# Editor de documento: variables, chips, and the side panel

**Route:** the same as `document-editor.md` (`/formularios/modelos/{id}/editar`) · part of that screen: the **variable picker** and the **chips** (in the text and in the signature lines), and the panel "Dados e campos" with "Dados do documento", "Campos livres" and "Assinaturas" · **Permission:** `printable_form_template:manage` · **Slice 1**

Rules: `docs/product/features/printable-forms.md` v6: AC-53, AC-54, AC-55, AC-58, AC-60 (the catalog), M-4, M-5, M-12, M-17, M-20, M-23. Patterns: `design-system.md` 6.3, 6.4, 6.21 (rows that move), 10. Technical names are ADR 0035 Amendment 2's (A2.14); alignment resolved, see `index.md`.

## The variable catalog the picker shows

The catalog is AC-60's table; the screen shows the labels below and never invents one. Which groups appear depends on "Dados do documento":

| Data source | Groups offered, in this order |
|---|---|
| Nenhum registro | Empresa, Data, Documento, Campos livres |
| Um parceiro | Empresa, {Papel}, Data, Documento, Campos livres |
| Contrato de compra | Empresa, Vendedor, Contrato, Data, Documento, Campos livres |
| Contrato de venda | Empresa, Comprador, Contrato, Data, Documento, Campos livres |

"{Papel}" is the role chosen for the partner ("Vendedor", "Comprador", "Produtor" or "Parceiro"). The labels (each is a **catalog key** in the stored text; the keys, labels, samples and sources come from `GET /printable-forms/document-catalog`; the examples below are the spec's samples and must match its `sample`; "Adicional por saca" is offered **only with "Contrato de compra"**, never with "Contrato de venda"):

| Group | Items (the label as the picker and the chip show it) | Example shown in the picker (AC-60's "printed as"; none when the spec gives none) |
|---|---|---|
| Empresa | Nome; CPF/CNPJ; Razão social; Nome fantasia; Inscrição estadual; Endereço completo; Cidade; UF; CEP | CPF/CNPJ "12.345.678/0001-90"; Inscrição estadual "123456789"; Endereço completo "Rua das Palmeiras, 100, Sala 2, Centro, Rio Verde/GO, CEP 75901-000"; Cidade "Rio Verde"; UF "GO"; CEP "75901-000" |
| {Papel} | Nome; CPF/CNPJ; Inscrição estadual; Endereço completo; Cidade; UF; CEP; Telefone | CPF/CNPJ "529.982.247-25"; Telefone "(64) 99999-1234"; the others as Empresa |
| Contrato | Número; Data do contrato; Produto; Safra; Quantidade (sacas); Quantidade (kg); Forma de preço; Preço por saca; Preço por saca por extenso; Valor total; Valor total por extenso; Adicional por saca; Modalidade de pagamento; Condição de pagamento; Prazo (dias); Data de vencimento; Início da entrega; Fim da entrega; Período de entrega; Observações; Corretor; Comissão do corretor | Número "004/2026"; Data do contrato "05/12/2026"; Produto "Soja"; Safra "2026/27"; Quantidade (sacas) "1.000,00 sc"; Quantidade (kg) "60.000 kg"; Forma de preço "Preço fixo"; Preço por saca "R$ 120,00"; por extenso "cento e vinte reais"; Valor total "R$ 120.000,00"; Adicional "R$ 2,00 por saca"; Modalidade "A prazo"; Prazo "30"; Data de vencimento "15/03/2027"; Início "01/02/2027"; Fim "31/03/2027"; Período "de 01/02/2027 a 31/03/2027"; Comissão "R$ 0,10 por saca" |
| Data | Hoje; Hoje por extenso | "21/12/2026"; "21 de dezembro de 2026" |
| Documento | Número do documento | "Nº 0001" |
| Campos livres | one item per free field of the template; at the end "Novo campo livre…" | none |

Never offered (M-12): margin, contract links, average linked price, the other side's contracts, fixations, CADPRO. "Compradores adicionais" and "Padrão de qualidade" come in slice 2; **not in the list**. The examples are the spec's samples, shown in `text-muted-foreground` after the label with the words "ex.:" so nobody reads them as real data; they are text constants of the frontend, not records.

## The picker (`VariablePicker`, AC-54)

A `Popover` with a `Command`, anchored at the caret (desktop); a bottom `Sheet` on phones (6.4).

```
+----------------------------------------------+
| (lupa) Buscar variável                        |
|----------------------------------------------|
| Empresa                                       |
|   Nome                                        |
|   CPF/CNPJ                 ex.: 12.345.678/…  |
| Vendedor                                      |
|   Nome                                        |
|   CPF/CNPJ                 ex.: 529.982.247-25|
| Contrato                                      |
|   Número                   ex.: 004/2026      |
|   ...                                         |
| Campos livres                                 |
|   Local de entrega                            |
|   + Novo campo livre…                         |
+----------------------------------------------+
```

| Behavior | Detail |
|---|---|
| Opens | by the toolbar button "Inserir variável", by typing `[` at the cursor (desktop and tablets with a keyboard; **not on a phone's touch keyboard**, where the button is the way: opening a sheet would close the keyboard in the middle of a word) |
| Search | the field "Buscar variável" (accessible name "Buscar variável"), ignoring case and accents, matches **group and item together** ("vendedor cpf" finds Vendedor › CPF/CNPJ). With the `[` trigger, what is typed after `[` goes to the search (the `[` and those letters stay in the text as typed until a choice) |
| Keyboard | arrows move through the items (skipping group headings), Enter inserts, Esc closes **and leaves the typed `[` and letters in the text**, Home and End go to the first and last item; the list is `role="listbox"` with `aria-activedescendant`, groups as `group` with their heading names |
| Choosing | the `[` and the typed letters are removed, a chip is inserted at the caret, the picker closes, **focus returns to the text after the chip**, and a polite status says "Variável inserida: Vendedor, CPF/CNPJ." |
| No result | "Nenhuma variável encontrada." and, when the data source is "Nenhum registro": "Os dados de um contrato ou de um parceiro aparecem quando você escolhe os dados do documento." |
| At 300 variables | the list opens with the line "O texto pode ter no máximo 300 variáveis." and every item `aria-disabled` (a visible reason, not only a tooltip) |
| "Novo campo livre…" | closes the picker, then opens `FreeFieldDialog` with the primary button "Criar e inserir no texto"; on success the chip goes at the saved caret. At 30 free fields the item is `aria-disabled` with the line "O modelo pode ter no máximo 30 campos livres." |
| Phone | the `Sheet` holds the search at the top (a 44 px `Input`, `autoFocus` off so the keyboard doesn't cover the list: the person taps the search to type), the groups below, items 44 px; closing returns focus to the editor at the caret |

The group headings are the role's name for the partner ("Vendedor", not "Parceiro"), as AC-54 says. The catalog is **read-only data**: nothing in the picker edits it.

## The chip (`VariableChip`, AC-54, M-23)

An inline atom in the text, one unit.

| Aspect | Rule |
|---|---|
| Looks | `rounded-sm border bg-accent text-accent-foreground px-1.5`, `text-sm`, the words "Vendedor › CPF/CNPJ" (the group's name, "›", the item's label); a free field "Campos livres › Local de entrega". It does **not** take the surrounding bold, italic or size on screen (it is a tag); the **formatting around it applies to the value it prints** (M-23): the editor shows the chip's text with the marks of its place as a small cue (a bold variable shows the label in `font-semibold`, an underlined one with an underline), so the person sees what will print bold |
| Unit | selected, moved, cut, copied and deleted whole; never edited letter by letter (`contenteditable="false"`, an atom node). Arrow keys move the caret across it and select it as a node; Backspace or Delete on it removes it whole |
| Selected | a 2 px `ring` |
| Accessible name | `role="img"` with `aria-label` "Variável: Vendedor, CPF/CNPJ" (AC-54's text; the separator becomes a comma). Free field: "Variável: Campos livres, Local de entrega" |
| In error | **a variable the data source doesn't offer** (AC-53): dashed `border-destructive`, a `TriangleAlert` icon before the text, and the name "Variável: Vendedor, CPF/CNPJ. Esta variável não existe para os dados escolhidos."; **a free field that no longer exists**: the text "Campos livres › (removido)", the same marks, the name ending "Este campo livre foi removido.". The marks show at once when the data source or the role changes (the text is kept, AC-53), never only at publish |
| Where the message is readable | not in a tooltip alone: the panel shows the line under "Dados do documento" (below), the problems list names it, and the chip's name carries it |
| Role changes | a change of role renames the partner's chips everywhere ("[Parceiro › Nome]" becomes "[Vendedor › Nome]", AC-53): the chip shows the current role's name, because the text stores the catalog key and not the label |
| Same variable many times | allowed, each its own chip |
| Typed `[Vendedor › Nome]` | plain text; it is not turned into a chip |
| Phones | tap selects the chip (the ring), a second tap does nothing; the delete is the keyboard's Backspace; there is no drag |

## The panel "Dados e campos" (`DataSourcePanel`, `FreeFieldsPanel`, `SignaturesPanel`)

A column of three sections, each with an `h2`-level heading inside its pane (`h3` under the pane's `h2` "Dados e campos do modelo"), separated by `Separator`. Not collapsible (three short sections fit; fewer controls to explain). The pane scrolls inside itself.

### 1. Dados do documento (AC-53)

| Label | Type | Required | Default | Help and messages | API field |
|---|---|---|---|---|---|
| Dados do documento | `Select`: "Nenhum registro", "Um parceiro", "Contrato de compra" (**only on a `grain_merchant`**; on a `farm` the option is not drawn), "Contrato de venda" | yes | "Nenhum registro" (a new document) | helper under it, by the option: Nenhum "O documento não usa um cadastro. Use campos livres para o que muda."; Um parceiro "Quem emite escolhe um parceiro."; the contracts "Quem emite escolhe um contrato." | `data_source` (`none`, `partner`, `purchase_contract`, `sale_contract`) |
| Como o parceiro é chamado no documento | `Select`: "Vendedor", "Comprador", "Produtor", "Parceiro" | yes; **only with "Um parceiro"** | "Parceiro" | none | `partner_role` (`seller`, `buyer`, `producer`, `partner`) |
| (read-only line, contract sources) | text, not a control | | | with "Contrato de compra": "Nos contratos de compra, o parceiro é o vendedor."; with "Contrato de venda": "Nos contratos de venda, o parceiro é o comprador principal." | |

**Changing the choice** (AC-53): the text is kept; no confirmation (it is reversible by choosing again). Chips the new choice doesn't offer become "in error" at once. When there are any, an `Alert` `warning` appears under the field (`role="status"`): "{n} variável não existe para os dados escolhidos." / "{n} variáveis não existem para os dados escolhidos." with the button "Ir à primeira", which selects the first chip in the text. A polite status repeats it once. The alert goes away when the count is 0. Changing to "Nenhum registro" with partner or contract variables in the text is the common case; the message is the same.

The choice is part of the version (D-7); nothing here is a record: **the panel never reads a partner or a contract** (M-18).

### 2. Campos livres (AC-55, `FreeFieldsPanel`)

A header line "Campos livres" with the counter "{n} de 30" (bold with an icon from 27) and the button **"Novo campo livre"** (`outline`, `Plus`; disabled at 30 with the visible line "O modelo pode ter no máximo 30 campos livres."). The list (`ul`, `aria-label` "Campos livres do modelo"), one `li` per field:

```
Local de entrega                       [Obrigatório]
Texto curto · no texto 2 vezes         [Inserir no texto] [...]
```

| Part | Content |
|---|---|
| Label | the field's rótulo, truncated with `title` |
| Meta | the type ("Texto curto", "Texto longo", "Número", "Valor em R$", "Data") and the use: "no texto {k} vezes" / "no texto 1 vez" / "fora do texto" (a field may exist unused) |
| Badge | "Obrigatório" (`outline`) when "Obrigatório para emitir" is on |
| "Inserir no texto" | `ghost` `sm`, `Braces`; inserts a chip at the caret (or at the end of the text when the editor was never focused) and returns focus to the text; accessible name "Inserir {rótulo} no texto" |
| Menu "Ações do campo livre {rótulo}" | "Editar" (opens `FreeFieldDialog`), "Remover". **"Remover" is disabled when the field is in the text**, with the visible line in the menu "Este campo está no texto. Remova-o do texto antes." (the spec's refusal text, shown before the person tries; the API still answers it if called) ; when unused: a `ConfirmDialog` `simple` "Remover o campo livre {rótulo}?" "Ele sai do modelo." with "Cancelar" and "Remover", then the toast is not needed (the row disappears; a polite status says "Campo livre removido.") |

Empty list: "Nenhum campo livre." and the sentence "Use campos livres para o que muda a cada documento e não está no cadastro, como o local de entrega." (new).

**`FreeFieldDialog`** (`Dialog`; "Novo campo livre" and "Editar campo livre"; one short task, 6.4):

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Rótulo | `Input`, counter "0/40" shown from 32 | none | yes | empty | "Escreva o rótulo do campo livre." (the API's) · "O rótulo pode ter no máximo 40 caracteres." (the API's) · 409/422 "Já existe um campo livre com este rótulo." (the client checks the list too, ignoring case and accents) | `label` |
| Tipo | `Select`: "Texto curto", "Texto longo", "Número", "Valor em R$", "Data" | none | yes | "Texto curto" | none | `type` (`short_text`, `long_text`, `number`, `money`, `date`) |
| Limite de caracteres (Texto curto only) | integer `Input`, `inputMode="numeric"` | digits | yes | 60 | "Use de 1 a 200 caracteres." | `max_chars` |
| Casas decimais (Número only) | `Select` 0, 1, 2, 3 | none | yes | 2 | none | `decimals` |
| (helper, Texto longo) | "Aceita quebras de linha, até 1.000 caracteres." | | | | | |
| (helper, Valor em R$) | "Valor em reais, de R$ 0,00 a R$ 100.000.000.000,00." | | | | | |
| (helper, Data) | "Sai como dd/mm/aaaa." | | | | | |
| Obrigatório para emitir | `Switch` | none | no | off | none | `required` |

Helper under "Obrigatório para emitir": "O documento só sai se este campo estiver preenchido." The primary button: "Criar campo" / "Salvar" when editing / "Criar e inserir no texto" from the picker (pending "Criando…" / "Salvando…"); "Cancelar" on the left. Enter submits (a single-line dialog), focus starts on "Rótulo". Closing with typed text asks nothing (it is short). Changing the label or the type of a field changes **every chip of it** (the chip shows the id's current label); a polite status says "Campo livre atualizado." The field keeps its id across versions (AC-55), which the screen never shows.

### 3. Assinaturas (AC-58, M-20, `SignaturesPanel`)

At most one block. Without it: the line "O documento não tem linhas de assinatura." and the button **"Adicionar assinaturas"** (`outline`, `Plus`). With it, a `ReorderableRows` (1 to 4 lines, side by side on paper) in the order the lines print:

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Rótulo (line {n}) | `InlineVariableField` (below), counter "0/40" counting the typed characters only | yes | empty | "Escreva o rótulo da assinatura." · "O rótulo pode ter no máximo 40 caracteres." | `signatures.lines[].label` |
| Legenda (opcional) | `InlineVariableField`, counter "0/60" | no | empty | "A legenda pode ter no máximo 60 caracteres." | `signatures.lines[].caption` |

Per line: "Subir a linha {n}", "Descer a linha {n}", "Remover a linha {n}" (the names and the polite statuses of `ReorderableRows`), "Adicionar linha" (disabled at 4 with the visible line "As assinaturas têm de 1 a 4 linhas."). **"Remover assinaturas"** (`ghost`, `text-destructive`) removes the block: with an empty block it acts at once; otherwise a `simple` `ConfirmDialog` "Remover as linhas de assinatura?" "Elas saem do documento." ("Cancelar", "Remover"). Helper: "As assinaturas saem depois do texto, na ordem de cima para baixo, e nunca ficam partidas entre duas páginas. O texto de cada linha pode crescer se o nome for longo." Example under the lines, as help: "Exemplo: rótulo VENDEDOR, legenda [Vendedor › Nome] — CPF/CNPJ [Vendedor › CPF/CNPJ]." (the spec's example, with the chip words in brackets as in the preview).

**`InlineVariableField`** (local): a one-line editor with the same chip, plain text and variables only (no marks, no breaks; Enter does nothing; a pasted break becomes a space), a trailing icon button "Inserir variável" (`Braces`, accessible name "Inserir variável no rótulo da linha {n}") that opens the same picker, and `[` as the trigger on a keyboard. Groups offered are the same as the text's, except "Documento › Número do documento" (kept: the spec doesn't forbid it; designer decision DD-4 in `index.md`). Variables in a line count toward the 300 placed in the template (the screen sums text and signatures; the API is the authority). The label messages are the API's: "Escreva o rótulo da assinatura.", "O rótulo pode ter no máximo 40 caracteres.", "A legenda pode ter no máximo 60 caracteres.", and "As assinaturas têm de 1 a 4 linhas." for the line count.

## Problems and their marks (shared with `document-editor.md`)

| What | Mark in the panel |
|---|---|
| A variable the choice doesn't offer | the `Alert` `warning` under "Dados do documento" |
| A free field in error (label empty can't happen: the dialog needs it) | none: the list never holds an invalid field |
| Signature line without label | the field's `FieldError`, after blur and at publish |
| A limit | the counter and its `FieldError` |

## States and texts (panel)

| State | What the user sees |
|---|---|
| Loading | `Skeleton`: three section headings and a select |
| Data source on a `farm` | the option "Contrato de compra" is not in the list |
| Archived template | every control disabled |
| Dialog with an error from the API | the field's message; other errors in a toast |

## Accessibility

- The three sections are headed (`h3`); the panel is a `section` named "Dados e campos do modelo".
- `Select`s and `Switch` have visible labels; the helpers are `aria-describedby`; the read-only role line is plain text read after the `Select`.
- The picker: described in "The picker"; the chips: in "The chip". The free fields list is a real `ul`; every row button names its object ("Inserir Local de entrega no texto", "Ações do campo livre Local de entrega").
- The reasons of disabled things are **visible text** (the disabled "Remover", "Novo campo livre" at 30, the picker at 300), as the design system's rule on disabled controls.
- Targets: 24 px on desktop (32 in practice), 44 px on phones. After removing a free field, focus goes to the "Novo campo livre" button; after adding a signature line, to its "Rótulo" field.

## Acceptance criteria covered

AC-53 (data source, role, read-only lines, the kept text and the marked chips, the role rename), AC-54 (picker, search, groups, chips as units, keyboard, accessible names), AC-55 (free fields, label rules, types, "Obrigatório para emitir", chips, removal refused, the 30 limit), AC-58 (the signature block, labels and captions with chips, limits), AC-60 (the catalog), M-4, M-5, M-12, M-17, M-20.
