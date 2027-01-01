"use client";

import { TriangleAlert } from "lucide-react";
import Link from "next/link";
import type { ReactNode, RefObject } from "react";

import { DateTime, Money, Quantity } from "@/components/shared/formatted-values";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCaption, TableCell, TableFooter, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { formatCalendarDate, formatDate, formatMoney } from "@/lib/formatters";
import { formatQuantity } from "@/lib/units";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

import type {
  ShareholderAdvanceLine,
  ShareholderFarmDebtLine,
  ShareholderGrainDebtLine,
  ShareholderNotChargedLine,
  ShareholderPaidBillLine,
  ShareholderPayableLine,
  ShareholderReturns,
  ShareholderTitleLine,
} from "../api/shareholder-positions";
import { byEncontro } from "../lib/encontro-texts";
import { contractPath } from "../lib/paths";
import { shortText } from "../lib/text-limits";
import {
  SHAREHOLDER_TEXTS,
  advanceLineName,
  farmDebtText,
  farmNotLinkedText,
  grainLineName,
} from "../lib/shareholder-texts";
import { NoPriceBadge } from "./shareholder-net";

const t = SHAREHOLDER_TEXTS;

export const HEADING_FOCUS =
  "rounded-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background";

export function PositionSection({
  id,
  heading,
  level,
  total,
  headingRef,
  children,
}: {
  id: string;
  heading: string;
  level: 2 | 3;
  total: number;
  headingRef?: RefObject<HTMLHeadingElement | null>;
  children: ReactNode;
}) {
  const Heading = level === 2 ? "h2" : "h3";
  return (
    <section aria-labelledby={id} className="flex flex-col gap-3 break-inside-avoid-page">
      <div className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
        <Heading
          id={id}
          ref={headingRef}
          tabIndex={-1}
          className={`${level === 2 ? "text-lg" : "text-base"} font-semibold ${HEADING_FOCUS}`}
        >
          {heading}
        </Heading>
        <Money value={total} className="font-medium" />
      </div>
      {children}
    </section>
  );
}

export function TruncatedNotice({ show, link }: { show: boolean; link?: { href: string; label: string } | null }) {
  if (!show) return null;
  return (
    <>
      <Alert variant="warning" role="status" className="print:hidden">
        <TriangleAlert aria-hidden="true" />
        <AlertTitle>{t.truncatedTitle}</AlertTitle>
        <AlertDescription className="flex flex-col items-start gap-1">
          <p>{t.truncatedText}</p>
          {link ? <TextLink href={link.href}>{link.label}</TextLink> : null}
        </AlertDescription>
      </Alert>
      <p className="hidden print:block">{t.truncatedCsv}</p>
    </>
  );
}

function TitleName({
  description,
  sub,
  href,
}: {
  description: string;
  sub: string;
  href: string | null;
}) {
  return (
    <span className="flex min-w-0 flex-col">
      {href ? (
        <Link href={href} className="font-medium underline underline-offset-4 wrap-anywhere">
          {shortText(description)}
        </Link>
      ) : (
        <span className="font-medium wrap-anywhere">{shortText(description)}</span>
      )}
      <span className="text-sm text-muted-foreground wrap-anywhere">{sub}</span>
    </span>
  );
}

function Pair({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex flex-wrap items-baseline justify-between gap-x-3">
      <dt className="text-muted-foreground">{label}</dt>
      <dd className="text-right">{children}</dd>
    </div>
  );
}

function PurchaseBlock({ purchase }: { purchase: NonNullable<ShareholderPayableLine["purchase"]> }) {
  return (
    <div className="flex flex-col gap-1 text-sm break-inside-avoid">
      <span className="text-muted-foreground">{`Compra de ${formatDate(purchase.occurred_on)}`}</span>
      <dl className="flex flex-col gap-1 md:flex-row md:flex-wrap md:gap-x-6">
        <Pair label={t.gross}>
          <Money value={purchase.gross_value} />
        </Pair>
        <Pair label={t.withheld}>
          <Money value={purchase.withheld} />
        </Pair>
        <Pair label={t.netValue}>
          <Money value={purchase.net_value} />
        </Pair>
      </dl>
      <span className="text-muted-foreground">{t.purchaseNote}</span>
    </div>
  );
}

