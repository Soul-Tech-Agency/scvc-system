import { formatCalendarDate, formatCount, formatDate, formatMoney } from "@/lib/formatters";
import { formatYearMonth, spokenMonth } from "@/lib/month";

import type { ForcedPreview, FunruralGuide, KeptReason, PlanGuide } from "./funrural";

function plural(count: number, one: string, many: string): string {
  return count === 1 ? one : many;
}

const STOCK_NOT_LOCKED = "O mês fechado ainda não trava o estoque.";

export const STATE_TEXTS = {
  accountOpen: "Aberta",
  accountReconciled: "Conciliada",
  accountClosed: "Fechada",
  accountReopened: "Reaberta",
  monthOpen: "Aberto",
  monthClosed: "Fechado no financeiro",
  monthReopened: "Reaberto",
  changedMark: "Alterado após o fechamento",
  noStatement: "Sem extrato",
  notRequired: "Ainda não exigida",
} as const;

export const LOCK_TEXTS = {
  account: (account: string, month: string) =>
    `A conta ${account} está fechada em ${formatYearMonth(month)}. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta.`,
  month: (month: string) =>
    `O mês ${formatYearMonth(month)} está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês.`,
  inlineMonth: "Mês fechado",
  inlineAccount: "Conta fechada",
  goToClose: "Ir para o fechamento",
} as const;

export const MONTHS_TEXTS = {
  title: "Fechamento",
  lastClosed: (month: string) => `Último mês fechado no financeiro: ${spokenMonth(month)}`,
  noneClosed: "Nenhum mês fechado ainda.",
  year: "Ano",
  caption: "Meses do fechamento, do mais recente para o mais antigo",
  month: "Mês",
  closedAccounts: "Contas fechadas",
  state: "Estado",
  action: "Ação",
  open: "Abrir",
  view: "Ver",
  openMonth: (month: string) => `Abrir ${spokenMonth(month)}`,
  ofTotal: (closed: number, total: number) => `${closed} de ${total}`,
  closedHidden: " contas fechadas",
  phoneCount: (closed: number, total: number) => `${closed} de ${total} contas fechadas`,
  emptyTitle: "Nenhuma conta para fechar",
  emptyText:
    "O fechamento confere cada conta com o extrato do banco, mês a mês. Cadastre as contas da companhia para começar.",
  newAccount: "Cadastrar conta",
  count: (count: number) => (count === 1 ? "1 mês." : `${count} meses.`),
} as const;

const KEPT_REASON_TEXTS: Record<Exclude<KeptReason, "paid">, string> = {
  other_paid: "A compra continua no mês de hoje, porque a mudança mexeria em uma guia já paga.",
  month_closed: "O outro mês da compra está fechado. Reabra-o e simule de novo.",
  installments: "As parcelas da conta não permitem a mudança. Acerte as parcelas e simule de novo.",
};

export const FUNRURAL_TEXTS = {
  title: "Funrural deste mês",
  introReopened:
    "Reabrir o mês não recalcula o Funrural. Simule para ver o que mudaria nas guias. Nada é alterado antes de você confirmar.",
  introOpen:
    "Use quando o imposto de uma compra ficou no mês errado. Simule para ver o que mudaria nas guias. Nada é alterado antes de você confirmar.",
  simulate: "Simular recálculo",
  simulating: "Simulando…",
  nothing: "Nenhuma guia muda. O Funrural deste mês já está certo.",
  onlyPurchases: "Nenhuma guia muda de valor. Só o mês registrado nas compras é acertado.",
  changedCaption: "Guias que mudam",
  keptCaption: "Guias que não serão alteradas",
  keptIntro: "Estas guias ficam como estão. A diferença é só um aviso: confira com o contador.",
  guide: "Guia",
  before: "Antes",
  after: "Depois",
  today: "Hoje",
  expected: "Pelo recálculo",
  difference: "Diferença",
  reason: "Motivo",
  guideName: (tax: string, month: string) => `${tax} de ${formatYearMonth(month)}`,
  keptReason: (reason: KeptReason, settled: number) =>
    reason === "paid" ? `Guia já paga (${formatMoney(settled)}). Não é alterada.` : KEPT_REASON_TEXTS[reason],
  apply: "Aplicar recálculo",
  applying: "Aplicando…",
  confirmTitle: "Aplicar o recálculo do Funrural?",
  confirmBody: (changed: FunruralGuide[], month: string) => {
    const paid = "Guias já pagas, mesmo em parte, não são alteradas.";
    if (changed.length === 0) return `Nenhuma guia muda de valor. ${paid}`;
    const total = changed.length === 1 ? "1 guia muda" : `${changed.length} guias mudam`;
    const others = changed
      .filter((guide) => guide.month !== month)
      .map(
        (guide) =>
          `${guide.tax} de ${formatYearMonth(guide.month)}, de ${formatMoney(guide.before)} para ${formatMoney(guide.after)}`,
      );
    const elsewhere = others.length === 0 ? "" : ` De outros meses abertos, também mudam: ${others.join("; ")}.`;
    return `${total} de valor, como mostrado na página.${elsewhere} ${paid}`;
  },
  applied: "Funrural recalculado.",
} as const;

