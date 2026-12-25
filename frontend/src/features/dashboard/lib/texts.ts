import { MAX_CARDS, MAX_GROUP_LEVELS, MAX_JOINED, MAX_NUMBERS, MAX_TITLE } from "./limits";

export const RETRY = "Tentar de novo";
export const ADD_CARD = "Adicionar card";
export const BACK_TO_PANEL = "Voltar ao dashboard";
export const UNTITLED = {
  name: "sem título",
  at: (position: number) => `sem título (posição ${position})`,
  title: (name: string) => `Card ${name}`,
};
export const FULL_PANEL = `O dashboard tem o máximo de ${MAX_CARDS} cards. Remova um para adicionar outro.`;
export const BUSY = "O dashboard está ocupado. Tente de novo em instantes.";
export const CATALOG_FAILED = "Não foi possível carregar os dados do dashboard.";
export const LAYOUT_FAILED = "Não foi possível carregar o seu dashboard.";

export const NOTHING_TO_READ = {
  title: "Você ainda não pode ver dados no dashboard.",
  description: "Peça a um dono da companhia para liberar o acesso.",
};

export const PANEL = {
  page: "Dashboard",
  title: "Cards",
  organizing: "Organizando os cards",
  count: (cards: number) => `${cards} de ${MAX_CARDS} cards`,
  updatedAt: (time: string) => `Atualizado às ${time}`,
  updatedStatus: (time: string) => `Dashboard atualizado às ${time}.`,
  refresh: "Atualizar",
  refreshing: "Atualizando…",
  refreshFailed: "Não foi possível atualizar o dashboard.",
  valuesFailed: "Não foi possível calcular os números do dashboard.",
  menu: "Mais ações do dashboard",
  organize: "Organizar cards",
  restore: "Voltar ao dashboard pronto",
  loading: "Carregando o dashboard…",
};

export const READY = {
  pending: "Montando seu dashboard…",
  failed: "Não foi possível montar o seu dashboard.",
  noValues: {
    title: "Ainda não há números para mostrar.",
    description: "Eles aparecem quando a companhia tiver registros.",
  },
  removed: {
    title: "Na próxima vez que você abrir, o dashboard pronto volta.",
    description: "Se preferir, volte a ele agora ou adicione um card.",
  },
  truncated: `Nem todas as sugestões couberam: o dashboard aceita até ${MAX_CARDS} cards. Remova alguns cards para adicionar outros.`,
  dismiss: "Entendi",
};

export const CARD_MENU = {
  name: (title: string) => `Ações do card ${title}`,
  edit: "Editar",
  remove: "Remover",
};

export const REMOVE = {
  title: (title: string) => `Remover o card ${title}?`,
  description: "Ele sai do seu dashboard. Os outros cards e os avisos não mudam. Esta ação não pode ser desfeita.",
  lastDescription: "Este é o último card. Na próxima vez que você abrir, o dashboard pronto volta. Esta ação não pode ser desfeita.",
  confirm: "Remover",
  pending: "Removendo…",
  done: "Card removido.",
};

export const RESTORE = {
  title: "Voltar ao dashboard pronto?",
  description:
    "Todos os seus cards saem e o dashboard pronto entra no lugar. Esta ação não pode ser desfeita.",
  nothing: "Ainda não há números para o dashboard pronto. Seus cards continuam aqui.",
  failed: "Não foi possível voltar ao dashboard pronto. Seus cards continuam aqui.",
  unknown: "Não foi possível voltar ao dashboard pronto. Recarregue a página para conferir seus cards.",
};

export const ORGANIZE = {
  help: "Use Subir e Descer para mudar a ordem.",
  save: "Salvar ordem",
  saving: "Salvando…",
  cancel: "Cancelar",
  position: (index: number, total: number) => `${index + 1} de ${total}`,
  up: "Subir",
  down: "Descer",
  upName: (title: string) => `Subir o card ${title}`,
  downName: (title: string) => `Descer o card ${title}`,
  moved: (title: string, index: number, total: number) =>
    `${title} movido para a posição ${index + 1} de ${total}.`,
  discardTitle: "Descartar a nova ordem?",
  discardDescription: "A ordem dos cards volta a ser a de antes.",
  discardCancel: "Voltar",
  discard: "Descartar",
  done: "Ordem salva.",
};

export const CONFLICT = {
  title: "O dashboard foi alterado em outra tela",
  message: "O dashboard foi alterado em outra tela. Recarregue para ver a versão atual.",
  orderNotSaved: "A nova ordem não foi salva.",
  reload: "Recarregar dashboard",
  reloading: "Recarregando…",
};

