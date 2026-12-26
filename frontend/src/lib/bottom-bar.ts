import {
  EMPLOYEE_HOME_HREF,
  MY_TASKS_HREF,
  SUMMARY_HREF,
  visibleNavigation,
  type CompanyKind,
  type NavGroupId,
  type NavItem,
  type NavOptions,
} from "@/lib/navigation";
import { hasAnyPermission, type Membership } from "@/lib/permissions";
import { SCALE_REVIEW_HREF } from "@/lib/records/scale-review-summary";

export type BottomBarDestination = { item: NavItem; label: string };

export type BottomBarContent = { destinations: BottomBarDestination[]; hasMore: boolean };

const PLACES = 4;
const MY_TIME_HREF = "/meu-ponto";
const PAYABLE = "/financeiro/contas-a-pagar";
const RECEIVABLE = "/financeiro/contas-a-receber";
const NEW_TICKET = "/balanca/tickets/novo";
const BALANCES = "/estoque/saldos";
const CONTRACTS = "/comercial/contratos";

const ORDER: Record<CompanyKind, readonly string[]> = {
  grain_merchant: [
    SUMMARY_HREF,
    "/balanca/tickets",
    NEW_TICKET,
    PAYABLE,
    BALANCES,
    CONTRACTS,
    RECEIVABLE,
    "/comercial/compras",
    "/comercial/lousa",
    "/comercial/vendas",
    MY_TASKS_HREF,
  ],
  farm: [
    SUMMARY_HREF,
    "/lavoura/aplicacoes",
    "/lavoura/colheitas",
    PAYABLE,
    BALANCES,
    CONTRACTS,
    "/comercial/compras/pedidos",
    RECEIVABLE,
    "/lavoura/talhoes",
    MY_TASKS_HREF,
  ],
};

const SHORT_LABELS: Readonly<Record<string, string>> = {
  [PAYABLE]: "A pagar",
  [RECEIVABLE]: "A receber",
  [NEW_TICKET]: "Novo ticket",
};

const TOO_WIDE_LABELS: ReadonlySet<string> = new Set([
  "Comparação da safra",
  "Movimentos",
  "Lançamentos",
  "Fechamento",
  "Pagamentos a funcionários",
  "Configurações",
  "Observações",
  "Formulários emitidos",
  "Funcionários",
]);

const NEVER_FILLED_GROUPS: readonly NavGroupId[] = ["company", "audit"];

function mayFill(item: NavItem): boolean {
  return (
    !NEVER_FILLED_GROUPS.includes(item.group) &&
    item.href !== SCALE_REVIEW_HREF &&
    item.catalog === undefined &&
    !TOO_WIDE_LABELS.has(item.label)
  );
}

export function bottomBarItems(
  kind: CompanyKind,
  membership: Membership,
  options: NavOptions = {},
): BottomBarContent {
  const menu = visibleNavigation(kind, membership, undefined, options).flatMap((section) => section.items);
  const at = (href: string) => menu.find((item) => item.href === href);
  const chosen = new Set<NavItem>();
  const add = (item: NavItem | undefined) => {
    if (item && chosen.size < PLACES) chosen.add(item);
  };

  if (hasAnyPermission(membership)) {
    if (options.isEmployee && !at(SUMMARY_HREF)) add(at(MY_TIME_HREF));
    ORDER[kind].forEach((href) => add(at(href)));
    menu.filter(mayFill).forEach(add);
  } else {
    [EMPLOYEE_HOME_HREF, MY_TIME_HREF, MY_TASKS_HREF].forEach((href) => add(at(href)));
  }

  return {
    destinations: [...chosen].map((item) => ({ item, label: SHORT_LABELS[item.href] ?? item.label })),
    hasMore: menu.length > chosen.size,
  };
}
