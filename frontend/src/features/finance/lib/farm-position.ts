import type { FarmHarvestComparison, FarmSaleContract } from "../api/farm-position";
import { toDeliverOf } from "./contracts";

const GRAMS_PER_SACA_HUNDREDTH = 600;

export type FarmFigures = {
  produced: number | null;
  sold: number | null;
  delivered: number | null;
  toDeliver: number | null;
  closedShort: number;
  closedShortValue: number;
  leftByValue: { contracts: number; value: number };
  fixed: number | null;
  toSell: number | null;
  excess: number;
};

export function producedGrams(report: FarmHarvestComparison): number {
  return report.rows.reduce((sum, row) => sum + (row.sacks ?? 0), 0) * GRAMS_PER_SACA_HUNDREDTH;
}

export function soldGrams(contracts: readonly FarmSaleContract[]): number {
  return contracts.reduce((sum, contract) => sum + (contract.quantity ?? contract.delivered), 0);
}

export function isClosed(contract: Pick<FarmSaleContract, "status">): boolean {
  return contract.status === "closed";
}

export function deliveredGrams(contracts: readonly FarmSaleContract[]): number {
  return contracts.reduce((sum, contract) => sum + contract.delivered, 0);
}

export function toDeliverGrams(contracts: readonly FarmSaleContract[]): number {
  return contracts.reduce((sum, contract) => sum + (isClosed(contract) ? 0 : (toDeliverOf(contract) ?? 0)), 0);
}

export function closedShortGrams(contracts: readonly FarmSaleContract[]): number {
  return contracts.reduce((sum, contract) => sum + (isClosed(contract) ? (toDeliverOf(contract) ?? 0) : 0), 0);
}

export function fixedGrams(contracts: readonly FarmSaleContract[]): number {
  return contracts.reduce((sum, contract) => sum + fixedOf(contract), 0);
}

export function fixedOf(contract: FarmSaleContract): number {
  if (contract.quantity === null) return contract.delivered - (contract.unpriced_delivered ?? 0);
  return contract.pricing === "fixed" ? contract.quantity : contract.fixed;
}

export function closedShortValue(contracts: readonly FarmSaleContract[]): number {
  return contracts.reduce((sum, contract) => sum + (isClosed(contract) ? (contract.missing_value ?? 0) : 0), 0);
}

export function leftByValue(contracts: readonly FarmSaleContract[]): { contracts: number; value: number } {
  const lacking = contracts.filter((contract) => !isClosed(contract) && (contract.missing_value ?? 0) > 0);
  return {
    contracts: lacking.length,
    value: lacking.reduce((sum, contract) => sum + (contract.missing_value ?? 0), 0),
  };
}

export function farmFigures(
  report: FarmHarvestComparison | undefined,
  contracts: readonly FarmSaleContract[] | undefined,
): FarmFigures {
  const produced = report ? producedGrams(report) : null;
  const sold = contracts ? soldGrams(contracts) : null;
  const fixed = contracts ? fixedGrams(contracts) : null;
  const left = produced !== null && sold !== null ? produced - sold : null;
  return {
    produced,
    sold,
    delivered: contracts ? deliveredGrams(contracts) : null,
    toDeliver: contracts ? toDeliverGrams(contracts) : null,
    closedShort: contracts ? closedShortGrams(contracts) : 0,
    closedShortValue: closedShortValue(contracts ?? []),
    leftByValue: leftByValue(contracts ?? []),
    fixed,
    toSell: left === null ? null : Math.max(left, 0),
    excess: left !== null && left < 0 ? -left : 0,
  };
}