function ListRows({ children }: { children: ReactNode }) {
  return <ul className="flex flex-col divide-y surface">{children}</ul>;
}

function TotalLabel({ truncated }: { truncated: boolean }) {
  return <>{truncated ? t.totalAll : t.total}</>;
}

export function ReturnsSection({
  id,
  heading,
  returns,
  titlesPath,
}: {
  id: string;
  heading: string;
  returns: ShareholderReturns | null | undefined;
  titlesPath: string | null;
}) {
  if (!returns || returns.total === 0) return null;
  return (
    <PositionSection id={id} heading={heading} level={3} total={returns.total}>
      <TruncatedNotice show={returns.truncated} />
      <ListRows>
        {returns.items.map((line) => (
          <li
            key={line.title_id}
            className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1 p-4 break-inside-avoid"
          >
            <TitleName
              description={line.description}
              sub={`${t.lastSettled}: ${formatCalendarDate(line.last_settled_on)}`}
              href={titlesPath && `${titlesPath}/${line.title_id}`}
            />
            <Money value={line.amount} />
          </li>
        ))}
      </ListRows>
      <p className="text-sm text-muted-foreground">{t.returnsFootnote}</p>
    </PositionSection>
  );
}

export function CompanyOwesTable({
  lines,
  total,
  truncated,
  canReadTitles,
}: {
  lines: readonly ShareholderPayableLine[];
  total: number;
  truncated: boolean;
  canReadTitles: boolean;
}) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const href = (line: ShareholderPayableLine) => (canReadTitles ? `${t.payablesPath}/${line.title_id}` : null);
  if (lines.length === 0) return <p className="text-sm text-muted-foreground">{t.noPayables}</p>;
  if (!isDesktop) {
    return (
      <ListRows>
        {lines.map((line) => (
          <li key={line.title_id} className="flex flex-col gap-2 p-4">
            <TitleName description={line.description} sub={line.category_name ?? t.noCategory} href={href(line)} />
            <dl className="flex flex-col gap-1 text-sm">
              <Pair label={t.dueOn}>
                <DateTime value={line.next_due_on} format="date" />
              </Pair>
              <Pair label={t.amount}>
                <Money value={line.amount} />
              </Pair>
              <Pair label={t.settled}>
                <Money value={line.settled_amount} />
                {line.encontro_amount ? (
                  <span className="block text-muted-foreground">{byEncontro(line.encontro_amount)}</span>
                ) : null}
              </Pair>
              <Pair label={t.open}>
                <Money value={line.open_amount} className="font-medium" />
              </Pair>
            </dl>
            {line.purchase ? <PurchaseBlock purchase={line.purchase} /> : null}
          </li>
        ))}
        <li className="flex justify-between p-4 font-medium">
          <TotalLabel truncated={truncated} />
          <Money value={total} />
        </li>
      </ListRows>
    );
  }
  return (
    <Table>
      <TableCaption className="sr-only">{t.payablesCaption}</TableCaption>
      <TableHeader>
        <TableRow>
          <TableHead scope="col">{t.account}</TableHead>
          <TableHead scope="col" className="text-right">
            {t.dueOn}
          </TableHead>
          <TableHead scope="col" className="text-right max-lg:hidden">
            {t.amount}
          </TableHead>
          <TableHead scope="col" className="text-right max-lg:hidden">
            {t.settled}
          </TableHead>
          <TableHead scope="col" className="text-right">
            {t.open}
          </TableHead>
        </TableRow>
      </TableHeader>
      {lines.map((line) => (
        <TableBody key={line.title_id} className="break-inside-avoid">
          <TableRow>
            <TableCell className="whitespace-normal">
              <TitleName description={line.description} sub={line.category_name ?? t.noCategory} href={href(line)} />
              <span className="text-sm text-muted-foreground lg:hidden">
                {`Valor ${formatMoney(line.amount)} · pago ${formatMoney(line.settled_amount)}`}
                {line.encontro_amount ? ` · ${byEncontro(line.encontro_amount)}` : null}
              </span>
            </TableCell>
            <TableCell className="text-right align-top">
              <DateTime value={line.next_due_on} format="date" />
            </TableCell>
            <TableCell className="text-right align-top max-lg:hidden">
              <Money value={line.amount} />
            </TableCell>
            <TableCell className="text-right align-top max-lg:hidden">
              <Money value={line.settled_amount} />
              {line.encontro_amount ? (
                <span className="block text-sm text-muted-foreground">{byEncontro(line.encontro_amount)}</span>
              ) : null}
            </TableCell>
            <TableCell className="text-right align-top">
              <Money value={line.open_amount} className="font-medium" />
            </TableCell>
          </TableRow>
          {line.purchase ? (
            <TableRow>
              <TableCell colSpan={5} className="whitespace-normal">
                <PurchaseBlock purchase={line.purchase} />
              </TableCell>
            </TableRow>
          ) : null}
        </TableBody>
      ))}
      <TableFooter>
        <TableRow>
          <TableCell colSpan={2}>
            <TotalLabel truncated={truncated} />
          </TableCell>
          <TableCell className="max-lg:hidden" />
          <TableCell className="max-lg:hidden" />
          <TableCell className="text-right">
            <Money value={total} />
          </TableCell>
        </TableRow>
      </TableFooter>
    </Table>
  );
}