export const TAX_MONTH_TEXTS = {
  ...FUNRURAL_TEXTS,
  simulate: "Simular a mudança",
  nothing: "Nenhuma guia muda. Não há o que corrigir nesta compra.",
  onlyPurchases: "Nenhuma guia muda de valor. Só o mês registrado na compra é acertado.",
  keptReason: (reason: KeptReason, settled: number) =>
    reason === "month_closed"
      ? "Há um mês fechado nesta mudança. Reabra-o e simule de novo."
      : FUNRURAL_TEXTS.keptReason(reason, settled),
  apply: "Aplicar a mudança",
  confirmTitle: "Aplicar a mudança do mês?",
  applied: "Mês do imposto corrigido.",
  ownerOnly: "Só o dono pode corrigir o mês do imposto.",
} as const;

function forcedGuideName(guide: PlanGuide): string {
  if (guide.description) return guide.description;
  const place = guide.number > 1 ? ` (guia ${guide.number})` : "";
  return `${guide.tax_name ?? "Imposto"} retido em ${formatYearMonth(guide.month.slice(0, 7))}${place}`;
}

function forcedCount(count: number): string {
  return count === 1 ? "1 guia muda" : `${formatCount(count)} guias mudam`;
}

export const FORCED_TEXTS = {
  offer: "O dono pode corrigir mesmo assim, com um motivo. Simule antes: nada muda sem você confirmar.",
  open: "Corrigir mesmo com guia paga",
  reasonLabel: "Motivo da correção",
  reasonHelp: "Fica no histórico, com o seu nome.",
  reasonRequired: "Informe o motivo para mover meses já pagos.",
  simulate: "Simular com o motivo",
  back: "Voltar",
  title: "Simulação com o motivo",
  reasonLine: (note: string) => `Motivo: ${note}`,
  changeReason: "Mudar o motivo",
  backToNormal: "Voltar à simulação sem motivo",
  summary: ({ changed, kept, planDigest, onlyUndone }: ForcedPreview, onlyPurchases: string) => {
    if (planDigest === null) return "Mesmo com o motivo, nenhuma guia muda.";
    if (changed.length === 0) {
      return onlyUndone
        ? "Nenhuma guia muda de valor. O imposto da compra desfeita continua na guia, como Revertido."
        : onlyPurchases;
    }
    const staying =
      kept.length === 0 ? "" : kept.length === 1 ? " e 1 fica como está" : ` e ${formatCount(kept.length)} ficam como estão`;
    return `${forcedCount(changed.length)}${staying}. Nada foi alterado ainda.`;
  },
  guideName: forcedGuideName,
  figures: [
    ["original", "Original"],
    ["reversed", "Estornado"],
    ["paid", "Pago"],
    ["open", "A pagar"],
  ],
  opens: "Será aberta",
  opensDue: "O vencimento aparece depois de aplicar. Ela pode já nascer vencida.",
  heldAmount: (held: number) => `Valor que fica: ${formatMoney(held)}`,
  periodClosed: "Há um mês fechado nesta mudança. Reabra-o e simule de novo.",
  together: "Aqui as compras saem juntas. Para corrigir uma só, abra a compra.",
  monthLink: (month: string) => `Ver os impostos retidos de ${formatYearMonth(month)}`,
  confirmTitle: "Corrigir mesmo com guia paga?",
  confirmIntro: (count: number) => `${forcedCount(count)}:`,
  confirmLine: (guide: PlanGuide) => {
    const { before, after } = guide;
    const name = forcedGuideName(guide);
    if (guide.title_id === null) return `${name}: é aberta com ${formatMoney(after.original)}.`;
    const entered = after.original - before.original;
    const reversed = after.reversed - before.reversed;
    const changes = [
      entered > 0 ? `entram ${formatMoney(entered)}` : "",
      entered < 0 ? `saem ${formatMoney(-entered)}` : "",
      reversed > 0 ? `saem ${formatMoney(reversed)}, como estorno` : "",
    ].filter(Boolean);
    return `${name}: ${changes.join("; ")}. A pagar: de ${formatMoney(before.open)} para ${formatMoney(after.open)}.`;
  },
  confirmEnd:
    "O que já foi pago não muda. Não há botão para desfazer: o mês só muda de novo se o mês da nota fiscal mudar.",
  todayClosed: "O estorno da guia leva a data de hoje. Nada foi alterado.",
} as const;

