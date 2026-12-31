import type { CategoryKind, ChartId, ChartNote, SeriesKey } from "../api/chart-types";
import type { ChartModel } from "./chart-model";
import { MAX_CARDS, MAX_NUMBERS, MAX_TITLE } from "./limits";
import type { NumberModel } from "./number-model";

export const RETRY = "Tentar de novo";
export const ADD_CARD = "Adicionar card";
export const BACK_TO_PANEL = "Voltar ao dashboard";
export const UNTITLED = {
  name: "sem título",
  at: (position: number) => `sem título (posição ${position})`,
  repeated: (title: string, position: number) => `${title} (posição ${position})`,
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
  count: (cards: number) => `${cards} de ${MAX_CARDS} cards`,
  updatedAt: (time: string) => `Atualizado às ${time}`,
  updatedStatus: (time: string) => `Dashboard atualizado às ${time}.`,
  refresh: "Atualizar",
  refreshing: "Atualizando…",
  refreshFailed: "Não foi possível atualizar o dashboard.",
  valuesFailed: "Não foi possível calcular os números do dashboard.",
  menu: "Mais ações do dashboard",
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
  empty: {
    title: "Seu dashboard está vazio.",
    description: "Adicione cards e arrume do seu jeito.",
  },
  use: "Usar cards prontos",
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
  description: "Ele sai do seu dashboard. Os outros cards não mudam. Esta ação não pode ser desfeita.",
  inUse: (names: readonly string[], canUndo = false) =>
    `Ele sai do seu dashboard. ${
      names.length === 1
        ? "1 card usa este na fórmula e vai parar de mostrar o valor"
        : `${names.length} cards usam este na fórmula e vão parar de mostrar o valor`
    }: ${new Intl.ListFormat("pt-BR").format(names)}.${canUndo ? "" : " Esta ação não pode ser desfeita."}`,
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

export const ORDER = {
  position: (index: number, total: number) => `${index + 1} de ${total}`,
  upName: (title: string) => `Subir o card ${title}`,
  downName: (title: string) => `Descer o card ${title}`,
  moved: (title: string, index: number, total: number) =>
    `${title} movido para a posição ${index + 1} de ${total}.`,
};

export const EDIT_GRID = {
  open: "Editar",
  add: "Adicionar",
  search: "Buscar número ou gráfico",
  noneFound: "Nenhum número ou gráfico encontrado.",
  kinds: { columns: "gráfico de colunas", bars: "gráfico de barras" },
  back: "Voltar",
  close: "Fechar",
  details: "Detalhes do número",
  chartDetails: "Detalhes do gráfico",
  missingProduct: (title: string) => `Falta escolher o produto em ${title}.`,
  missingCategory: (title: string) => `Falta escolher a categoria em ${title}.`,
  save: "Salvar",
  saving: "Salvando…",
  cancel: "Cancelar",
  undo: "Desfazer",
  help: "Pelo teclado: Enter pega o card, as setas movem, Shift com as setas muda o tamanho, Enter solta e Esc desfaz.",
  handle: (title: string) => `Mover: ${title}`,
  place: (title: string, column: number, row: number, width: number, height: number) =>
    `${title}, coluna ${column}, linha ${row}, ${width} por ${height}`,
  move: "Mover",
  size: "Tamanho",
  sizeOnComputer: "O tamanho se muda no computador.",
  moves: {
    left: "Mover para a esquerda",
    right: "Mover para a direita",
    up: "Mover para cima",
    down: "Mover para baixo",
  },
  model: "Modelo",
  needs: (width: number, height: number) => `precisa de ${width} por ${height}`,
  resizes: { left: "Mais estreito", right: "Mais largo", up: "Mais baixo", down: "Mais alto" },
  discardTitle: "Descartar as alterações?",
  discardDescription: "O que você mudou no dashboard não será salvo.",
  discardCancel: "Voltar",
  discard: "Descartar",
};

export const CONFLICT = {
  title: "O dashboard foi alterado em outra tela",
  message: "O dashboard foi alterado em outra tela. Recarregue para ver a versão atual.",
  editLost: "Se você recarregar, esta edição será perdida.",
  reloadEdit: "Recarregar",
  back: "Voltar",
  reload: "Recarregar dashboard",
  reloading: "Recarregando…",
};

export const CARD = {
  loading: "Calculando…",
  seeAll: "Ver tudo",
  seeAllName: (title: string) => `Ver tudo: ${title}`,
  unsupported: "Esta versão do sistema não mostra este card. Recarregue a página. O card continua salvo.",
  noPermission: "Sem permissão para ver este dado.",
  noPermissionFormula: "Sem permissão para ver um dos dados deste card.",
  noPermissionHelp: "Peça a um dono da companhia para liberar o acesso.",
  cardRemoved: "O card usado nesta fórmula foi removido.",
  cardNotUsable:
    "Esta fórmula usa um card que não funciona nesta versão do sistema. Escolha outro card na fórmula ou tente mais tarde.",
  cardHasBills: "Este cartão agora tem faturas. Use Total devido nos cartões.",
  unavailable: "Este dado não está disponível agora.",
  unavailableHelp: "O produto ou a safra pode ter sido removido, ou falta a lousa do produto. Edite o card.",
  notFound: "Produto ou safra não encontrado.",
  recordGone: "Este registro não existe mais. Edite o card.",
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
  byValueLeftOut: "Sem contar contratos por valor.",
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
  allHarvests: "Todas as safras",
  product: (name: string) => `Produto: ${name}`,
  own: "Do estoque da companhia",
  thirdParties: "Estoque de terceiros",
  kg: "Em quilos",
  t: "Em toneladas",
  capacityTotal: "Total em reais",
  capacityOf: (product: string) => `Capacidade de ${product}, em sacas`,
};

const NO_MONEY_MOVED = "Nenhuma entrada ou saída neste período.";
const NOTHING = "Nada neste período.";
const NO_ACCOUNT = "Nenhuma conta cadastrada.";
const NO_EXPENSE = "Nenhuma despesa paga neste período.";
const NOTHING_OPEN = "Nada em aberto para receber ou pagar.";
const NO_TRADE = "Nenhuma compra ou venda neste período.";
const NO_STOCK = "Nenhum estoque neste período.";
const NO_FIELD_COST = "Nenhum custo nos talhões desta safra.";
const NO_FIELD_YIELD = "Nenhuma colheita nos talhões desta safra.";
const NO_GRAIN = "Nenhum grão em estoque.";

export const EMPTY_CHARTS: Record<ChartId, string> = {
  money_in_and_out: NO_MONEY_MOVED,
  account_balance_by_month: NO_ACCOUNT,
  open_by_due_month: NOTHING_OPEN,
  money_left_by_month: NO_MONEY_MOVED,
  expected_cash: NOTHING,
  overdue_by_delay: "Nenhuma conta vencida.",
  expenses_by_month: NO_EXPENSE,
  category_by_month: NOTHING,
  expenses_by_category: NO_EXPENSE,
  income_by_category: "Nenhuma receita neste período.",
  balance_by_account: NO_ACCOUNT,
  paid_by_supplier: NOTHING,
  receivable_by_client: NOTHING_OPEN,
  payable_by_supplier: NOTHING_OPEN,
  payable_by_category: NOTHING_OPEN,
  grain_trades_by_month: NO_TRADE,
  own_stock_by_month: NO_STOCK,
  stock_by_product: NO_GRAIN,
  grain_trade_values_by_month: NO_TRADE,
  grain_average_prices_by_month: NO_TRADE,
  board_price_by_month: NOTHING,
  third_party_stock_by_month: NO_STOCK,
  stock_by_harvest: NO_GRAIN,
  stock_at_board_price: NO_GRAIN,
  farm_sales_by_month: NOTHING,
  purchases_by_producer: NOTHING,
  sales_by_buyer: NOTHING,
  scale_movement_by_month: NOTHING,
  grain_losses_by_month: NOTHING,
  input_purchases_by_month: NOTHING,
  harvested_by_month: NOTHING,
  field_cost_per_hectare: NO_FIELD_COST,
  withdrawals_by_month: NOTHING,
  field_yield_per_hectare: NO_FIELD_YIELD,
};

export const CHART_TITLES: Record<ChartId, string> = {
  money_in_and_out: "Entradas e saídas por mês",
  account_balance_by_month: "Saldo das contas por mês",
  open_by_due_month: "A receber e a pagar por vencimento",
  money_left_by_month: "Sobra do mês",
  expected_cash: "Caixa previsto por mês",
  overdue_by_delay: "Contas vencidas por atraso",
  expenses_by_month: "Despesas por mês",
  category_by_month: "Uma categoria por mês",
  expenses_by_category: "Despesas por categoria",
  income_by_category: "Receitas por categoria",
  balance_by_account: "Saldo por conta",
  paid_by_supplier: "Fornecedores que mais receberam",
  receivable_by_client: "A receber por cliente",
  payable_by_supplier: "A pagar por fornecedor",
  payable_by_category: "A pagar por categoria",
  grain_trades_by_month: "Compras e vendas de grão por mês",
  own_stock_by_month: "Estoque por mês",
  stock_by_product: "Estoque por produto",
  grain_trade_values_by_month: "Valor de compras e vendas por mês",
  grain_average_prices_by_month: "Preço médio de compra e de venda por mês",
  board_price_by_month: "Lousa por mês",
  third_party_stock_by_month: "Estoque de terceiros por mês",
  stock_by_harvest: "Estoque por safra",
  stock_at_board_price: "Estoque pela lousa",
  farm_sales_by_month: "Vendas de grão por mês",
  purchases_by_producer: "Compras por produtor",
  sales_by_buyer: "Vendas por comprador",
  scale_movement_by_month: "Movimento da balança por mês",
  grain_losses_by_month: "Quebras de grão por mês",
  input_purchases_by_month: "Compras de insumos por mês",
  harvested_by_month: "Colheita por mês",
  field_cost_per_hectare: "Custo por hectare por talhão",
  withdrawals_by_month: "Retiradas por mês",
  field_yield_per_hectare: "Produtividade por talhão",
};

export const CHART_LINES: Record<ChartId, string> = {
  money_in_and_out: "Quanto entrou e quanto saiu em cada mês.",
  account_balance_by_month: "Quanto havia nas contas no fim de cada mês.",
  open_by_due_month: "O que está em aberto para receber e para pagar, por mês de vencimento.",
  money_left_by_month: "Quanto sobrou ou faltou em cada mês: o que entrou menos o que saiu.",
  expected_cash: "O saldo de hoje mais o que há para receber, menos o que há para pagar, mês a mês.",
  overdue_by_delay: "O que está vencido para receber e para pagar, por dias de atraso.",
  expenses_by_month: "Quanto foi pago de despesas em cada mês.",
  category_by_month: "Quanto foi pago ou recebido em uma categoria, em cada mês.",
  expenses_by_category: "Quanto foi pago de despesas no período, por categoria.",
  income_by_category: "Quanto foi recebido no período, por categoria.",
  balance_by_account: "Quanto há em cada conta agora.",
  paid_by_supplier: "Quanto foi pago no período, por fornecedor.",
  receivable_by_client: "Quanto está em aberto para receber, por cliente.",
  payable_by_supplier: "Quanto está em aberto para pagar, por fornecedor.",
  payable_by_category: "Quanto está em aberto para pagar, por categoria.",
  grain_trades_by_month: "Quantas sacas foram compradas e vendidas em cada mês.",
  own_stock_by_month: "Quantas sacas a companhia tinha no próprio estoque no fim de cada mês.",
  stock_by_product: "Quantas sacas a companhia tem agora no próprio estoque, por produto, somando todas as safras.",
  grain_trade_values_by_month: "O valor das compras e das vendas de grão em cada mês, só do que já tem preço.",
  grain_average_prices_by_month: "O preço médio da saca comprada e da saca vendida em cada mês.",
  board_price_by_month: "O preço da saca na lousa no fim de cada mês.",
  third_party_stock_by_month: "Quantas sacas de terceiros havia no fim de cada mês.",
  stock_by_harvest: "Quantas sacas a companhia tem agora no próprio estoque, por safra.",
  stock_at_board_price: "Quanto vale agora o estoque da própria companhia, pelo preço da lousa, por produto.",
  farm_sales_by_month: "Quantas sacas do estoque da fazenda foram vendidas em cada mês.",
  purchases_by_producer: "Quantas sacas foram compradas no período, por produtor.",
  sales_by_buyer: "Quantas sacas foram vendidas no período, por comprador.",
  scale_movement_by_month: "Quantas sacas entraram e saíram pela balança em cada mês.",
  grain_losses_by_month: "Quantas sacas do estoque da companhia se perderam em cada mês.",
  input_purchases_by_month: "Quanto foi comprado de insumos em cada mês, em reais.",
  harvested_by_month: "Quantas sacas foram colhidas em cada mês.",
  field_cost_per_hectare: "Quanto custou cada hectare na safra, por talhão, já sem os descontos das contas.",
  withdrawals_by_month: "Quantas sacas os produtores retiraram em cada mês.",
  field_yield_per_hectare: "Quantas sacas cada hectare rendeu na safra, por talhão.",
};

export const CHART_FIELDS = {
  kind: "O que mostrar",
  kinds: [
    { value: "number", label: "Número" },
    { value: "chart", label: "Gráfico" },
  ],
  chart: "Gráfico",
  which: "Qual gráfico",
  none: "Não há gráficos para o que você pode ver agora.",
  period: "Período",
  months: [
    { value: "6", label: "Últimos 6 meses" },
    { value: "12", label: "Últimos 12 meses" },
  ],
  periods: [
    { value: "this_month", label: "Este mês" },
    { value: "last_month", label: "Mês passado" },
    { value: "this_year", label: "Este ano" },
    { value: "last_year", label: "Ano passado" },
  ],
  category: "Categoria",
  chooseCategory: "Escolha a categoria.",
  categoryGone: "Esta categoria não existe mais. Escolha outra.",
  crop: "Cultura",
  chooseCrop: "Escolha a cultura.",
  chooseHarvest: "Escolha a safra.",
  ofCategory: (category: string) => `${category} por mês`,
  model: "Modelo",
} as const;

export const MODELS: Record<NumberModel | ChartModel, string> = {
  number: "Só o número",
  number_details: "Número e explicação",
  number_comparison: "Número e comparação",
  number_chart: "Número e gráfico",
  chart_small: "Resumido",
  chart: "Gráfico",
  chart_table: "Gráfico e tabela",
  bars_top: "Maiores",
  bars: "Barras",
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
  value: "Valor no fim do mês",
  bought: "Compras",
  sold: "Vendas",
  stock: "Estoque no fim do mês",
  price: "Lousa no fim do mês",
  weighed_in: "Entrada",
  weighed_out: "Saída",
  lost: "Perdas",
  inputs: "Insumos",
  harvested: "Colheita",
  withdrawn: "Retiradas",
};

export const HISTORY = {
  failed: "Não foi possível calcular os meses passados.",
  noPermission: "Sem permissão para ver os meses passados.",
  nothing: "Sem valor no mês passado.",
  noMonths: "Sem valor nos meses passados.",
  past: (month: string) => `Fim de ${month}:`,
  more: (month: string) => `a mais que no fim de ${month}`,
  less: (month: string) => `a menos que no fim de ${month}`,
  same: (month: string) => `Igual ao fim de ${month}`,
  corrected: "Os meses passados já contam as correções feitas até hoje.",
  datedAhead: "O valor de hoje inclui lançamento ou abertura de conta com data depois deste mês.",
};

export const CHART = {
  loading: "Carregando gráfico…",
  months: (count: number) => `Últimos ${count} meses`,
  month: "Mês",
  due: "Vencimento",
  delay: "Atraso",
  inProgress: "(em andamento)",
  overdue: "Vencidos",
  later: "Depois",
  delays: { "30": "Até 30 dias", "60": "31 a 60 dias", "90": "61 a 90 dias", over_90: "Mais de 90 dias" },
  hiddenName: "nome oculto",
  noAccount: "Sem conta neste mês",
  noPricedPurchase: "Sem compra com preço",
  noPricedSale: "Sem venda com preço",
  noBoardPrice: "Sem lousa neste mês",
  averageOf: { bought: "Compra", sold: "Venda" },
  received: "Recebido",
  paid: "Pago",
  period: {
    this_month: (month: string) => `Este mês: ${month}`,
    last_month: (month: string) => `Mês passado: ${month}`,
    this_year: (year: string) => `Este ano: ${year}`,
    last_year: (year: string) => `Ano passado: ${year}`,
  },
  today: "hoje",
  names: {
    personnel: "Pessoal",
    no_supplier: "Sem fornecedor informado",
    no_client: "Sem cliente informado",
    no_buyer: "Sem comprador",
    removed_partner: "Parceiro removido",
    no_harvest: "Sem safra",
    hidden: "nome oculto",
  },
  rest: {
    categories: (count: number) => (count === 1 ? "Outros (1 categoria)" : `Outros (${count} categorias)`),
    accounts: (count: number) => (count === 1 ? "Outras (1 conta)" : `Outras (${count} contas)`),
    people: (count: number) => (count === 1 ? "Outros (1 nome)" : `Outros (${count} nomes)`),
    products: (count: number) => (count === 1 ? "Outros (1 produto)" : `Outros (${count} produtos)`),
    harvests: (count: number) => (count === 1 ? "Outras (1 safra)" : `Outras (${count} safras)`),
    fields: (count: number) => (count === 1 ? "Outros (1 talhão)" : `Outros (${count} talhões)`),
  },
  more: (count: number) => `Mais ${count}`,
  leftOut: (count: number) =>
    count === 1 ? "Mais 1 produto fora do gráfico." : `Mais ${count} produtos fora do gráfico.`,
  fieldsLeftOut: (count: number) =>
    count === 1 ? "Mais 1 talhão fora do gráfico." : `Mais ${count} talhões fora do gráfico.`,
  withoutPrice: (products: readonly string[]) =>
    `Sem lousa, fora do gráfico: ${new Intl.ListFormat("pt-BR").format(products)}.`,
  total: { all: "Total", without_personnel: "Total sem pessoal" },
  byName: (title: string, when: string) => `${title}, ${when}. Os valores estão na lista abaixo.`,
  byMonth: (title: string, from: string, to: string) =>
    `${title}, de ${from} a ${to}. Os valores estão na tabela abaixo.`,
  byDue: (title: string) => `${title}, por mês de vencimento. Os valores estão na tabela abaixo.`,
  byDelay: (title: string) => `${title}, por dias de atraso. Os valores estão na tabela abaixo.`,
};

export const OFFSETS: Record<CategoryKind | "unknown", string> = {
  unknown: "Inclui contas quitadas sem movimentar dinheiro, como na troca por grão.",
  expense: "Inclui contas quitadas sem sair dinheiro, como na troca por grão.",
  income: "Inclui contas quitadas sem entrar dinheiro, como na troca por grão.",
};

export const COMPANY_STOCK = {
  all: "Estoque da companhia, todas as safras.",
  of: (harvest: string) => `Estoque da companhia, ${harvest}.`,
};
export const SCALE_NOTE = "Pelo peso final, sem as pesagens avulsas.";

export const ENCONTRO_PART = (amount: string) =>
  `Inclui ${amount} por encontro de contas, sem passar por banco ou caixa.`;

export const CHART_NOTES: Record<Exclude<ChartNote, "offsets_included" | "company_stock">, string> = {
  transfers_left_out: "Transferências entre as suas contas não entram.",
  one_account: "Com uma conta só, as transferências contam como entrada ou saída.",
  not_profit: "É o que entrou menos o que saiu das contas. Não é o lucro.",
  expected_cash:
    "Saldo de hoje mais o que há para receber, menos o que há para pagar. O que está vencido entra neste mês.",
  payroll_hidden: "Sem os gastos com pessoal: você não tem permissão para ver.",
  payroll_left_out: "Contas de pessoal não entram neste gráfico.",
  card_bills_left_out: "Faturas de cartão ficam de fora.",
  grain_and_withheld_left_out: "Compra de grão e impostos retidos não entram neste gráfico.",
  money_dated_ahead:
    "Há lançamento ou abertura de conta com data depois deste mês. Isso não entra neste gráfico.",
  only_priced: "Só o que já tem preço.",
  todays_shareholders: "Sem o grão dos sócios, pela lista de sócios de hoje.",
  farm_own_stock: "Só o grão que saiu do estoque da própria fazenda.",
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
  percentHelp: "Mostra 0,25 como 25,00 %. Use em fórmulas que dividem uma coisa por outra da mesma unidade.",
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
  measure: "Número",
  noMeasure: "Nenhum número encontrado.",
  measureLocked: "Você não pode ver este dado agora.",
  noFilters: "Sem filtros.",
  tooManyNumbers: `A fórmula tem números demais. O máximo é ${MAX_NUMBERS}.`,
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
  { value: "add", symbol: "+" },
  { value: "sub", symbol: "−" },
  { value: "mul", symbol: "×" },
  { value: "div", symbol: "÷" },
] as const;
