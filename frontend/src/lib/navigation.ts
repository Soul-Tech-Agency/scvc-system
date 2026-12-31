import {
  Activity,
  ArrowLeftRight,
  BadgeDollarSign,
  BadgePercent,
  Bot,
  BookText,
  Boxes,
  Building2,
  CalendarCheck,
  Cctv,
  CalendarClock,
  ChartColumn,
  ChartLine,
  ChartNoAxesCombined,
  ClipboardList,
  Clock,
  Coins,
  FileCheck2,
  FileSignature,
  FileSpreadsheet,
  FileText,
  Footprints,
  LayoutDashboard,
  LayoutTemplate,
  GitCompareArrows,
  Grid3x3,
  HandCoins,
  HardHat,
  Handshake,
  History,
  House,
  KeyRound,
  Landmark,
  LandPlot,
  Link2,
  ListChecks,
  ListTodo,
  MapPinned,
  MessageSquareText,
  Package,
  PackageOpen,
  PackagePlus,
  PenLine,
  Percent,
  PiggyBank,
  Receipt,
  ReceiptText,
  Recycle,
  Repeat,
  Scale,
  ScanBarcode,
  ShoppingCart,
  SlidersHorizontal,
  Split,
  SprayCan,
  Sprout,
  Stamp,
  Sun,
  Tags,
  Tractor,
  TrendingUp,
  Truck,
  UserRoundCog,
  Users,
  WalletCards,
  Wheat,
  type LucideIcon,
} from "lucide-react";

import { hasAnyPermission, hasPermission, type Membership } from "@/lib/permissions";

export type CompanyKind = "farm" | "grain_merchant";

const EVERY_KIND: readonly CompanyKind[] = ["farm", "grain_merchant"];
export const WEIGHING_KINDS: readonly CompanyKind[] = ["grain_merchant"];
export const FARMING_KINDS: readonly CompanyKind[] = ["farm"];

export const EMPLOYEE_ONLY = "employee";

export const SUMMARY_HREF = "/painel";
export const EMPLOYEE_HOME_HREF = "/inicio";
export const MY_TASKS_HREF = "/tarefas/minhas";
export const TODAY_HREF = "/tarefas/hoje";
const DASHBOARD_FIGURES = ["account:read", "title:read", "stock_balance:read", "contract:read"];

export const NAV_GROUPS = [
  { id: "summary", label: "Geral", kinds: EVERY_KIND },
  { id: "my_work", label: "Meu trabalho", kinds: EVERY_KIND },
  { id: "farming", label: "Lavoura", kinds: FARMING_KINDS },
  { id: "weighing", label: "Balança", kinds: WEIGHING_KINDS },
  { id: "inventory", label: "Estoque", kinds: EVERY_KIND },
  { id: "commercial", label: "Comercial", kinds: EVERY_KIND },
  { id: "finance", label: "Financeiro", kinds: EVERY_KIND },
  { id: "fiscal", label: "Fiscal", kinds: EVERY_KIND },
  { id: "tasks", label: "Tarefas", kinds: EVERY_KIND },
  { id: "printable_forms", label: "Fichas e formulários", kinds: EVERY_KIND },
  { id: "team", label: "Equipe", kinds: EVERY_KIND },
  { id: "payroll", label: "Folha", kinds: EVERY_KIND },
  { id: "monitoring", label: "Monitoramento", kinds: EVERY_KIND },
  { id: "registry", label: "Cadastros", kinds: EVERY_KIND },
  { id: "company", label: "Companhia", kinds: EVERY_KIND },
  { id: "audit", label: "Auditoria", kinds: EVERY_KIND },
] as const;

export type NavGroupId = (typeof NAV_GROUPS)[number]["id"];

export type NavItem = {
  group: NavGroupId;
  label: string;
  href: string;
  icon: LucideIcon;
  kinds: readonly CompanyKind[];
  requires?: string | readonly string[];
  alsoRequires?: string;
  hiddenWith?: string;
  landsWith?: string;
  catalog?: string;
  alsoActiveFor?: readonly string[];
};

export type NavSection = {
  id: NavGroupId;
  label: string;
  items: NavItem[];
};

export type NavOptions = {
  isEmployee?: boolean;
  catalog?: readonly string[] | null;
};