export const MONTH_TEXTS = {
  crumb: "Fechamento",
  closedCount: (closed: number, total: number) => `${closed} de ${total} contas fechadas.`,
  closesAlone: "O mês fecha sozinho quando a última conta fechar.",
  reopenMonth: "Reabrir mês",
  closeMonth: "Fechar mês",
  missing: "Falta fechar: ",
  stockNotLocked: STOCK_NOT_LOCKED,
  changedTitle: "Alterado após o fechamento",
  changedText: (month: string) =>
    `Depois do fechamento de ${formatYearMonth(month)}, uma nota deste mês foi cancelada na SEFAZ. O mês continua fechado. Avise o contador se a apuração dele precisa mudar.`,
  markLine: (date: string, number: number | null) => `${date} · Nota ${number ?? ""} cancelada na SEFAZ`.replace("  ", " "),
  reopened: (withStock: boolean) => `Este mês está reaberto: ${lockedList(withStock)} voltam a aceitar alterações.`,
  accounts: "Contas",
  caption: (month: string) => `Contas exigidas em ${spokenMonth(month)}`,
  account: "Conta",
  statement: "Extrato",
  difference: "Diferença",
  state: "Estado",
  action: "Ação",
  sentOn: (date: string) => `Enviado em ${date}`,
  missingStatement: "Falta enviar",
  notRequiredFrom: (month: string) => `Entra no fechamento a partir de ${formatYearMonth(month)}.`,
  reconcile: "Conciliar",
  sendStatement: "Enviar extrato",
  replaceStatement: "Substituir extrato",
  checkBalance: "Conferir saldo",
  close: "Fechar",
  view: "Ver",
  ownerCloses: "Falta o dono fechar.",
  closeOrder: (month: string) => `Feche ${formatYearMonth(month)} desta conta antes.`,
  firstMonth: "Escolha o primeiro mês a fechar desta conta.",
  beforeFirstMonth: "Esta conta só fecha a partir do primeiro mês escolhido nas configurações.",
  menu: (account: string) => `Ações da conta ${account}`,
  monthMovements: "Ver lançamentos do mês",
  settings: "Configurar fechamento",
  reopen: "Reabrir",
  rowAction: (label: string, account: string, month: string) => `${label} ${account} em ${formatYearMonth(month)}`,
  locksTitle: "O que este mês trava",
  unlocked: "Aberto",
  historyTitle: "Histórico do fechamento",
  historyEmpty: "Nada foi fechado nem reaberto neste mês ainda.",
  reasonLine: (reason: string) => `Motivo: “${reason}”`,
  noAccountsTitle: "Nenhuma conta exigida neste mês",
  noAccountsText: (month: string) => `Nenhuma conta estava ativa em ${spokenMonth(month)}. Não há o que fechar.`,
  backToList: "Fechamento",
  accountClosedStatus: (account: string) => `Conta ${account} fechada.`,
  monthClosedStatus: "Mês fechado.",
} as const;

