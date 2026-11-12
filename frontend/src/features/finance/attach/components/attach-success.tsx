"use client";

import { CircleCheck, TriangleAlert } from "lucide-react";
import Link from "next/link";

import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { formatMoney } from "@/lib/formatters";

import type { FinanceDocument } from "../../documents/api/types";
import { COMMERCIAL_PATHS, titleHref } from "../../lib/paths";
import type { AttachTargetItem, SettlementLabel, TitleLabel } from "../api/paths";
import type { AttachKind } from "../lib/link";
import { ATTACH_TEXTS, describeTarget } from "../lib/texts";
import { FocusedHeading, GoToSystem } from "./attach-parts";

function whereText(kind: AttachKind, count: number, first: string): string {
  if (count <= 1) return first;
  return `${count} ${kind === "baixa" ? "baixas" : "contas"}`;
}

export function viewHref(kind: AttachKind, first: AttachTargetItem | undefined): { href: string; label: string } | null {
  if (!first?.label) return null;
  if (kind === "contrato") return { href: COMMERCIAL_PATHS.contracts, label: "Ver o contrato" };
  if (kind === "baixa") {
    const label = first.label as SettlementLabel;
    return { href: titleHref(label.title_id, label.title_kind === "payable" ? "payable" : "receivable"), label: "Ver a baixa" };
  }
  const label = first.label as TitleLabel;
  return { href: titleHref(first.id, label.kind === "payable" ? "payable" : "receivable"), label: "Ver a conta" };
}

export function AttachSuccess({
  kind,
  targets,
  names,
  documents,
  canView,
  onAnother,
}: {
  kind: AttachKind;
  targets: AttachTargetItem[];
  names: string[];
  documents: FinanceDocument[];
  canView: boolean;
  onAnother: () => void;
}) {
  const first = targets[0];
  const where = whereText(kind, targets.length, first ? describeTarget(kind, first) : "");
  const divergences = documents.flatMap((document) => (document.warnings.divergence ? [document.warnings.divergence] : []));
  const duplicates = documents.some((document) => document.warnings.duplicates.length > 0);
  const view = canView ? viewHref(kind, first) : null;
  return (
    <section className="flex flex-col items-center gap-4 text-center" aria-labelledby="attach-done">
      <CircleCheck aria-hidden="true" className="size-10 text-success" />
      <div className="flex flex-col gap-2">
        <FocusedHeading id="attach-done">{ATTACH_TEXTS.successTitle}</FocusedHeading>
        <p className="text-muted-foreground">
          {`${names.length === 1 ? "1 arquivo anexado" : `${names.length} arquivos anexados`} em ${where}. O assistente confere e confirma para você.`}
        </p>
      </div>
      <ul className="flex flex-col gap-1 text-sm" aria-label="Arquivos anexados">
        {names.map((name, index) => (
          <li key={`${index}-${name}`} className="wrap-anywhere">{name}</li>
        ))}
      </ul>
      {divergences.map((divergence, index) => (
        <Alert key={index} variant="warning" className="text-left">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>
            <p className="font-medium">Divergência de valor</p>
            <p>{`O comprovante diz ${formatMoney(divergence.amount)}; a baixa pagou ${formatMoney(divergence.linked_net_total)}.`}</p>
          </AlertDescription>
        </Alert>
      ))}
      {duplicates ? (
        <Alert variant="warning" className="text-left">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>Possível duplicidade</AlertDescription>
        </Alert>
      ) : null}
      <div className="flex flex-wrap justify-center gap-2">
        {view ? (
          <Button asChild variant="outline" className="max-md:h-11">
            <Link href={view.href}>{view.label}</Link>
          </Button>
        ) : (
          <GoToSystem variant="outline" />
        )}
        <Button type="button" variant="outline" onClick={onAnother} className="max-md:h-11">
          {ATTACH_TEXTS.another}
        </Button>
      </div>
    </section>
  );
}
