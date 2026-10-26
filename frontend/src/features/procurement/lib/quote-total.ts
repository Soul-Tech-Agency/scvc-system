const THOUSANDTHS = BigInt(1000);
const HALF = BigInt(500);

export function quoteTotal(quantity: string, productCents: number, serviceCents: number): number | null {
  const match = /^(\d+)(?:\.(\d{1,3}))?$/.exec(quantity);
  if (!match) return null;
  const thousandths = BigInt(match[1]) * THOUSANDTHS + BigInt((match[2] ?? "").padEnd(3, "0"));
  const product = thousandths * BigInt(productCents + serviceCents);
  const total = (product + HALF) / THOUSANDTHS;
  return total > BigInt(Number.MAX_SAFE_INTEGER) ? null : Number(total);
}
