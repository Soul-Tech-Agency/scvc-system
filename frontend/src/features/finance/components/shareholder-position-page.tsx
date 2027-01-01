"use client";

import { Download, Info, Printer, RefreshCw, SearchX, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useRef, useState, type ReactNode } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Money } from "@/components/shared/formatted-values";
import { NotAvailableState } from "@/components/shared/not-available-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { saveBlob } from "@/lib/files";
import { formatDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { onlyWhileShown } from "@/lib/only-while-shown";
import { usePageError } from "@/lib/page-hold";
import { cn } from "@/lib/utils";

import {
  useShareholderAccess,
  useShareholderPosition,
  type ShareholderGrainDebtLine,
  type ShareholderPaidBillLine,
  type ShareholderPosition,
} from "../api/shareholder-positions";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { positionCsv, positionCsvFileName } from "../lib/shareholder-csv";
import { SHAREHOLDER_TEXTS, partnerNameOf } from "../lib/shareholder-texts";
import { ReferencePriceDialog, UnmarkBillDialog, type UnmarkTarget } from "./shareholder-dialogs";
import { netFigureText } from "./shareholder-net";
import {
  AdvancesList,
  CompanyOwesTable,
  FarmsSection,
  GrainDebtList,
  HEADING_FOCUS,
  NotChargedList,
  OpenReceivablesTable,
  PaidBillsTable,
  PositionSection,
  ReturnsSection,
  TruncatedNotice,
  grainLineKey,
} from "./shareholder-position-sections";

const t = SHAREHOLDER_TEXTS;
const PARTNERS_TRAIL = [{ label: "Parceiros", href: "/parceiros" }] as const;
const LIST_TRAIL = [{ label: t.listTitle, href: t.listPath }] as const;

function useTrail() {
  return useCan("partner:read") ? PARTNERS_TRAIL : LIST_TRAIL;
}

const PRINT_CSS = `@page { size: A4 portrait; margin: 15mm; }
@media print {
  [data-shareholder-position] { font-size: 10pt; color-scheme: light; }
  [data-shareholder-position] tr { break-inside: avoid; }
  [data-shareholder-position] thead { display: table-header-group; }
}`;

function NetFigure({
  position,
  canSetPrice,
  onSetPrice,
}: {
  position: ShareholderPosition;
  canSetPrice: boolean;
  onSetPrice: () => void;
}) {
  const missing = position.net.grain_value_missing;
  const label = missing ? t.netMissing : t.net;
  const products = [
    ...new Set(
      position.shareholder_owes.grain_debts.items
        .filter((line) => line.reference_price === null)
        .map((line) => line.product_name ?? ""),
    ),
  ].filter((name) => name !== "");
  return (
    <section aria-labelledby="saldo" className="flex flex-col gap-2 break-inside-avoid">
      <p id="saldo" className="text-sm font-medium text-muted-foreground">
        {label}
      </p>
      <p className="text-3xl font-semibold tabular-nums wrap-anywhere">
        {netFigureText(position.net.amount, position.partner_name)}
      </p>
      <p className="flex flex-col text-sm text-muted-foreground sm:flex-row sm:flex-wrap sm:gap-x-1">
        <span>
          {t.companyOwes} <Money value={position.company_owes.total} />
        </span>
        <span>
          {"− o sócio deve "}
          <Money value={position.shareholder_owes.total} />
        </span>
      </p>
      {missing ? (
        <Alert variant="warning" className="print:hidden">
          <TriangleAlert aria-hidden="true" />
          <AlertTitle>{t.missingTitle}</AlertTitle>
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>{`O saldo não conta o grão de ${products.join(", ")}. Defina o preço para incluir o valor dele.`}</p>
            {canSetPrice ? (
              <Button type="button" size="sm" className="max-sm:h-11" onClick={onSetPrice}>
                {t.setPrice}
              </Button>
            ) : (
              <p>{t.askOwner}</p>
            )}
          </AlertDescription>
        </Alert>
      ) : null}
    </section>
  );
}

function ExportActions({ position }: { position: ShareholderPosition }) {
  const [pending, setPending] = useState(false);
  const [status, setStatus] = useState("");
  const download = () => {
    setPending(true);
    setStatus("");
    try {
      saveBlob(new Blob([positionCsv(position)], { type: "text/csv;charset=utf-8" }), positionCsvFileName(position));
      setStatus(t.csvDone);
    } catch {
      notify.error(t.csvError);
    } finally {
      setPending(false);
    }
  };
  return (
    <div className="flex flex-col gap-2 print:hidden">
      <div className="flex flex-col gap-2 sm:flex-row sm:flex-wrap">
        <Button type="button" variant="outline" disabled={pending} className="max-sm:w-full" onClick={download}>
          <Download aria-hidden="true" data-icon="inline-start" />
          {pending ? t.csvPending : t.csv}
        </Button>
        <Button type="button" variant="outline" className="max-sm:w-full" onClick={() => window.print()}>
          <Printer aria-hidden="true" data-icon="inline-start" />
          {t.print}
        </Button>
      </div>
      <p className="text-sm text-muted-foreground">{t.printHelp}</p>
      <p role="status" className="sr-only">
        {status}
      </p>
    </div>
  );
}

function RefreshButton({ fetching, onRefresh }: { fetching: boolean; onRefresh: () => void }) {
  return (
    <Button
      type="button"
      variant="ghost"
      aria-label={fetching ? undefined : t.refreshName}
      disabled={fetching}
      className="print:hidden"
      onClick={onRefresh}
    >
      {fetching ? <Spinner aria-hidden="true" /> : <RefreshCw aria-hidden="true" data-icon="inline-start" />}
      {fetching ? t.refreshing : t.refresh}
    </Button>
  );
}

function PositionView({
  nav,
  position,
  fetching,
  error,
  onRefresh,
}: {
  nav?: ReactNode;
  position: ShareholderPosition;
  fetching: boolean;
  error: unknown;
  onRefresh: () => Promise<{ isError: boolean; error: unknown }>;
}) {
  const access = useShareholderAccess();
  const trail = useTrail();
  const companyName = useActiveCompany()?.company.name ?? "";
  const name = partnerNameOf(position.partner_name);
  const title = `Posição de ${name}`;
  const asOf = formatDate(position.as_of);
  const owes = position.shareholder_owes;
  const paidHeading = useRef<HTMLHeadingElement>(null);
  const unmarked = useRef(false);
  const [pricing, setPricing] = useState<ShareholderGrainDebtLine | null>(null);
  const [unmarking, setUnmarking] = useState<UnmarkTarget | null>(null);
  const [refreshStatus, setRefreshStatus] = useState("");

  const refresh = async () => {
    setRefreshStatus("");
    const result = await onRefresh();
    setRefreshStatus(result.isError ? "" : t.refreshed);
  };

  const focusFirstMissing = () => {
    const first = owes.grain_debts.items.find((line) => line.reference_price === null);
    if (!first) return;
    const button = document.querySelector<HTMLElement>(`[data-grain-line="${grainLineKey(first)}"]`);
    button?.scrollIntoView({ block: "center" });
    button?.focus();
  };

  const openUnmark = (line: ShareholderPaidBillLine) =>
    setUnmarking({
      markId: line.mark_id,
      titleId: line.title_id,
      description: line.description,
      amount: line.paid_amount,
      partnerName: position.partner_name,
    });

  return (
    <div data-shareholder-position="" className="flex flex-col gap-8">
      <style ref={onlyWhileShown}>{PRINT_CSS}</style>
      <DocumentTitle title={title} />
      <p className="hidden print:block">{`${title} em ${asOf} · ${companyName}`}</p>
      <PageHeader
        className="pb-0"
        title={title}
        breadcrumb={
          <div className="print:hidden">
            <PageBreadcrumb trail={trail} current={name} />
          </div>
        }
        description={
          <span className="flex flex-wrap items-center gap-x-3 gap-y-1">
            <span>{`Posição em ${asOf}`}</span>
            <RefreshButton fetching={fetching} onRefresh={() => void refresh()} />
          </span>
        }
        actions={<ExportActions position={position} />}
      />
      {nav}
      <p role="status" className="sr-only">
        {refreshStatus}
      </p>
      {error && !fetching ? (
        <ErrorAlert message={errorMessage(error)} onRetry={() => void refresh()} className="print:hidden" />
      ) : null}
      <Alert variant="info" className="print:hidden">
        <Info aria-hidden="true" />
        <AlertDescription>{t.notice}</AlertDescription>
      </Alert>
      <p className="hidden font-medium print:block">{t.notice}</p>
      <div
        aria-busy={fetching || undefined}
        className={cn("flex flex-col gap-8", fetching && "opacity-60")}
      >
        <NetFigure position={position} canSetPrice={access.canSetPrice} onSetPrice={focusFirstMissing} />
        <Separator />
        <PositionSection id="cerealista-deve" heading={t.companyOwesHeading} level={2} total={position.company_owes.total}>
          <TruncatedNotice
            show={position.company_owes.open_payables_truncated}
            link={access.canReadTitles ? { href: t.payablesPath, label: t.seeAllPayables } : null}
          />
          <CompanyOwesTable
            lines={position.company_owes.open_payables}
            total={position.company_owes.total - (position.company_owes.to_return?.total ?? 0)}
            truncated={position.company_owes.open_payables_truncated}
            canReadTitles={access.canReadTitles}
          />
          <p className="text-sm text-muted-foreground">{t.companyOwesFootnote}</p>
          <ReturnsSection
            id="devolver-ao-socio"
            heading={t.returnsToHimHeading}
            returns={position.company_owes.to_return}
            titlesPath={access.canReadTitles ? t.receivablesPath : null}
          />
        </PositionSection>
        <Separator />
        <PositionSection id="socio-deve" heading={t.shareholderOwesHeading} level={2} total={owes.total}>
          <div className="flex flex-col gap-8">
            <PositionSection
              id="contas-pagas"
              heading={t.paidBillsHeading}
              level={3}
              total={owes.paid_bills.total}
              headingRef={paidHeading}
            >
              <TruncatedNotice
                show={owes.paid_bills.truncated}
                link={access.canReadTitles ? { href: t.payablesPath, label: t.seeAllPayables } : null}
              />
              <PaidBillsTable
                lines={owes.paid_bills.items}
                total={owes.paid_bills.total}
                truncated={owes.paid_bills.truncated}
                canReadTitles={access.canReadTitles}
                canMark={access.canMark}
                onUnmark={openUnmark}
              />
            </PositionSection>
            <PositionSection
              id="contas-a-receber"
              heading={t.receivablesHeading}
              level={3}
              total={owes.open_receivables.total}
            >
              <TruncatedNotice
                show={owes.open_receivables.truncated}
                link={access.canReadTitles ? { href: t.receivablesPath, label: t.seeAllReceivables } : null}
              />
              <OpenReceivablesTable
                lines={owes.open_receivables.items}
                total={owes.open_receivables.total}
                truncated={owes.open_receivables.truncated}
                canReadTitles={access.canReadTitles}
              />
              <p className="text-sm text-muted-foreground">{t.receivablesFootnote}</p>
            </PositionSection>
            <PositionSection id="grao-devido" heading={t.grainHeading} level={3} total={owes.grain_debts.total_value}>
              <TruncatedNotice show={owes.grain_debts.truncated} />
              <GrainDebtList
                lines={owes.grain_debts.items}
                canSetPrice={access.canSetPrice}
                onSetPrice={setPricing}
              />
              <p className="text-sm text-muted-foreground">{t.grainFootnote}</p>
            </PositionSection>
            {owes.advances && owes.advances.total > 0 ? (
              <PositionSection id="adiantamentos" heading={t.advancesHeading} level={3} total={owes.advances.total}>
                <TruncatedNotice show={owes.advances.truncated} />
                <AdvancesList lines={owes.advances.items} />
                <p className="text-sm text-muted-foreground">{t.advancesFootnote}</p>
              </PositionSection>
            ) : null}
            <ReturnsSection
              id="socio-devolve"
              heading={t.returnsFromHimHeading}
              returns={owes.to_return}
              titlesPath={access.canReadTitles ? t.payablesPath : null}
            />
          </div>
        </PositionSection>
        <FarmsSection
          debts={position.farm_debts ?? []}
          notLinked={position.farms_not_linked ?? []}
          canChoose={access.isOwner}
        />
        {position.not_charged.length > 0 ? (
          <>
            <Separator />
            <section aria-labelledby="nao-cobrado" className="flex flex-col gap-3">
              <h2 id="nao-cobrado" className={`text-lg font-semibold ${HEADING_FOCUS}`}>
                {t.notChargedHeading}
              </h2>
              <TruncatedNotice show={position.not_charged_truncated} />
              <NotChargedList lines={position.not_charged} />
            </section>
          </>
        ) : null}
      </div>
      <ReferencePriceDialog
        open={pricing !== null}
        onOpenChange={(open) => {
          if (!open) setPricing(null);
        }}
        partnerId={position.partner_id}
        partnerName={position.partner_name}
        line={
          owes.grain_debts.items.find(
            (line) => line.product_id === pricing?.product_id && line.harvest_id === pricing.harvest_id,
          ) ?? pricing
        }
        lines={pricing ? owes.grain_debts.items.filter((line) => line.product_id === pricing.product_id) : []}
      />
      <UnmarkBillDialog
        target={unmarking}
        onOpenChange={(open) => {
          if (!open) setUnmarking(null);
        }}
        onCloseAutoFocus={(event) => {
          if (!unmarked.current) return;
          unmarked.current = false;
          event.preventDefault();
          paidHeading.current?.focus();
        }}
        onUnmarked={() => {
          unmarked.current = true;
        }}
      />
    </div>
  );
}

function DetailSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-6">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-10 w-72" />
      <Skeleton className="h-4 w-96 max-w-full" />
      {[0, 1, 2].map((section) => (
        <div key={section} className="flex flex-col gap-2">
          <Skeleton className="h-6 w-56" />
          <Skeleton className="h-10" />
          <Skeleton className="h-10" />
        </div>
      ))}
    </div>
  );
}

