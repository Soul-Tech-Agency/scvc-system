"use client";

import { Info, TriangleAlert } from "lucide-react";

import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";

import { useTaskRequests } from "../api/purchase-requests";
import { isRequestOpen } from "../lib/labels";

export const UNKNOWN_TEXT = "Não foi possível saber se esta tarefa tem pedido de compra aberto.";
export const CHECKING_TEXT = "Verificando se esta tarefa tem pedido de compra aberto…";

export function TaskPurchaseNotice({ taskId, responsible }: { taskId: string; responsible: boolean }) {
  const canRead = useCan("purchase_request:read") || responsible;
  const list = useTaskRequests(taskId, canRead);
  const open = list.requests?.filter((request) => isRequestOpen(request.status)) ?? [];
  if (list.requests && open.length === 0) return null;
  const checking = canRead && list.isFetching && !list.requests;
  const unknown = !list.requests && !checking;
  return (
    <Alert variant={unknown ? "warning" : "info"} role="status">
      {unknown ? <TriangleAlert aria-hidden="true" /> : <Info aria-hidden="true" />}
      <AlertDescription className="flex flex-col items-start gap-2">
        {open.map((request) => (
          <p key={request.id}>{`O pedido de compra ${request.number} continua aberto em Compras.`}</p>
        ))}
        {checking ? <p>{CHECKING_TEXT}</p> : null}
        {unknown ? <p>{UNKNOWN_TEXT}</p> : null}
        {unknown && canRead ? (
          <Button type="button" variant="outline" size="sm" className="text-foreground max-sm:h-11" onClick={() => void list.refetch()}>
            Tentar de novo
          </Button>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}
