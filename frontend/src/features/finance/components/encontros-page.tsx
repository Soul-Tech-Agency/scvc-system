"use client";

import { ArrowLeftRight, Check, Download, SearchX, TriangleAlert, Undo2, UserRound } from "lucide-react";
import Link from "next/link";
import { parseAsString, parseAsStringLiteral } from "nuqs";
import { Fragment, useId, useState } from "react";

import { DataTablePagination } from "@/components/shared/data-table-pagination";
import { DateInput } from "@/components/shared/date-input";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { FilterBar } from "@/components/shared/filter-bar";
import type { FilterChip } from "@/components/shared/filter-chips";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { ListCount } from "@/components/shared/list-parts";
import { PageHeader } from "@/components/shared/page-header";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { PendingButton } from "@/components/shared/pending-button";
import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isHandledByTheShell } from "@/lib/api/api-error";
import { saveBlob } from "@/lib/files";
import { formatCalendarDate, formatDate, formatDateTime } from "@/lib/formatters";
import { PAGE_SIZES, useListFilters, usePaginationParams } from "@/lib/list-params";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { useMediaQuery } from "@/lib/use-media-query";
import { isCalendarDate } from "@/lib/validators";

import { fetchEncontrosCsv, useEncontroAuthors, useEncontros } from "../api/encontros";
import type { EncontroListItem, EncontroListParams, PayableAuthorFilter, EncontroStatusFilter } from "../api/encontro-paths";
import {
  ENCONTRO_STATUS_OPTIONS,
  ENCONTROS_TEXTS as TEXTS,
  PAYABLE_AUTHOR_OPTIONS,
  payableAuthorName,
} from "../lib/encontro-texts";
import { usePartnerChipName } from "../lib/filter-names";
import { NOT_A_MEMBER, memberName } from "../lib/not-charged-texts";
import { REMOVED_PARTNER_LABEL } from "../lib/labels";
import { isForbidden } from "../lib/page-errors";
import { FINANCE_PATHS, partnerPath, titleHref } from "../lib/paths";
import { EncontrosNav, useCanReadEncontros, usePendingReviewCount } from "./encontros-nav";

const AUTHOR_VALUES = ["same", "different", "unknown", "system", "integration"] as const;
const STATUS_VALUES = ["live", "reversed"] as const;

const encontroFilters = {
  de: parseAsString,
  ate: parseAsString,
  parceiro: parseAsString,
  autor: parseAsStringLiteral(AUTHOR_VALUES),
  fez: parseAsString,
  lancou: parseAsString,
  situacao: parseAsStringLiteral(STATUS_VALUES),
};

type FilterValues = {
  de: string | null;
  ate: string | null;
  parceiro: string | null;
  autor: PayableAuthorFilter | null;
  fez: string | null;
  lancou: string | null;
  situacao: Exclude<EncontroStatusFilter, "all"> | null;
};

function DateBound({
  label,
  value,
  onChange,
}: {
  label: string;
  value: string | null;
  onChange: (value: string | null) => void;
}) {
  const id = useId();
  const [text, setText] = useState(value ?? "");
  const [shown, setShown] = useState(value);
  if (value !== shown) {
    setShown(value);
    setText(value ?? "");
  }
  return (
    <span className="flex min-w-0 items-center gap-1.5">
      <Label htmlFor={id} className="shrink-0 font-normal text-muted-foreground">
        {label}
      </Label>
      <DateInput
        id={id}
        value={text}
        className="w-36"
        onChange={(next) => {
          setText(next);
          if (next === "") onChange(null);
          else if (isCalendarDate(next)) onChange(next);
        }}
      />
    </span>
  );
}

function DateRangeFilter({
  from,
  to,
  onChange,
}: {
  from: string | null;
  to: string | null;
  onChange: (patch: { de?: string | null; ate?: string | null }) => void;
}) {
  return (
    <fieldset className="flex min-w-0 flex-col gap-1">
      <legend className="mb-1 text-sm font-medium">{TEXTS.dateFilter}</legend>
      <span className="flex flex-wrap items-center gap-2">
        <DateBound label={TEXTS.from} value={from} onChange={(de) => onChange({ de })} />
        <DateBound label={TEXTS.to} value={to} onChange={(ate) => onChange({ ate })} />
      </span>
    </fieldset>
  );
}