function PositionLoader({ partnerId, nav }: { partnerId: string; nav?: ReactNode }) {
  const query = useShareholderPosition(partnerId);
  const queryError = usePageError(query);
  const canReadPartner = useCan("partner:read");
  const trail = useTrail();

  if (isForbidden(queryError)) return <ForbiddenState />;
  if (isNotFound(queryError)) {
    return (
      <EmptyState
        icon={SearchX}
        title={t.notFoundTitle}
        description={t.notFoundText}
        headingLevel={1}
        action={
          <Button asChild>
            <Link href={canReadPartner ? `/parceiros/${partnerId}` : t.listPath}>
              {canReadPartner ? t.backToPartner : t.backToList}
            </Link>
          </Button>
        }
      />
    );
  }
  if (query.data) {
    return (
      <PositionView
        nav={nav}
        position={query.data}
        fetching={query.isFetching}
        error={query.error}
        onRefresh={() => query.refetch()}
      />
    );
  }
  return (
    <>
      <PageHeader title={t.detailTitle} breadcrumb={<PageBreadcrumb trail={trail} current={t.detailTitle} />} />
      {nav}
      {query.isPending ? (
        <DetailSkeleton />
      ) : (
        <ErrorAlert message={errorMessage(query.error)} onRetry={() => void query.refetch()} />
      )}
    </>
  );
}

export function ShareholderPositionPage({ partnerId, nav }: { partnerId: string; nav?: ReactNode }) {
  const access = useShareholderAccess();
  const canReadPartner = useCan("partner:read");
  if (!access.isGrainMerchant) return <NotAvailableState />;
  if (!access.canRead) return <ForbiddenState />;
  return (
    <div className="mx-auto w-full max-w-5xl">
      <PositionLoader partnerId={partnerId} nav={canReadPartner ? nav : undefined} />
    </div>
  );
}