export function PaidBillsTable({
  lines,
  total,
  truncated,
  canReadTitles,
  canMark,
  onUnmark,
}: {
  lines: readonly ShareholderPaidBillLine[];
  total: number;
  truncated: boolean;
  canReadTitles: boolean;
  canMark: boolean;
  onUnmark: (line: ShareholderPaidBillLine) => void;
}) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const href = (line: ShareholderPaidBillLine) => (canReadTitles ? `${t.payablesPath}/${line.title_id}` : null);
  const markedBy = (line: ShareholderPaidBillLine) =>
    line.marked_by_name ? `${line.marked_by_name}, ${formatDate(line.marked_at)}` : "—";
  const unmarkButton = (line: ShareholderPaidBillLine, wide: boolean) =>
    canMark ? (
      <Button
        type="button"
        variant="outline"
        size="sm"
        aria-label={`${t.unmark} ${shortText(line.description)}`}
        className={wide ? "h-11 w-full print:hidden" : "print:hidden"}
        onClick={() => onUnmark(line)}
      >
        {t.unmark}
      </Button>
    ) : null;
  if (lines.length === 0) return <p className="text-sm text-muted-foreground">{t.noPaidBills}</p>;
  if (!isDesktop) {
    return (
      <ListRows>
        {lines.map((line) => (
          <li key={line.mark_id} className="flex flex-col gap-2 p-4">
            <TitleName description={line.description} sub={line.payee_name ?? t.noPayee} href={href(line)} />
            <dl className="flex flex-col gap-1 text-sm">
              <Pair label={t.lastSettled}>
                <DateTime value={line.last_settled_on} format="date" />
              </Pair>
              <Pair label={t.paidAmount}>
                <Money value={line.paid_amount} />
              </Pair>
              <Pair label={t.markedBy}>{markedBy(line)}</Pair>
            </dl>
            {unmarkButton(line, true)}
          </li>
        ))}
        <li className="flex justify-between p-4 font-medium">
          <TotalLabel truncated={truncated} />
          <Money value={total} />
        </li>
      </ListRows>
    );
  }
  return (
    <Table>
      <TableCaption className="sr-only">{t.paidBillsCaption}</TableCaption>
      <TableHeader>
        <TableRow>
          <TableHead scope="col">{t.account}</TableHead>
          <TableHead scope="col" className="text-right">
            {t.lastSettled}
          </TableHead>
          <TableHead scope="col" className="text-right">
            {t.paidAmount}
          </TableHead>
          <TableHead scope="col">{t.markedBy}</TableHead>
          {canMark ? (
            <TableHead scope="col" className="text-right print:hidden">
              <span className="sr-only">{t.actions}</span>
            </TableHead>
          ) : null}
        </TableRow>
      </TableHeader>
      <TableBody>
        {lines.map((line) => (
          <TableRow key={line.mark_id}>
            <TableCell className="whitespace-normal">
              <TitleName description={line.description} sub={line.payee_name ?? t.noPayee} href={href(line)} />
            </TableCell>
            <TableCell className="text-right align-top">
              <DateTime value={line.last_settled_on} format="date" />
            </TableCell>
            <TableCell className="text-right align-top">
              <Money value={line.paid_amount} />
            </TableCell>
            <TableCell className="align-top whitespace-normal">{markedBy(line)}</TableCell>
            {canMark ? <TableCell className="text-right align-top print:hidden">{unmarkButton(line, false)}</TableCell> : null}
          </TableRow>
        ))}
      </TableBody>
      <TableFooter>
        <TableRow>
          <TableCell colSpan={2}>
            <TotalLabel truncated={truncated} />
          </TableCell>
          <TableCell className="text-right">
            <Money value={total} />
          </TableCell>
          <TableCell colSpan={canMark ? 2 : 1} />
        </TableRow>
      </TableFooter>
    </Table>
  );
}