export const CARD = {
  loading: "Calculando…",
  unsupported: "Esta versão do sistema não mostra este card. Recarregue a página. O card continua salvo.",
  noPermission: "Sem permissão para ver este dado.",
  noPermissionFormula: "Sem permissão para ver um dos dados deste card.",
  noPermissionHelp: "Peça a um dono da companhia para liberar o acesso.",
  unavailable: "Este dado não está disponível agora.",
  unavailableHelp: "O produto ou a safra pode ter sido removido, ou falta a lousa do produto. Edite o card.",
  notFound: "Produto ou safra não encontrado.",
  noBoardPrice: (product: string | null) =>
    product ? `Falta a lousa de ${product}.` : "Falta a lousa de um produto.",
  noPricedPurchase: "Nenhuma compra com preço nesta safra.",
  noPricedSale: "Nenhuma venda com preço nesta safra.",
  edit: "Editar card",
  noHarvest: "Nenhuma safra em andamento",
  noHarvestHelp: "Quando uma safra começar, o valor aparece aqui.",
  failed: "Não foi possível calcular.",
  retrying: "Tentando…",
  retryName: (title: string) => `${RETRY}: ${title}`,
  noValue: "sem valor",
  divisionByZero: "Divisão por zero.",
  tooLarge: "Valor grande demais para mostrar.",
  mixedUnits: (units: string) => `Atenção: este card combina unidades diferentes (${units}).`,
  exactValue: (value: string) =>
    `O valor passa do que a tela mostra com exatidão. Valor exato: ${value}.`,
};

export const WORDS = {
  allAccounts: "Todas as contas",
  account: (name: string) => `Conta: ${name}`,
  noDue: "Sem data limite",
  due: (date: string) => `Vencimento até ${date}`,
  currentHarvest: (name: string) => `Safra atual: ${name}`,
  usedHarvests: (names: string) => `Safras usadas: ${names}`,
  fixedHarvest: (name: string) => `Safra: ${name}`,
  own: "Do estoque da companhia",
  thirdParties: "Estoque de terceiros",
  kg: "Em quilos",
  t: "Em toneladas",
  capacityTotal: "Total em reais",
  capacityOf: (product: string) => `Capacidade de ${product}, em sacas`,
};

export const EDITOR = {
  newTitle: "Novo card",
  editTitle: "Editar card",
  newDescription: "Escolha o que o card mostra. Você vê o resultado ao lado enquanto monta.",
  editDescription: "Mude o que o card mostra ou como ele aparece.",
  loading: "Carregando…",
  title: "Título",
  titleHelp: "Os títulos dos cards entram na exportação dos dados da companhia.",
  titleRequired: "Dê um título ao card.",
  titleTooLong: `O título pode ter até ${MAX_TITLE} caracteres.`,
  useSuggestion: "Usar o título sugerido",
  look: "Aparência",
  size: "Tamanho",
  sizeHelp: "No celular, todos os cards ocupam a linha toda.",
  format: "Formato",
  percentHelp: "Mostra 0,25 como 25,00 %. Use em contas que dividem uma coisa por outra da mesma unidade.",
  preview: "Prévia",
  previewRegion: "Prévia do card",
  previewWaiting: "Preencha o que falta para ver o resultado.",
  previewNow: "Atualizado agora",
  previewFailed: "Não foi possível calcular.",
  previewAnnounce: (text: string) => `Prévia: ${text}`,
  save: "Salvar card",
  saving: "Salvando…",
  saved: "Card salvo.",
  cancel: "Cancelar",
  dirty: "Há alterações não salvas",
  discardTitle: "Descartar as alterações?",
  discardDescription: "O que você mudou neste card não será salvo.",
  keepEditing: "Continuar editando",
  discard: "Descartar",
  invalid: "Corrija os campos marcados.",
  saveFailed: "Não foi possível salvar o card. Tente de novo.",
  notFoundTitle: "Card não encontrado",
  notFoundDescription: "Ele pode ter sido removido. Volte ao dashboard e tente de novo.",
  kept: "O dashboard mudou em outra tela. O que você digitou foi mantido: confira e salve de novo.",
  removedElsewhere: "Este card foi removido em outra tela. Ao salvar, ele volta ao fim do dashboard.",
  restored: "Recuperamos o que você digitou.",
};

export const FORMATS = [
  { value: "auto", label: "Automático (pela unidade)" },
  { value: "number", label: "Número" },
  { value: "integer", label: "Número inteiro" },
  { value: "percent", label: "Porcentagem" },
] as const;

export const SIZES = [
  { value: "1", label: "Pequeno", description: "1 de 3 colunas" },
  { value: "2", label: "Médio", description: "2 de 3 colunas" },
  { value: "3", label: "Largo", description: "a linha toda" },
] as const;

