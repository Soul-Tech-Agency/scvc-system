# Texts of the printable forms screens: the new ones, for the user's approval

Every text the user reads is pt-BR, short, in the business's words (`voice-tone.md`). The texts that **come from the spec or the ADR** (`printable-forms.md` AC, `0035-printable-forms.openapi.yaml`) are used **verbatim** and are only listed by source in the last section. Everything in the first section is **new, written by the designer, and waits for the user's approval** before `frontend-dev` builds it. Where a text has `{x}`, `x` is filled by the screen.

## New texts (to approve)

### Modelos (`templates.md`)

| Where | Text |
|---|---|
| Menu group; entries | "Fichas e formulários"; "Modelos"; "Formulários emitidos" |
| Empty, builder | title "Nenhum modelo ainda"; text "Monte as fichas e os formulários que a equipe imprime e preenche. O primeiro leva poucos minutos."; button "Novo modelo" |
| Empty, who only fills | title "Nenhum modelo para preencher"; text "Peça a quem monta os modelos para publicar o primeiro." |
| Empty, filtered | "Nada encontrado"; "Nenhum modelo com este nome ou nesta situação." |
| New dialog | title "Novo modelo"; "Dê um nome para o modelo. Você monta a ficha na próxima tela."; helper "Este nome é o do modelo na lista. O título que sai na ficha você escolhe no cabeçalho."; error "Informe o nome do modelo."; buttons "Criar modelo", "Criando…" |
| Copy dialog | title "Copiar modelo"; "Cria um modelo novo com os mesmos blocos de “{nome}”. A numeração começa em Nº 0001."; field "Nome da cópia"; buttons "Copiar modelo", "Copiando…"; toast "Modelo copiado." |
| Rename dialog | title "Renomear modelo"; "Muda o nome do modelo na lista."; field "Novo nome"; helper "As fichas já emitidas mantêm o nome com que foram impressas, e o título impresso na ficha não muda."; buttons "Renomear", "Renomeando…"; toast "Modelo renomeado." |
| Archive | title "Arquivar o modelo {nome}?"; "Ele sai da lista de modelos para preencher. As fichas já emitidas continuam na lista e podem ser reimpressas."; buttons "Cancelar", "Arquivar", "Arquivando…"; toast "Modelo arquivado." |
| Reactivate | toast "Modelo reativado." |
| Discard | title "Descartar o rascunho da versão {n}?"; "A versão {n−1} publicada continua a mesma. O que você mudou no rascunho será perdido. Esta ação não pode ser desfeita."; buttons "Descartar", "Descartando…"; toast "Rascunho descartado." |
| Delete | title "Excluir o modelo {nome}?"; "O modelo e o rascunho saem do sistema. Esta ação não pode ser desfeita."; buttons "Excluir", "Excluindo…"; toast "Modelo excluído." |
| Reactivate with the name taken | title "Não foi possível reativar"; "Já existe um modelo ativo com o nome “{nome}”. Renomeie um dos dois para reativar."; buttons "Renomear este modelo (arquivado)", "Renomear o modelo ativo"; step 2 button "Renomear e reativar"; after a half failure, title "Renomeado, falta reativar", button "Reativar" |
| Row menu | "Preencher", "Editar", "Continuar rascunho", "Imprimir em branco", "Ver formulários emitidos", "Copiar modelo…", "Renomear modelo…", "Arquivar…", "Reativar", "Descartar rascunho…", "Excluir modelo…"; search "Buscar por nome"; filter "Situação" with "Todas", "Rascunho", "Publicado", "Arquivado" |
| Badges | "Rascunho", "Publicado", "Rascunho da v{n}", "Arquivado" |
| Errors | "Este modelo não existe mais." |

### Construtor (`builder.md`, `builder-properties.md`, `builder-header-logo.md`)