export function OpenReceivablesTable({
  lines,
  total,
  truncated,
  canReadTitles,
}: {
  lines: readonly ShareholderTitleLine[];
  total: number;
  truncated: boolean;
  canReadTitles: boolean;
}) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const href = (line: ShareholderTitleLine) => (canReadTitles ? `${t.receivablesPath}/${line.title_id}` : null);
  if (lines.length === 0) return <p className="text-sm text-muted-foreground">{t.noReceivables}</p>;
  if (!isDesktop) {
    return (
      <ListRows>
        {lines.map((line) => (
          <li key={line.title_id} className="flex flex-col gap-2 p-4">
            <TitleName description={line.description} sub={line.category_name ?? t.noCategory} href={href(line)} />
            <dl className="flex flex-col gap-1 text-sm">
              <Pair label={t.dueOn}>
                <DateTime value={line.next_due_on} format="date" />
              </Pair>
              <Pair label={t.open}>
                <Money value={line.open_amount} className="font-medium" />
              </Pair>
            </dl>
          </li>
        ))}
        <li className="flex justify-between p-4 font-medium">
          <TotalLabel truncated={truncated} />
          <Money value={total} />
        </li>
      </ListRows>
    );
  }
  return (
    <Table>
      <TableCaption className="sr-only">{t.receivablesCaption}</TableCaption>
      <TableHeader>
        <TableRow>
          <TableHead scope="col">{t.account}</TableHead>
          <TableHead scope="col" className="text-right">
            {t.dueOn}
          </TableHead>
          <TableHead scope="col" className="text-right">
            {t.open}
          </TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {lines.map((line) => (
          <TableRow key={line.title_id}>
            <TableCell className="whitespace-normal">
              <TitleName description={line.description} sub={line.category_name ?? t.noCategory} href={href(line)} />
            </TableCell>
            <TableCell className="text-right align-top">
              <DateTime value={line.next_due_on} format="date" />
            </TableCell>
            <TableCell className="text-right align-top">
              <Money value={line.open_amount} className="font-medium" />
            </TableCell>
          </TableRow>
        ))}
      </TableBody>
      <TableFooter>
        <TableRow>
          <TableCell colSpan={2}>
            <TotalLabel truncated={truncated} />
          </TableCell>
          <TableCell className="text-right">
            <Money value={total} />
          </TableCell>
        </TableRow>
      </TableFooter>
    </Table>
  );
}

export function grainLineKey(line: ShareholderGrainDebtLine): string {
  return `${line.product_id}-${line.harvest_id ?? "none"}`;
}

export function AdvancesList({ lines }: { lines: readonly ShareholderAdvanceLine[] }) {
  return (
    <ListRows>
      {lines.map((line, index) => (
        <li
          key={line.contract_id ?? index}
          className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1 p-4 break-inside-avoid"
        >
          {line.contract_id ? (
            <TextLink href={contractPath(line.contract_id)} className="font-medium wrap-anywhere">
              {advanceLineName(line)}
            </TextLink>
          ) : (
            <span className="font-medium wrap-anywhere">{advanceLineName(line)}</span>
          )}
          <Money value={line.balance} />
        </li>
      ))}
    </ListRows>
  );
}

