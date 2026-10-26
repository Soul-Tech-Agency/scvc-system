"use client";

import { SectionNav } from "@/components/shared/section-nav";

import { DRYERS_PATH, SILOS_PATH } from "../lib/paths";

const LINKS = [
  { href: DRYERS_PATH, label: "Secadores" },
  { href: SILOS_PATH, label: "Silos" },
] as const;

export function DryingNav() {
  return <SectionNav label="Páginas de secadores e silos" links={LINKS} />;
}
