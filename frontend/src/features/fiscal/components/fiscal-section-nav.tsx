"use client";

import { SectionNav } from "@/components/shared/section-nav";
import { useCan } from "@/lib/account/active-company-context";

export const PROFILES_PATH = "/fiscal/perfis";
export const PARTNER_PROFILES_PATH = "/fiscal/perfis/parceiros";

const LINKS = [
  { href: PROFILES_PATH, label: "Perfis" },
  { href: PARTNER_PROFILES_PATH, label: "Parceiros" },
] as const;

export function FiscalProfilesNav() {
  const canSeeProfiles = useCan("tax_profile:read");
  const canSeePartners = useCan("partner_tax_profile:read");
  if (!canSeeProfiles || !canSeePartners) return null;
  return <SectionNav label="Perfis de cliente" links={LINKS} />;
}

export const VOIDINGS_PATH = "/fiscal/notas/inutilizacoes";

const INVOICE_LINKS = [
  { href: "/fiscal/notas", label: "Notas" },
  { href: VOIDINGS_PATH, label: "Inutilizações" },
] as const;

export function InvoicesNav() {
  return <SectionNav label="Notas fiscais" links={INVOICE_LINKS} />;
}
