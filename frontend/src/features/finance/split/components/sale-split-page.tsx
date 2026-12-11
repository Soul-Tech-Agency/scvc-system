"use client";

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb, type BreadcrumbStep } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";

import { saleKeys } from "../../api/keys";
import { saleQueryOptions } from "../../api/sales";
import { SalePriceDialog } from "../../components/sale-price-dialog";
import { buyerName, operationTitle } from "../../lib/commercial";
import { contractShortName } from "../../lib/contracts";
import { isForbidden, isNotFound } from "../../lib/page-errors";
import { COMMERCIAL_PATHS, contractPath, salePath } from "../../lib/paths";
import { splitKeys } from "../api/keys";
import { splitSaleOf } from "../api/readers";
import { useAllocationSuggestion } from "../api/split-api";
import type { SplitSale } from "../api/types";
import { lockOf, sacasNotedContracts, ticketNoteOf } from "../lib/sale-split";
import { kgScText } from "../lib/split-lines";
import { SaleSplitEditor } from "./sale-split-editor";

export const SALE_SPLIT_PAGE_TEXTS = {
  title: "Dividir a venda entre contratos",
  fromContract: "Dividir ticket",
  crumb: "Dividir entre contratos",
  sales: "Vendas",
  contracts: "Contratos",
  manual: "Saída manual",
  noBuyer: "Defina o comprador antes de dividir: só entram contratos do comprador da venda.",
  defineBuyer: "Definir comprador e preço",
  transfer: "Venda para produtor pela lousa não vai para contrato.",
  back: "Voltar para a venda",
  settlement: "Esta venda já tem recebimento. Estorne as baixas para mudar a divisão.",
};

export function finishedText(status: string): string {
  return `Esta venda foi ${status === "canceled" ? "cancelada" : "desfeita"}: a divisão não muda mais.`;
}

export function ticketNoteText(number: string | null): string {
  return `Esta venda tem a nota ${number ?? ""} (por ticket). A divisão só muda como correção, com o motivo, e sem mudar o valor total nem as parcelas da nota.`;
}

export function sacasNoteText(contracts: readonly string[]): string {
  return `As partes com nota não mudam: ${contracts.join(", ")}. As outras partes mudam normalmente.`;
}

export function weightLine(grams: number): string {
  return `Peso do ticket ${kgScText(grams)}`;
}

function describe(sale: SplitSale): string {
  const origin = sale.ticket_scale_code ? `Ticket ${sale.ticket_scale_code}` : SALE_SPLIT_PAGE_TEXTS.manual;
  return [origin, buyerName(sale), sale.harvest_name, formatCalendarDate(sale.sold_on)].filter(Boolean).join(" · ");
}

function Notice({ variant, text, children }: { variant: "warning" | "info"; text: string; children?: React.ReactNode }) {
  return (
    <Alert variant={variant} role="status">
      <AlertDescription className="flex flex-col items-start gap-2">
        <p>{text}</p>
        {children}
      </AlertDescription>
    </Alert>
  );
}

function SplitSkeleton() {
  return (
    <div className="flex flex-col gap-3" aria-hidden="true">
      <Skeleton className="h-16 w-full" />
      <Skeleton className="h-12 w-full" />
      <Skeleton className="h-12 w-full" />
      <Skeleton className="h-12 w-full" />
    </div>
  );
}