export function GrainDebtList({
  lines,
  canSetPrice,
  onSetPrice,
}: {
  lines: readonly ShareholderGrainDebtLine[];
  canSetPrice: boolean;
  onSetPrice: (line: ShareholderGrainDebtLine) => void;
}) {
  if (lines.length === 0) return <p className="text-sm text-muted-foreground">{t.noGrain}</p>;
  return (
    <ul className="flex flex-col divide-y surface">
      {lines.map((line) => {
        const name = grainLineName(line);
        const price = line.reference_price;
        return (
          <li key={grainLineKey(line)} className="flex flex-col gap-2 p-4 break-inside-avoid sm:flex-row sm:items-start sm:justify-between">
            <div className="flex min-w-0 flex-col gap-1">
              <span className="font-medium wrap-anywhere">{`${t.grainHeading}: ${name}: ${formatQuantity(line.quantity_grams, "sc")}`}</span>
              <Quantity value={line.quantity_grams} unit="kg" className="text-sm text-muted-foreground" />
              {price ? (
                <>
                  <span className="text-sm tabular-nums">
                    {`Valor de referência: ${formatMoney(line.reference_value)} (${formatMoney(price.price_per_sack)}/sc)`}
                  </span>
                  <span className="text-sm text-muted-foreground">
                    {price.set_by_name
                      ? `Preço definido por ${price.set_by_name} em ${formatDate(price.set_at)}`
                      : `Preço definido em ${formatDate(price.set_at)}`}
                  </span>
                </>
              ) : (
                <span className="flex flex-col items-start gap-1">
                  <NoPriceBadge />
                  {canSetPrice ? null : <span className="text-sm text-muted-foreground">{t.askOwner}</span>}
                </span>
              )}
            </div>
            {canSetPrice ? (
              <Button
                type="button"
                size="sm"
                variant={price ? "outline" : "default"}
                data-grain-line={grainLineKey(line)}
                aria-label={`${price ? "Alterar" : "Definir"} preço de referência do ${line.product_name ?? ""}`}
                className="shrink-0 max-sm:h-11 max-sm:w-full print:hidden"
                onClick={() => onSetPrice(line)}
              >
                {price ? t.changePrice : t.setPrice}
              </Button>
            ) : null}
          </li>
        );
      })}
    </ul>
  );
}

export function FarmsSection({
  debts,
  notLinked,
  canChoose,
}: {
  debts: readonly ShareholderFarmDebtLine[];
  notLinked: readonly { farm_name: string; reason: string }[];
  canChoose: boolean;
}) {
  if (debts.length === 0 && notLinked.length === 0) return null;
  return (
    <section
      aria-labelledby="fazendas-do-socio"
      className={cn("flex flex-col gap-3 break-inside-avoid-page", debts.length === 0 && "print:hidden")}
    >
      <h2 id="fazendas-do-socio" className="text-lg font-semibold">
        {t.farmsHeading}
      </h2>
      <ul className="flex flex-col divide-y surface">
        {debts.map((farm, index) => (
          <li key={index} className="p-4 wrap-anywhere tabular-nums">
            {farmDebtText(farm.farm_name, formatMoney(farm.open_amount))}
          </li>
        ))}
        {notLinked.map((farm, index) => (
          <li key={`not-linked-${index}`} className="p-4 wrap-anywhere text-muted-foreground print:hidden">
            {farmNotLinkedText(farm)}
          </li>
        ))}
      </ul>
      <p className="text-sm text-muted-foreground">{t.farmsFootnote}</p>
      {canChoose ? (
        <TextLink
          href={t.chooseFarmsPath}
          className="self-start text-sm max-md:inline-flex max-md:min-h-11 max-md:items-center print:hidden"
        >
          {t.chooseFarms}
        </TextLink>
      ) : null}
    </section>
  );
}

export function NotChargedList({ lines }: { lines: readonly ShareholderNotChargedLine[] }) {
  return (
    <ul className="flex flex-col divide-y surface">
      {lines.map((line, index) => (
        <li key={index} className="flex flex-col gap-1 p-4 text-sm">
          <span className="flex flex-wrap justify-between gap-2 font-medium">
            <span>{line.kind === "title" ? t.kindTitle : t.kindGrain}</span>
            {line.kind === "title" ? (
              <Money value={line.amount} />
            ) : (
              <Quantity value={line.quantity_grams} unit="sc" />
            )}
          </span>
          <span className="wrap-anywhere">{`Motivo: ${line.reason}`}</span>
          <span className="text-muted-foreground">
            {line.decided_by_name
              ? `Decidido por ${line.decided_by_name} em ${formatDate(line.decided_at)}`
              : `Decidido em ${formatDate(line.decided_at)}`}
          </span>
        </li>
      ))}
    </ul>
  );
}
