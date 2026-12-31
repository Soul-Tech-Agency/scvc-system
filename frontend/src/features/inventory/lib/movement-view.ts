import { isGrain } from "@/lib/product-categories";
import type { Movement, MovementLine } from "@/lib/records/movements";
import { productUnitSymbol, type QuantityUnit } from "@/lib/units";

import { MOVEMENT_KIND_LABELS, OTHER_COMPANY_LABEL, harvestText, ownerText } from "./labels";

export function isBetweenCompanies(movement: Pick<Movement, "lines">): boolean {
  const [first, ...rest] = movement.lines;
  return first !== undefined && rest.some((line) => line.company_id !== first.company_id);
}

export function primaryLine(movement: Movement, companyId: string): MovementLine | null {
  return (
    movement.lines.find((line) => line.company_id === companyId) ?? movement.lines[0] ?? null
  );
}

function sides(movement: Movement): { from: MovementLine; to: MovementLine } | null {
  if (movement.lines.length !== 2) return null;
  const [first, second] = movement.lines;
  return first.quantity < 0 ? { from: first, to: second } : { from: second, to: first };
}

function isOtherCompany(line: MovementLine, companyId: string): boolean {
  return line.company_id !== companyId;
}

export function movementOwnerText(movement: Movement, companyId: string): string {
  const pair = sides(movement);
  if (!pair) {
    const line = primaryLine(movement, companyId);
    return line ? ownerText(line) : "";
  }
  const side = (line: MovementLine) =>
    isOtherCompany(line, companyId) ? (line.company_name ?? OTHER_COMPANY_LABEL) : ownerText(line);
  return `${side(pair.from)} → ${side(pair.to)}`;
}

export function movementHarvestText(movement: Movement, companyId: string): string | null {
  const line = primaryLine(movement, companyId);
  if (!line) return null;
  const grain = isGrain(line.category);
  const pair = sides(movement);
  if (!pair) {
    if (grain) return harvestText(line);
    return movement.used_in_harvest_name ? `Usado em ${movement.used_in_harvest_name}` : null;
  }
  if (!grain) return null;
  if (isBetweenCompanies(movement)) return harvestText(line);
  if (pair.from.harvest_id === pair.to.harvest_id) return harvestText(pair.from);
  return `${harvestText(pair.from) ?? ""} → ${harvestText(pair.to) ?? ""}`;
}

export function otherCompanySide(movement: Movement, companyId: string): "from" | "to" | null {
  const pair = sides(movement);
  if (!pair || !isBetweenCompanies(movement)) return null;
  return isOtherCompany(pair.from, companyId) ? "from" : "to";
}

export type MovementQuantity = {
  value: number;
  unit: QuantityUnit | null;
  signed: boolean;
};

export function movementQuantity(movement: Movement, companyId: string): MovementQuantity | null {
  const line = primaryLine(movement, companyId);
  if (!line) return null;
  const unit = productUnitSymbol(line.unit);
  if (movement.lines.length === 2) return { value: Math.abs(line.quantity), unit, signed: false };
  return { value: line.quantity, unit, signed: true };
}

export function movementProduct(movement: Movement, companyId: string): string {
  const line = primaryLine(movement, companyId);
  return line?.product_name ?? "";
}

export function movementTitle(movement: Movement, companyId: string): string {
  const product = movementProduct(movement, companyId);
  const kind = MOVEMENT_KIND_LABELS[movement.kind];
  return product ? `${kind} de ${product}` : kind;
}
