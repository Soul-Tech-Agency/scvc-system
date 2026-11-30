# Screen text approvals, 2026-12-01 (PO)

Policy: `docs/ops/delivery-and-resources.md` §4, only the texts of MAIN screens go to the user; the PO approves the rest. Track: Fast (docs).

**MAIN** = the screen a member lands on and works in daily, or a text with legal, money, tax or irreversible meaning (confirmations of delete, issue, publish, sign; money amounts). **SECONDARY** = everything else.
Sources read with `git show` (branches not merged): `custom-dashboard.md` and `frontend/docs/design/screens/dashboard/` at agent/ux80 4d82e355; `chunked-upload.md` and `frontend/docs/design/screens/upload/` at agent/ux81 c67fa1b6; `printable-forms.md` v5 at agent/fa-po 4c10e4b3, ADR 0035 at agent/fa-arch 9c6c2013, `frontend/docs/design/screens/printable_forms/` at agent/ux87 95241a4f. Checked against `frontend/docs/design/system/voice-tone.md` (voice, glossary, standard strings), the spec ACs and the module rules.

Texts marked **user**, **spec**, **adr/API** or **system** in the designers' tables are already decided and are not re-approved here; only the designers' new texts are counted.

## Summary

| Feature | SECONDARY rows/ids reviewed | Approved by the PO | Corrections | MAIN rows to the user |
|---|---|---|---|---|
| #80 custom dashboard (ADR 0030) | 62 | 57 | 5 (+4 texts missing from `texts.md`) | 39 (+1 missing: "Removendo…") |
| #81 chunked upload (ADR 0029) | 37 (T1–T41 minus API/user T24, T26, T31, T33; T42 decided C25) | 32 | 5 (+5 texts missing from the T table) | none |
| #87 printable forms (ADR 0035) | 25 | 17 | 8 (+6 texts missing from `texts.md`) | 4 screens/groups (see batch) |

A SECONDARY text listed below as corrected is approved **with** the correction: the designer applies it, no new round with the PO.

## 1. #80 Custom dashboard

### Classification

| Screen file | Class | Why |
|---|---|---|
| `home.md` (Resumo, Meu painel, remove/clear dialogs) | MAIN | landing page of every member; holds the delete confirmations |
| `card.md` (card states, filters in words) | MAIN | read daily on the home; money figures |
| `card-editor.md` | SECONDARY | occasional setup |
| `formula-builder.md` | SECONDARY | occasional setup |
| `suggestions.md` | SECONDARY | one-time action |

### SECONDARY: approved, with these corrections (for `ux-ui-designer`, agent/ux80)

| # | Where (`texts.md` row) | Now | Correction | Rule |
|---|---|---|---|---|
| DC-1 | Editor, Title errors | "Dê um título ao card." | "Informe o título do card." | standard string "Informe {o/a} {campo}." |
| DC-2 | Formula, Fixed number errors | "Digite o valor fixo." | "Informe o valor fixo." | same |
| DC-3 | Formula, Account | "Conta · Todas as contas" | "Conta bancária ou caixa · Todas as contas e caixas" | glossary: bare "conta" is a conta a pagar/receber; say "conta bancária" or "caixa" |
| DC-4 | Formula, Type | "3ª safra" | "3ª safra (inverno)" | glossary: "3ª safra (inverno)" |
| DC-5 | Formula, Combine menu | "Grupo entre parênteses" (menu) vs "Grupo ( )" (term type in `formula-builder.md`) | one name in both places: "Grupo entre parênteses" | an action keeps its name through the flow |

Missing from `texts.md` (add, approved as below):
- `card-editor.md` preview line "Atualizado agora" → **"Calculado às {HH:MM}"** (voice: no "agora há pouco", show times).
- "Aparência" (editor fieldset), "Prévia do card" (region name), "Número do sistema" (term type): approved as written.

Everything else in the editor, formula builder and suggestions tables is approved, including D3, D4 and D5 of the reconciliation table.

## 2. #81 Chunked upload

### Classification

All SECONDARY: `UploadFileRow` and the queue are a component inside host screens (contract copies, finance documents, `/anexar`); the cancel confirmation discards a transfer, not a record (the file can be sent again). No MAIN text; nothing goes to the user. T42 was decided by the user (C25, 2026-11-27).

