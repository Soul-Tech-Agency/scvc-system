import type { CategoryKind, ChartId, ChartNote, SeriesKey } from "../api/types";
import { MAX_CARDS, MAX_GROUP_LEVELS, MAX_JOINED, MAX_NUMBERS, MAX_TITLE } from "./limits";

export const RETRY = "Tentar de novo";
export const ADD_CARD = "Adicionar card";
export const BACK_TO_PANEL = "Voltar ao painel";
export const UNTITLED = {
  name: "sem título",
  at: (position: number) => `sem título (posição ${position})`,
  title: (name: string) => `Card ${name}`,
};
export const FULL_PANEL = `O painel tem o máximo de ${MAX_CARDS} cards. Remova um para adicionar outro.`;
export const BUSY = "O painel está ocupado. Tente de novo em instantes.";
export const CATALOG_FAILED = "Não foi possível carregar os dados do painel.";
export const LAYOUT_FAILED = "Não foi possível carregar o seu painel.";

export const NOTHING_TO_READ = {
  title: "Você ainda não pode ver dados no painel",
  description: "Peça a um dono da companhia para liberar o acesso.",
};

export const PANEL = {
  page: "Resumo",
  title: "Meu painel",
  organizing: "Meu painel · Organizando",
  count: (cards: number) => `${cards} de ${MAX_CARDS} cards`,
  updatedAt: (time: string) => `Atualizado às ${time}`,
  updatedStatus: (time: string) => `Painel atualizado às ${time}.`,
  refresh: "Atualizar",
  refreshing: "Atualizando…",
  refreshFailed: "Não foi possível atualizar o painel.",
  valuesFailed: "Não foi possível calcular os números do painel.",
  menu: "Mais ações do painel",
  organize: "Organizar cards",
  clear: "Limpar painel",
  loading: "Carregando o painel…",
};

export const EMPTY = {
  title: "Seu painel está vazio",
  description: "Monte seu painel com os números que você acompanha.",
  suggest: "Começar com sugestões",
  help: "As sugestões seguem o que a sua companhia usa e o que você pode ver. Você muda ou remove qualquer uma depois.",
};

export const SUGGESTIONS = {
  pending: "Montando seu painel…",
  added: (count: number) => (count === 1 ? "1 card adicionado." : `${count} cards adicionados.`),
  truncated: `Nem todas as sugestões couberam: o painel aceita até ${MAX_CARDS} cards. Remova alguns cards para adicionar outros.`,
  dismiss: "Entendi",
  none: "Não há sugestões para o que você pode ver agora. Use “Adicionar card” para montar o seu painel.",
  notEmpty: "Seu painel já tem cards.",
  failed: "Não foi possível montar o painel. Tente de novo.",
};

export const CARD_MENU = {
  name: (title: string) => `Ações do card ${title}`,
  edit: "Editar",
  remove: "Remover",
};

export const REMOVE = {
  title: (title: string) => `Remover o card ${title}?`,
  description: "Ele sai do seu painel. Os outros cards e os avisos não mudam. Esta ação não pode ser desfeita.",
  confirm: "Remover",
  pending: "Removendo…",
  done: "Card removido.",
};

export const CLEAR = {
  title: "Limpar o painel?",
  description: (cards: number) =>
    cards === 1
      ? "O card sai do seu painel. Os avisos de cima não mudam. Esta ação não pode ser desfeita."
      : `Todos os ${cards} cards saem do seu painel. Os avisos de cima não mudam. Esta ação não pode ser desfeita.`,
  confirm: "Limpar painel",
  pending: "Limpando…",
  done: "Painel limpo.",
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
  title: "O painel foi alterado em outra tela",
  message: "O painel foi alterado em outra tela. Recarregue para ver a versão atual.",
  orderNotSaved: "A nova ordem não foi salva.",
  reload: "Recarregar painel",
  reloading: "Recarregando…",
};

