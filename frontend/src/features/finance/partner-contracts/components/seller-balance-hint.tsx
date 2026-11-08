"use client";

import { TriangleAlert } from "lucide-react";
import { useEffect, useState } from "react";

import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";

import { useSellerBalance } from "../api/partner-contracts";
import { sacks } from "../lib/names";

export const BALANCE_DEBOUNCE_MS = 500;

export const SELLER_BALANCE_TEXTS = {
  today: "No armazém hoje",
  others: "A entregar em outros contratos de sócio",
  free: "Livre para este contrato",
  advice: "É só um aviso: as cargas saem do saldo dele quando saírem.",
  warning: (seller: string) =>
    `O saldo de ${seller} hoje é menor que o contrato. As cargas ainda saem; o que faltar fica como saldo negativo.`,
  failed: (seller: string) => `Não foi possível ler o saldo de ${seller}. Você pode cadastrar mesmo assim.`,
  retry: "Tentar de novo",
};

/** Sacks with a true minus sign (U+2212) for negative figures. */
export function signedSacks(grams: number): string {
  return grams < 0 ? `−${sacks(Math.abs(grams))}` : sacks(grams);
}

function useDebounced<T>(value: T, delay: number): T {
  const [debounced, setDebounced] = useState(value);
  useEffect(() => {
    const timer = setTimeout(() => setDebounced(value), delay);
    return () => clearTimeout(timer);
  }, [value, delay]);
  return debounced;
}

export type SellerBalanceHintProps = {
  sellerId: string | null;
  sellerName: string;
  productId: string | null;
  harvestId: string | null;
  harvestName: string;
  quantity: number | null;
  excludeId?: string;
  /** On edit the block shows only when the quantity is raised above this saved one. */
  savedQuantity?: number;
};

export function SellerBalanceHint({
  sellerId,
  sellerName,
  productId,
  harvestId,
  harvestName,
  quantity,
  excludeId,
  savedQuantity,
}: SellerBalanceHintProps) {
  const ready = sellerId !== null && productId !== null && harvestId !== null;
  const typed = useDebounced(quantity, BALANCE_DEBOUNCE_MS);
  const raised = savedQuantity === undefined || (typed !== null && typed > savedQuantity);
  const balance = useSellerBalance(
    ready && raised
      ? { seller_id: sellerId, product_id: productId, harvest_id: harvestId, ...(excludeId ? { exclude_id: excludeId } : {}) }
      : null,
  );
  if (!ready || !raised) return null;
  if (balance.isPending) {
    return <Skeleton className="h-28 w-full" data-testid="seller-balance-loading" />;
  }
  if (balance.isError) {
    return (
      <Alert variant="info" role="status">
        <AlertDescription className="flex flex-col items-start gap-2">
          <p>{SELLER_BALANCE_TEXTS.failed(sellerName)}</p>
          <Button type="button" variant="outline" onClick={() => void balance.refetch()}>
            {SELLER_BALANCE_TEXTS.retry}
          </Button>
        </AlertDescription>
      </Alert>
    );
  }
  const figures = balance.data;
  if (figures === null) return null;
  const short = typed !== null && typed > figures.available;
  const heading = `Saldo de ${sellerName} em ${harvestName}`;
  const rows = (
    <LabeledValueList>
      <LabeledValue label={SELLER_BALANCE_TEXTS.today} value={<span className="tabular-nums">{signedSacks(figures.balance)}</span>} />
      <LabeledValue label={SELLER_BALANCE_TEXTS.others} value={<span className="tabular-nums">{signedSacks(figures.open_to_deliver)}</span>} />
      <LabeledValue label={SELLER_BALANCE_TEXTS.free} value={<span className="tabular-nums">{signedSacks(figures.available)}</span>} />
    </LabeledValueList>
  );
  return (
    <section aria-label={heading} className="flex flex-col gap-3 rounded-md border p-4">
      <h3 className="text-sm font-medium">{heading}</h3>
      {short ? (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>{SELLER_BALANCE_TEXTS.warning(sellerName)}</AlertDescription>
        </Alert>
      ) : null}
      {rows}
      <p className="text-sm text-muted-foreground">{SELLER_BALANCE_TEXTS.advice}</p>
    </section>
  );
}