function PartnerName({ encontro }: { encontro: EncontroListItem }) {
  const canRead = useCan("partner:read");
  if (!encontro.partner_name) return <>{REMOVED_PARTNER_LABEL}</>;
  if (!canRead || !encontro.partner_id) return <>{encontro.partner_name}</>;
  return <TextLink href={partnerPath(encontro.partner_id)}>{encontro.partner_name}</TextLink>;
}

function SideLink({ side, describedBy }: { side: EncontroListItem["payable"]; describedBy?: string }) {
  return (
    <TextLink href={titleHref(side.title_id, side.kind)} aria-describedby={describedBy} className="wrap-anywhere">
      {TEXTS.installment(side.description, side.installment_number)}
    </TextLink>
  );
}

function StatusOf({ encontro }: { encontro: EncontroListItem }) {
  return encontro.reversed ? (
    <StatusBadge variant="secondary" icon={Undo2} label={TEXTS.reversed} />
  ) : (
    <StatusBadge variant="outline" icon={Check} label={TEXTS.live} />
  );
}

function isSamePerson(encontro: EncontroListItem): boolean {
  return (
    encontro.payable_created_by_kind === "user" &&
    encontro.payable_created_by !== null &&
    encontro.payable_created_by === encontro.created_by
  );
}

function SamePersonBadge() {
  return (
    <span role="img" aria-label={TEXTS.samePersonName} className="inline-flex">
      <StatusBadge variant="outline" icon={UserRound} label={TEXTS.samePerson} />
    </span>
  );
}

function ReasonText({ reason }: { reason: string }) {
  const [open, setOpen] = useState(false);
  const long = reason.length > 120;
  return (
    <span className="flex flex-col items-start gap-0.5">
      <span className={open || !long ? "wrap-anywhere" : "line-clamp-2 wrap-anywhere"}>{`Motivo: ${reason}`}</span>
      {long && !open ? (
        <Button type="button" variant="link" size="sm" className="h-auto p-0 max-sm:min-h-11" onClick={() => setOpen(true)}>
          {TEXTS.seeAll}
        </Button>
      ) : null}
    </span>
  );
}

function SecondLines({ encontro, id, withBadge = true }: { encontro: EncontroListItem; id?: string; withBadge?: boolean }) {
  return (
    <span id={id} className="flex flex-col gap-1 text-sm text-muted-foreground">
      <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
        <span>
          {`${TEXTS.madeBy(memberName(encontro.created_by_name), formatDateTime(encontro.created_at))} · ${TEXTS.payableBy(
            payableAuthorName(encontro.payable_created_by_kind, encontro.payable_created_by_name),
            formatDate(encontro.payable_created_at),
          )}`}
        </span>
        {withBadge && isSamePerson(encontro) ? <SamePersonBadge /> : null}
      </span>
      <ReasonText reason={encontro.reason} />
      {encontro.reversed ? (
        <span className="wrap-anywhere">
          {`Estornado por ${memberName(encontro.reversed.by_name)} em ${formatDate(encontro.reversed.at)}: ${encontro.reversed.reason}`}
        </span>
      ) : null}
    </span>
  );
}

function DesktopRow({ encontro }: { encontro: EncontroListItem }) {
  const id = useId();
  return (
    <>
      <TableRow className="border-b-0 hover:bg-transparent">
        <TableCell className="px-3 text-right align-top">
          <DateTime value={encontro.settled_on} format="date" />
        </TableCell>
        <TableCell className="px-3 align-top whitespace-normal wrap-anywhere">
          <PartnerName encontro={encontro} />
        </TableCell>
        <TableCell className="px-3 align-top whitespace-normal">
          <SideLink side={encontro.payable} describedBy={id} />
        </TableCell>
        <TableCell className="px-3 align-top whitespace-normal">
          <SideLink side={encontro.receivable} />
        </TableCell>
        <TableCell className="px-3 text-right align-top">
          <Money value={encontro.amount} />
        </TableCell>
        <TableCell className="px-3 align-top">
          <StatusOf encontro={encontro} />
        </TableCell>
      </TableRow>
      <TableRow className="hover:bg-transparent">
        <TableCell colSpan={6} className="px-3 pt-0 pb-3 whitespace-normal">
          <SecondLines encontro={encontro} id={id} />
        </TableCell>
      </TableRow>
    </>
  );
}