### Corrections (for `ux-ui-designer`, agent/ux81, `chunked-upload.md` "Texts for approval" and `upload-file-row.md`)

| # | Id | Now | Correction | Rule |
|---|---|---|---|---|
| UC-1 | T8 | "Falhou. Tentando de novo (1 de 3)…" | "Tentando de novo (1 de 3)…" | the spec says retrying is "no alarm"; errors don't announce failure without a step |
| UC-2 | T14 and the row states | "Enviada" · "Não enviada" · "Recusada" | "Enviado" · "Não enviado" · "Recusado" | the row is an "arquivo" (T37 "arquivos enviados"); the host keeps its own toast ("Via enviada.") |
| UC-3 | T18 | "Continuar enviando · Cancelar envio" | "Voltar · Cancelar envio" | standard string: dismiss of a "Cancelar…" confirmation is "Voltar" |
| UC-4 | T23 | "Voltar · Sair" | "Voltar · Sair desta tela" | glossary: "Sair" ends the session |
| UC-5 | T25 | "Envios de outras empresas…" | "Envios de outras companhias e de outros aparelhos também contam. Depois de cancelar, o espaço volta em alguns minutos." | glossary: "companhia", never "empresa" |

Missing from the T table (add, approved): "Preparando…" (photo), "Remover da lista", and the button names "Cancelar envio de {arquivo}" / "Tentar de novo o envio de {arquivo}" / "Enviar de novo o envio de {arquivo}".

Approved as written: T1–T7, T9–T13, T15–T17, T19–T22, T27–T30, T32, T34–T41.

## 3. #87 Printable forms

### Classification

| Screen file | Class | Why |
|---|---|---|
| `templates.md` (Modelos) | MAIN | entry of "Fichas e formulários"; who fills lands here daily; holds the delete, discard and archive confirmations |
| `fill.md` (Preencher) | MAIN | daily work; "Emitir" takes a number and is irreversible |
| `issued-forms.md`, `issued-form.md` | MAIN | daily (reprint, duplicate); the issued record |
| `builder.md`, `builder-properties.md`, `builder-header-logo.md` | SECONDARY, except its confirmations: publish (a version never changes), remove block, change columns, remove field (MAIN) | setup by the template builder |
| `../party/company-logo.md` | SECONDARY, except "Remover logotipo" (MAIN) | occasional setting |
| `ficha-aplicacao-walkthrough.md` | not a screen (example data) | — |

### SECONDARY: corrections (for `ux-ui-designer`, agent/ux87, `texts.md` and the screen files)

| # | Where | Now | Correction | Rule |
|---|---|---|---|---|
| PC-1 | Save status, alert | "Não foi possível salvar o rascunho. Vamos tentar de novo." | "Não foi possível salvar o rascunho. O sistema tenta de novo em instantes." | voice: the system doesn't speak as "nós" |
| PC-2 | Leaving | buttons "Continuar editando", "Sair" | "Continuar editando", "Sair sem salvar" | glossary: "Sair" ends the session |
| PC-3 | One page | "Passa {excess} mm. Remova blocos ou diminua linhas." | "A página passa {excess} mm. Remova blocos ou diminua linhas." | a sentence with its subject |
| PC-4 | Header, logo missing | "Peça a um dono da companhia." | "Peça a um dono da companhia para cadastrar o logotipo." | an error says what to do |
| PC-5 | Logo picker; list options | "{n} de 50 usados"; "A lista pode ter no máximo 20 opções." | "{n} de {máx} usados"; "A lista pode ter no máximo {máx} opções." | AC-14/D-19 and ADR D2: limits are initial values read from `GET /printable-forms/limits` |
| PC-6 | Other blocks, computed hint | "Se a coluna de origem ou o campo do cabeçalho estiver vazio, esta coluna fica vazia e a ficha não sai." | "Se a coluna de origem ou o campo do cabeçalho estiver vazio, esta coluna sai em branco para preencher à mão." | **wrong rule**: AC-35 step 1, an empty input leaves the computed cell empty and it prints blank; the form is still issued |
| PC-7 | Header properties vs `builder-header-logo.md` | "Se ela mudar o logotipo, as próximas fichas saem com o novo." and, in the screen file, "Se a companhia trocar o logotipo, as próximas fichas saem com o novo; as já emitidas não mudam." | one text in both: "Se a companhia trocar o logotipo, as próximas fichas saem com o novo. As fichas já emitidas não mudam." | one text per place; AC-39/AC-31 |
| PC-8 | ADR Amendment 1 wording | "As unidades da coluna calculada são as de {coluna}." | "A medida da coluna calculada segue a de {coluna}." | the feature says "medida" everywhere (builder "Medidas aceitas", AC-36) |

