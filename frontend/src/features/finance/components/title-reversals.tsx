"use client";

import { DateTime, EmptyValue, Money } from "@/components/shared/formatted-values";
import { TextLink } from "@/components/shared/text-link";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { formatCalendarDate } from "@/lib/formatters";
import { useMediaQuery } from "@/lib/use-media-query";

import type { TitleWithPaymentAccount } from "../api/titles";
import { REMOVED_PRODUCT_LABEL, WITHHELD_TAX_ORIGIN } from "../lib/labels";
import { purchasePath } from "../lib/paths";

type Reversal = NonNullable<TitleWithPaymentAccount["reversals"]>[number];

const TEXTS = {
  heading: "Estornos",
  caption: "Estornos da conta",
  date: "Data",
  amount: "Valor",
  reason: "Motivo",
  by: "Quem",
  system: "Sistema",
  purchase: "Compra",
};

function ReversalPurchase({ reversal }: { reversal: Reversal }) {
  const canRead = useCan("purchase:read");
  if (reversal.purchase_id === null) return <EmptyValue />;
  const product = reversal.product_name ?? REMOVED_PRODUCT_LABEL;
  const label = reversal.purchased_on ? `${product}, ${formatCalendarDate(reversal.purchased_on)}` : product;
  if (!canRead) return <>{label}</>;
  return (
    <TextLink
      href={purchasePath(reversal.purchase_id)}
      className="max-md:inline-flex max-md:min-h-11 max-md:items-center"
    >
      {label}
    </TextLink>
  );
}

export function TitleReversals({ title }: { title: TitleWithPaymentAccount }) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const reversals = title.reversals ?? [];
  if (reversals.length === 0) return null;
  const isGuide = title.origin === WITHHELD_TAX_ORIGIN;
  return (
    <section aria-labelledby="estornos" data-full-width className="flex flex-col gap-3">
      <h2 id="estornos" className="text-lg font-semibold">
        {TEXTS.heading}
      </h2>
      {isDesktop ? (
        <div className="surface">
          <Table>
            <caption className="sr-only">{TEXTS.caption}</caption>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="col" className="rounded-tl-lg bg-muted px-3 text-right">
                  {TEXTS.date}
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3 text-right">
                  {TEXTS.amount}
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3">
                  {TEXTS.reason}
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3">
                  {TEXTS.by}
                </TableHead>
                {isGuide ? (
                  <TableHead scope="col" className="bg-muted px-3">
                    {TEXTS.purchase}
                  </TableHead>
                ) : null}
              </TableRow>
            </TableHeader>
            <TableBody>
              {reversals.map((reversal, index) => (
                <TableRow key={index} className="h-10 hover:bg-transparent">
                  <TableCell className="px-3 text-right">
                    <DateTime value={reversal.on} format="date" />
                  </TableCell>
                  <TableCell className="px-3 text-right">
                    <Money value={reversal.amount} />
                  </TableCell>
                  <TableCell className="min-w-40 px-3 wrap-anywhere whitespace-normal">{reversal.reason}</TableCell>
                  <TableCell className="min-w-24 px-3 wrap-anywhere whitespace-normal">
                    {reversal.by_name ?? TEXTS.system}
                  </TableCell>
                  {isGuide ? (
                    <TableCell className="min-w-32 px-3 wrap-anywhere whitespace-normal">
                      <ReversalPurchase reversal={reversal} />
                    </TableCell>
                  ) : null}
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </div>
      ) : (
        <ul aria-label={TEXTS.caption} className="flex flex-col gap-3">
          {reversals.map((reversal, index) => (
            <li key={index} className="flex flex-col gap-2 surface p-3">
              <h3 className="font-medium">
                {"Estorno de "}
                <DateTime value={reversal.on} format="date" />
              </h3>
              <dl className="grid grid-cols-[auto_1fr] items-center gap-x-4 gap-y-1 text-sm">
                <dt className="text-muted-foreground">{TEXTS.amount}</dt>
                <dd className="text-right">
                  <Money value={reversal.amount} />
                </dd>
                <dt className="text-muted-foreground">{TEXTS.reason}</dt>
                <dd className="text-right wrap-anywhere">{reversal.reason}</dd>
                <dt className="text-muted-foreground">{TEXTS.by}</dt>
                <dd className="text-right wrap-anywhere">{reversal.by_name ?? TEXTS.system}</dd>
                {isGuide ? (
                  <>
                    <dt className="text-muted-foreground">{TEXTS.purchase}</dt>
                    <dd className="text-right wrap-anywhere">
                      <ReversalPurchase reversal={reversal} />
                    </dd>
                  </>
                ) : null}
              </dl>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
