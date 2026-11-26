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
| Header properties | "Logotipo"; "Logotipo da companhia", "Logotipo próprio do modelo", "Sem logotipo"; hints "O logotipo que a companhia cadastrou. Se ela mudar o logotipo, as próximas fichas saem com o novo.", "Um logotipo só deste modelo.", "A ficha sai sem logotipo."; "A companhia não tem logotipo."; "Escolha ou envie o logotipo do modelo."; "O logotipo sempre cabe numa caixa fixa, sem mudar o tamanho da página."; "Este logotipo faz parte da versão: se você trocar, vale para a próxima versão que publicar."; "Título", "Subtítulo (opcional)"; "Informe o título da ficha." |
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
| Section | "Logotipo da companhia"; "Nenhum logotipo"; "Sai no cabeçalho das fichas que usam o logotipo da companhia."; "As fichas já emitidas não mudam."; "As fichas que usam o logotipo da companhia saem sem logotipo."; "PNG ou JPEG, até 1 MB e 4096 × 4096 pixels."; "Os dados escondidos da imagem (como local e data da foto) são removidos ao salvar."; "Novo logotipo (ainda não salvo)"; "Não foi possível mostrar o logotipo." |
| Buttons and toasts | "Enviar logotipo", "Trocar logotipo", "Salvar logotipo", "Salvando…", "Remover logotipo", "Removendo…", "Cancelar"; toasts "Logotipo salvo.", "Logotipo removido." |
| Remove dialog | "Remover o logotipo da companhia?"; "As fichas que usam o logotipo da companhia passam a sair sem logotipo. As fichas já emitidas não mudam." |

## Texts that come from the spec or the ADR, used verbatim

The error and message texts of the spec's "Errors" table and ACs, in the specs of these screens exactly as written there: AC-1 "Já existe um modelo com este nome."; AC-1 "Este rascunho foi alterado por outra pessoa. Recarregue para ver a versão atual."; AC-2 "O modelo passa de uma página. Remova blocos ou diminua linhas antes de publicar." and "O modelo tem blocos incompletos."; AC-3 "Este modelo ainda não foi publicado. Para descartá-lo, use Excluir modelo."; AC-5 "O nome pode ter no máximo 60 caracteres."; AC-14 "O modelo pode ter no máximo {n} {campos|tabelas|caixas de texto|blocos}."; AC-18 the two "As opções não cabem…" sentences; AC-20 "Escolha uma coluna de número e um campo de número do cabeçalho." and "Esta coluna é usada no cálculo de {coluna}."; AC-22 "O modelo passa de uma página."; AC-23 "Informe um valor entre {mín} e {máx}.", "Use no máximo {n} casas decimais.", "O texto passa do limite de {n} caracteres.", "Preencha {rótulo}.", "Preencha {coluna} na linha {n}.", "O texto tem caracteres que não podem ser impressos.", "Use vírgula para os decimais.", "Corrija os campos marcados.", "Muitas tentativas. Tente novamente mais tarde."; AC-24 "Este item já está na tabela."; AC-25 "Este item não está mais cadastrado. Escolha outro ou digite o nome.", "Escolha um item da lista.", and the two "O nome cadastrado tem caracteres…"; AC-27 "Não cabe na ficha. Encurte o texto." and "O formulário não cabe em uma página. Encurte os campos marcados."; AC-28 "O modelo foi atualizado. Confira a prévia e emita de novo."; AC-29 the three "…foram mantidos como texto livre / ficaram em branco / não foram copiados" sentences and "Duplicado da Nº {n}"; AC-30 "Este modelo está arquivado. Reative-o para preencher ou duplicar."; AC-35 "O valor calculado fica menor que o mínimo. Confira {coluna} e {campo}."; AC-36 "Alterado à mão", "Voltar ao cálculo", "Use a mesma medida de {coluna} ({unidades})."; AC-39 "A companhia não tem logotipo. Cadastre-o nas configurações da companhia.", "A companhia já enviou o máximo de {n} logotipos de modelos. Use um dos logotipos já enviados.", "Logotipo não encontrado. Envie o logotipo de novo."; AC-46 "Envie uma imagem PNG ou JPEG.", "A imagem deve ter no máximo 1 MB.", "A imagem deve ter no máximo 4096 × 4096 pixels.", "Não foi possível ler esta imagem."; the OpenAPI's "A lista precisa de pelo menos 2 opções.", "O pedido é grande demais."; the button names of the spec: "Fichas e formulários" › "Modelos" › "Novo modelo", "Publicar", "Editar", "Arquivar", "Reativar", "Descartar rascunho", "Excluir modelo", "Copiar modelo", "Renomear modelo", "Obrigatório para emitir", "Limpar ao duplicar", "Aceitar texto livre", "Usar “{texto}” sem cadastro", "Emitir", "Imprimir", "Baixar PDF", "Reimprimir", "Duplicar", "Imprimir em branco", "Formulários emitidos", "Preencher", "Subir", "Descer", "Adicionar bloco", "Enviar logotipo", "Remover logotipo", "Logotipo da companhia", "Logotipo próprio do modelo", "Sem logotipo".

The `render_busy` text is the spec's, "O sistema está ocupado. Tente de novo em instantes." (the fragment's example was updated by ADR 0035 Amendment 1). The text "As unidades da coluna calculada são as de {coluna}." is the Amendment's ("wording for the PO"): listed here for the user's approval.
