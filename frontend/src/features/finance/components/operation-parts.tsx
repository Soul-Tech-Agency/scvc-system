"use client";

import type { ReactNode } from "react";

import { DateTime, Money, Quantity } from "@/components/shared/formatted-values";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { formatCount } from "@/lib/formatters";

import type { Purchase } from "../api/purchases";
import { WITHOUT_HARVEST_TEXT, partOrigin, partsText, purchaseParts, purchasePrice } from "../lib/commercial";
import { harvestPath, partnerPath, productPath, titleHref } from "../lib/paths";
import { shortText } from "../lib/text-limits";
import { TitleBadges } from "./finance-badges";
import { TextLink } from "@/components/shared/text-link";

export function DetailSection({ id, title, children }: { id: string; title: string; children: ReactNode }) {
  return (
    <section aria-labelledby={id} className="flex min-w-0 flex-col gap-3">
      <h2 id={id} className="text-lg font-semibold">
        {title}
      </h2>
      {children}
    </section>
  );
}

export function SackQuantity({ value, abbr = false }: { value: number; abbr?: boolean }) {
  return <Quantity value={value} unit="sc" also="kg" layout="inline" abbr={abbr} />;
}

export function PurchasePrice({ purchase }: { purchase: Purchase }) {
  const parts = purchaseParts(purchase);
  if (!parts) return <Money value={purchasePrice(purchase)} per="sc" />;
  return (
    <span className="flex flex-col whitespace-normal tabular-nums">
      {parts.map((part) => (
        <span key={partOrigin(part)}>{partsText([part])}</span>
      ))}
    </span>
  );
}

export function PartnerValue({ id, name, removed }: { id: string | null; name: string | null; removed: string }) {
  const canRead = useCan("partner:read");
  if (id === null || name === null) return <span className="wrap-anywhere">{removed}</span>;
  if (!canRead) return <span className="wrap-anywhere">{name}</span>;
  return (
    <TextLink href={partnerPath(id)} className="wrap-anywhere">
      {name}
    </TextLink>
  );
}

export function ProductValue({ id, name }: { id: string; name: string | null }) {
  const canRead = useCan("product:read");
  if (name === null) return <span>Produto removido</span>;
  if (!canRead) return <span className="wrap-anywhere">{name}</span>;
  return (
    <TextLink href={productPath(id)} className="wrap-anywhere">
      {name}
    </TextLink>
  );
}

export function HarvestValue({ id, name }: { id: string | null; name: string | null }) {
  const canRead = useCan("harvest:read");
  if (id === null) return <span>{WITHOUT_HARVEST_TEXT}</span>;
  if (name === null) return <span>Safra removida</span>;
  if (!canRead) return <span className="wrap-anywhere">{name}</span>;
  return (
    <TextLink href={harvestPath(id)} className="wrap-anywhere">
      {name}
    </TextLink>
  );
}

export type TitleSummaryFields = {
  title_id: string | null;
  title_description: string | null;
  title_amount: number | null;
  title_status: string | null;
  title_offset_only?: boolean;
  title_encontro_amount?: number;
  title_overdue: boolean | null;
  title_next_due_on: string | null;
  title_installments_count: number | null;
};

export function TitleSummary({
  record,
  kind,
  reverted = false,
  show = "due",
}: {
  record: TitleSummaryFields;
  kind: "payable" | "receivable";
  reverted?: boolean;
  show?: "due" | "amount";
}) {
  const canRead = useCan("title:read");
  if (record.title_id === null) return null;
  const text = record.title_description ?? "";
  const description = canRead ? shortText(text) : text;
  const count = record.title_installments_count ?? 1;
  return (
    <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
      {canRead ? (
        <TextLink href={titleHref(record.title_id, kind)} className="wrap-anywhere">
          {description}
        </TextLink>
      ) : (
        <span className="wrap-anywhere">{description}</span>
      )}
      {show === "amount" ? (
        <span className="text-muted-foreground">
          <Money value={record.title_amount} />
        </span>
      ) : count > 1 ? (
        <span className="text-muted-foreground tabular-nums">{`${formatCount(count)} parcelas`}</span>
      ) : record.title_next_due_on ? (
        <span className="text-muted-foreground">
          {"vence em "}
          <DateTime value={record.title_next_due_on} format="date" />
        </span>
      ) : null}
      {record.title_status ? (
        <TitleBadges
          kind={kind}
          status={record.title_status}
          offsetOnly={record.title_offset_only}
          offsetAmount={record.title_encontro_amount}
          overdue={record.title_overdue ?? false}
          reverted={reverted}
        />
      ) : null}
    </span>
  );
}

export function StatusLinks({ links }: { links: readonly { href: string; label: string }[] }) {
  if (links.length === 0) return null;
  return (
    <p className="flex flex-wrap gap-x-3 gap-y-1">
      {links.map((link) => (
        <TextLink key={link.href} href={link.href} className="text-current underline">
          {link.label}
        </TextLink>
      ))}
    </p>
  );
}

export function OperationSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-8">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-28" />
      <div className="flex flex-col gap-3">
        <Skeleton className="h-5 w-32" />
        {Array.from({ length: 5 }, (_, index) => (
          <Skeleton key={index} className="h-6" />
        ))}
      </div>
      <Skeleton className="h-24" />
    </div>
  );
}
