"use client";

import { ExternalLink, FileSearch, Lock, RefreshCw, TriangleAlert } from "lucide-react";
import Link from "next/link";

import { EmptyState } from "@/components/shared/empty-state";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";

import { TEMPLATES_PATH } from "../../lib/paths";
import { TEXTS } from "../../lib/texts";

export const ISSUE_STATE_TEXTS = {
  noContracts: "Você não tem permissão para ver contratos.",
  noPartners: "Você não tem permissão para ver parceiros.",
  noRecordText: (what: "contratos" | "parceiros") =>
    `Para emitir este documento é preciso poder ver ${what}. Peça a um dono da companhia.`,
  noContractPartnerText:
    "Este documento usa dados do parceiro do contrato. Para emitir, é preciso poder ver parceiros. Peça a um dono da companhia.",
  missingTitle: "Em branco no cadastro",
  missingText: "Corrija o cadastro e atualize a prévia, ou emita assim e preencha à mão.",
  openPartner: "Abrir o parceiro",
  openContract: "Abrir o contrato",
  newTab: "(abre em outra aba)",
};

export function NoRecordPermission({ kind, contractPartner = false }: { kind: "contracts" | "partners"; contractPartner?: boolean }) {
  const title = kind === "contracts" ? ISSUE_STATE_TEXTS.noContracts : ISSUE_STATE_TEXTS.noPartners;
  const text = contractPartner
    ? ISSUE_STATE_TEXTS.noContractPartnerText
    : ISSUE_STATE_TEXTS.noRecordText(kind === "contracts" ? "contratos" : "parceiros");
  return (
    <EmptyState
      icon={Lock}
      headingLevel={2}
      title={title}
      description={text}
      action={
        <Button asChild variant="outline" className="max-md:h-11">
          <Link href={TEMPLATES_PATH}>{TEXTS.backToTemplates}</Link>
        </Button>
      }
    />
  );
}

export function MissingDataAlert({
  missing,
  onRefresh,
  links,
}: {
  missing: readonly string[];
  onRefresh: () => void;
  links: readonly { href: string; label: string }[];
}) {
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertTitle>{ISSUE_STATE_TEXTS.missingTitle}</AlertTitle>
      <AlertDescription className="flex flex-col items-start gap-2">
        <ul className="list-disc pl-5">
          {missing.map((item) => (
            <li key={item}>{item}</li>
          ))}
        </ul>
        <p>{ISSUE_STATE_TEXTS.missingText}</p>
        <div className="flex flex-wrap items-center gap-2">
          <Button type="button" variant="outline" size="sm" onClick={onRefresh} className="max-md:h-11">
            <RefreshCw aria-hidden="true" data-icon="inline-start" />
            {TEXTS.refreshPreview}
          </Button>
          {links.map((link) => (
            <Button key={link.href} asChild variant="link" size="sm" className="max-md:h-11">
              <a href={link.href} target="_blank" rel="noopener noreferrer">
                {link.label}
                <span className="sr-only"> {ISSUE_STATE_TEXTS.newTab}</span>
                <ExternalLink aria-hidden="true" data-icon="inline-end" />
              </a>
            </Button>
          ))}
        </div>
      </AlertDescription>
    </Alert>
  );
}

export function ChooseRecordFirst({ text }: { text: string }) {
  return <EmptyState icon={FileSearch} headingLevel={2} title={text} description="" />;
}
