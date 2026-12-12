import { TriangleAlert } from "lucide-react";

import { Money } from "@/components/shared/formatted-values";
import { StatusBadge } from "@/components/shared/status-badge";
import { formatMoney } from "@/lib/formatters";

import { SHAREHOLDER_TEXTS, favorOf } from "../lib/shareholder-texts";

export function NoPriceBadge() {
  return <StatusBadge variant="warning" icon={TriangleAlert} label={SHAREHOLDER_TEXTS.noPrice} />;
}

export function netFigureText(amount: number, partnerName: string | null): string {
  const favor = favorOf(amount, partnerName);
  return amount === 0 ? favor : `${favor}: ${formatMoney(Math.abs(amount))}`;
}

export function ShareholderNetCell({
  net,
  partnerName,
  grainValueMissing,
}: {
  net: number;
  partnerName: string | null;
  grainValueMissing: boolean;
}) {
  return (
    <span className="inline-flex flex-col items-end gap-1 text-right max-md:items-start max-md:text-left">
      <span>{favorOf(net, partnerName)}</span>
      {net === 0 ? null : <Money value={Math.abs(net)} className="font-medium" />}
      {grainValueMissing ? <NoPriceBadge /> : null}
    </span>
  );
}