const NOT_LOCKED_YET = "Ainda não trava, mesmo com o mês fechado";

export type LockLine = { key: string; name: string; closed: string | null; open: string; grainMerchantOnly?: true };

export function lockLines(stockLocked: boolean): readonly LockLine[] {
  return [
    {
      key: "money",
      name: "Dinheiro das contas",
      closed: "Travado: lançamentos, baixas e transferências de cada conta fechada",
      open: "Trava conta por conta, quando a conta fecha",
    },
    {
      key: "month",
      name: "Valores não cobrados e contas pagas por outra pessoa",
      closed: "Travado: com data neste mês",
      open: "Trava quando o mês fecha",
    },
    {
      key: "invoices",
      name: "Notas fiscais recebidas",
      closed: "Travado: notas deste mês; a que chega depois entra como atrasada",
      open: "Trava quando o mês fecha",
    },
    {
      key: "trades",
      name: "Compras e vendas de grão",
      closed: "Travado: preço, fixação e cancelamento com data neste mês",
      open: "Trava quando o mês fecha",
    },
    {
      key: "bills",
      name: "Contas sem pagamento, fretes e serviços",
      closed: "Travado: contas e fretes que vencem neste mês e serviços emitidos nele",
      open: "Trava quando o mês fecha",
    },
    {
      key: "funrural",
      name: "Funrural",
      closed: "Travado: retenções e guias desta competência",
      open: "Trava quando o mês fecha",
      grainMerchantOnly: true,
    },
    {
      key: "payroll",
      name: "Folha de pagamento",
      closed: "Travado: folhas, guias e rateios desta competência",
      open: "Trava quando o mês fecha",
    },
    {
      key: "employee_payments",
      name: "Pagamentos a funcionários",
      closed: "Travado: lançar e cancelar os deste mês; pagar continua livre",
      open: "Trava quando o mês fecha",
    },
    {
      key: "barter",
      name: "Compensações da troca por insumos",
      closed: "Travado: com data neste mês",
      open: "Trava quando o mês fecha",
    },
    {
      key: "intercompany",
      name: "Pagamentos entre companhias",
      closed: "Travado: com data neste mês, se o mês estiver fechado em qualquer uma das duas companhias",
      open: "Trava quando o mês fecha em qualquer uma das duas companhias",
    },
    stockLocked
      ? {
          key: "stock",
          name: "Estoque",
          closed: "Travado: entradas e saídas com data neste mês, inclusive de ticket, compra e aplicação",
          open: "Trava quando o mês fecha",
        }
      : { key: "stock", name: "Estoque", closed: null, open: NOT_LOCKED_YET },
  ];
}

export function historyText(entry: {
  kind: string;
  account_name: string | null;
  invoice_number: number | null;
}): string {
  switch (entry.kind) {
    case "account_closed":
      return `Conta ${entry.account_name ?? ""} fechada`;
    case "account_reopened":
      return `Conta ${entry.account_name ?? ""} reaberta`;
    case "month_closed":
      return "Mês fechado";
    case "month_reopened":
      return "Mês reaberto";
    default:
      return `Alterado após o fechamento: nota ${entry.invoice_number ?? ""} cancelada na SEFAZ`;
  }
}