Missing from `texts.md` (add, approved as written): "Inserir símbolo" (Q-D6), "Mais ações do modelo", "Voltar para Modelos", "Salvo." (status), "Zoom da página: ajustar à largura / 100% / 150%", "Logotipo do cabeçalho". "Baixando…" / "Arquivo baixado." and the date/time messages of `fill.md` are system strings (6.18, 7.5): no approval needed.

Approved as written (SECONDARY): Panes, Conflict dialog, Block kinds, Add menu hints and limits, Block list marks, Block actions, Preview, Publish problems, Published no draft, Archived (Q-D2), Phones, Header properties (with PC-7), Logo upload and picker (with PC-5), Field row (non-dialog texts), Common field, Field type settings (with PC-5), Other blocks (with PC-6), Company logo section, buttons and toasts.

Contradiction noted, not changed: the glossary says "Remover", not "excluir"; "Excluir modelo" is the spec's button name (AC-4, spec v5 approved by the user), so it stays.

### Q-D7: the name rule to record (user decision C24, 2026-11-27)

**Spec**, `docs/product/features/printable-forms.md` (agent/fa-po):
1. Decisions table, new row after D-35:
   > | D-36 | **Template name characters (Q-D7, 2026-11-27):** a template's name follows AC-23's character rule on create, copy and rename; a name the forms' fonts can't print, or with a control, format or separator character, is refused with 422 `invalid` on `field: name`, "O texto tem caracteres que não podem ser impressos.". Rejected: no character rule on the name. |
2. AC-1, after `"Já existe um modelo com este nome."` inside the parenthesis, insert:
   > ; no character AC-23 refuses, else "O texto tem caracteres que não podem ser impressos." (D-36)
3. AC-5 and AC-50 already say "AC-1's name rules": append "(characters included, D-36)" after "AC-1's name rules" in each.

**ADR 0035** (agent/fa-arch):
1. D4, after item 2 (before "Incomplete while drafting"), new bullet:
   > - **Template name (Q-D7, user 2026-11-27):** `name` on create, copy and rename passes the level-1 character rule above (no `Cc`, `Cf`, `Zl`, `Zp`, no line feed, every character covered by the embedded fonts); a failure is 422 `invalid` with `field: name` and "O texto tem caracteres que não podem ser impressos.". It runs in the usecase before the uniqueness check; `name_key` is computed only from an accepted name.
2. D12 routes table: in the `POST /printable-forms/templates` row and the `POST /printable-forms/templates/{id}/copy` row, after `409 template_name_in_use`, add "; 422 `invalid` (`field: name`)" (the `PATCH` row already has it).
3. "Decided by the user" section: add "Q-D7 (2026-11-27, C24): the name follows AC-23's character rule (D4)." The OpenAPI fragment's 422 on those two routes follows.

## 4. MAIN batch for the user

One message, grouped by screen. "OK" approves the group; the PO's recommendation is in each group. Already-decided texts (user/spec/API/system) are not repeated.

### #80 Painel (Resumo)