function PhoneItem({ encontro }: { encontro: EncontroListItem }) {
  return (
    <li className="flex flex-col gap-2 rounded-lg border p-3 text-sm">
      <span className="flex items-start justify-between gap-3">
        <DateTime value={encontro.settled_on} format="date" />
        <Money value={encontro.amount} />
      </span>
      <span className="wrap-anywhere">
        <PartnerName encontro={encontro} />
      </span>
      <span className="flex min-h-11 flex-wrap items-center gap-1">
        {`${TEXTS.columns.payable}: `}
        <SideLink side={encontro.payable} />
      </span>
      <span className="flex min-h-11 flex-wrap items-center gap-1">
        {`${TEXTS.columns.receivable}: `}
        <SideLink side={encontro.receivable} />
      </span>
      <span className="flex flex-wrap gap-2">
        <StatusOf encontro={encontro} />
        {isSamePerson(encontro) ? <SamePersonBadge /> : null}
      </span>
      <SecondLines encontro={encontro} withBadge={false} />
    </li>
  );
}

function LoadingRows({ desktop }: { desktop: boolean }) {
  return (
    <div aria-busy="true" className="flex flex-col gap-2">
      <span className="sr-only">{TEXTS.loadingCount}</span>
      {Array.from({ length: desktop ? 8 : 4 }, (_, index) => (
        <div key={index} className="flex flex-col gap-1">
          <Skeleton className="h-8" />
          <Skeleton className="h-5 w-2/3" />
        </div>
      ))}
    </div>
  );
}

function ExportButton({ params, compact }: { params: Omit<EncontroListParams, "page" | "per_page">; compact: boolean }) {
  const [pending, setPending] = useState(false);
  const run = async () => {
    if (pending) return;
    setPending(true);
    try {
      const blob = await fetchEncontrosCsv(params);
      saveBlob(blob, TEXTS.fileName(todayInBrasilia()));
      notify.success(TEXTS.exported);
    } catch (error) {
      if (!isHandledByTheShell(error)) notify.error(TEXTS.exportFailed);
    } finally {
      setPending(false);
    }
  };
  return (
    <PendingButton
      type="button"
      variant="outline"
      size={compact ? "icon" : "default"}
      aria-label={TEXTS.exportName}
      pending={pending}
      pendingLabel={compact ? "" : TEXTS.exporting}
      onClick={() => void run()}
      className={compact ? "size-11" : undefined}
    >
      <Download aria-hidden="true" />
      {compact ? null : TEXTS.exportCsv}
    </PendingButton>
  );
}

export function ReviewsCountAlert({ count }: { count: number | null }) {
  if (!count) return null;
  return (
    <Alert variant="warning" role="status" className="mb-4">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription>
        <Link href={FINANCE_PATHS.encontroReviews} className="font-medium underline-offset-4 hover:underline">
          {TEXTS.reviewsAlert(count)}
        </Link>
      </AlertDescription>
    </Alert>
  );
}