export const RECONCILIATION_TEXTS = {
  title: (account: string, month: string) => `${account} · ${spokenMonth(month)}`,
  statementLine: (date: string, name: string | null, count: number) =>
    `Extrato enviado em ${date}${name ? ` por ${name}` : ""} · ${count} ${plural(count, "lançamento", "lançamentos")}`,
  send: "Enviar extrato",
  replace: "Substituir extrato",
  closeButton: (account: string, month: string) => `Fechar ${account} em ${formatYearMonth(month)}`,
  differences: (count: number) => (count === 1 ? "Ainda há 1 diferença." : `Ainda há ${count} diferenças.`),
  balanceDiffers: (cents: number) => `O saldo do sistema difere do extrato em ${formatMoney(cents)}.`,
  typeBalance: "Informe o saldo do extrato.",
  sendToReconcile: "Envie o extrato para conciliar.",
  closeOrder: (month: string) => `Feche ${formatYearMonth(month)} desta conta antes.`,
  firstMonth: "Escolha o primeiro mês a fechar desta conta.",
  beforeFirstMonth: "Esta conta só fecha a partir do primeiro mês escolhido nas configurações.",
  settings: "Configurar fechamento",
  ownerCloses: "Falta o dono fechar.",
  closedLine: (date: string, name: string | null) => `Fechada em ${date}${name ? ` por ${name}` : ""}.`,
  reopen: "Reabrir",
  statementBalance: (date: string) => `Saldo do extrato em ${date}`,
  systemBalance: (date: string) => `Saldo do sistema em ${date}`,
  countedBalance: (date: string) => `Saldo contado em ${date}`,
  difference: "Diferença",
  equal: "Saldos iguais",
  notEqual: "Não bate",
  fromFile: "Do arquivo",
  typedBy: (name: string | null) => `Digitado por ${name ?? ""}`.trim(),
  fix: "Corrigir",
  balanceMissing: (date: string) =>
    `O extrato não traz o saldo de ${date}. Digite o saldo impresso no extrato.`,
  saveBalance: "Salvar saldo",
  savingBalance: "Salvando…",
  balanceSaved: "Saldo informado.",
  missingInSystem: "No extrato, falta no sistema",
  missingInStatement: "No sistema, falta no extrato",
  listCount: (count: number, total: number) => `${count} · ${formatMoney(total)}`,
  missingInSystemCaption: "Lançamentos do extrato que faltam no sistema",
  missingInStatementCaption: "Lançamentos do sistema que faltam no extrato",
  date: "Data",
  description: "Descrição",
  amount: "Valor",
  select: "Selecionar",
  selectRow: (date: string, amount: string) => `Selecionar ${date}, ${amount}`,
  openTransaction: (date: string, amount: string) => `Abrir lançamento de ${date}, ${amount}`,
  suggestions: (count: number) => (count === 1 ? "Sugestão: 1 lançamento" : `Sugestão: ${count} lançamentos`),
  tooManySuggestions: "Mais de 10 sugestões",
  seeSuggestions: "Ver",
  nothingMissingInSystem: "Nada falta no sistema.",
  nothingMissingInStatement: "Nada falta no extrato.",
  allMatched: "Tudo conciliado. Saldos iguais.",
  checkBalances: "Confira o saldo do extrato, o saldo inicial da conta e os lançamentos de meses anteriores.",
  barRegion: "Conciliação da seleção",
  barSums: (statement: number, system: number) => `Extrato ${formatMoney(statement)} · Sistema ${formatMoney(system)}`,
  pickSystem: "Escolha também um lançamento do sistema.",
  pickStatement: "Escolha também uma linha do extrato.",
  manyToMany: "Escolha uma linha de um lado e uma ou mais do outro. Não dá para conciliar várias com várias.",
  tooMany: (count: number, side: "statement" | "system") =>
    `Dá para conciliar até 50 de cada vez. Você escolheu ${count} ${side === "statement" ? "no extrato" : "no sistema"}.`,
  canMatch: (statement: number, system: number) =>
    `Pode conciliar: extrato ${formatMoney(statement)}, sistema ${formatMoney(system)}.`,
  noMovementsTitle: (month: string) => `Sem movimentos em ${spokenMonth(month)}`,
  noMovementsText: "Nenhum lançamento nesta conta no mês. Se o saldo contado for igual ao saldo do sistema, você pode fechar.",
  totalsDiffer: (statement: number, system: number) =>
    `Os valores não batem: extrato ${formatMoney(statement)}, sistema ${formatMoney(system)}.`,
  match: "Conciliar",
  matching: "Conciliando…",
  matched: "Conciliado.",
  matchedStatus: (lines: number, transactions: number, difference: number | null) =>
    `Conciliado: ${lines} ${plural(lines, "linha do extrato", "linhas do extrato")} com ${transactions} ${plural(
      transactions,
      "lançamento",
      "lançamentos",
    )}. Diferença ${formatMoney(difference)}.`,
  matchedTitle: "Conciliados",
  statementDate: "Data do extrato",
  statementDescription: "Descrição do extrato",
  how: "Como",
  automatic: "Automática",
  manual: "Manual",
  manualBy: (name: string | null, date: string) => `por ${name ?? ""} em ${date}`.replace("por  em", "em"),
  undo: "Desfazer conciliação",
  undone: "Conciliação desfeita.",
  matchDropped: "Uma conciliação foi desfeita porque o lançamento mudou.",
  emptyTitle: (month: string) => `Envie o extrato de ${spokenMonth(month)}`,
  emptyText: "Use o arquivo OFX do banco. O sistema compara com os lançamentos da conta e mostra o que falta.",
  emptyNoPermission: "Peça a quem pode enviar extratos para enviar o arquivo.",
  readCounts: (read: number, auto: number) =>
    `${read} ${plural(read, "lançamento lido", "lançamentos lidos")} · ${auto} ${plural(
      auto,
      "conciliado sozinho",
      "conciliados sozinhos",
    )}`,
  duplicates: (count: number) =>
    count === 1
      ? "1 lançamento repetido no arquivo foi ignorado."
      : `${count} lançamentos repetidos no arquivo foram ignorados.`,
  droppedAfterReplace: (count: number) =>
    count === 1
      ? "1 conciliação feita à mão foi desfeita porque a linha mudou no novo extrato:"
      : `${count} conciliações feitas à mão foram desfeitas porque a linha mudou no novo extrato:`,
  dismiss: "Fechar",
  noPermissionFull: "Para conciliar, você também precisa ver lançamentos e contas. Peça a um dono da companhia.",
  countedMissing: "Informe o saldo contado.",
  countedDiffers: (counted: number, system: number) =>
    `O saldo contado (${formatMoney(counted)}) difere do saldo do sistema (${formatMoney(system)}). Acerte os lançamentos antes de fechar.`,
  ownerCounts: "Falta o dono informar o saldo contado.",
  movements: (month: string, count: number) => `Movimentos de ${spokenMonth(month)} (${formatCount(count)})`,
  partialList: (shown: number, total: number) => `Mostrando ${formatCount(shown)} de ${formatCount(total)}`,
  balanceAfter: "Saldo",
  fullStatement: "Ver no extrato completo",
  listsToggle: "Listas",
  phoneInStatement: (count: number) => `No extrato (${count})`,
  phoneInSystem: (count: number) => `No sistema (${count})`,
  phoneMatched: (count: number) => `Conciliados (${count})`,
  payableSettlement: "Baixa de conta a pagar",
  receivableSettlement: "Baixa de conta a receber",
  transferTo: (account: string) => `Transferência para ${account}`,
  transferFrom: (account: string) => `Transferência de ${account}`,
  manualOrigin: (category: string | null) => (category ? `Manual · ${category}` : "Manual"),
  intercompany: "Pagamento entre companhias",
  removedAccount: "uma conta removida",
} as const;