**H. Home** — recommendation: approve, with H-21 and H-22 changed as shown.
H-1 "5 de 24 cards" · H-2 "Mais ações do painel" · H-3 "Organizar cards" / "Limpar painel" · H-4 "O painel tem o máximo de 24 cards. Remova um para adicionar outro." · H-5 "Seu painel está vazio" · H-6 "As sugestões seguem o que a sua companhia usa e o que você pode ver. Você muda ou remove qualquer uma depois." · H-7 "Você ainda não pode ver dados no painel" · H-8 "Não foi possível carregar o seu painel." · H-9 "Não foi possível carregar os dados do painel." · H-10 "Não foi possível calcular os números do painel." · H-11 "Não foi possível atualizar o painel." · H-12 "Ações do card {título}" · H-13 "Editar" / "Remover" · H-14 remover: "Ele sai do seu painel. Os outros cards e os avisos não mudam. Esta ação não pode ser desfeita." · pendente "Removendo…" · H-15 "Limpar o painel?" · H-16 "Limpar painel" / "Limpando…" / "Painel limpo." · H-17 "Use Subir e Descer para mudar a ordem." · H-18 "Salvar ordem" / "Cancelar" · H-19 "Descartar a nova ordem?" / "A ordem dos cards volta a ser a de antes." / "Voltar" / "Descartar" · H-20 "Ordem salva." · H-21 limpar, corpo: "Todos os {n} cards saem do seu painel. Os avisos de cima não mudam. Esta ação não pode ser desfeita." → **recommend** for 1 card: "O card sai do seu painel. …" · H-22 conflito: título "O painel foi alterado em outra tela" and corpo repeating the same sentence → **recommend** corpo only "Recarregue para ver a versão atual." · H-23 "A nova ordem não foi salva." · H-24 "Recarregar painel" · H-25 "Painel atualizado às 14:32."

**C. Card** — recommendation: approve, with C-10, C-11 and C-12 changed as shown.
C-1 "Peça a um dono da companhia para liberar o acesso." · C-2 "Este dado não está disponível agora." · C-3 "Falta a lousa deste produto." · C-4 "Este dado não é usado pela sua companhia. Troque o número do card ou remova-o." · C-5 "O produto ou a safra pode ter sido removido, ou falta a lousa do produto. Edite o card." · C-6 "Editar card" · C-7 "Quando uma safra começar, o valor aparece aqui." · C-8 "Safras usadas: Soja 2026/27 · Milho safrinha 2027" / "Safra: Soja 2025/26" · C-9 "Em quilos" / "Em toneladas" · "Total em reais" / "Capacidade de {produto}, em sacas" · C-10 "Todas as contas" / "Conta: {nome}" → **recommend** "Todas as contas e caixas" (glossary) · C-11 "Sem data limite" / "Vencimento até 31/12/2026" → **recommend** "Todos os vencimentos" ("data limite" is not used) · C-12 "Do estoque da companhia" / "Estoque de terceiros" → **recommend** "Estoque da companhia" (parallel with the second)

### #87 Fichas e formulários

**M. Modelos** — recommendation: approve as written.
M-1 vazio: "Nenhum modelo ainda" / "Monte as fichas e os formulários que a equipe imprime e preenche. O primeiro leva poucos minutos." / "Novo modelo" · M-2 vazio, quem só preenche: "Nenhum modelo para preencher" / "Peça a quem monta os modelos para publicar o primeiro." · M-3 "Nada encontrado" / "Nenhum modelo com este nome ou nesta situação." · M-4 novo: "Dê um nome para o modelo. Você monta a ficha na próxima tela." / "Este nome é o do modelo na lista. O título que sai na ficha você escolhe no cabeçalho." / "Informe o nome do modelo." / "Criar modelo" · M-5 copiar: "Cria um modelo novo com os mesmos blocos de “{nome}”. A numeração começa em Nº 0001." / "Nome da cópia" / "Modelo copiado." · M-6 renomear: "Muda o nome do modelo na lista." / "Novo nome" / "As fichas já emitidas mantêm o nome com que foram impressas, e o título impresso na ficha não muda." / "Modelo renomeado." · M-7 arquivar: "Arquivar o modelo {nome}?" / "Ele sai da lista de modelos para preencher. As fichas já emitidas continuam na lista e podem ser reimpressas." / "Modelo arquivado." · "Modelo reativado." · M-8 descartar: "Descartar o rascunho da versão {n}?" / "A versão {n−1} publicada continua a mesma. O que você mudou no rascunho será perdido. Esta ação não pode ser desfeita." / "Rascunho descartado." · M-9 excluir: "Excluir o modelo {nome}?" / "O modelo e o rascunho saem do sistema. Esta ação não pode ser desfeita." / "Modelo excluído." · M-10 nome em uso ao reativar: "Não foi possível reativar" / "Já existe um modelo ativo com o nome “{nome}”. Renomeie um dos dois para reativar." / "Renomear este modelo (arquivado)" / "Renomear o modelo ativo" / "Renomear e reativar" / "Renomeado, falta reativar" · M-11 menu: "Preencher", "Editar", "Continuar rascunho", "Imprimir em branco", "Ver formulários emitidos", "Copiar modelo…", "Renomear modelo…", "Arquivar…", "Reativar", "Descartar rascunho…", "Excluir modelo…"; "Buscar por nome"; "Situação": "Todas", "Rascunho", "Publicado", "Arquivado"; selos "Rascunho da v{n}" · M-12 "Este modelo não existe mais."

