"use client";

import { Info, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { parseAsString, useQueryState } from "nuqs";
import { useState, type ReactNode } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { LoadingState } from "@/components/shared/loading-state";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { SEE_REQUEST, type ExpensePreset } from "@/lib/expense-preset";

import { useProcurementSettings, usePurchaseRequest, type PurchaseRequest } from "../api/purchase-requests";
import { skippedApprovalFrom } from "../lib/approval";
import {
  chosenModel,
  expenseDescription,
  expenseLink,
  launchHref,
  noticeText,
  otherKind,
  purchaseText,
  suggestedKind,
  type ExpenseKind,
} from "../lib/expense";
import { quantityText } from "../lib/labels";
import { REQUESTS_PATH, requestHref } from "../lib/paths";
import { useExpenseRights } from "./request-expense";

const OTHER_FORM: Record<ExpenseKind, { text: string; button: string }> = {
  title: {
    text: "Este pedido é de um produto do estoque. Na conta a pagar ele não entra no estoque: use quando o produto não vai para lá, como a gasolina posta direto no carro. Se vai, como a gasolina do tanque da fazenda, lance a compra de insumos.",
    button: "Lançar a compra de insumos",
  },
  input_purchase: {
    text: "Este pedido não é de um produto do estoque. A compra de insumos coloca o item no estoque: use quando ele vai para lá, como a gasolina do tanque da fazenda. Se não vai, como a gasolina posta direto no carro, lance só a conta a pagar.",
    button: "Lançar como conta a pagar",
  },
};

type Render = (preset: ExpensePreset | null) => ReactNode;

function RequestNotice({ request, live, kind }: { request: PurchaseRequest; live: PurchaseRequest; kind: ExpenseKind }) {
  const rights = useExpenseRights();
  const other = otherKind(kind);
  return (
    <div className="mb-4 flex flex-col gap-4">
      {awaitsExpense(live) ? null : <Blocked request={live} />}
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertTitle>{`Despesa do pedido ${request.number}`}</AlertTitle>
        <AlertDescription>{noticeText(request)}</AlertDescription>
      </Alert>
      {suggestedKind(request) === kind ? null : (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>{OTHER_FORM[kind].text}</p>
            {rights[other] ? (
              <Button asChild variant="outline" className="text-foreground no-underline! max-md:w-full">
                <Link href={launchHref(other, request.id)}>{OTHER_FORM[kind].button}</Link>
              </Button>
            ) : null}
          </AlertDescription>
        </Alert>
      )}
    </div>
  );
}

function awaitsExpense(request: PurchaseRequest): boolean {
  return request.status === "bought" && request.pending_expense;
}

function purchaseKey(request: PurchaseRequest): string {
  return `${request.product_id ?? ""} ${chosenModel(request) ?? ""} ${purchaseText(request)}`;
}

function presetOf(
  request: PurchaseRequest,
  live: PurchaseRequest,
  kind: ExpenseKind,
  reread: () => Promise<unknown>,
  readable: boolean,
  approvalFrom: number | null,
): ExpensePreset {
  return {
    requestId: request.id,
    requestHref: requestHref(request.id),
    version: readable ? live.version : null,
    reread,
    notice: <RequestNotice request={request} live={live} kind={kind} />,
    description: expenseDescription(request),
    storeName: request.choice?.store_name ?? null,
    amount: request.choice?.amount ?? null,
    boughtOn: request.bought?.bought_on ?? "",
    productId: request.product_id,
    quantity: request.quantity,
    unit: request.unit,
    quantityText: quantityText(request),
    approvalFrom,
  };
}

function useCanUndoExpense(request: PurchaseRequest): boolean {
  const canUndo: Record<ExpenseKind, boolean> = { title: useCan("title:delete"), input_purchase: useCan("movement:create") };
  const kind = expenseLink(request)?.kind;
  return kind ? canUndo[kind] : canUndo.title && canUndo.input_purchase;
}

function Blocked({ request }: { request: PurchaseRequest }) {
  const canUndo = useCanUndoExpense(request);
  const recorded = request.status === "bought";
  return (
    <Alert variant={recorded ? "info" : "warning"} role="status">
      {recorded ? <Info aria-hidden="true" /> : <TriangleAlert aria-hidden="true" />}
      <AlertTitle>{recorded ? "Este pedido já tem despesa lançada" : "O pedido ainda não foi comprado"}</AlertTitle>
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>
          {recorded
            ? `Só pode haver uma despesa por pedido. Se ela foi lançada errado, ${
                canUndo ? "desfaça-a e lance de novo" : "peça a quem pode desfazê-la e lançar de novo"
              }.`
            : "Marque a compra no pedido antes de lançar a despesa."}
        </p>
        <Button asChild variant="outline" className="text-foreground no-underline!">
          <Link href={requestHref(request.id)}>{SEE_REQUEST}</Link>
        </Button>
      </AlertDescription>
    </Alert>
  );
}

function WithRequest({ id, kind, title, children }: { id: string; kind: ExpenseKind; title: string; children: Render }) {
  const request = usePurchaseRequest(id);
  const forbidden = isApiError(request.error) && request.error.status === 403;
  const refreshing = request.isFetching && !request.isFetchedAfterMount;
  const [opened, setOpened] = useState<PurchaseRequest | "without" | null>(null);
  const [kept, setKept] = useState<string | null>(null);
  const settings = useProcurementSettings({ enabled: request.data?.status === "bought" && !request.data.approval });
  if (opened === null && forbidden) setOpened("without");
  else if (opened === null && !refreshing && request.data && awaitsExpense(request.data)) setOpened(request.data);
  if (opened !== null && opened !== "without") {
    const live = request.data ?? opened;
    const changed = awaitsExpense(live) && purchaseKey(live) !== purchaseKey(opened);
    const approvalFrom = skippedApprovalFrom(settings.data, live);
    return children({
      ...presetOf(opened, live, kind, request.refetch, !forbidden, approvalFrom),
      change: changed
        ? {
            text: purchaseText(live),
            preset: presetOf(live, live, kind, request.refetch, !forbidden, approvalFrom),
            kept: kept === purchaseKey(live),
            take: () => setOpened(live),
            keep: () => setKept(purchaseKey(live)),
          }
        : null,
    });
  }
  if (opened === "without" || forbidden) return <WithoutRequest>{children(null)}</WithoutRequest>;
  if (isApiError(request.error) && request.error.status === 404) {
    return <NotFoundState listName="pedidos de compra" listHref={REQUESTS_PATH} />;
  }
  return (
    <div className="mx-auto w-full max-w-3xl">
      <PageHeader title={title} />
      {request.data && !awaitsExpense(request.data) ? (
        <Blocked request={request.data} />
      ) : request.error ? (
        <ErrorAlert message={errorMessage(request.error)} onRetry={() => void request.refetch()} />
      ) : (
        <LoadingState rows={5} />
      )}
    </div>
  );
}

function WithoutRequest({ children }: { children: ReactNode }) {
  return (
    <>
      <Alert variant="info" className="mx-auto mb-4 w-full max-w-3xl">
        <Info aria-hidden="true" />
        <AlertDescription>Você não tem permissão para ver o pedido, então o formulário abriu vazio.</AlertDescription>
      </Alert>
      {children}
    </>
  );
}

export function ExpenseFormGate(props: { kind: ExpenseKind; title: string; children: Render }) {
  const [id] = useQueryState("pedido", parseAsString);
  return <GateOf key={id} id={id} {...props} />;
}

function GateOf({ id, kind, title, children }: { id: string | null; kind: ExpenseKind; title: string; children: Render }) {
  const canReadNow = useCan("purchase_request:read");
  const [canRead] = useState(canReadNow);
  const canLaunch = useExpenseRights()[kind];
  if (!id || !canLaunch) return children(null);
  if (!canRead) return <WithoutRequest>{children(null)}</WithoutRequest>;
  return (
    <WithRequest id={id} kind={kind} title={title}>
      {children}
    </WithRequest>
  );
}
