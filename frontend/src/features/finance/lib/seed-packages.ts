import { formatCount } from "@/lib/formatters";
import { formatQuantity } from "@/lib/units";

export function wholePackages(quantity: number | null, packageGrams: number | null): number | null {
  return quantity !== null && packageGrams && quantity % packageGrams === 0 ? quantity / packageGrams : null;
}

export function packagesText(quantity: number, packageGrams: number | null): string | null {
  const packages = wholePackages(quantity, packageGrams);
  if (!packages || !packageGrams) return null;
  return `${formatCount(packages)} ${packages === 1 ? "embalagem" : "embalagens"} de ${formatQuantity(packageGrams, "kg")}`;
}
