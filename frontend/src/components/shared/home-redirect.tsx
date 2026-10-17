"use client";

import { useRouter } from "next/navigation";
import { useEffect } from "react";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { useEmployeeLink } from "@/lib/account/employee-link";
import {
  NAV_ITEMS,
  homeHref,
  needsEmployeeLink,
  type CompanyKind,
  type NavItem,
} from "@/lib/navigation";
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
  const href = isSettled ? homeHref(kind, membership, items, { isEmployee }) : null;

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
