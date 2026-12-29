import { TriangleAlert } from "lucide-react";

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