export const POST_TEXTS = {
  open: "Lançar",
  openLine: (date: string, cents: number, memo: string) => `Lançar ${date}, ${formatMoney(cents)}, ${memo}`,
  title: "Lançar do extrato",
  line: (account: string, date: string, cents: number) =>
    `${account} · ${date} · ${cents < 0 ? "Saída" : "Entrada"} de ${formatMoney(Math.abs(cents))}`,
  similar: (count: number, truncated: boolean, cents: number) => {
    const many = truncated || count > 1;
    const found = truncated ? "mais de 10 lançamentos" : `${count} ${plural(count, "lançamento", "lançamentos")}`;
    return `O sistema já tem ${found} de ${formatMoney(Math.abs(cents))} perto desta data. ${
      many ? "Se um deles for este dinheiro" : "Se for este dinheiro"
    }, feche e use Conciliar.`;
  },
  category: "Categoria",
  categoryRequired: "Escolha a categoria.",
  description: "Descrição",
  descriptionRequired: "Escreva a descrição.",
  descriptionHelp: "Sem CPF e CNPJ. Quem vê os lançamentos lê este texto.",
  notAnEntry:
    "É o pagamento ou o recebimento de uma conta? Registre a baixa na conta, que já cria o lançamento. É dinheiro entre contas da empresa? Use a transferência.",
  payables: "Contas a pagar",
  receivables: "Contas a receber",
  transfer: "Fazer uma transferência",
  submitOut: "Lançar saída",
  submitIn: "Lançar entrada",
  submitting: "Lançando…",
  done: (difference: number | null) =>
    difference === null ? "Lançado e conciliado." : `Lançado e conciliado. Diferença ${formatMoney(difference)}.`,
} as const;