export const NAV_ITEMS: readonly NavItem[] = [
  {
    group: "summary",
    label: "Dashboard",
    href: SUMMARY_HREF,
    icon: LayoutDashboard,
    kinds: ["farm"],
    requires: DASHBOARD_FIGURES,
    alsoActiveFor: ["/"],
  },
  {
    group: "summary",
    label: "Dashboard",
    href: SUMMARY_HREF,
    icon: LayoutDashboard,
    kinds: ["grain_merchant"],
    requires: [...DASHBOARD_FIGURES, "finance_report:read", "receiving_capacity:read", "board_price:read"],
    alsoActiveFor: ["/"],
  },
  {
    group: "my_work",
    label: "Início",
    href: EMPLOYEE_HOME_HREF,
    icon: House,
    kinds: EVERY_KIND,
    requires: EMPLOYEE_ONLY,
  },
  {
    group: "my_work",
    label: "Meu ponto",
    href: "/meu-ponto",
    icon: Clock,
    kinds: EVERY_KIND,
    requires: EMPLOYEE_ONLY,
  },
  {
    group: "farming",
    label: "Aplicações",
    href: "/lavoura/aplicacoes",
    icon: SprayCan,
    kinds: FARMING_KINDS,
    requires: "field_application:read",
  },
  {
    group: "farming",
    label: "Colheitas",
    href: "/lavoura/colheitas",
    icon: Wheat,
    kinds: FARMING_KINDS,
    requires: "field_harvest:read",
  },
  {
    group: "farming",
    label: "Comparação da safra",
    href: "/lavoura/comparacao",
    icon: GitCompareArrows,
    kinds: FARMING_KINDS,
    requires: "field_cost:read",
  },
  {
    group: "farming",
    label: "Talhões",
    href: "/lavoura/talhoes",
    icon: LandPlot,
    kinds: FARMING_KINDS,
    requires: "field:read",
    alsoActiveFor: ["/lavoura/propriedades", "/lavoura/plantios"],
  },
  {
    group: "farming",
    label: "Máquinas",
    href: "/lavoura/maquinas",
    icon: Tractor,
    kinds: FARMING_KINDS,
    requires: "field:read",
  },
  {
    group: "weighing",
    label: "Tickets",
    href: "/balanca/tickets",
    icon: ReceiptText,
    kinds: WEIGHING_KINDS,
    requires: "ticket:read",
  },
  {
    group: "weighing",
    label: "Para revisar",
    href: "/balanca/revisao",
    icon: ListChecks,
    kinds: WEIGHING_KINDS,
    requires: "ticket:read",
  },
  {
    group: "weighing",
    label: "Novo ticket manual",
    href: "/balanca/tickets/novo",
    icon: PenLine,
    kinds: WEIGHING_KINDS,
    requires: "manual_ticket:create",
    hiddenWith: "ticket:read",
  },
  {
    group: "weighing",
    label: "Códigos da balança",
    href: "/balanca/codigos",
    icon: Link2,
    kinds: WEIGHING_KINDS,
    requires: ["participant_alias:read", "product_alias:read", "discount_alias:read"],
  },
  {
    group: "weighing",
    label: "Balanças",
    href: "/balanca/balancas",
    icon: Scale,
    kinds: WEIGHING_KINDS,
    requires: "scale:read",
  },
  {
    group: "inventory",
    label: "Saldos",
    href: "/estoque/saldos",
    icon: Boxes,
    kinds: EVERY_KIND,
    requires: "stock_balance:read",
  },
  {
    group: "inventory",
    label: "Dívidas de grão",
    href: "/estoque/dividas-de-grao",
    icon: HandCoins,
    kinds: EVERY_KIND,
    requires: "stock_balance:read",
  },
  {
    group: "inventory",
    label: "Movimentos",
    href: "/estoque/movimentos",
    icon: ArrowLeftRight,
    kinds: EVERY_KIND,
    requires: "movement:read",
  },
  {
    group: "inventory",
    label: "Saídas na cerealista",
    href: "/estoque/saidas-na-cerealista",
    icon: Truck,
    kinds: FARMING_KINDS,
    requires: "movement:read",
  },
  {
    group: "inventory",
    label: "Produtos",
    href: "/estoque/produtos",
    icon: Package,
    kinds: EVERY_KIND,
    requires: "product:read",
  },
  {
    group: "inventory",
    label: "Resíduo da limpeza",
    href: "/estoque/residuo-da-limpeza",
    icon: Recycle,
    kinds: ["grain_merchant"],
    requires: "product:read",
  },
  {
    group: "inventory",
    label: "Safras",
    href: "/estoque/safras",
    icon: Sprout,
    kinds: ["grain_merchant"],
    requires: ["harvest:read", "finance_report:read"],
    landsWith: "harvest:read",
    alsoActiveFor: ["/comercial/fechamentos-de-safra"],
  },
  {
    group: "inventory",
    label: "Safras",
    href: "/estoque/safras",
    icon: Sprout,
    kinds: FARMING_KINDS,
    requires: "harvest:read",
  },
  {
    group: "commercial",
    label: "Contratos",
    href: "/comercial/contratos",
    icon: FileSignature,
    kinds: ["grain_merchant"],
    requires: ["contract:read", "service_contract:read"],
  },
  {
    group: "commercial",
    label: "Contratos",
    href: "/comercial/contratos",
    icon: FileSignature,
    kinds: ["farm"],
    requires: "contract:read",
  },
  {
    group: "commercial",
    label: "Lousa",
    href: "/comercial/lousa",
    icon: TrendingUp,
    kinds: ["grain_merchant"],
    requires: "board_price:read",
  },
  {
    group: "commercial",
    label: "Compras",
    href: "/comercial/compras",
    icon: ShoppingCart,
    kinds: ["grain_merchant"],
    requires: ["purchase:read", "purchase_request:read"],
  },
  {
    group: "commercial",
    label: "Compras",
    href: "/comercial/compras/pedidos",
    icon: ShoppingCart,
    kinds: ["farm"],
    requires: "purchase_request:read",
  },
  {
    group: "commercial",
    label: "Vendas",
    href: "/comercial/vendas",
    icon: BadgeDollarSign,
    kinds: EVERY_KIND,
    requires: "sale:read",
  },
  {
    group: "commercial",
    label: "Retiradas",
    href: "/comercial/retiradas",
    icon: PackageOpen,
    kinds: EVERY_KIND,
    requires: "withdrawal:read",
  },
  {
    group: "commercial",
    label: "Posição da safra",
    href: "/comercial/posicao-da-safra",
    icon: ChartNoAxesCombined,
    kinds: FARMING_KINDS,
    requires: ["field_cost:read", "contract:read"],
  },
  {
    group: "finance",
    label: "Contas a pagar",
    href: "/financeiro/contas-a-pagar",
    icon: HandCoins,
    kinds: EVERY_KIND,
    requires: "title:read",
  },
  {
    group: "finance",
    label: "Contas a receber",
    href: "/financeiro/contas-a-receber",
    icon: Coins,
    kinds: EVERY_KIND,
    requires: "title:read",
  },
  {
    group: "finance",
    label: "Contas e caixa",
    href: "/financeiro/contas",
    icon: Landmark,
    kinds: EVERY_KIND,
    requires: "account:read",
  },
  {
    group: "finance",
    label: "Previsão do caixa",
    href: "/financeiro/previsao",
    icon: ChartLine,
    kinds: EVERY_KIND,
    requires: "title:read",
    alsoRequires: "account:read",
  },
  {
    group: "finance",
    label: "Lançamentos",
    href: "/financeiro/lancamentos",
    icon: BookText,
    kinds: EVERY_KIND,
    requires: "transaction:read",
  },
  {
    group: "finance",
    label: "Fechamento",
    href: "/financeiro/fechamento",
    icon: CalendarCheck,
    kinds: EVERY_KIND,
    requires: "account:read",
  },
  {
    group: "finance",
    label: "Compras de insumos",
    href: "/financeiro/compras-de-insumos",
    icon: PackagePlus,
    kinds: EVERY_KIND,
    requires: "input_purchase:read",
  },
  {
    group: "finance",
    label: "Fretes",
    href: "/financeiro/fretes",
    icon: Truck,
    kinds: EVERY_KIND,
    requires: "freight:read",
  },
  {
    group: "finance",
    label: "Impostos retidos",
    href: "/financeiro/impostos-retidos",
    icon: Percent,
    kinds: ["grain_merchant"],
    requires: ["purchase:read", "withholding_tax:read"],
  },
  {
    group: "finance",
    label: "Comissões",
    href: "/financeiro/comissoes",
    icon: BadgePercent,
    kinds: EVERY_KIND,
    requires: "commission:read",
  },
  {
    group: "finance",
    label: "Encontros de contas",
    href: "/financeiro/encontros-de-contas",
    icon: ArrowLeftRight,
    kinds: EVERY_KIND,
    requires: "settlement:read",
    alsoRequires: "title:read",
  },
  {
    group: "finance",
    label: "Pagamentos a funcionários",
    href: "/financeiro/pagamentos-a-funcionarios",
    icon: WalletCards,
    kinds: EVERY_KIND,
    requires: "employee_payment:read",
  },
  {
    group: "finance",
    label: "Categorias",
    href: "/financeiro/categorias",
    icon: Tags,
    kinds: EVERY_KIND,
    requires: "category:read",
  },
  {
    group: "finance",
    label: "Posição dos sócios",
    href: "/financeiro/posicao-de-socios",
    icon: Handshake,
    kinds: ["grain_merchant"],
    requires: "shareholder_account:read",
    hiddenWith: "partner:read",
    alsoActiveFor: ["/parceiros"],
  },
  {
    group: "finance",
    label: "Configurações",
    href: "/financeiro/configuracoes",
    icon: SlidersHorizontal,
    kinds: ["grain_merchant"],
    requires: ["sale:read", "withdrawal:read"],
  },
  {
    group: "fiscal",
    label: "Notas",
    href: "/fiscal/notas",
    icon: FileText,
    kinds: EVERY_KIND,
    requires: "invoice:read",
  },
  {
    group: "fiscal",
    label: "Regras fiscais",
    href: "/fiscal/regras",
    icon: Grid3x3,
    kinds: EVERY_KIND,
    requires: "tax_rule:read",
  },
  {
    group: "fiscal",
    label: "Perfis de cliente",
    href: "/fiscal/perfis",
    icon: UserRoundCog,
    kinds: EVERY_KIND,
    requires: ["tax_profile:read", "partner_tax_profile:read"],
  },
  {
    group: "fiscal",
    label: "NCM dos produtos",
    href: "/fiscal/produtos",
    icon: ScanBarcode,
    kinds: EVERY_KIND,
    requires: "product_tax:read",
  },
  {
    group: "fiscal",
    label: "Perfil fiscal",
    href: "/fiscal/perfil",
    icon: Stamp,
    kinds: EVERY_KIND,
    requires: "fiscal_profile:read",
  },
  {
    group: "tasks",
    label: "Hoje",
    href: TODAY_HREF,
    icon: Sun,
    kinds: EVERY_KIND,
    alsoActiveFor: ["/tarefas/execucoes"],
  },
  {
    group: "tasks",
    label: "Minhas tarefas",
    href: MY_TASKS_HREF,
    icon: ListChecks,
    kinds: EVERY_KIND,
  },
  {
    group: "tasks",
    label: "Vistoria",
    href: "/tarefas/vistoria",
    icon: Footprints,
    kinds: EVERY_KIND,
    requires: "observation:create",
  },
  {
    group: "tasks",
    label: "Tarefas",
    href: "/tarefas",
    icon: ListTodo,
    kinds: EVERY_KIND,
    requires: "task:read",
  },
  {
    group: "tasks",
    label: "Observações",
    href: "/tarefas/observacoes",
    icon: MessageSquareText,
    kinds: EVERY_KIND,
    requires: "observation:read",
  },
  {
    group: "tasks",
    label: "Relatório do dia",
    href: "/tarefas/relatorio",
    icon: ClipboardList,
    kinds: EVERY_KIND,
    requires: "observation:read",
  },
  {
    group: "tasks",
    label: "Rotinas",
    href: "/tarefas/rotinas",
    icon: Repeat,
    kinds: EVERY_KIND,
    requires: "routine:read",
    alsoActiveFor: ["/tarefas/execucoes"],
  },
  {
    group: "tasks",
    label: "Áreas e setores",
    href: "/tarefas/areas",
    icon: MapPinned,
    kinds: EVERY_KIND,
    requires: ["sector:create", "sector:update", "sector:delete"],
    alsoActiveFor: ["/tarefas/setores"],
  },
  {
    group: "printable_forms",
    label: "Modelos",
    href: "/formularios/modelos",
    icon: LayoutTemplate,
    kinds: EVERY_KIND,
    requires: ["printable_form:read", "printable_form:issue", "printable_form_template:manage"],
  },
  {
    group: "printable_forms",
    label: "Formulários emitidos",
    href: "/formularios/emitidos",
    icon: FileCheck2,
    kinds: EVERY_KIND,
    requires: ["printable_form:read", "printable_form:issue"],
  },
  {
    group: "team",
    label: "Funcionários",
    href: "/funcionarios",
    icon: HardHat,
    kinds: EVERY_KIND,
    requires: "employee:read",
  },
  {
    group: "team",
    label: "Ponto",
    href: "/ponto",
    icon: CalendarClock,
    kinds: EVERY_KIND,
    requires: "time_punch:read",
  },
  {
    group: "payroll",
    label: "Folhas",
    href: "/folha",
    icon: FileSpreadsheet,
    kinds: EVERY_KIND,
    requires: "payroll:read",
  },
  {
    group: "payroll",
    label: "Encargos",
    href: "/folha/encargos",
    icon: Receipt,
    kinds: EVERY_KIND,
    requires: ["payroll:read", "payroll_guide:manage"],
  },
  {
    group: "payroll",
    label: "Provisões",
    href: "/folha/provisoes",
    icon: PiggyBank,
    kinds: EVERY_KIND,
    requires: "payroll:read",
  },
  {
    group: "payroll",
    label: "Conciliação",
    href: "/folha/conciliacao",
    icon: Scale,
    kinds: EVERY_KIND,
    requires: "payroll:read",
  },
  {
    group: "payroll",
    label: "Rateio",
    href: "/folha/rateio",
    icon: Split,
    kinds: EVERY_KIND,
    requires: "payroll:read",
  },
  {
    group: "payroll",
    label: "Custo por setor",
    href: "/folha/relatorios/centros-de-custo",
    icon: ChartColumn,
    kinds: EVERY_KIND,
    requires: "payroll:read",
  },
  {
    group: "payroll",
    label: "Configurações",
    href: "/folha/configuracoes",
    icon: SlidersHorizontal,
    kinds: EVERY_KIND,
    requires: "payroll:read",
  },
  {
    group: "monitoring",
    label: "Câmeras",
    href: "/cameras",
    icon: Cctv,
    kinds: EVERY_KIND,
    requires: ["camera:read", "camera:watch"],
    catalog: "camera:read",
  },
  {
    group: "registry",
    label: "Parceiros",
    href: "/parceiros",
    icon: Handshake,
    kinds: EVERY_KIND,
    requires: "partner:read",
    alsoActiveFor: ["/financeiro/posicao-de-socios"],
  },
  {
    group: "company",
    label: "Dados da companhia",
    href: "/companhia",
    icon: Building2,
    kinds: EVERY_KIND,
  },
  {
    group: "company",
    label: "Membros",
    href: "/membros",
    icon: Users,
    kinds: EVERY_KIND,
    requires: "member:read",
  },
  {
    group: "company",
    label: "Chaves de integração",
    href: "/chaves-de-integracao",
    icon: KeyRound,
    kinds: EVERY_KIND,
    requires: "integration_key:read",
  },
  {
    group: "company",
    label: "Assistentes conectados",
    href: "/assistentes",
    icon: Bot,
    kinds: EVERY_KIND,
  },
  {
    group: "audit",
    label: "Alterações",
    href: "/auditoria/alteracoes",
    icon: History,
    kinds: EVERY_KIND,
    requires: "change_record:read",
  },
  {
    group: "audit",
    label: "Requisições",
    href: "/auditoria/requisicoes",
    icon: Activity,
    kinds: EVERY_KIND,
    requires: "request_record:read",
  },
];

