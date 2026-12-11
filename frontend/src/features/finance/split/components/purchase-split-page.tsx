"use client";

import { useQueryClient } from "@tanstack/react-query";
import Link from "next/link";
import { useState } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb, type BreadcrumbStep } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { formatDateTime } from "@/lib/formatters";

import { isForbidden, isNotFound } from "../../lib/page-errors";
import { COMMERCIAL_PATHS, newContractPath, ticketPath } from "../../lib/paths";
import { splitKeys } from "../api/keys";
import { usePurchaseSplit } from "../api/split-api";
import type { PurchaseSplitView } from "../api/types";
import { freeWeightLine } from "../lib/purchase-split";
import { kgText } from "../lib/split-lines";
import { SPLIT_TEXTS } from "../lib/texts";
import { PurchaseSplitEditor } from "./purchase-split-editor";

export const PURCHASE_SPLIT_PAGE_TEXTS = {
  title: "Dividir a entrega entre contratos",
  crumb: "Dividir entre contratos",
  purchases: "Compras",
  notPurchasable: "Este ticket não pode receber compras: precisa ser uma entrada de produtor lançada no estoque.",
  backToTicket: "Voltar para o ticket",
  allBought: "Este ticket já foi todo comprado. Não há peso livre para dividir.",
  seePurchases: "Ver as compras do ticket",
  newContract: "Cadastrar contrato",
};

export function exceedText(grams: number): string {
  return `As compras deste ticket passam do peso dele em ${kgText(grams)}.`;
}

export function noContractText(producer: string, harvest: string): string {
  return `${producer} não tem contrato de compra aberto para a safra ${harvest}. Escolha «Pela lousa do dia» ou deixe o peso em depósito.`;
}

export function ticketPurchasesPath(ticketId: string): string {
  return `${COMMERCIAL_PATHS.purchases}?ticket=${ticketId}&periodo=todos`;
}

export function purchaseSplitPath(ticketId: string): string {
  return `/comercial/compras/dividir?ticket=${ticketId}`;
}

function describe(view: PurchaseSplitView): string {
  const ticket = view.ticket;
  return [
    `Ticket ${ticket.scale_code}`,
    ticket.producer_name,
    ticket.product_name,
    ticket.harvest_name,
    `2ª pesagem ${formatDateTime(ticket.second_weighing_at)}`,
  ]
    .filter(Boolean)
    .join(" · ");
}

function Skeletons() {
  return (
    <div className="flex flex-col gap-3" aria-hidden="true">
      <Skeleton className="h-6 w-2/3" />
      <Skeleton className="h-16 w-full" />
      <Skeleton className="h-12 w-full" />
      <Skeleton className="h-12 w-full" />
    </div>
  );
}

