import {
  Activity,
  ArrowLeftRight,
  Boxes,
  Building2,
  Handshake,
  History,
  KeyRound,
  Package,
  Sprout,
  Users,
  type LucideIcon,
} from "lucide-react";

import { hasPermission, type Membership } from "@/lib/permissions";

export type CompanyKind = "farm" | "grain_merchant";

const EVERY_KIND: readonly CompanyKind[] = ["farm", "grain_merchant"];

export const NAV_GROUPS = [
  { id: "weighing", label: "Balança" },
  { id: "inventory", label: "Estoque" },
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
