import { formatCalendarDate, formatCalendarPeriod, formatCount } from "@/lib/formatters";

import type { CashForecast, CashForecastLine } from "../api/cash-forecast";
import { COMMERCIAL_PATHS } from "./paths";

export const FORECAST_DAYS = ["60", "90", "180", "365"] as const;
export const FORECAST_GROUPS = ["week", "month"] as const;

export const CASH_FORECAST_TEXTS = {
  title: "Previsão do caixa",
  forecastOnly: "Previsão. O saldo de hoje não muda.",
  whatCounts:
    "Conta o que já está lançado e ainda não foi pago nem recebido, pela data de vencimento. A fatura do cartão entra na data em que vence.",
  whatIsLeftOut:
    "Fica de fora o que ainda não tem valor ou data, como venda sem preço e contrato não entregue, e o que foi estornado ou removido.",
  hidden:
    "Há valores que você não tem permissão para ver. Eles não estão nesta previsão, então pode sobrar menos dinheiro do que ela mostra.",
  newPayable: "Lançar conta futura",
  days: "Até",
  defaultDays: "30 dias",
  group: "Mostrar por",
  defaultGroup: "Dia",
  figures: "Resumo da previsão",
  today: "Saldo de hoje",
  lowest: "Menor saldo previsto",
  end: "Saldo no fim da previsão",
  overdue: "Atrasado",
  overdueHelp: "Já venceu e continua em aberto. Escolha o que entra no saldo previsto.",
  countPayable: "Contar o atrasado a pagar",
  countReceivable: "Contar o atrasado a receber",
  seePayable: "Ver contas a pagar vencidas",
  seeReceivable: "Ver contas a receber vencidas",
  byDate: "Por data",
  caption: "Entradas, saídas e saldo previsto por data",
  date: "Data",
  receivable: "A receber",
  payable: "A pagar",
  balance: "Saldo previsto",
  emptyTitle: "Nada a vencer neste prazo",
  emptyText: "Nenhuma conta em aberto vence até o fim da previsão. Escolha um prazo maior ou lance uma conta futura.",
  pending: "Ainda sem valor ou data",
  pendingHelp: "Não entra na previsão até ter preço ou virar conta.",
  undone: "Conta de operação desfeita",
  undoneHelp:
    "A compra, a venda ou outra operação foi cancelada ou desfeita, mas a conta dela continua em aberto. Não entra na previsão.",
} as const;

export const FORECAST_DAY_OPTIONS = [
  { value: "60", label: "60 dias" },
  { value: "90", label: "90 dias" },
  { value: "180", label: "6 meses" },
  { value: "365", label: "1 ano" },
];

export const FORECAST_GROUP_OPTIONS = [
  { value: "week", label: "Semana" },
  { value: "month", label: "Mês" },
];

export function lineLabel(line: CashForecastLine): string {
  return line.from === line.to ? formatCalendarDate(line.from) : formatCalendarPeriod(line.from, line.to);
}

export function overdueInBalance(
  overdue: CashForecast["overdue"],
  counted: { receivable: boolean; payable: boolean },
): number {
  return (counted.receivable ? overdue.receivable : 0) - (counted.payable ? overdue.payable : 0);
}

function countText(count: number, one: string, many: string): string {
  return `${formatCount(count)} ${count === 1 ? one : many}`;
}

export type PendingItem = { text: string; href: string };

export function pendingItems(pending: CashForecast["pending"]): PendingItem[] {
  const items = [
    {
      count: pending.sales,
      one: "venda sem preço",
      many: "vendas sem preço",
      href: `${COMMERCIAL_PATHS.sales}?situacao=pending&periodo=todos`,
    },
    {
      count: pending.purchases,
      one: "compra sem preço",
      many: "compras sem preço",
      href: `${COMMERCIAL_PATHS.purchases}?situacao=pending&periodo=todos`,
    },
    {
      count: pending.contracts_to_deliver,
      one: "contrato de venda a entregar",
      many: "contratos de venda a entregar",
      href: `${COMMERCIAL_PATHS.contracts}?tipo=sale&situacao=open`,
    },
    {
      count: pending.contracts_to_receive,
      one: "contrato de compra a receber",
      many: "contratos de compra a receber",
      href: `${COMMERCIAL_PATHS.contracts}?tipo=purchase&situacao=open`,
    },
  ];
  return items.flatMap(({ count, one, many, href }) =>
    count ? [{ text: countText(count, one, many), href }] : [],
  );
}