export const BILL_TEXTS = {
  section: "A fatura impressa",
  total: (month: string) => `Total da fatura que fechou em ${formatYearMonth(month)}`,
  totalHelp: "Digite o total impresso na fatura do banco.",
  inCredit: "A fatura veio com crédito a favor da companhia (total negativo)",
  creditIn: (cents: number) => `Crédito da fatura anterior: ${formatMoney(cents)}`,
  totalMissing: "Informe o total da fatura.",
  ownerTypes: "Falta o dono informar o total da fatura.",
  summary: (cents: number) => `Total impresso na fatura: ${formatMoney(cents)}.`,
  notPrinted: (from: string, to: string, dueOn: string) =>
    `Estes lançamentos de ${formatShortDate(from)} a ${formatShortDate(to)} não estão na fatura impressa. Eles vão para a fatura que vence em ${formatCalendarDate(dueOn)}. Confira se falta algum: depois de fechar, incluir outro exige reabrir o mês.`,
  nothingNotPrinted: (from: string, to: string) =>
    `Nenhum lançamento de ${formatShortDate(from)} a ${formatShortDate(to)}. Se houve compra nesses dias, lance antes de fechar.`,
  notPrintedCaption: "Lançamentos que não estão na fatura impressa",
  notPrintedTotal: "Total",
} as const;

