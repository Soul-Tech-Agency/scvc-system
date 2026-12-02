"use client";

import { useRouter } from "next/navigation";
import { useEffect } from "react";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { useEmployeeLink } from "@/lib/account/employee-link";
import {
  NAV_ITEMS,
  catalogGatedItems,
  homeHref,
  needsEmployeeLink,
  type CompanyKind,
  type NavItem,
} from "@/lib/navigation";
import { useNavCatalog } from "@/lib/permission-catalog";
import type { Membership } from "@/lib/permissions";

export function HomeRedirect({
  kind,
  membership,
  companyId = null,
  items = NAV_ITEMS,
}: {
  kind: CompanyKind;
  membership: Membership;
  companyId?: string | null;
  items?: readonly NavItem[];
}) {
  const router = useRouter();
  const { isEmployee, isSettled } = useEmployeeLink(companyId, needsEmployeeLink(items));
  const nav = useNavCatalog(catalogGatedItems(kind, membership, items, { isEmployee }));
  const href =
    isSettled && nav.isSettled ? homeHref(kind, membership, items, { isEmployee, catalog: nav.catalog }) : null;

  useEffect(() => {
    if (href) router.replace(href);
  }, [href, router]);

  return null;
}

export function ActiveCompanyHome() {
  const active = useActiveCompany();
  if (!active) return null;
  return (
    <HomeRedirect
      kind={active.company.kind}
      membership={active.membership}
      companyId={active.company.id}
    />
  );
}