export const BUILDER = {
  legend: "O que mostrar",
  measure: "Número",
  chooseMeasure: "Escolha o número",
  measureRequired: "Escolha o número que o card mostra.",
  searchMeasure: "Buscar número",
  noMeasure: "Nenhum número encontrado.",
  measureCount: (count: number) => (count === 1 ? "1 número" : `${count} números`),
  measureLocked: "Você não pode ver este dado agora.",
  noFilters: "Sem filtros.",
  combine: "Combinar com…",
  addMeasure: "Outro número do sistema",
  addFixed: "Valor fixo",
  addGroup: "Grupo entre parênteses",
  groupLimit: "A conta chegou ao máximo de níveis de grupo.",
  group: "Grupo",
  readout: "Como a conta é lida",
  counter: (count: number) => `${count} de ${MAX_NUMBERS} números`,
  counterFull: `A conta chegou ao máximo de ${MAX_NUMBERS} números.`,
  tooManyNumbers: `A conta tem números demais. O máximo é ${MAX_NUMBERS}.`,
  tooManyLevels: `A conta tem grupos demais dentro de grupos. O máximo é ${MAX_GROUP_LEVELS} níveis.`,
  tooManySums: `Não dá para somar mais de ${MAX_JOINED} números de uma vez. Use um grupo.`,
  tooManyProducts: `Não dá para multiplicar mais de ${MAX_JOINED} números de uma vez. Use um grupo.`,
  missingAfter: (symbol: string) => `Fórmula incompleta: falta um número depois de ${symbol}.`,
  emptyGroup: "Fórmula incompleta: o grupo está vazio.",
  fixed: "Valor fixo",
  fixedHelp: "Por exemplo 0,10 para dez por cento, ou 2 para dobrar.",
  fixedRequired: "Digite o valor fixo.",
  fixedInvalid: "Digite um número, por exemplo 0,10.",
  fixedWithDot: "Use vírgula para as casas decimais.",
  fixedTooLong: "Use até 13 dígitos antes da vírgula e até 6 depois.",
  account: "Conta",
  chooseAccount: "Escolha a conta",
  accountGone: "Esta conta não existe mais. Escolha outra.",
  due: "Vencimento até",
  dueHelp: "Deixe em branco para somar tudo que está em aberto.",
  dueInvalid: "Data inválida. Use dd/mm/aaaa.",
  product: "Produto",
  chooseProduct: "Escolha o produto",
  productRequired: "Escolha o produto.",
  productGone: "Este produto não existe mais. Escolha outro.",
  productNoPermission: "Você não tem permissão para escolher produtos.",
  searchProduct: "Buscar produto",
  noProduct: "Nenhum produto encontrado.",
  clearProduct: "Limpar produto",
  productCount: (count: number) => (count === 1 ? "1 produto" : `${count} produtos`),
  capacityHelp: "Sem produto, mostra o total em reais. Com produto, mostra as sacas.",
  harvest: "Safra",
  chooseHarvest: "Escolha a safra",
  currentHarvest: "Safra atual",
  currentHarvestHelp: "Muda sozinha quando a safra seguinte começa.",
  harvestGone: "Esta safra não existe mais. Escolha outra.",
  season: "Tipo da safra",
  chooseSeason: "Escolha o tipo",
  allSeasons: "Todas as safras em andamento",
  seasonRequired: (product: string | null) => `Escolha o tipo de safra para ${product ?? "este produto"}.`,
  untypedHelp:
    "Para a safra cadastrada sem tipo. O card continua lendo essa safra mesmo quando começar outra do mesmo produto.",
  today: (names: string) => `Hoje: ${names}.`,
  todayNone: "Hoje: nenhuma safra em andamento.",
  owner: "De quem é o estoque",
  own: "Da companhia",
  thirdParties: "De terceiros",
  unit: "Unidade",
  ownUnit: (label: string) => `Em ${label}.`,
};

export const SEASONS = [
  { value: "first", label: "1ª safra (verão)" },
  { value: "second", label: "2ª safra (safrinha)" },
  { value: "third", label: "3ª safra" },
  { value: "none", label: "Sem tipo" },
] as const;

export const GRAIN_UNITS = [
  { value: "sc", label: "Sacas (sc)" },
  { value: "kg", label: "Quilos (kg)" },
  { value: "t", label: "Toneladas (t)" },
] as const;

export const OPERATIONS = [
  { value: "add", symbol: "+", label: "+ mais" },
  { value: "sub", symbol: "−", label: "− menos" },
  { value: "mul", symbol: "×", label: "× vezes" },
  { value: "div", symbol: "÷", label: "÷ dividido por" },
] as const;

export function rowName(position: number, group: number | null): string {
  return group === null ? `o número ${position}` : `o número ${position} do grupo ${group}`;
}

export const ROW = {
  label: (position: number, group: number | null) =>
    group === null ? `Número ${position}` : `Grupo ${group}, número ${position}`,
  operation: (position: number, group: number | null) =>
    group === null ? `Operação antes do número ${position}` : `Operação antes do número ${position} do grupo ${group}`,
  up: (position: number, group: number | null) => `Subir ${rowName(position, group)}`,
  down: (position: number, group: number | null) => `Descer ${rowName(position, group)}`,
  remove: (position: number, group: number | null) => `Remover ${rowName(position, group)}`,
  moved: (from: number, to: number, total: number) => `Número ${from} movido para a posição ${to} de ${total}.`,
};