function groupKinds(group: NavGroupId): readonly CompanyKind[] {
  return NAV_GROUPS.find((each) => each.id === group)?.kinds ?? EVERY_KIND;
}

export function navItemKinds(item: NavItem): CompanyKind[] {
  const served = groupKinds(item.group);
  return item.kinds.filter((kind) => served.includes(kind));
}

function isInTheShortMenu(item: NavItem): boolean {
  return item.group === "my_work" || item.href === MY_TASKS_HREF;
}

export function isNavItemVisible(
  item: NavItem,
  kind: CompanyKind,
  membership: Membership,
  { isEmployee = false, catalog = null }: NavOptions = {},
): boolean {
  if (!navItemKinds(item).includes(kind)) return false;
  if (!hasAnyPermission(membership)) {
    if (!isInTheShortMenu(item)) return false;
    if (item.href === EMPLOYEE_HOME_HREF) return true;
  }
  if (item.catalog !== undefined && !catalog?.includes(item.catalog)) return false;
  if (item.hiddenWith && hasPermission(membership, item.hiddenWith)) return false;
  if (item.alsoRequires && !hasPermission(membership, item.alsoRequires)) return false;
  if (!item.requires) return true;
  if (item.requires === EMPLOYEE_ONLY) return isEmployee;
  const anyOf = typeof item.requires === "string" ? [item.requires] : item.requires;
  return anyOf.some((permission) => hasPermission(membership, permission));
}