**F. Preencher** — recommendation: approve, with F-7 and F-8 changed as shown.
F-1 "Versão {n} · Nº ____ (o número sai ao emitir)" · "Esta é uma ficha nova. A original continua como está." · F-2 " (obrigatório)" / "Limpar a escolha de {rótulo}" / "Limpar escolha" · F-3 "Buscar talhão" / "Buscar funcionário" / "Buscar insumo" / "Nada encontrado." / "Não foi possível carregar a lista." / "Informe um valor maior que 0 e até {máx}." · F-4 tabela: "Linha {n}", "Adicionar linha", "{k} de {total} linhas", "A tabela tem {total} linhas. Não há mais espaço na ficha.", "Remover linha {n}", "Alterar", "Colunas calculadas atualizadas.", "Preencha {coluna} e {campo} para calcular." · F-5 "As assinaturas são feitas no papel, depois de imprimir." · F-6 "Emitir" / "Emitindo…" / "Imprimir em branco" / "Preparando…" / "Cabe em uma página." / "Não cabe em uma página." · F-7 "Corrija {n} campos para emitir." → **recommend** singular "Corrija 1 campo para emitir." · F-8 "Mudaram no modelo e não foram mantidos: {campos}." → **recommend** "Estes campos mudaram no modelo e não foram mantidos: {campos}." · F-9 "Este modelo ainda não foi publicado" / "Só dá para preencher depois que ele for publicado." / "Abrir o construtor" / "Reativar modelo" · F-10 sair: "Descartar o que você preencheu?" / "O que você digitou será perdido." / "Continuar preenchendo" / "Descartar"

**E. Formulários emitidos e a ficha** — recommendation: approve, with E-5 changed as shown.
E-1 "Nenhuma ficha emitida" / "As fichas que você emitir aparecem aqui, da mais nova para a mais antiga." / "Ver modelos" / "Nenhuma ficha com estes filtros. Confira o número, o período ou o texto." · E-2 "Buscar por nome ou texto" / "Mostra também as fichas emitidas com o nome antigo do modelo." / "Use só números." / "Número da ficha" · E-3 "Ver", "Ações da ficha Nº {n}" · E-4 "Esta ficha não existe mais." / "Não foi possível abrir o PDF. Baixe o arquivo e imprima por ele." / "Não foi possível mostrar os valores. Você ainda pode imprimir e baixar o PDF." · E-5 "Ficha Nº {n} emitida." → **recommend** title without the period, "Ficha Nº {n} emitida" · "Imprima agora ou baixe o PDF. O número já é desta ficha." / "Emitir outra ficha" / "Ver todas as fichas" · E-6 "Emissão", "Valores", "Arquivo" / "Fichas emitidas não mudam. Para corrigir uma ficha, use Duplicar." / "Imprime o mesmo arquivo da emissão." · E-7 "Na janela de impressão, escolha papel A4 e tamanho real (100%)."

**B. Confirmações do construtor e do logotipo** — recommendation: approve, with B-3 changed as shown.
B-1 publicar: "Publicar a versão {n} de {nome}?" / "Depois de publicada, a versão não muda. Para alterar, você cria uma nova versão." / (v2+) "Quem estiver preenchendo a ficha agora precisará conferir a prévia e emitir de novo." / "Publicar" / "Publicando…" / "Modelo publicado." · B-2 remover bloco: "Remover o bloco {nome}?" / "Ele sai do modelo, com os campos que tem. Esta ação não pode ser desfeita." · B-3 colunas: "Mudar para {n} colunas?" / "{Rótulos} sai da linha. Esta ação não pode ser desfeita." / "Mudar" → **recommend** verb agreeing: "sai" for one, "saem" for more · B-4 "Remover o campo {rótulo}?" · B-5 logotipo: "Remover o logotipo da companhia?" / "As fichas que usam o logotipo da companhia passam a sair sem logotipo. As fichas já emitidas não mudam."

### #81 Envio em partes

No MAIN text: nothing to the user (the PO approved it, with the corrections above).