function EncontrosList() {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(encontroFilters);
  const authors = useEncontroAuthors();
  const partnerChip = usePartnerChipName(filters.parceiro);
  const pendingCount = usePendingReviewCount();

  const query: Omit<EncontroListParams, "page" | "per_page"> = {
    purpose: "encontro",
    ...(filters.de ? { from: filters.de } : {}),
    ...(filters.ate ? { to: filters.ate } : {}),
    ...(filters.parceiro ? { partner_id: filters.parceiro } : {}),
    ...(filters.autor ? { payable_author: filters.autor } : {}),
    ...(filters.fez ? { created_by: filters.fez } : {}),
    ...(filters.lancou ? { payable_created_by: filters.lancou } : {}),
    status: filters.situacao ?? "all",
  };
  const encontros = useEncontros({ ...query, ...pagination.apiParams });

  if (isForbidden(encontros.error)) return <ForbiddenState />;

  const authorOptions = (authors.data ?? []).map((author) => ({ value: author.id, label: author.name }));
  const authorName = (id: string | null) => authorOptions.find((option) => option.value === id)?.label ?? NOT_A_MEMBER;
  const isFiltered = activeKeys.length > 0;
  const total = encontros.data?.meta.total;
  const rows = encontros.data?.data;

  const values: FilterValues = { ...filters };
  const apply = (next: FilterValues) => setFilters(next);

  const optionLabel = (options: readonly { value: string; label: string }[], value: string | null) =>
    options.find((option) => option.value === value)?.label ?? value ?? "";

  const chips: FilterChip[] = [
    ...(filters.de || filters.ate
      ? [
          {
            key: "data",
            label: TEXTS.dateFilter,
            value: [filters.de ? `de ${formatCalendarDate(filters.de)}` : null, filters.ate ? `até ${formatCalendarDate(filters.ate)}` : null]
              .filter(Boolean)
              .join(" "),
            onRemove: () => setFilters({ de: null, ate: null }),
          },
        ]
      : []),
    ...(filters.parceiro && partnerChip
      ? [{ key: "parceiro", label: TEXTS.partner, value: partnerChip, onRemove: () => setFilters({ parceiro: null }) }]
      : []),
    ...(filters.autor
      ? [
          {
            key: "autor",
            label: TEXTS.author,
            value: optionLabel(PAYABLE_AUTHOR_OPTIONS, filters.autor),
            onRemove: () => setFilters({ autor: null }),
          },
        ]
      : []),
    ...(filters.fez
      ? [{ key: "fez", label: TEXTS.createdBy, value: authorName(filters.fez), onRemove: () => setFilters({ fez: null }) }]
      : []),
    ...(filters.lancou
      ? [
          {
            key: "lancou",
            label: TEXTS.payableCreatedBy,
            value: authorName(filters.lancou),
            onRemove: () => setFilters({ lancou: null }),
          },
        ]
      : []),
    ...(filters.situacao
      ? [
          {
            key: "situacao",
            label: TEXTS.status,
            value: optionLabel(ENCONTRO_STATUS_OPTIONS, filters.situacao),
            onRemove: () => setFilters({ situacao: null }),
          },
        ]
      : []),
  ];

  const moreActive = (filters.fez ? 1 : 0) + (filters.lancou ? 1 : 0) + (filters.situacao ? 1 : 0);

  const content = encontros.isPending ? (
    <LoadingRows desktop={isDesktop} />
  ) : encontros.isError ? (
    <ErrorAlert message={errorMessage(encontros.error)} onRetry={() => void encontros.refetch()} />
  ) : !rows || rows.length === 0 ? (
    isFiltered ? (
      <EmptyState
        icon={SearchX}
        title={TEXTS.filteredTitle}
        description=""
        action={
          <Button type="button" variant="outline" onClick={clearFilters}>
            Limpar filtros
          </Button>
        }
      />
    ) : (
      <EmptyState
        icon={ArrowLeftRight}
        title={TEXTS.emptyTitle}
        description={TEXTS.emptyText}
        action={
          <Button asChild variant="outline">
            <Link href={FINANCE_PATHS.payables}>{TEXTS.emptyAction}</Link>
          </Button>
        }
      />
    )
  ) : isDesktop ? (
    <div className="rounded-lg border">
      <Table>
        <caption className="sr-only">{TEXTS.caption}</caption>
        <TableHeader>
          <TableRow className="hover:bg-transparent">
            <TableHead scope="col" className="rounded-tl-lg bg-muted px-3 text-right">
              {TEXTS.columns.date}
            </TableHead>
            <TableHead scope="col" className="bg-muted px-3">
              {TEXTS.columns.partner}
            </TableHead>
            <TableHead scope="col" className="bg-muted px-3">
              {TEXTS.columns.payable}
            </TableHead>
            <TableHead scope="col" className="bg-muted px-3">
              {TEXTS.columns.receivable}
            </TableHead>
            <TableHead scope="col" className="bg-muted px-3 text-right">
              {TEXTS.columns.amount}
            </TableHead>
            <TableHead scope="col" className="rounded-tr-lg bg-muted px-3">
              {TEXTS.columns.status}
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {rows.map((encontro) => (
            <Fragment key={encontro.id}>
              <DesktopRow encontro={encontro} />
            </Fragment>
          ))}
        </TableBody>
      </Table>
    </div>
  ) : (
    <ul aria-label={TEXTS.caption} className="flex flex-col gap-3">
      {rows.map((encontro) => (
        <PhoneItem key={encontro.id} encontro={encontro} />
      ))}
    </ul>
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title={TEXTS.title}
        count={
          <span aria-live="polite">
            <ListCount text={total === undefined ? TEXTS.loadingCount : TEXTS.count(total)} />
          </span>
        }
        primaryAction={<ExportButton params={query} compact={!isDesktop} />}
      />
      <div className="mb-4">
        <EncontrosNav pendingCount={pendingCount} />
      </div>
      <ReviewsCountAlert count={pendingCount} />
      <div className="mb-4">
        <FilterBar<FilterValues>
          values={values}
          onChange={apply}
          renderFilters={(draft, change) => (
            <>
              <FilterField kind="period">
                <DateRangeFilter from={draft.de} to={draft.ate} onChange={change} />
              </FilterField>
              <FilterField kind="combobox">
                <PartnerCombobox
                  variant="filter"
                  label={TEXTS.partner}
                  allLabel={TEXTS.all}
                  allOptionLabel={TEXTS.all}
                  value={draft.parceiro}
                  onChange={(parceiro) => change({ parceiro })}
                />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label={TEXTS.author}
                  options={PAYABLE_AUTHOR_OPTIONS}
                  value={draft.autor}
                  description={TEXTS.authorHelper}
                  onChange={(autor) => change({ autor: AUTHOR_VALUES.find((each) => each === autor) ?? null })}
                />
              </FilterField>
            </>
          )}
          renderMore={(draft, change) => (
            <>
              {authorOptions.length > 0 ? (
                <>
                  <FilterField kind="select">
                    <FilterSelect
                      label={TEXTS.createdBy}
                      options={authorOptions}
                      value={draft.fez}
                      onChange={(fez) => change({ fez })}
                    />
                  </FilterField>
                  <FilterField kind="select">
                    <FilterSelect
                      label={TEXTS.payableCreatedBy}
                      options={authorOptions}
                      value={draft.lancou}
                      onChange={(lancou) => change({ lancou })}
                    />
                  </FilterField>
                </>
              ) : null}
              <FilterField kind="select">
                <FilterSelect
                  label={TEXTS.status}
                  options={ENCONTRO_STATUS_OPTIONS}
                  value={draft.situacao}
                  onChange={(situacao) =>
                    change({ situacao: STATUS_VALUES.find((each) => each === situacao) ?? null })
                  }
                />
              </FilterField>
            </>
          )}
          moreActiveCount={moreActive}
          chips={chips}
          filterCount={4 + (authorOptions.length > 0 ? 2 : 0)}
          activeCount={
            activeKeys.filter((key) => key !== "de" && key !== "ate").length + (filters.de || filters.ate ? 1 : 0)
          }
          isFiltered={isFiltered}
          onClear={clearFilters}
        />
      </div>
      {content}
      {total !== undefined && total > 0 ? (
        <div className="mt-4">
          <DataTablePagination
            page={pagination.page}
            perPage={pagination.perPage}
            total={total}
            pageSizes={PAGE_SIZES}
            onPageChange={pagination.setPage}
            onPerPageChange={pagination.setPerPage}
          />
        </div>
      ) : null}
    </div>
  );
}

export function EncontrosPage() {
  const canRead = useCanReadEncontros();
  return canRead ? <EncontrosList /> : <ForbiddenState />;
}
