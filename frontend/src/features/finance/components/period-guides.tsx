"use client";

import { ErrorAlert } from "@/components/shared/error-state";
import { Money } from "@/components/shared/formatted-values";
import { TextLink } from "@/components/shared/text-link";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableFooter, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { errorMessage } from "@/lib/api/api-error";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

import type { WithholdingGuideListParams } from "../api/keys";
import { useWithholdingGuides, type WithholdingGuide, type WithholdingGuideTotals } from "../api/withholdings";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { titleHref } from "../lib/paths";
import { GUIDES_TEXTS, guidesCountText, inForceLabel } from "../lib/withholding-guides";
import { TitleBadges } from "./finance-badges";

const HEADING_ID = "guias-do-periodo";
const FIGURES = ["original", "reversed", "paid", "open"] as const;

type Figure = (typeof FIGURES)[number];

type GuidesProps = {
  guides: readonly WithholdingGuide[];
  meta: WithholdingGuideTotals;
  inForce: string;
};

function GuideLink({ guide, className }: { guide: WithholdingGuide; className?: string }) {
  return (
    <TextLink href={titleHref(guide.title_id, "payable")} className={cn("wrap-anywhere", className)}>
      {guide.description}
    </TextLink>
  );
}

function GuideBadges({ guide }: { guide: WithholdingGuide }) {
  return <TitleBadges status={guide.status} overdue={guide.overdue} difference={guide.difference} kind="payable" />;
}

function InForce({ label, amount }: { label: string; amount: number }) {
  return (
    <>
      {`${label}: `}
      <Money value={amount} />
    </>
  );
}

function GuidesTable({ guides, meta, inForce }: GuidesProps) {
  return (
    <div className="surface">
      <Table>
        <caption className="sr-only">{GUIDES_TEXTS.title}</caption>
        <TableHeader>
          <TableRow className="hover:bg-transparent">
            <TableHead scope="col" className="rounded-tl-lg bg-muted px-3">
              {GUIDES_TEXTS.guide}
            </TableHead>
            {FIGURES.map((figure) => (
              <TableHead key={figure} scope="col" className="bg-muted px-3 text-right">
                {GUIDES_TEXTS[figure]}
              </TableHead>
            ))}
            <TableHead scope="col" className="rounded-tr-lg bg-muted px-3">
              {GUIDES_TEXTS.status}
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {guides.map((guide) => (
            <TableRow key={guide.title_id} className="h-10 hover:bg-transparent">
              <TableHead scope="row" className="min-w-32 px-3 font-normal whitespace-normal">
                <GuideLink guide={guide} />
              </TableHead>
              {FIGURES.map((figure) => (
                <TableCell key={figure} className="px-3 text-right">
                  <Money value={guide[figure]} />
                </TableCell>
              ))}
              <TableCell className="px-3">
                <GuideBadges guide={guide} />
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
        <TableFooter>
          <TableRow className="hover:bg-transparent">
            <TableHead scope="row" colSpan={3} className="px-3 font-semibold">
              <InForce label={inForce} amount={meta.in_force} />
            </TableHead>
            <TableCell className="px-3 text-right font-semibold">
              <Money value={meta.paid} />
            </TableCell>
            <TableCell className="px-3 text-right font-semibold">
              <Money value={meta.open} />
            </TableCell>
            <TableCell className="px-3">{guidesCountText(meta.count, meta.reversed_count)}</TableCell>
          </TableRow>
        </TableFooter>
      </Table>
    </div>
  );
}

function FigurePairs({
  values,
  figures = FIGURES,
}: {
  values: Partial<Record<Figure, number>>;
  figures?: readonly Figure[];
}) {
  return (
    <dl className="grid grid-cols-2 gap-x-4 gap-y-2 text-sm sm:grid-cols-4">
      {figures.map((figure) => (
        <div key={figure} className="flex min-w-0 flex-col">
          <dt className="text-muted-foreground">{GUIDES_TEXTS[figure]}</dt>
          <dd className="wrap-anywhere">
            <Money value={values[figure]} />
          </dd>
        </div>
      ))}
    </dl>
  );
}

function GuideCards({ guides, meta, inForce }: GuidesProps) {
  return (
    <ul aria-labelledby={HEADING_ID} className="divide-y surface">
      {guides.map((guide) => (
        <li key={guide.title_id} className="flex flex-col gap-2 p-3">
          <GuideLink guide={guide} className="inline-flex min-h-11 items-center self-start" />
          <GuideBadges guide={guide} />
          <FigurePairs values={guide} />
        </li>
      ))}
      <li className="flex flex-col gap-2 p-3">
        <p className="font-semibold wrap-anywhere">
          <InForce label={inForce} amount={meta.in_force} />
        </p>
        <FigurePairs values={meta} figures={["paid", "open"]} />
        <p className="text-sm">{guidesCountText(meta.count, meta.reversed_count)}</p>
      </li>
    </ul>
  );
}

function GuidesSkeleton() {
  return (
    <div aria-busy="true" className="mb-4 flex flex-col gap-2">
      <Skeleton className="h-5 w-40" />
      <Skeleton className="h-10" />
      <Skeleton className="h-10" />
      <Skeleton className="h-10" />
    </div>
  );
}

export function PeriodGuides({
  params,
  listFiltered,
}: {
  params: WithholdingGuideListParams;
  listFiltered: boolean;
}) {
  const isWide = useMediaQuery("(min-width: 1024px)", true);
  const guides = useWithholdingGuides(params);
  if (isForbidden(guides.error) || isNotFound(guides.error)) return null;
  if (guides.isPending) return <GuidesSkeleton />;
  if (guides.data?.data.length === 0) return null;
  const List = isWide ? GuidesTable : GuideCards;
  return (
    <section aria-labelledby={HEADING_ID} className="mb-4 flex min-w-0 flex-col gap-2">
      <h2 id={HEADING_ID} className="text-base font-semibold">
        {GUIDES_TEXTS.title}
      </h2>
      {guides.data ? (
        <div aria-busy={guides.isFetching || undefined} className={cn(guides.isPlaceholderData && "opacity-60")}>
          <List guides={guides.data.data} meta={guides.data.meta} inForce={inForceLabel(params.from, params.to)} />
        </div>
      ) : (
        <ErrorAlert message={errorMessage(guides.error)} onRetry={() => void guides.refetch()} />
      )}
      {guides.data && listFiltered ? <p className="text-sm text-muted-foreground">{GUIDES_TEXTS.whole}</p> : null}
    </section>
  );
}
