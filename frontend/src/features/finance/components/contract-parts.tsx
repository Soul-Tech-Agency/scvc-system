import type { ReactNode } from "react";

import { EmptyValue, Money, SACA_TITLE } from "@/components/shared/formatted-values";
import { UncomputedTotal } from "@/components/shared/too-large-value";
import { formatMoney, isBeyondSafeInteger } from "@/lib/formatters";
import { formatQuantity } from "@/lib/units";
import { cn } from "@/lib/utils";

import type { Contract } from "../api/contracts";
import { NOT_BY_VALUE_TEXT, kindOfContract } from "../lib/contracts";
import { BY_VALUE_TEXTS, deliveredValueText, valueProgress } from "../lib/contracts-by-value";
import { unpricedText } from "../lib/commercial";
import { OverContractBadge, PartialMarginBadge, ToBeFixedBadge, UnpricedMarginBadge } from "./finance-badges";

export const MARGIN_TEXTS = {
  label: "Margem bruta",
  help: "Diferença entre o preço de venda e o preço médio de compra. Não desconta frete, secagem, impostos, comissões nem o custo do prazo de pagamento.",
  total: "no total",
  partial: "A margem usa só a parte que já tem preço.",
  unpriced: "Ainda não há preço de um dos lados, então não há margem para mostrar.",
};

const SACK_SUFFIX = / sc$/;

export function sacksNumber(grams: number): string {
  return formatQuantity(grams, "sc").replace(SACK_SUFFIX, "");
}

export function sacks(grams: number | null): string {
  return formatQuantity(grams, "sc");
}

export function kilos(grams: number): string {
  return formatQuantity(grams, "kg");
}

export function partOfText(part: number, whole: number | null): string {
  if (whole === null) return sacks(part);
  return `${sacksNumber(part)} de ${sacks(whole)}`;
}

export function leftOfText(left: number | null, whole: number | null): string {
  return whole === null ? sacks(null) : `${sacks(left)} de ${sacks(whole)}`;
}

export function premiumLine(premium: number | null): string {
  return `Lousa + ${formatMoney(premium ?? 0)} / sc`;
}

const SACK_TOKEN = /(\s)sc(?=$|[\s.,;:)])/u;

export function SackAbbr({ text }: { text: string }) {
  const match = SACK_TOKEN.exec(text);
  if (!match) return <>{text}</>;
  const start = match.index + (match[1]?.length ?? 0);
  return (
    <>
      {text.slice(0, start)}
      <abbr title={SACA_TITLE}>sc</abbr>
      {text.slice(start + 2)}
    </>
  );
}

export function PerSackMoney({ value, abbr = false, className }: { value: number | null; abbr?: boolean; className?: string }) {
  if (!abbr || value === null || isBeyondSafeInteger(value)) {
    return <Money value={value} per="sc" className={className} />;
  }
  return (
    <span className={cn("tabular-nums", value < 0 && "text-destructive", className)}>
      <SackAbbr text={`${formatMoney(value)} / sc`} />
    </span>
  );
}

export function ProgressBar({
  value,
  max,
  label,
  className,
}: {
  value: number;
  max: number;
  label?: string;
  className?: string;
}) {
  const ratio = max > 0 ? Math.min(1, Math.max(0, value / max)) : 0;
  return (
    <span
      {...(label ? { role: "img", "aria-label": label } : { "aria-hidden": true })}
      className={cn("block h-1.5 w-full overflow-hidden rounded-full bg-muted", className)}
    >
      <span className="block h-full rounded-full bg-primary" style={{ width: `${Math.round(ratio * 100)}%` }} />
    </span>
  );
}

export function ContractPrice({ contract }: { contract: Contract }) {
  if (contract.pricing === "fixed") return <Money value={contract.price_per_sack} per="sc" />;
  if (contract.agreed_value != null) {
    return (
      <span className="flex flex-col items-start">
        <span>{BY_VALUE_TEXTS.boardPrice}</span>
        {contract.premium ? (
          <span className="text-sm text-muted-foreground tabular-nums">{`+ ${formatMoney(contract.premium)} / sc`}</span>
        ) : null}
      </span>
    );
  }
  return (
    <span className="flex flex-col items-start gap-1">
      <ToBeFixedBadge />
      {kindOfContract(contract.kind) === "purchase" ? (
        <span className="text-sm whitespace-normal text-muted-foreground tabular-nums">{premiumLine(contract.premium)}</span>
      ) : null}
    </span>
  );
}

export type MarginCase = "none" | "unpriced" | "priced";

export function marginCase(contract: Pick<Contract, "covered" | "margin_per_sack">): MarginCase {
  if (contract.covered <= 0) return "none";
  return contract.margin_per_sack === null ? "unpriced" : "priced";
}

export function MarginTotal({ contract }: { contract: Pick<Contract, "margin_total"> }) {
  if (contract.margin_total === null) return <UncomputedTotal />;
  return (
    <span>
      <Money value={contract.margin_total} />
      {` ${MARGIN_TEXTS.total}`}
    </span>
  );
}

export function MarginCell({ contract, align = "end" }: { contract: Contract; align?: "start" | "end" }) {
  const shown = marginCase(contract);
  if (contract.agreed_value != null) return <EmptyValue hiddenText={NOT_BY_VALUE_TEXT} />;
  if (shown === "none") return <EmptyValue />;
  if (shown === "unpriced") return <UnpricedMarginBadge />;
  return (
    <span className={cn("flex flex-col gap-0.5", align === "end" ? "items-end" : "items-start")}>
      <span className="flex flex-wrap items-center gap-1.5">
        <Money value={contract.margin_per_sack} per="sc" />
        {contract.margin_partial ? <PartialMarginBadge withTitle /> : null}
      </span>
      <span className="text-sm text-muted-foreground tabular-nums">
        <MarginTotal contract={contract} />
      </span>
    </span>
  );
}

export function DeliveredText({ contract, abbr = false }: { contract: Contract; abbr?: boolean }) {
  const text = partOfText(contract.delivered, contract.quantity);
  const delivered = kilos(contract.delivered);
  return (
    <span
      className="tabular-nums"
      title={contract.quantity === null ? delivered : `${delivered} de ${kilos(contract.quantity)}`}
    >
      {abbr ? <SackAbbr text={text} /> : text}
    </span>
  );
}

export function DeliveredValue({ contract, align = "end" }: { contract: Contract; align?: "start" | "end" }) {
  const progress = valueProgress(contract);
  if (!progress) return null;
  return (
    <span className={cn("flex flex-col gap-1", align === "end" ? "items-end text-right" : "items-start")}>
      <span className="tabular-nums">{deliveredValueText(progress)}</span>
      <ProgressBar value={progress.delivered} max={progress.agreed} className="w-28" />
      {progress.unpricedGrams > 0 ? (
        <span className="text-sm text-muted-foreground tabular-nums">{unpricedText(progress.unpricedGrams)}</span>
      ) : null}
      {progress.over > 0 ? <OverContractBadge label={BY_VALUE_TEXTS.over} /> : null}
    </span>
  );
}

export function invoiceText(invoice: string | null): ReactNode {
  return invoice ? `NF ${invoice}` : <span className="text-muted-foreground">Sem nota</span>;
}
