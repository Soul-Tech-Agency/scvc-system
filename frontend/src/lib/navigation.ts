import {
  Activity,
  ArrowLeftRight,
  BadgeDollarSign,
  BookText,
  Boxes,
  Building2,
  ChartColumn,
  Coins,
  FileSignature,
  FileText,
  Grid3x3,
  HandCoins,
  Handshake,
  History,
  KeyRound,
  Landmark,
  Link2,
  Package,
  PackageOpen,
  PackagePlus,
  Percent,
  ReceiptText,
  Scale,
  ScanBarcode,
  ShoppingCart,
  SlidersHorizontal,
  Sprout,
  Stamp,
  Tags,
  TrendingUp,
  Truck,
  UserRoundCog,
  Users,
  type LucideIcon,
} from "lucide-react";

import { hasPermission, type Membership } from "@/lib/permissions";

export type CompanyKind = "farm" | "grain_merchant";

const EVERY_KIND: readonly CompanyKind[] = ["farm", "grain_merchant"];
export const WEIGHING_KINDS: readonly CompanyKind[] = ["grain_merchant"];

export const OWNER_ONLY = "owner";

export const NAV_GROUPS = [
  { id: "weighing", label: "Balança" },
  { id: "inventory", label: "Estoque" },
  { id: "commercial", label: "Comercial" },
  { id: "finance", label: "Financeiro" },
  { id: "fiscal", label: "Fiscal" },
  { id: "registry", label: "Cadastros" },
  { id: "company", label: "Companhia" },
  { id: "audit", label: "Auditoria" },
] as const;

export type NavGroupId = (typeof NAV_GROUPS)[number]["id"];

export type NavItem = {
  group: NavGroupId;
  label: string;
  href: string;
  icon: LucideIcon;
  kinds: readonly CompanyKind[];
  requires?: string | readonly string[];
};

export type NavSection = {
  id: NavGroupId;
  label: string;
  items: NavItem[];
};

export const NAV_ITEMS: readonly NavItem[] = [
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
    label: "Movimentos",
    href: "/estoque/movimentos",
    icon: ArrowLeftRight,
    kinds: EVERY_KIND,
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
    label: "Safras",
    href: "/estoque/safras",
    icon: Sprout,
    kinds: EVERY_KIND,
    requires: "harvest:read",
  },
  {
    group: "commercial",
    label: "Contratos",
    href: "/comercial/contratos",
    icon: FileSignature,
    kinds: EVERY_KIND,
    requires: "contract:read",
  },
  {
    group: "commercial",
    label: "Lousa",
    href: "/comercial/lousa",
    icon: TrendingUp,
    kinds: EVERY_KIND,
    requires: "board_price:read",
  },
  {
    group: "commercial",
    label: "Compras de grão",
    href: "/comercial/compras",
    icon: ShoppingCart,
    kinds: EVERY_KIND,
    requires: "purchase:read",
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
    label: "Lançamentos",
    href: "/financeiro/lancamentos",
    icon: BookText,
    kinds: EVERY_KIND,
    requires: "transaction:read",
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
    kinds: EVERY_KIND,
    requires: ["purchase:read", "withholding_tax:read"],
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
    label: "Resumo por categoria",
    href: "/financeiro/resumo-por-categoria",
    icon: ChartColumn,
    kinds: EVERY_KIND,
    requires: "finance_report:read",
  },
  {
    group: "finance",
    label: "Configurações",
    href: "/financeiro/configuracoes",
    icon: SlidersHorizontal,
    kinds: EVERY_KIND,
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
    requires: OWNER_ONLY,
  },
  {
    group: "registry",
    label: "Parceiros",
    href: "/parceiros",
    icon: Handshake,
    kinds: EVERY_KIND,
    requires: "partner:read",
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

export function isNavItemVisible(
  item: NavItem,
  kind: CompanyKind,
  membership: Membership,
): boolean {
  if (!item.kinds.includes(kind)) return false;
  if (!item.requires) return true;
  if (item.requires === OWNER_ONLY) return membership.role === "owner";
  const anyOf = typeof item.requires === "string" ? [item.requires] : item.requires;
  return anyOf.some((permission) => hasPermission(membership, permission));
}

export function visibleNavigation(
  kind: CompanyKind,
  membership: Membership,
  items: readonly NavItem[] = NAV_ITEMS,
): NavSection[] {
  return NAV_GROUPS.map((group) => ({
    id: group.id,
    label: group.label,
    items: items.filter(
      (item) =>
        item.group === group.id && isNavItemVisible(item, kind, membership),
    ),
  })).filter((section) => section.items.length > 0);
}

export function homeHref(
  kind: CompanyKind,
  membership: Membership,
  items: readonly NavItem[] = NAV_ITEMS,
): string | null {
  const [first] = visibleNavigation(kind, membership, items);
  return first?.items[0]?.href ?? null;
}

export function isActiveHref(pathname: string, href: string): boolean {
  return pathname === href || pathname.startsWith(`${href}/`);
}