export function visibleNavigation(
  kind: CompanyKind,
  membership: Membership,
  items: readonly NavItem[] = NAV_ITEMS,
  options: NavOptions = {},
): NavSection[] {
  return NAV_GROUPS.map((group) => ({
    id: group.id,
    label: group.label,
    items: items.filter(
      (item) => item.group === group.id && isNavItemVisible(item, kind, membership, options),
    ),
  })).filter((section) => section.items.length > 0);
}

export function catalogGatedItems(
  kind: CompanyKind,
  membership: Membership,
  items: readonly NavItem[] = NAV_ITEMS,
  options: NavOptions = {},
): NavItem[] {
  return items.filter(
    (item) =>
      item.catalog !== undefined && isNavItemVisible(item, kind, membership, { ...options, catalog: [item.catalog] }),
  );
}

export function needsEmployeeLink(items: readonly NavItem[] = NAV_ITEMS): boolean {
  return items.some((item) => item.requires === EMPLOYEE_ONLY);
}

function isLanding(item: NavItem, membership: Membership): boolean {
  return item.landsWith === undefined || hasPermission(membership, item.landsWith);
}

function isEveryMemberEntry(item: NavItem): boolean {
  return item.requires === undefined;
}

export function homeHref(
  kind: CompanyKind,
  membership: Membership,
  items: readonly NavItem[] = NAV_ITEMS,
  options: NavOptions = {},
): string | null {
  if (!hasAnyPermission(membership) && items.some((item) => item.href === EMPLOYEE_HOME_HREF)) return EMPLOYEE_HOME_HREF;
  const visible = visibleNavigation(kind, membership, items, options)
    .flatMap((section) => section.items)
    .filter((item) => item.href !== SUMMARY_HREF && isLanding(item, membership));
  const ownWork = visible.filter((item) => item.group === "my_work");
  const work = visible.filter((item) => item.group !== "my_work" && !isEveryMemberEntry(item));
  if (options.isEmployee && work.length === 0 && ownWork.length > 0) return ownWork[0].href;
  if (work.length > 0) return work[0].href;
  return visible.find(isEveryMemberEntry)?.href ?? ownWork[0]?.href ?? null;
}

export function isActiveHref(pathname: string, href: string): boolean {
  return pathname === href || pathname.startsWith(`${href}/`);
}

function matchLength(pathname: string, item: NavItem): number {
  return [item.href, ...(item.alsoActiveFor ?? [])].reduce(
    (longest, prefix) =>
      isActiveHref(pathname, prefix)
        ? Math.max(longest, prefix.length * 2 + (prefix === item.href ? 1 : 0))
        : longest,
    0,
  );
}

export function activeNavHref(pathname: string, items: readonly NavItem[]): string | null {
  let active: NavItem | null = null;
  let longest = 0;
  for (const item of items) {
    const length = matchLength(pathname, item);
    if (length > 0 && length >= longest) {
      active = item;
      longest = length;
    }
  }
  return active?.href ?? null;
}

export function kindsForHref(
  href: string,
  items: readonly NavItem[] = NAV_ITEMS,
): CompanyKind[] | null {
  const matching = items.filter((each) => each.href === href);
  if (matching.length === 0) return null;
  return [...new Set(matching.flatMap(navItemKinds))];
}