export const DIALOG_TEXTS = {
  network: "Sem conexão com o servidor. Confira a internet e tente de novo.",
  conflict: "Outra pessoa mexeu neste fechamento ao mesmo tempo. Tente de novo.",
  cancel: "Cancelar",
  uploadTitle: "Enviar extrato",
  uploadDescription: (account: string, month: string) => `${account} · ${spokenMonth(month)}`,
  file: "Arquivo do extrato",
  fileHelp: "Arquivo OFX do banco, até 2 MB e 5.000 lançamentos, de uma só conta.",
  replaceNotice:
    "Este extrato troca o que já foi enviado. As conciliações feitas à mão continuam quando a linha for a mesma no novo arquivo.",
  send: "Enviar extrato",
  replace: "Substituir extrato",
  sending: "Enviando…",
  sent: "Extrato enviado.",
  replaced: "Extrato substituído.",
  countsToast: (replaced: boolean, read: number, auto: number) =>
    `${replaced ? "Extrato substituído." : "Extrato enviado."} ${read} ${plural(read, "lançamento lido", "lançamentos lidos")}, ${auto} ${plural(
      auto,
      "conciliado sozinho",
      "conciliados sozinhos",
    )}.`,
  droppedCount: (count: number) =>
    count === 1 ? "1 conciliação feita à mão foi desfeita." : `${count} conciliações feitas à mão foram desfeitas.`,
  closeTitle: (account: string, month: string) => `Fechar ${account} em ${formatYearMonth(month)}?`,
  closeConsequence: (month: string) =>
    `Depois de fechada, ninguém lança, altera nem remove movimentos desta conta em ${spokenMonth(month)}. Só o dono pode reabrir, com um motivo.`,
  closeSummaryStatement: (cents: number) => `Saldo do sistema e do extrato: ${formatMoney(cents)}.`,
  closeSummaryCounted: (cents: number) => `Saldo contado e do sistema: ${formatMoney(cents)}.`,
  lastAccount: (month: string, withStock: boolean) =>
    `Esta é a última conta aberta: o mês ${formatYearMonth(month)} também fecha e trava ${lockedList(withStock)}. Lance antes as contas e os salários que faltam.`,
  stockNotLocked: STOCK_NOT_LOCKED,
  closeAccount: "Fechar conta",
  closing: "Fechando…",
  accountClosed: "Conta fechada.",
  accountAndMonthClosed: (month: string) => `Conta fechada. O mês ${formatYearMonth(month)} também foi fechado.`,
  goToMonth: (month: string) => `Ir para ${formatYearMonth(month)}`,
  reopenAccountTitle: (account: string, month: string) => `Reabrir ${account} em ${formatYearMonth(month)}?`,
  closedBy: (date: string, name: string | null) => `Fechada em ${date}${name ? ` por ${name}` : ""}.`,
  reason: "Motivo",
  reasonShort: "O motivo precisa ter pelo menos 10 caracteres.",
  reasonLong: "O motivo é grande demais para guardar.",
  reasonCharacters: "O motivo tem caracteres inválidos.",
  alsoReopens: "Isto também reabre:",
  alsoAccount: (account: string, month: string) => `${account} em ${formatYearMonth(month)}`,
  alsoMonth: (month: string, detail: string | null) =>
    `O mês ${formatYearMonth(month)}${detail ? ` (${detail})` : ""}`,
  alsoMonthDetail: (withStock: boolean) => lockedList(withStock),
  ownersTold: "Os outros donos serão avisados aqui no sistema, com o seu nome e o motivo.",
  onlyOwner: "Fica registrado quem reabriu e o motivo.",
  reopenAccount: "Reabrir conta",
  reopening: "Reabrindo…",
  accountReopened: "Conta reaberta.",
  alreadyReopened: "Essa conta já tinha sido reaberta.",
  monthAlreadyReopened: "Esse mês já tinha sido reaberto.",
  closeMonthTitle: (month: string) => `Fechar o mês de ${spokenMonth(month)}?`,
  closeMonthBody: (withStock: boolean) =>
    `O mês volta a travar ${lockedList(withStock)}. As contas continuam fechadas.`,
  closeMonth: "Fechar mês",
  monthClosed: "Mês fechado.",
  reopenMonthTitle: (month: string) => `Reabrir o mês de ${spokenMonth(month)}?`,
  monthClosedOn: (date: string) => `Fechado em ${date}.`,
  reopenMonthBody: (withStock: boolean) =>
    `Só o mês reabre: ${lockedList(withStock)} deste mês voltam a aceitar alterações. As contas continuam fechadas.`,
  reopenMonth: "Reabrir mês",
  monthReopened: "Mês reaberto.",
  settingsTitle: (account: string) => `Configurar o fechamento de ${account}`,
  mode: "Como esta conta é conferida",
  withStatement: "Com extrato do banco",
  withStatementHint: "Você envia o extrato OFX todo mês.",
  bankOnly: "Só contas bancárias recebem extrato.",
  withoutStatement: "Sem extrato",
  withoutStatementHint: "Você confere o saldo contado, como no caixa.",
  modeRequired: "Escolha como a conta é conferida.",
  firstMonth: "Primeiro mês a fechar",
  firstMonthHint:
    "Os meses antes deste também ficam travados enquanto a conta tiver mês fechado. Feche os seguintes em ordem. A conta só é exigida a partir deste mês.",
  firstMonthAfterFixes: "Escolha depois de acertar os lançamentos antigos.",
  settingsLocked: "Não dá para mudar com meses fechados. Reabra a conta antes.",
  save: "Salvar",
  saving: "Salvando…",
  saved: "Configuração salva.",
} as const;

function lockedList(withStock: boolean): string {
  const items = [
    "notas fiscais",
    "compras",
    "vendas",
    "contas sem pagamento",
    "valores não cobrados",
    "contas pagas por outra pessoa",
    "pagamentos entre companhias",
    "folha",
    "pagamentos a funcionários",
    ...(withStock ? ["estoque"] : []),
  ];
  const last = items.pop() ?? "";
  return `${items.join(", ")} e ${last}`;
}

export function formatShortDate(date: string): string {
  return formatCalendarDate(date).slice(0, 5);
}

export function formatShortInstant(instant: string): string {
  return formatDate(instant).slice(0, 5);
}
