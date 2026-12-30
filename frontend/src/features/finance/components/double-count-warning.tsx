import { useQuery } from "@tanstack/react-query";
import { TriangleAlert } from "lucide-react";

import { DateTime, Money } from "@/components/shared/formatted-values";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";

import { alikeInputPurchasesQueryOptions } from "../api/input-purchases";

export const DOUBLE_COUNT_TITLE = "Esta despesa pode contar duas vezes no custo do talhão";

function doubleCountText(total: number, listed: boolean): string {
  const counted = total === 1 ? "há 1 compra de insumo" : `há ${total} compras de insumo`;
  const found = listed ? counted : "há compra de insumo";
  return `Nos últimos 120 dias ${found} do mesmo fornecedor ou da mesma categoria. Se for o mesmo gasto, ele já entra no custo quando o produto é aplicado. Você pode registrar mesmo assim.`;
}

export function DoubleCountWarning({
  supplierId = null,
  categoryId,
}: {
  supplierId?: string | null;
  categoryId: string | null;
}) {
  const { data } = useQuery({
    ...alikeInputPurchasesQueryOptions(supplierId, categoryId),
    enabled: supplierId !== null || categoryId !== null,
  });
  if (!data || data.total === 0) return null;
  const more = data.total - data.purchases.length;
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertTitle>{DOUBLE_COUNT_TITLE}</AlertTitle>
      <AlertDescription>
        <p>{doubleCountText(data.total, data.purchases.length > 0)}</p>
        {data.purchases.length > 0 ? (
          <ul aria-label="Compras de insumos parecidas" className="list-disc pl-5">
            {data.purchases.map((purchase) => (
              <li key={purchase.id} className="wrap-anywhere">
                <DateTime value={purchase.purchased_on} format="date" />
                {` · ${[purchase.supplier_name, purchase.category_name].filter(Boolean).join(" · ")} · `}
                <Money value={purchase.total} />
              </li>
            ))}
            {more > 0 ? <li>{`e mais ${more}`}</li> : null}
          </ul>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}
