import {
  Building2,
  Handshake,
  KeyRound,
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
