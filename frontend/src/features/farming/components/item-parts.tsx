import { CircleAlert } from "lucide-react";

import { Money, Quantity } from "@/components/shared/formatted-values";
import { formatCount } from "@/lib/formatters";
import { formatDose, isProductUnit, productUnitSymbol, type ProductUnit } from "@/lib/units";

import type { ApplicationItem } from "../api/applications";
import { APPLICATION_TEXTS } from "./application-parts";

export const NO_STOCK_COST = "Sem custo no estoque";

function unitOf(item: Pick<ApplicationItem, "product_unit">): ProductUnit | null {
  const unit = item.product_unit ?? "";
  return isProductUnit(unit) ? unit : null;
}

export function doseText(item: Pick<ApplicationItem, "dose_per_area" | "dose_area_unit" | "product_unit">): string {
  const unit = unitOf(item);
  return unit ? formatDose(item.dose_per_area, unit, item.dose_area_unit) : formatCount(item.dose_per_area);
}

export function pumpDoseText(item: Pick<ApplicationItem, "dose_per_pump" | "product_unit">): string {
  const unit = unitOf(item);
  return unit ? formatDose(item.dose_per_pump, unit) : formatCount(item.dose_per_pump);
}

export function ItemQuantity({ item }: { item: Pick<ApplicationItem, "quantity" | "product_unit"> }) {
  const unit = productUnitSymbol(item.product_unit);
  if (!unit) return <span className="tabular-nums">{formatCount(item.quantity)}</span>;
  return <Quantity value={item.quantity} unit={unit} />;
}

export function ItemCost({ cost }: { cost: number | null }) {
  if (cost === 0) {
    return (
      <span className="inline-flex flex-wrap items-center justify-end gap-x-2">
        <span className="inline-flex items-center gap-1 text-sm text-warning">
          <CircleAlert aria-hidden="true" className="size-4" />
          {NO_STOCK_COST}
        </span>
        <Money value={0} />
      </span>
    );
  }
  return <Money value={cost} emptyText={APPLICATION_TEXTS.noCost} />;
}
