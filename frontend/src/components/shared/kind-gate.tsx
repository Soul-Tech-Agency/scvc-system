"use client";

import type { ReactNode } from "react";

import { NotAvailableState } from "@/components/shared/not-available-state";
import { useActiveCompany } from "@/lib/account/active-company-context";
import { NAV_ITEMS, kindsForHref, type CompanyKind, type NavItem } from "@/lib/navigation";

type KindGateProps =
  | { kinds: readonly CompanyKind[]; href?: never; items?: never; children: ReactNode }
  | { href: string; kinds?: never; items?: readonly NavItem[]; children: ReactNode };

export function KindGate({ kinds, href, items = NAV_ITEMS, children }: KindGateProps) {
  const active = useActiveCompany();
  const served = kinds ?? (href === undefined ? null : kindsForHref(href, items));
  if (active && served && !served.includes(active.company.kind)) return <NotAvailableState />;
  return children;
}