export const CARD = {
  loading: "Calculando…",
  unsupported: "Este card foi criado em uma versão mais nova do sistema. Atualize a página para ver.",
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
  recordGone: "Este registro não existe mais. Edite o card.",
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
  notFoundDescription: "Ele pode ter sido removido. Volte ao painel e tente de novo.",
  kept: "O painel mudou em outra tela. O que você digitou foi mantido: confira e salve de novo.",
  removedElsewhere: "Este card foi removido em outra tela. Ao salvar, ele volta ao fim do painel.",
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

export const KIND_OF_CARD = { label: "Tipo de card", number: "Número", chart: "Gráfico" };

export const CHARTS = {
  description: "Escolha o que o card mostra.",
  title: "Gráficos prontos",
  help: "Toque em um gráfico para adicionar ao seu painel.",
  money: "Dinheiro",
  customize: "Personalizar",
  customizeName: (chart: string) => `Personalizar ${chart}`,
  none: "Não há gráficos para o que você pode ver agora.",
  added: "Gráfico adicionado.",
  adding: "Adicionando…",
  addFailed: "Não foi possível adicionar o gráfico. Tente de novo.",
};

export const CHART_NAMES: Record<ChartId, string> = {
  money_in_and_out: "Entradas e saídas por mês",
  account_balance_by_month: "Saldo das contas por mês",
  open_by_due_month: "A receber e a pagar por vencimento",
  expenses_by_category: "Despesas por categoria",
  money_left_by_month: "Sobra do mês",
  expected_cash: "Caixa previsto por mês",
  balance_by_account: "Saldo por conta",
  overdue_by_delay: "Contas vencidas por atraso",
  income_by_category: "Receitas por categoria",
  expenses_by_month: "Despesas por mês",
  category_by_month: "Uma categoria por mês",
};

const NO_MONEY_MOVED = "Nenhuma entrada ou saída neste período.";
const NO_ACCOUNT = "Nenhuma conta cadastrada.";
const NO_EXPENSE = "Nenhuma despesa paga neste período.";
const NOTHING = "Nada neste período.";

export const EMPTY_CHARTS: Record<ChartId, string> = {
  money_in_and_out: NO_MONEY_MOVED,
  account_balance_by_month: NO_ACCOUNT,
  open_by_due_month: "Nada em aberto para receber ou pagar.",
  expenses_by_category: NO_EXPENSE,
  money_left_by_month: NO_MONEY_MOVED,
  expected_cash: NOTHING,
  balance_by_account: NO_ACCOUNT,
  overdue_by_delay: "Nenhuma conta vencida.",
  income_by_category: "Nenhuma receita neste período.",
  expenses_by_month: NO_EXPENSE,
  category_by_month: NOTHING,
};

export const SERIES: Record<SeriesKey, string> = {
  money_in: "Entradas",
  money_out: "Saídas",
  balance: "Saldo no fim do mês",
  to_receive: "A receber",
  to_pay: "A pagar",
  left: "Sobra",
  expected: "Caixa previsto",
  expenses: "Despesas pagas",
  category: "Valor",
};

export const CHART = {
  loading: "Carregando gráfico…",
  months: (count: number) => `Últimos ${count} meses`,
  period: {
    this_month: (month: string) => `Este mês: ${month}`,
    last_month: (month: string) => `Mês passado: ${month}`,
    this_year: (year: string) => `Este ano: ${year}`,
  },
  month: "Mês",
  due: "Vencimento",
  delay: "Atraso",
  inProgress: "(em andamento)",
  overdue: "Vencidos",
  later: "Depois",
  delays: { "30": "Até 30 dias", "60": "31 a 60 dias", "90": "61 a 90 dias", over_90: "Mais de 90 dias" },
  noAccount: "Sem conta neste mês",
  personnel: "Pessoal",
  total: "Total",
  totalWithoutPersonnel: "Total sem pessoal",
  otherCategories: (count: number) => (count === 1 ? "Outros (1 categoria)" : `Outros (${count} categorias)`),
  otherAccounts: (count: number) => (count === 1 ? "Outras (1 conta)" : `Outras (${count} contas)`),
  received: "Recebido",
  paid: "Pago",
  byMonth: (title: string, from: string, to: string) =>
    `${title}, de ${from} a ${to}. Os valores estão na tabela abaixo.`,
  byDue: (title: string) => `${title}, por mês de vencimento. Os valores estão na tabela abaixo.`,
  byDelay: (title: string) => `${title}, por dias de atraso. Os valores estão na tabela abaixo.`,
  byPeriod: (title: string, period: string) => `${title}, ${period}. Os valores estão na lista abaixo.`,
  today: (title: string) => `${title}, hoje. Os valores estão na lista abaixo.`,
};

const PAID_WITHOUT_MONEY = "Inclui contas quitadas sem sair dinheiro, como na troca por grão.";
const RECEIVED_WITHOUT_MONEY = "Inclui contas quitadas sem entrar dinheiro, como na troca por grão.";

export const OFFSETS: Record<CategoryKind, string> = {
  expense: PAID_WITHOUT_MONEY,
  income: RECEIVED_WITHOUT_MONEY,
};

export const NOTES: Record<Exclude<ChartNote, "offsets_included">, string> = {
  transfers_left_out: "Transferências entre as suas contas não entram.",
  one_account: "Com uma conta só, as transferências contam como entrada ou saída.",
  not_profit: "É o que entrou menos o que saiu das contas. Não é o lucro.",
  expected_cash:
    "Saldo de hoje mais o que há para receber, menos o que há para pagar. O que está vencido entra neste mês.",
  payroll_hidden: "Sem os gastos com pessoal: você não tem permissão para ver.",
  payroll_left_out: "Contas de pessoal não entram neste gráfico.",
  grain_and_withheld_left_out: "Compra de grão e impostos retidos não entram neste gráfico.",
  money_dated_ahead:
    "Há lançamento ou abertura de conta com data depois deste mês. Isso não entra neste gráfico.",
};

export const CHART_EDITOR = {
  kind: "Gráfico",
  period: "Período",
  category: "Categoria",
  chooseCategory: "Escolha a categoria.",
  categoryGone: "Esta categoria não existe mais. Escolha outra.",
  sizeHelp: "Gráficos ocupam 2 colunas ou a linha toda.",
  fixed: "A conta deste gráfico é fixa. Você pode mudar o título, as opções e o tamanho.",
};

export const MONTHS = [
  { value: "6", label: CHART.months(6) },
  { value: "12", label: CHART.months(12) },
] as const;

export const PERIODS = [
  { value: "this_month", label: "Este mês" },
  { value: "last_month", label: "Mês passado" },
  { value: "this_year", label: "Este ano" },
] as const;

export const CATEGORY_KINDS: Record<CategoryKind, string> = { income: "Receita", expense: "Despesa" };