function Loaded({ sale, contractId, back }: { sale: SplitSale; contractId: string | null; back: string }) {
  const queryClient = useQueryClient();
  const [reloads, setReloads] = useState(0);
  const [defining, setDefining] = useState(false);
  const closed = sale.status === "canceled" || sale.status === "reverted";
  const transfer = sale.movement_kind === "transfer";
  const active = !closed && !transfer;
  const suggestion = useAllocationSuggestion(sale.id, { enabled: active && sale.buyer_id !== null });
  const candidates = suggestion.data?.candidates ?? [];
  const contract = contractId ? candidates.find((candidate) => candidate.contract_id === contractId) : null;
  const productTitle = operationTitle("Venda", sale.product_name);
  const title = contractId ? SALE_SPLIT_PAGE_TEXTS.fromContract : SALE_SPLIT_PAGE_TEXTS.title;
  const trail: [BreadcrumbStep, ...BreadcrumbStep[]] =
    contractId !== null
      ? [
          { label: SALE_SPLIT_PAGE_TEXTS.contracts, href: COMMERCIAL_PATHS.contracts },
          { label: contract ? contractShortName(contract) : SALE_SPLIT_PAGE_TEXTS.contracts, href: contractPath(contractId) },
        ]
      : [
          { label: SALE_SPLIT_PAGE_TEXTS.sales, href: COMMERCIAL_PATHS.sales },
          { label: productTitle, href: salePath(sale.id) },
        ];
  const ticketNote = ticketNoteOf(sale);
  const sacas = sacasNotedContracts(sale);
  const settled = sale.allocations.some((allocation) => lockOf(allocation) === "settlement");

  const reload = () => {
    void Promise.all([
      queryClient.refetchQueries({ queryKey: saleKeys.detail(sale.id) }),
      queryClient.refetchQueries({ queryKey: splitKeys.suggestion(sale.id) }),
    ]).then(() => setReloads((count) => count + 1));
  };

  const backLink = (
    <TextLink href={salePath(sale.id)} className="text-foreground">
      {SALE_SPLIT_PAGE_TEXTS.back}
    </TextLink>
  );

  return (
    <div className="mx-auto flex w-full max-w-4xl flex-col gap-6">
      <DocumentTitle title={title} />
      <PageHeader
        className="pb-0"
        title={SALE_SPLIT_PAGE_TEXTS.title}
        description={
          <span className="flex flex-col gap-1">
            <span className="wrap-anywhere">{describe(sale)}</span>
            <span className="tabular-nums text-foreground">{weightLine(sale.quantity)}</span>
          </span>
        }
        breadcrumb={<PageBreadcrumb trail={trail} current={contractId ? SALE_SPLIT_PAGE_TEXTS.fromContract : SALE_SPLIT_PAGE_TEXTS.crumb} />}
      />
      {transfer ? <Notice variant="info" text={SALE_SPLIT_PAGE_TEXTS.transfer}>{backLink}</Notice> : null}
      {!transfer && closed ? <Notice variant="info" text={finishedText(sale.status)}>{backLink}</Notice> : null}
      {active && sale.buyer_id === null ? (
        <Notice variant="warning" text={SALE_SPLIT_PAGE_TEXTS.noBuyer}>
          <Button type="button" variant="outline" className="text-foreground" onClick={() => setDefining(true)}>
            {SALE_SPLIT_PAGE_TEXTS.defineBuyer}
          </Button>
        </Notice>
      ) : null}
      {active && ticketNote ? <Notice variant="warning" text={ticketNoteText(ticketNote.number)} /> : null}
      {active && !ticketNote && sacas.length > 0 ? <Notice variant="warning" text={sacasNoteText(sacas)} /> : null}
      {active && settled ? <Notice variant="info" text={SALE_SPLIT_PAGE_TEXTS.settlement} /> : null}
      {active ? (
        sale.buyer_id !== null && suggestion.isPending ? (
          <SplitSkeleton />
        ) : (
          <SaleSplitEditor
            key={`${sale.version}-${reloads}`}
            sale={sale}
            suggestion={suggestion.data ?? null}
            suggestionFailed={suggestion.isError}
            origin={{ contractId, back }}
            onReload={reload}
            onRetrySuggestion={async () => (await suggestion.refetch()).data ?? null}
          />
        )
      ) : null}
      <SalePriceDialog open={defining} onOpenChange={setDefining} sale={sale} onDone={() => setDefining(false)} />
    </div>
  );
}

function Loader({ id, contractId, back }: { id: string; contractId: string | null; back: string }) {
  const sale = useQuery(saleQueryOptions(id));
  const breadcrumb = (
    <PageBreadcrumb trail={[{ label: SALE_SPLIT_PAGE_TEXTS.sales, href: COMMERCIAL_PATHS.sales }]} current={SALE_SPLIT_PAGE_TEXTS.crumb} />
  );
  if (sale.isPending) {
    return (
      <div className="mx-auto flex w-full max-w-4xl flex-col gap-6">
        <PageHeader className="pb-0" title={SALE_SPLIT_PAGE_TEXTS.title} breadcrumb={breadcrumb} />
        <SplitSkeleton />
      </div>
    );
  }
  if (isForbidden(sale.error)) return <ForbiddenState />;
  if (isNotFound(sale.error)) return <NotFoundState listName="vendas" listHref={COMMERCIAL_PATHS.sales} />;
  if (!sale.data) {
    return (
      <div className="mx-auto w-full max-w-4xl">
        <PageHeader title={SALE_SPLIT_PAGE_TEXTS.title} breadcrumb={breadcrumb} />
        <ErrorAlert message={errorMessage(sale.error)} onRetry={() => void sale.refetch()} />
      </div>
    );
  }
  return <Loaded sale={splitSaleOf(sale.data)} contractId={contractId} back={back} />;
}

export function SaleSplitPage({ id, contractId = null, back = null }: { id: string; contractId?: string | null; back?: string | null }) {
  const canUpdate = useCan("sale:update");
  const canRead = useCan("sale:read");
  if (!canUpdate || !canRead) return <ForbiddenState />;
  const backPath = back === "contrato" && contractId ? contractPath(contractId) : salePath(id);
  return <Loader id={id} contractId={contractId} back={backPath} />;
}
