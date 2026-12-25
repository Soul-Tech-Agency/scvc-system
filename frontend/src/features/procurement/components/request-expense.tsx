"use client";

import { FilePlus2, TriangleAlert } from "lucide-react";
import Link from "next/link";

import { StillWaitingNotice } from "@/components/shared/still-waiting-notice";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { useCan } from "@/lib/account/active-company-context";
import { formatMoney } from "@/lib/formatters";

import type { PurchaseRequest } from "../api/purchase-requests";
import {
  OTHER_KIND_LABEL,
  boughtText,
  expenseLink,
  expenseState,
  launchHref,
  launchKind,
  otherKind,
  type ExpenseRights,
} from "../lib/expense";

export function useExpenseRights(): ExpenseRights {
  return { title: useCan("title:create"), input_purchase: useCan("input_purchase:create") };
}

export function ExpenseLine({ request }: { request: PurchaseRequest }) {
  const canReadTitle = useCan("title:read");
  const canReadPurchase = useCan("input_purchase:read");
  const link = expenseLink(request);
  const canOpen = link?.kind === "title" ? canReadTitle : canReadPurchase;
  return (
    <div className="flex flex-col items-start gap-1">
      <p className="tabular-nums wrap-anywhere">
        {[expenseState(request) ?? "Despesa lançada.", expenseState(request) ? boughtText(request) : null].filter(Boolean).join(" · ")}
      </p>
      {link && canOpen ? <TextLink href={link.href}>{link.label}</TextLink> : null}
    </div>
  );
}

function pendingLines(request: PurchaseRequest): string[] {
  if (request.expense?.recorded === false) {
    return ["A conta a pagar foi removida, ou a compra de insumos foi cancelada. O pedido voltou a faltar lançar."];
  }
  return [
    request.choice
      ? `A compra de ${formatMoney(request.choice.amount)} ainda não virou despesa no financeiro.`
      : "A compra ainda não virou despesa no financeiro.",
    request.product_id
      ? "O produto pode entrar no estoque, como a gasolina do tanque da fazenda: lance a compra de insumos. Se não entra, como a gasolina posta direto no carro, lance só a conta a pagar."
      : "Lance a conta a pagar. Se o item entra no estoque, como a gasolina do tanque da fazenda, lance a compra de insumos.",
  ];
}

export function RequestExpense({
  request,
  waiting,
  timedOut,
  onRefresh,
}: {
  request: PurchaseRequest;
  waiting: boolean;
  timedOut: boolean;
  onRefresh: () => void;
}) {
  const rights = useExpenseRights();
  if (request.status !== "bought" && !request.expense) return null;
  if (waiting && request.pending_expense) {
    return (
      <Alert variant="info" role="status">
        <Spinner aria-hidden="true" />
        <AlertTitle>
          <h2 className="text-base font-semibold">Despesa lançada</h2>
        </AlertTitle>
        <AlertDescription>
          {timedOut ? <StillWaitingNotice who="O financeiro" onRefresh={onRefresh} /> : <p>Estamos atualizando o pedido.</p>}
        </AlertDescription>
      </Alert>
    );
  }
  if (!request.pending_expense && request.expense?.recorded !== false) {
    return (
      <section aria-labelledby="request-expense" className="flex flex-col gap-2">
        <h2 id="request-expense" tabIndex={-1} className="text-lg font-semibold focus-visible:outline-none">
          A despesa
        </h2>
        <ExpenseLine request={request} />
      </section>
    );
  }
  const kind = launchKind(request, rights);
  if (!kind) return null;
  const other = otherKind(kind);
  const undone = request.expense?.recorded === false;
  return (
    <Alert variant="warning">
      {undone ? <TriangleAlert aria-hidden="true" /> : <FilePlus2 aria-hidden="true" />}
      <AlertTitle>
        <h2 className="text-base font-semibold">{undone ? "Despesa desfeita" : "Falta lançar"}</h2>
      </AlertTitle>
      <AlertDescription className="flex flex-col gap-3">
        <div className="flex flex-col gap-1 text-foreground">
          {pendingLines(request).map((line) => (
            <p key={line}>{line}</p>
          ))}
        </div>
        <div className="flex flex-wrap gap-2 max-md:flex-col">
          <Button asChild className="no-underline! hover:text-primary-foreground! max-md:h-11">
            <Link href={launchHref(kind, request.id)}>Lançar despesa</Link>
          </Button>
          {rights[other] ? (
            <Button asChild variant="link" className="max-md:h-11">
              <Link href={launchHref(other, request.id)}>{OTHER_KIND_LABEL[other]}</Link>
            </Button>
          ) : null}
        </div>
      </AlertDescription>
    </Alert>
  );
}