| Where | Text |
|---|---|
| Panes | "Blocos do modelo"; "Propriedades: {tipo do bloco} (bloco {n})"; "Prévia da página"; nothing selected "Escolha um bloco na lista ou na página para mudar as propriedades."; counters "Blocos {n} de {máx} · Campos {n} de {máx}"; the list's start "Adicione o primeiro bloco." |
| Save status | "Salvando…"; "Salvo às {HH:MM}"; "Não salvo"; "Tentar de novo"; alert "Não foi possível salvar o rascunho. Vamos tentar de novo."; "Corrija os campos marcados para salvar o rascunho." |
| Conflict dialog | title "Este rascunho mudou"; "Este rascunho foi alterado por outra pessoa. Recarregue para ver a versão atual. O que você mudou depois do último salvamento será perdido." (the middle sentence is the spec's); button "Recarregar" |
| Leaving | "Sair sem salvar?"; "O que você mudou depois do último salvamento será perdido."; "Continuar editando", "Sair" |
| Block kinds | "Cabeçalho", "Linha de campos", "Título de seção", "Nota fixa", "Tabela", "Caixa de texto", "Linhas de assinatura"; "Fixo no topo" |
| Add menu hints | "Um, dois ou três campos lado a lado."; "Um título em verde, como PRODUTOS."; "Um texto impresso que ninguém preenche."; "Linhas e colunas para preencher, com cálculo opcional."; "Uma caixa grande para observações."; "De 1 a 4 linhas para assinar à mão." |
| Add menu, limits | "O modelo já tem linhas de assinatura. Edite o bloco que existe." (the other limit texts are the spec's) |
| Block list marks | "Corrigir", "Incompleto", "Não cabe" |
| Block actions | "Subir o bloco {n}: {nome}", "Descer o bloco {n}: {nome}", "Ações do bloco {n}: {nome}", "Duplicar", "Remover"; "Já é o primeiro bloco depois do cabeçalho."; status "Bloco {n} adicionado.", "Bloco {n} movido para a posição {m} de {total}.", "Bloco removido. {k} blocos." |
| Remove block | "Remover o bloco {nome}?"; "Ele sai do modelo, com os campos que tem. Esta ação não pode ser desfeita."; "Cancelar", "Remover" |
| One page | "Passa {excess} mm. Remova blocos ou diminua linhas."; "Ir ao bloco"; statuses "A prévia agora passa de uma página.", "A prévia voltou a caber em uma página." |
| Preview | "Montando a prévia…", "Atualizando a prévia…", "Atualizar a prévia", "Ampliar a página"; zoom "Ajustar", "100%", "150%"; "Corrija os campos marcados para atualizar a prévia."; "O sistema está ocupado. Tente de novo em instantes."; "Sem conexão com o servidor. Confira a internet e tente de novo." |
| Header, logo missing in the preview | link "Abrir os dados da companhia"; "Peça a um dono da companhia."; empty page: "A prévia espera o logotipo" / "Logotipo não encontrado. Envie o logotipo de novo, escolha outro ou mude a escolha do cabeçalho." / "Ir ao cabeçalho" |
| Publish dialog | "Publicar a versão {n} de {nome}?"; "Depois de publicada, a versão não muda. Para alterar, você cria uma nova versão."; (v2 on) "Quem estiver preenchendo a ficha agora precisará conferir a prévia e emitir de novo."; "Cancelar", "Publicar", "Publicando…"; toast "Modelo publicado." |
| Publish problems | "{n} problemas"; "Todos os problemas foram corrigidos."; "Fechar" |
| Published, no draft | title "Este modelo está publicado"; "Para mudar, crie uma nova versão. A versão publicada continua valendo até você publicar a nova."; button "Criar nova versão" |
| Archived | "Este modelo está arquivado. Reative-o para editar." (if question 4 is answered (a)) |
| Phones | "O construtor é mais confortável no computador. Você pode editar daqui, mas a página fica pequena." |
| Header properties | "Logotipo"; "Logotipo da companhia", "Logotipo próprio do modelo", "Sem logotipo"; hints "O logotipo que a companhia cadastrou. Se ela mudar o logotipo, as próximas fichas saem com o novo.", "Um logotipo só deste modelo.", "A ficha sai sem logotipo."; "A companhia não tem logotipo."; "Escolha ou envie o logotipo do modelo."; "O logotipo sempre cabe numa caixa fixa, sem mudar o tamanho da página." (ficha); "O logotipo sai com no máximo 45 × 18 mm, sem perder a proporção." (document); "Este logotipo faz parte da versão: se você trocar, vale para a próxima versão que publicar."; "Título", "Subtítulo (opcional)"; "Informe o título da ficha." |
| Logo upload and picker | "Enviar logotipo", "Trocar logotipo", "Escolher entre os já enviados", "Enviando…", toast "Logotipo enviado."; "O logotipo fica guardado para os próximos modelos. Não dá para excluir um logotipo enviado."; picker "Logotipos já enviados", "Escolha um logotipo para este modelo.", "{n} de 50 usados", "Enviar um logotipo novo", "Em uso neste modelo", "Enviado em {data}", "Usar este logotipo"; empty "Nenhum logotipo enviado" / "Os logotipos que você enviar para os modelos aparecem aqui."; thumbnail name "Logotipo enviado em {data}, {largura} por {altura} pixels" |
| Field row | "1 coluna", "2 colunas", "3 colunas"; "Coluna {k}: {rótulo}"; "Coluna {k}: vazia"; "Adicionar campo", "Editar campo", "Remover campo", "Mover para a esquerda", "Mover para a direita"; status "Campo movido para a coluna {k}."; "Mudar para {n} colunas?"; "{Rótulos} sai da linha. Esta ação não pode ser desfeita."; "Mudar"; "Remover o campo {rótulo}?"; "Este campo é usado no cálculo de {coluna}."; "Um horário com início e fim ocupa duas linhas na página." |
| Common field | "Rótulo", "Legenda (opcional)", "Tipo", "Obrigatório para emitir", "Limpar ao duplicar"; "Informe o rótulo do campo." / "…da coluna." / "…da caixa."; helpers "Sai impresso como você digitar, por exemplo TALHÃO:.", "Sai impresso no alto da coluna.", "Um texto pequeno embaixo do rótulo, por exemplo nome do talhão.", "A ficha só sai se este campo estiver preenchido. Na ficha em branco isso não vale.", "Vale para cada linha preenchida. A tabela pode sair vazia.", "Ao duplicar uma ficha emitida, este campo volta vazio."; type names "Texto", "Número", "Número com medida", "Data", "Hora", "Horário com início e fim", "Lista de opções", "Lista do sistema"; "Mudar o tipo apaga as configurações do tipo anterior."; "Este campo já está na versão publicada. Se você mudar o tipo, as fichas antigas não levam o valor dele ao duplicar." |
| Field type settings | "Limite de caracteres"; "Use de {min} a {max} caracteres."; "Casas decimais"; "Valor mínimo (opcional)", "Valor máximo (opcional)"; "Sem valor, a ficha só aceita números maiores que 0."; "Sem valor, vale até {máx}."; "Use um valor até {máx}."; "O mínimo não pode ser maior que o máximo."; "Texto depois do valor (opcional)"; "Sai impresso depois do número, como alq em “10 alq”. Não muda o valor."; "Medidas aceitas", "Medida inicial"; "Escolha pelo menos uma medida."; "O ml e o L medem volume; o g e o kg, peso; o un conta unidades. Quem preenche escolhe a medida de cada valor."; date "Qualquer data, inclusive futura. Sai como dd/mm/aaaa."; time "Sai como HH:MM."; range "Sai como “das HH:MM às HH:MM”. Quem preenche pode deixar um dos lados em branco."; list "Opções", "Adicionar opção", "Subir a opção {n}", "Descer a opção {n}", "Remover a opção {n}", "Informe o texto da opção.", "Já existe uma opção com este texto.", "A lista pode ter no máximo 20 opções.", "As opções são impressas todas na mesma linha, cada uma com uma caixa. Quem preenche marca uma."; system list "Lista", "Aceitar texto livre", "Escolha a lista.", "Os talhões cadastrados e não removidos. Se dois tiverem o mesmo nome, sai também a propriedade.", "Quem trabalha na companhia e não foi desligado.", "Os produtos cadastrados que não são grão.", "Se o nome não estiver no cadastro, quem preenche pode digitar.", "Só vale quem está no cadastro. Se faltar alguém, cadastre antes." |
| Other blocks | "Texto", "Observação ao lado (opcional)", "Informe o texto do título."; "Estilo", "Normal", "Pequeno em itálico", "Informe o texto da nota."; "Linhas", "Colunas", "Adicionar coluna", "Largura", "Esta coluna ocupa {p}% da largura.", "Use de {min} a {max} linhas.", "A tabela pode ter no máximo {n} colunas."; computed: "Coluna calculada", "Multiplicar a coluna", "pelo campo do cabeçalho", "Permitir alterar à mão", "O resultado sai na medida mais legível: 1.000 ml viram 1 L, 1.000 g viram 1 kg. A medida acompanha a da coluna {origem}.", "Se a coluna de origem ou o campo do cabeçalho estiver vazio, esta coluna fica vazia e a ficha não sai.", "Para calcular, a tabela precisa de outra coluna de número e o modelo de um campo de número em uma linha de campos."; text box "Altura (linhas)", "Use de 2 a 20 linhas.", "Use de 1 a 1.000 caracteres.", "Informe o rótulo da caixa.", "Quem preenche pode pular linha. O texto que não couber na caixa impede a emissão da ficha."; signatures "Informe o rótulo da assinatura.", "Use de 1 a 4 linhas de assinatura.", "As linhas ficam lado a lado e ninguém as preenche no sistema: a pessoa assina no papel." |

### Preencher (`fill.md`)

| Where | Text |
|---|---|
| Header | "Versão {n} · Nº ____ (o número sai ao emitir)"; "Duplicado da Nº {n}"; "Esta é uma ficha nova. A original continua como está." |
| Marks | " (obrigatório)"; "Limpar a escolha de {rótulo}"; "Limpar escolha" |
| Controls | placeholders "Buscar talhão", "Buscar funcionário", "Buscar insumo"; "Nada encontrado."; "Não foi possível carregar a lista."; "Informe um valor maior que 0 e até {máx}." |
| Table | "Linha {n}", "Adicionar linha", "{k} de {total} linhas", "A tabela tem {total} linhas. Não há mais espaço na ficha.", "Remover linha {n}"; computed: "Alterar", "Alterado à mão", "Voltar ao cálculo", "Colunas calculadas atualizadas.", hidden "Preencha {coluna} e {campo} para calcular." |
| Signatures help | "As assinaturas são feitas no papel, depois de imprimir." |
| Buttons and status | "Emitir", "Emitindo…", "Cancelar", "Imprimir em branco", "Preparando…"; "Corrija {n} campos para emitir."; "Cabe em uma página." / "Não cabe em uma página." |
| Stale | "Mudaram no modelo e não foram mantidos: {campos}." |
| Unpublished | title "Este modelo ainda não foi publicado"; "Só dá para preencher depois que ele for publicado."; "Abrir o construtor"; archived: "Reativar modelo" |
| Leaving | "Descartar o que você preencheu?"; "O que você digitou será perdido."; "Continuar preenchendo", "Descartar" |

### Formulários emitidos e uma ficha (`issued-forms.md`, `issued-form.md`)

| Where | Text |
|---|---|
| Empty | "Nenhuma ficha emitida"; "As fichas que você emitir aparecem aqui, da mais nova para a mais antiga."; "Ver modelos"; filtered "Nenhuma ficha com estes filtros. Confira o número, o período ou o texto." |
| Filters | "Buscar por nome ou texto"; accessible "Buscar em nomes e textos preenchidos"; "Mostra também as fichas emitidas com o nome antigo do modelo."; "Use só números."; "Número da ficha" |
| Menu | "Ver", "Reimprimir", "Baixar PDF", "Duplicar"; "Ações da ficha Nº {n}" |
| Errors | "Esta ficha não existe mais."; "Não foi possível abrir o PDF. Baixe o arquivo e imprima por ele."; "Não foi possível mostrar os valores. Você ainda pode imprimir e baixar o PDF." |
| After issuing | title "Ficha Nº {n} emitida."; "Imprima agora ou baixe o PDF. O número já é desta ficha."; "Emitir outra ficha", "Ver todas as fichas" |
| Detail | "Emissão", "Valores", "Arquivo"; "Fichas emitidas não mudam. Para corrigir uma ficha, use Duplicar."; "Imprime o mesmo arquivo da emissão." |
| PDF help (6.23) | "Na janela de impressão, escolha papel A4 e tamanho real (100%)." |

### Logotipo da companhia (`../party/company-logo.md`)

| Where | Text |
|---|---|
| Section | "Logotipo da companhia"; "Nenhum logotipo"; "Sai no cabeçalho das fichas que usam o logotipo da companhia."; "As fichas já emitidas não mudam."; "As fichas que usam o logotipo da companhia saem sem logotipo."; "PNG ou JPG, até 1 MB e 4096 × 4096 pixels."; "Os dados escondidos da imagem (como local e data da foto) são removidos ao salvar."; "Novo logotipo (ainda não salvo)"; "Não foi possível mostrar o logotipo." |
| Buttons and toasts | "Enviar logotipo", "Trocar logotipo", "Salvar logotipo", "Enviando… {n}%", "Salvando…", "Remover logotipo", "Removendo…", "Cancelar"; toasts "Logotipo salvo.", "Logotipo removido." |
| Remove dialog | "Remover o logotipo da companhia?"; "As fichas que usam o logotipo da companhia passam a sair sem logotipo. As fichas já emitidas não mudam." |
| Until the designed documents are turned on | "O logotipo ainda não sai nos documentos. Ele fica guardado e passa a sair quando os novos modelos de documentos forem ligados."; in the remove dialog "A imagem é apagada. Para voltar a ter um logotipo, envie a imagem de novo." |
| Lost answer | "A resposta do envio se perdeu, mas há um logotipo novo salvo. Confira se é a imagem que você enviou." |

## v6, slice 1: documents with variables (2026-12-21)

New texts for the document screens, for the user's review. Texts that come from the v6 spec (AC-51 to AC-72 and its errors table) are in "Texts that come from the v6 spec, used verbatim" at the end of this file. The words: **documento, variável, campo livre, dados do documento, em branco no cadastro, Emitir documento**; "Preencher" stays for fichas; "template" never appears.

### Modelos with documents (`templates.md`)

| Where | Text |
|---|---|
| Column and filter | badges "Documento", "Ficha"; filter "Tipo" with "Todos", "Documento", "Ficha"; chip "Tipo: Documento (remover filtro)" |
| Row | "Emitir documento"; accessible "Emitir documento {nome}" |
| Novo modelo, only Documento | description "Dê um nome para o modelo. Você escreve o texto do documento na próxima tela."; helper "Este nome é o do modelo na lista. O título do documento é o que você escrever no texto." |
| Novo modelo, with the kind (slice 3) | "Tipo do modelo"; description "Escolha o tipo e dê um nome. O tipo não muda depois."; error "Escolha o tipo do modelo." |
| Copy (document) | "Cria um modelo novo com o mesmo texto de “{nome}”. A numeração começa em Nº 0001." |
| Rename (document) | "Os documentos já emitidos mantêm o nome com que foram impressos." |
| Archive (document) | "Ele sai da lista de modelos para emitir. Os documentos já emitidos continuam na lista e podem ser reimpressos." |
| Empty, builder (documents only) | "Nenhum modelo ainda"; "Escreva um contrato ou outro documento uma vez, com variáveis no lugar dos dados, e emita quantos precisar."; "Novo modelo" |
| Empty, who only fills | "Nenhum modelo para emitir"; "Peça a quem monta os modelos para publicar o primeiro." |
| Empty, filtered | "Nada encontrado"; "Nenhum modelo com este nome, tipo ou situação." |

### Editor de documento (`document-editor.md`)

| Where | Text |
|---|---|
| Panes | "Dados e campos do modelo"; "Texto do documento"; "Prévia das páginas"; tabs "Texto", "Dados e campos", "Prévia"; badge "Documento" |
| Toolbar | group name "Formatação do texto"; "Estilo do texto"; "Parágrafo", "Subtítulo", "Título"; "Negrito", "Itálico", "Sublinhado"; "Alinhar à esquerda", "Centralizar", "Alinhar à direita", "Justificar"; "Lista numerada", "Lista com marcadores"; "Quebra de página"; "Desfazer", "Refazer"; "Inserir variável"; "Mais formatação"; "Atalhos do teclado"; tooltips "Negrito (Ctrl+B)", "Itálico (Ctrl+I)", "Sublinhado (Ctrl+U)" |
| Shortcuts list | "Ctrl+B negrito", "Ctrl+I itálico", "Ctrl+U sublinhado", "[ abre as variáveis", "Shift+Enter quebra a linha", "Alt+F10 vai para a barra de ferramentas", "Esc volta para o texto" |
| Under the text | counters "{n} de 50.000 caracteres · {v} de 300 variáveis"; hint "Digite [ ou use “Inserir variável” para colocar no texto um dado do sistema."; "A página impressa aparece na prévia."; placeholder "Escreva o texto aqui…" |
| Paste | "Colado só com a formatação que o documento usa. Fontes, cores, imagens e tabelas ficaram de fora."; "Fechar" |
| Text error | "Ir ao caractere" (the message is the spec's) |
| Preview | "{n} páginas" / "1 página"; "Página {n} de {total}"; alt "Prévia da página {n} de {total} do modelo {nome}, com os nomes das variáveis entre colchetes"; "O documento tem {n} páginas."; "O documento passa de 10 páginas." (the box); the alert is the spec's publish text; "Montando a prévia…", "Atualizando a prévia…" (v5) |
| Publish | "Publicar a versão {n} de {nome}?"; "Depois de publicada, a versão não muda. Para alterar, você cria uma nova versão."; (v2 on) "Quem estiver emitindo este documento agora precisará conferir a prévia e emitir de novo."; "Cancelar", "Publicar", "Publicando…"; toast "Modelo publicado." |
| Problems | title "O modelo tem itens incompletos." (spec); "{n} problemas"; links "Texto: Escreva o texto do documento.", "Texto, variável {nome}: {mensagem}", "Texto, campo livre {rótulo}: {mensagem}", "Assinaturas, linha {n}: {mensagem}", "Documento: {mensagem}"; "Todos os problemas foram corrigidos."; "Fechar" |
| Statuses | "Variável inserida: {nome}."; "Variável removida: {nome}." |
| Chip names | "Variável: {grupo}, {item}"; with a problem, the sentence of the problem after it; removed free field "Campos livres › (removido)" |
| Data source on a farm | "Contratos de compra não existem em uma fazenda." |

### Painel e variáveis (`document-editor-panel.md`)

| Where | Text |
|---|---|
| Picker | "Buscar variável"; "ex.: {exemplo}" after an item; "Nenhuma variável encontrada."; "Os dados de um contrato ou de um parceiro aparecem quando você escolhe os dados do documento."; "Novo campo livre…"; groups "Empresa", "{Vendedor\|Comprador\|Produtor\|Parceiro}", "Contrato", "Data", "Documento", "Campos livres" |
| Dados do documento | "Dados do documento"; options "Nenhum registro", "Um parceiro", "Contrato de compra", "Contrato de venda"; helpers "O documento não usa um cadastro. Use campos livres para o que muda.", "Quem emite escolhe um parceiro.", "Quem emite escolhe um contrato."; "Como o parceiro é chamado no documento"; "Vendedor", "Comprador", "Produtor", "Parceiro" |
| Chips that no longer apply | "{n} variável não existe para os dados escolhidos." / "{n} variáveis não existem para os dados escolhidos."; "Ir à primeira" |
| Campos livres | "Campos livres"; "{n} de 30"; "Novo campo livre"; "Nenhum campo livre."; "Use campos livres para o que muda a cada documento e não está no cadastro, como o local de entrega."; use "no texto {k} vezes", "no texto 1 vez", "fora do texto"; badge "Obrigatório"; "Inserir no texto"; accessible "Inserir {rótulo} no texto", "Ações do campo livre {rótulo}", "Editar", "Remover"; "Remover o campo livre {rótulo}?"; "Ele sai do modelo."; status "Campo livre removido.", "Campo livre atualizado."; "Campos livres do modelo" |
| Free field dialog | titles "Novo campo livre", "Editar campo livre"; "Rótulo"; "Tipo"; "Texto curto", "Texto longo", "Número", "Valor em R$", "Data"; "Limite de caracteres"; "Casas decimais"; "Obrigatório para emitir"; "O documento só sai se este campo estiver preenchido."; helpers "Aceita quebras de linha, até 1.000 caracteres.", "Valor em reais, de R$ 0,00 a R$ 100.000.000.000,00.", "Sai como dd/mm/aaaa."; errors "Escreva o rótulo do campo livre.", "O rótulo pode ter no máximo 40 caracteres.", "Use de 1 a 200 caracteres."; buttons "Criar campo", "Criar e inserir no texto", "Salvar", "Criando…", "Salvando…", "Cancelar" |
| Assinaturas | "Assinaturas"; "O documento não tem linhas de assinatura."; "Adicionar assinaturas"; "Rótulo", "Legenda (opcional)"; "Subir a linha {n}", "Descer a linha {n}", "Remover a linha {n}", "Adicionar linha"; "Remover assinaturas"; "Remover as linhas de assinatura?"; "Elas saem do documento."; helper "As assinaturas saem depois do texto, na ordem de cima para baixo, e nunca ficam partidas entre duas páginas. O texto de cada linha pode crescer se o nome for longo."; "Exemplo: rótulo VENDEDOR, legenda [Vendedor › Nome] — CPF/CNPJ [Vendedor › CPF/CNPJ]."; "Inserir variável no rótulo da linha {n}" |

### Emitir documento (`document-issue.md`)

| Where | Text |
|---|---|
| Header | badge "Documento"; "Versão {n} · Nº ____ (o número sai ao emitir)" (v5's); tabs "Dados", "Prévia" |
| Form | "Contrato"; "Dados para preencher"; "Este documento não precisa de dados. Confira a prévia e emita."; " (obrigatório)" |
| Picker | "Escolha o contrato"; "Escolha o {vendedor\|comprador\|produtor\|parceiro}"; row "{número ou sem número} · {parceiro} · {produto} {safra} · {quantidade} sc"; badge "Encerrado"; "Mostrar mais"; "Nenhum contrato encontrado."; "Nenhum parceiro encontrado."; errors "Escolha o contrato.", "Escolha o vendedor." (and the other roles) |
| No record in the company | "Nenhum contrato de compra" / "Nenhum contrato de venda" / "Nenhum parceiro"; "Cadastre um para emitir este documento."; "Ver contratos", "Ver parceiros" |
| Pages | "A prévia usa os dados de agora. Ao emitir, eles ficam gravados no documento."; "Escolha o contrato para ver as páginas." / "Escolha o vendedor para ver as páginas."; alt "Prévia da página {n} de {total} com os dados escolhidos" |
| Em branco no cadastro | title "Em branco no cadastro"; items "{grupo} › {nome}"; the closing sentence is the spec's; "Atualizar a prévia"; "Abrir o parceiro (abre em outra aba)", "Abrir o contrato (abre em outra aba)" |
| Bar and status | "Emitir", "Emitindo…", "Cancelar"; "{n} dados em branco no cadastro."; "Ver"; "Corrija {n} campos para emitir."; "O documento passa de 10 páginas." |
| No permission | title and text: "Você não tem permissão para ver contratos." / "…parceiros." (the spec's) and "Para emitir este documento é preciso poder ver {contratos\|parceiros}. Peça a um dono da companhia."; "Voltar para Modelos" |
| Errors | "O nome cadastrado tem caracteres que não podem ser impressos. Corrija o cadastro." (the spec's); the others are the spec's |
| Not published | "Este modelo ainda não foi publicado"; "Só dá para emitir depois que ele for publicado."; "Abrir o editor" |
| Leaving | "Descartar o que você preencheu?"; "O que você digitou será perdido."; "Continuar preenchendo", "Descartar" (as fichas) |

### Formulários emitidos e um documento (`issued-forms.md`, `issued-document.md`)

| Where | Text |
|---|---|
| List | title "Formulários emitidos"; count "{n} formulários" / "1 formulário"; headers "Nº", "Tipo", "Modelo", "Dados", "Emitido em", "Emitido por", "Origem"; "Buscar por nome, contrato ou texto"; "Mostra também os formulários emitidos com o nome antigo do modelo."; menu "Ações do documento Nº {n}"; link "Documento Nº {n}" |
| Empty | "Nenhum formulário emitido"; "Os documentos e as fichas que você emitir aparecem aqui, do mais novo para o mais antigo."; filtered "Nenhum formulário com estes filtros. Confira o número, o período ou o texto." |
| Detail | sections "Emissão", "Dados do documento", "Valores impressos", "Campos livres"; rows "Modelo", "Versão", "Emitido em", "Emitido por", "Arquivo", "Origem", "Registro"; "Um parceiro ({papel})"; "PDF, {n} páginas, {tamanho}"; "em branco no cadastro"; "O cadastro pode ter mudado depois da emissão."; "Abrir o contrato", "Abrir o parceiro" (with "(abre em outra aba)" in the name); "Documentos emitidos não mudam. Se o contrato ou o cadastro mudar, emita de novo para imprimir os dados novos." |
| After issuing | "Documento Nº {n} emitido."; "Imprima agora ou baixe o PDF. O número já é deste documento."; "Emitir outro documento", "Ver todos os documentos", "Voltar ao contrato" |
| Errors | "Não foi possível mostrar os valores. Você ainda pode imprimir e baixar o PDF." (v5's); "Este documento não existe mais." (ruling of 2026-12-21) |

### Imprimir contrato (`../finance/contract-print.md`)

| Where | Text |
|---|---|
| Button | "Imprimir contrato" |
| Dialog | "Qual modelo?"; "Escolha o documento para o contrato {número · parceiro}."; row "{nome}" with "Versão {n}"; "Buscar modelo"; "Cancelar"; empty "Nenhum modelo disponível para este contrato."; "Fechar" |

### M-25 and M-26: partner data and the permissions screen

| Where | Text |
|---|---|
| Issue screen, contract source without `partner:read` (title is the API's) | "Você não tem permissão para ver parceiros."; "Este documento usa dados do parceiro do contrato. Para emitir, é preciso poder ver parceiros. Peça a um dono da companhia."; "Voltar para Modelos" |
| Permissions screen, resource "Formulários", hint line of "Ver" (M-26) | "Ver modelos e formulários emitidos, inclusive os dados de parceiros e os valores de contratos impressos neles. Ver: todos os formulários emitidos. Preencher e emitir: só os que você emitiu." |

### Texts of ADR 0035 Amendment 2 (A2.11, A2.14, A2.15), used verbatim

| Where | Text |
|---|---|
| Archived document (issue preview, issue, "Emitir outro documento") | "Este modelo está arquivado. Reative-o para emitir." |
| Record not chosen | "Escolha o contrato." / "Escolha o {papel}." (the role in lowercase: "Escolha o vendedor.") |
| Free field label | "Escreva o rótulo do campo livre."; "O rótulo pode ter no máximo 40 caracteres."; "Já existe um campo livre com este rótulo." |
| Signatures | "As assinaturas têm de 1 a 4 linhas."; "Escreva o rótulo da assinatura."; "O rótulo pode ter no máximo 40 caracteres."; "A legenda pode ter no máximo 60 caracteres." |
| Paragraph limit | "O texto pode ter no máximo 1.000 parágrafos." |
| Free field "Número" | "Informe um valor entre 0 e 100.000.000.000." |
| Not found (a document) | "Este documento não existe mais." |
| Payment condition, 0 days (printed in the document) | "A prazo, no dia de cada entrega"; "Por fixação, no dia de cada fixação" |
| Premium | "Adicional por saca" is offered only with "Contrato de compra" |

## Texts that come from the v6 spec, used verbatim

AC-51 "Documento — texto com variáveis (contratos, fichas de compra)" and "Ficha — formulário em blocos (fichas de campo)"; AC-52 "O texto tem caracteres que não podem ser impressos.", "O texto pode ter no máximo 50.000 caracteres.", "O texto pode ter no máximo 300 variáveis."; AC-53 "Nos contratos de compra, o parceiro é o vendedor.", "Nos contratos de venda, o parceiro é o comprador principal.", "Esta variável não existe para os dados escolhidos.", "Como o parceiro é chamado no documento"; AC-54 "Inserir variável", the chip name "Variável: Vendedor, CPF/CNPJ"; AC-55 "Já existe um campo livre com este rótulo.", "Este campo está no texto. Remova-o do texto antes.", "O modelo pode ter no máximo 30 campos livres.", "Novo campo livre", "Rótulo", "Obrigatório para emitir"; AC-56 "O modelo tem itens incompletos.", "Escreva o texto do documento.", "Este campo livre foi removido.", "O documento passa de 10 páginas. Encurte o texto ou divida em dois modelos."; AC-57 "O documento passa de 10 páginas.", "Página {n} de {total}"; AC-58 "Adicionar assinaturas"; AC-59 "Escolha o contrato", "Escolha o {papel em minúsculas}"; AC-61 "Em branco no cadastro: … Corrija o cadastro e atualize a prévia, ou emita assim e preencha à mão.", "Preencha {rótulo}."; AC-62 "Este contrato não está mais disponível. Escolha outro.", "Este parceiro não está mais disponível. Escolha outro.", "O documento passa de 10 páginas. Encurte os campos livres ou o texto do modelo.", "O nome cadastrado tem caracteres que não podem ser impressos. Corrija o cadastro."; AC-60 "Informe um valor entre R$ 0,00 e R$ 100.000.000.000,00."; AC-64 the footer "Nº {n}" and "Página {n} de {total}"; AC-65 "Qual modelo?", "Imprimir contrato"; AC-67 "Você não tem permissão para ver {contratos|parceiros}."; the buttons "Emitir documento", "Emitir", "Imprimir", "Reimprimir", "Baixar PDF".

## Texts that come from the spec or the ADR, used verbatim

The error and message texts of the spec's "Errors" table and ACs, in the specs of these screens exactly as written there: AC-1 "Já existe um modelo com este nome."; AC-1 "Este rascunho foi alterado por outra pessoa. Recarregue para ver a versão atual."; AC-2 "O modelo passa de uma página. Remova blocos ou diminua linhas antes de publicar." and "O modelo tem blocos incompletos."; AC-3 "Este modelo ainda não foi publicado. Para descartá-lo, use Excluir modelo."; AC-5 "O nome pode ter no máximo 60 caracteres."; AC-14 "O modelo pode ter no máximo {n} {campos|tabelas|caixas de texto|blocos}."; AC-18 the two "As opções não cabem…" sentences; AC-20 "Escolha uma coluna de número e um campo de número do cabeçalho." and "Esta coluna é usada no cálculo de {coluna}."; AC-22 "O modelo passa de uma página."; AC-23 "Informe um valor entre {mín} e {máx}.", "Use no máximo {n} casas decimais.", "O texto passa do limite de {n} caracteres.", "Preencha {rótulo}.", "Preencha {coluna} na linha {n}.", "O texto tem caracteres que não podem ser impressos.", "Use vírgula para os decimais.", "Corrija os campos marcados.", "Muitas tentativas. Tente novamente mais tarde."; AC-24 "Este item já está na tabela."; AC-25 "Este item não está mais cadastrado. Escolha outro ou digite o nome.", "Escolha um item da lista.", and the two "O nome cadastrado tem caracteres…"; AC-27 "Não cabe na ficha. Encurte o texto." and "O formulário não cabe em uma página. Encurte os campos marcados."; AC-28 "O modelo foi atualizado. Confira a prévia e emita de novo."; AC-29 the three "…foram mantidos como texto livre / ficaram em branco / não foram copiados" sentences and "Duplicado da Nº {n}"; AC-30 "Este modelo está arquivado. Reative-o para preencher ou duplicar."; AC-35 "O valor calculado fica menor que o mínimo. Confira {coluna} e {campo}."; AC-36 "Alterado à mão", "Voltar ao cálculo", "Use a mesma medida de {coluna} ({unidades})."; AC-39 "A companhia não tem logotipo. Cadastre-o nas configurações da companhia.", "A companhia já enviou o máximo de {n} logotipos de modelos. Use um dos logotipos já enviados.", "Logotipo não encontrado. Envie o logotipo de novo."; AC-46 "Envie uma imagem PNG ou JPEG.", "A imagem deve ter no máximo 1 MB.", "A imagem deve ter no máximo 4096 × 4096 pixels.", "Não foi possível ler esta imagem."; the OpenAPI's "A lista precisa de pelo menos 2 opções.", "O pedido é grande demais."; the button names of the spec: "Fichas e formulários" › "Modelos" › "Novo modelo", "Publicar", "Editar", "Arquivar", "Reativar", "Descartar rascunho", "Excluir modelo", "Copiar modelo", "Renomear modelo", "Obrigatório para emitir", "Limpar ao duplicar", "Aceitar texto livre", "Usar “{texto}” sem cadastro", "Emitir", "Imprimir", "Baixar PDF", "Reimprimir", "Duplicar", "Imprimir em branco", "Formulários emitidos", "Preencher", "Subir", "Descer", "Adicionar bloco", "Enviar logotipo", "Remover logotipo", "Logotipo da companhia", "Logotipo próprio do modelo", "Sem logotipo".

The `render_busy` text is the spec's, "O sistema está ocupado. Tente de novo em instantes." (the fragment's example was updated by ADR 0035 Amendment 1). The text "As unidades da coluna calculada são as de {coluna}." is the Amendment's ("wording for the PO"): listed here for the user's approval.
