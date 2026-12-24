import type { FarmHarvestComparison, FarmSaleContract } from "../api/farm-position";

const GRAMS_PER_SACA_HUNDREDTH = 600;

export type FarmFigures = {
  produced: number | null;
  sold: number | null;
  fixed: number | null;
  toSell: number | null;
  excess: number;
};

export function producedGrams(report: FarmHarvestComparison): number {
  return report.rows.reduce((sum, row) => sum + (row.sacks ?? 0), 0) * GRAMS_PER_SACA_HUNDREDTH;
}

export function soldGrams(contracts: readonly FarmSaleContract[]): number {
  return contracts.reduce((sum, contract) => sum + contract.quantity, 0);
}

export function fixedGrams(contracts: readonly FarmSaleContract[]): number {
  return contracts.reduce(
    (sum, contract) => sum + (contract.pricing === "fixed" ? contract.quantity : contract.fixed),
    0,
  );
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
    fixed,
    toSell: left === null ? null : Math.max(left, 0),
    excess: left !== null && left < 0 ? -left : 0,
  };
}