function Loaded({ view, back, onReload, onRedo }: { view: PurchaseSplitView; back: string; onReload: () => void; onRedo: () => Promise<PurchaseSplitView | null> }) {
  const canCreateContract = useCan("contract:create");
  const excess = view.in_deposit_quantity < 0 ? -view.in_deposit_quantity : 0;
  const ticket = view.ticket;
  return (
    <>
      {ticket.ticket_alert === "ticket_reverted" ? (
        <Alert variant="warning" role="status">
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>{SPLIT_TEXTS.ticketRevertedLine}</p>
            <TextLink href={ticketPath(ticket.id)}>{PURCHASE_SPLIT_PAGE_TEXTS.backToTicket}</TextLink>
          </AlertDescription>
        </Alert>
      ) : null}
      {excess > 0 ? (
        <Alert variant="warning" role="status">
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>{exceedText(excess)}</p>
            <TextLink href={ticketPurchasesPath(ticket.id)}>{PURCHASE_SPLIT_PAGE_TEXTS.seePurchases}</TextLink>
          </AlertDescription>
        </Alert>
      ) : null}
      {view.in_deposit_quantity === 0 ? (
        <Alert variant="info" role="status">
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>{PURCHASE_SPLIT_PAGE_TEXTS.allBought}</p>
            <TextLink href={ticketPurchasesPath(ticket.id)}>{PURCHASE_SPLIT_PAGE_TEXTS.seePurchases}</TextLink>
          </AlertDescription>
        </Alert>
      ) : null}
      {view.candidates.length === 0 ? (
        <Alert variant="info" role="status">
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>{noContractText(ticket.producer_name ?? "", ticket.harvest_name ?? "")}</p>
            {canCreateContract ? (
              <Button asChild variant="outline" size="sm" className="text-foreground">
                <Link href={newContractPath({ kind: "purchase", product: ticket.product_id, harvest: ticket.harvest_id ?? undefined })}>
                  {PURCHASE_SPLIT_PAGE_TEXTS.newContract}
                </Link>
              </Button>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
      <PurchaseSplitEditor view={view} back={back} onReload={onReload} onRedo={onRedo} />
    </>
  );
}

function Loader({ ticketId, back }: { ticketId: string; back: string }) {
  const queryClient = useQueryClient();
  const canReadTickets = useCan("ticket:read");
  const [reloads, setReloads] = useState(0);
  const view = usePurchaseSplit(ticketId);
  const data = view.data;
  const trail: [BreadcrumbStep, ...BreadcrumbStep[]] =
    data && canReadTickets
      ? [{ label: `Ticket ${data.ticket.scale_code}`, href: ticketPath(ticketId) }]
      : [{ label: PURCHASE_SPLIT_PAGE_TEXTS.purchases, href: COMMERCIAL_PATHS.purchases }];
  const header = (
    <PageHeader
      className="pb-0"
      title={PURCHASE_SPLIT_PAGE_TEXTS.title}
      breadcrumb={<PageBreadcrumb trail={trail} current={PURCHASE_SPLIT_PAGE_TEXTS.crumb} />}
      description={
        data ? (
          <span className="flex flex-col gap-1">
            <span className="wrap-anywhere">{describe(data)}</span>
            <span className="tabular-nums text-foreground">
              {freeWeightLine(data.ticket.final_weight, data.purchased_quantity, data.in_deposit_quantity)}
            </span>
          </span>
        ) : undefined
      }
    />
  );
  const shell = (body: React.ReactNode) => (
    <div className="mx-auto flex w-full max-w-4xl flex-col gap-6">
      <DocumentTitle title={PURCHASE_SPLIT_PAGE_TEXTS.title} />
      {header}
      {body}
    </div>
  );
  if (view.isPending) return shell(<Skeletons />);
  if (isForbidden(view.error)) return <ForbiddenState />;
  if (isNotFound(view.error)) return <NotFoundState listName="compras" listHref={COMMERCIAL_PATHS.purchases} />;
  if (isApiError(view.error) && view.error.code === "ticket_not_purchasable") {
    return shell(
      <Alert variant="destructive" role="alert">
        <AlertDescription className="flex flex-col items-start gap-2">
          <p>{PURCHASE_SPLIT_PAGE_TEXTS.notPurchasable}</p>
          <TextLink href={ticketPath(ticketId)}>{PURCHASE_SPLIT_PAGE_TEXTS.backToTicket}</TextLink>
        </AlertDescription>
      </Alert>,
    );
  }
  if (!data) return shell(<ErrorAlert message={errorMessage(view.error)} onRetry={() => void view.refetch()} />);
  return shell(
    <Loaded
      key={reloads}
      view={data}
      back={back}
      onReload={() => {
        void queryClient.refetchQueries({ queryKey: splitKeys.purchaseSplit(ticketId) }).then(() => setReloads((count) => count + 1));
      }}
      onRedo={async () => (await view.refetch()).data ?? null}
    />,
  );
}

export function PurchaseSplitPage({ ticketId, back = null }: { ticketId: string | null; back?: string | null }) {
  const canCreate = useCan("purchase:create");
  const canRead = useCan("purchase:read");
  if (!canCreate || !canRead) return <ForbiddenState />;
  if (!ticketId) return <NotFoundState listName="compras" listHref={COMMERCIAL_PATHS.purchases} />;
  const backPath = back && back.startsWith("/") && !back.startsWith("//") ? back : ticketPath(ticketId);
  return (
    <GrainMerchantOnly>
      <Loader ticketId={ticketId} back={backPath} />
    </GrainMerchantOnly>
  );
}
