"use client";

import { useRouter } from "next/navigation";
import { useEffect } from "react";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { homeHref, type CompanyKind } from "@/lib/navigation";
import type { Membership } from "@/lib/permissions";

export function HomeRedirect({
  kind,
  membership,
}: {
  kind: CompanyKind;
  membership: Membership;
}) {
  const router = useRouter();
  const href = homeHref(kind, membership);

  useEffect(() => {
    if (href) router.replace(href);
  }, [href, router]);

  return null;
}

export function ActiveCompanyHome() {
  const active = useActiveCompany();
  if (!active) return null;
  return <HomeRedirect kind={active.company.kind} membership={active.membership} />;
}
