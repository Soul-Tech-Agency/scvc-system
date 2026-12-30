"use client";

import { SectionNav } from "@/components/shared/section-nav";

import { PAYROLL_RUBRICS_PATH, PAYROLL_SECTORS_PATH, PAYROLL_SETTINGS_PATH } from "../lib/paths";

const LINKS = [
  { href: PAYROLL_SETTINGS_PATH, label: "Encargos do empregador" },
  { href: PAYROLL_RUBRICS_PATH, label: "Rubricas" },
  { href: PAYROLL_SECTORS_PATH, label: "Setores" },
] as const;

export function SettingsNav() {
  return <SectionNav label="Configurações da folha" links={LINKS} />;
}
