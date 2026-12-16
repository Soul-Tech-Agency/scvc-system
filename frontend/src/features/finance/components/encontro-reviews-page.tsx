"use client";

import { Check, CircleCheck, Undo2 } from "lucide-react";
import { parseAsStringLiteral, useQueryState } from "nuqs";
import { useRef, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { FilterSelect } from "@/components/shared/filter-select";
import { Money } from "@/components/shared/formatted-values";
import { ListCount } from "@/components/shared/list-parts";
import { PageHeader } from "@/components/shared/page-header";
import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatCalendarDate, formatDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { useMediaQuery } from "@/lib/use-media-query";

import { useCheckEncontroReview, useEncontroReviews } from "../api/encontros";
import type { EncontroReviewItem, ReviewOperationKind } from "../api/encontro-paths";
import { ENCONTROS_TEXTS, REVIEW_TEXTS as TEXTS } from "../lib/encontro-texts";
import { memberName } from "../lib/not-charged-texts";
import { isForbidden } from "../lib/page-errors";
import { inputPurchasePath, purchasePath, salePath, titleHref, withdrawalPath } from "../lib/paths";
import { encontroRowId } from "./title-encontro";
import { EncontrosNav, useCanReadEncontros } from "./encontros-nav";

const STATUS_VALUES = ["pending", "checked", "all"] as const;

const CHECK_REFUSALS = ["conflict", "encontro_review_not_pending"] as const;

const OPERATION_PATH: Readonly<Record<ReviewOperationKind, (id: string) => string>> = {
  purchase: purchasePath,
  sale: salePath,
  withdrawal: withdrawalPath,
  input_purchase: inputPurchasePath,
};

const OPERATION_PERMISSION: Readonly<Record<ReviewOperationKind, string>> = {
  purchase: "purchase:read",
  sale: "sale:read",
  withdrawal: "withdrawal:read",
  input_purchase: "input_purchase:read",
};

function itemKey(item: EncontroReviewItem): string {
  return `${item.operation.kind}:${item.operation.id}:${item.encontro.id}`;
}

function operationName(item: EncontroReviewItem): string {
  return TEXTS.operation[item.operation.kind](item.operation.date);
}

function OperationCell({ item }: { item: EncontroReviewItem }) {
  const canRead = useCan(OPERATION_PERMISSION[item.operation.kind]);
  const name = operationName(item);
  return (
    <span className="flex flex-col items-start gap-1">
      {canRead ? (
        <TextLink href={OPERATION_PATH[item.operation.kind](item.operation.id)} className="max-md:min-h-11">
          {name}
        </TextLink>
      ) : (
        <span>{name}</span>
      )}
      <StatusBadge variant="secondary" icon={Undo2} label={TEXTS.undone} />
    </span>
  );
}

function TitleCell({ item }: { item: EncontroReviewItem }) {
  return (
    <span className="flex flex-col items-start gap-0.5">
      <TextLink href={titleHref(item.title.title_id, item.title.kind)} className="wrap-anywhere">
        {ENCONTROS_TEXTS.installment(item.title.description, item.title.installment_number)}
      </TextLink>
      <span className="text-sm text-muted-foreground">{TEXTS.side[item.title.kind]}</span>
    </span>
  );
}

function EncontroCell({ item }: { item: EncontroReviewItem }) {
  return (
    <span className="flex flex-col gap-0.5">
      <span className="tabular-nums">
        {`${formatCalendarDate(item.encontro.settled_on)} · `}
        <Money value={item.encontro.amount} />
      </span>
      <span className="line-clamp-2 text-sm text-muted-foreground wrap-anywhere">{`Motivo: ${item.encontro.reason}`}</span>
    </span>
  );
}

function ItemActions({
  item,
  isOwner,
  wide,
  onCheck,
}: {
  item: EncontroReviewItem;
  isOwner: boolean;
  wide: boolean;
  onCheck: () => void;
}) {
  const href = `${titleHref(item.title.title_id, item.title.kind)}#${encontroRowId(item.encontro.id)}`;
  return (
    <span className={wide ? "flex flex-col gap-2" : "flex flex-wrap justify-end gap-2"}>
      <Button asChild variant="outline" size={wide ? "default" : "sm"} className={wide ? "h-11 w-full" : undefined}>
        <a href={href} aria-label={TEXTS.seeName(item.encontro.settled_on, item.title.description)}>
          {TEXTS.see}
        </a>
      </Button>
      {item.checked ? (
        <StatusBadge variant="outline" icon={Check} label={TEXTS.checkedBadge} />
      ) : isOwner ? (
        <Button
          type="button"
          size={wide ? "default" : "sm"}
          data-review-check={itemKey(item)}
          aria-label={TEXTS.checkName(operationName(item))}
          className={wide ? "h-11 w-full" : undefined}
          onClick={onCheck}
        >
          {TEXTS.check}
        </Button>
      ) : null}
    </span>
  );
}

function SecondLine({ item }: { item: EncontroReviewItem }) {
  return (
    <span className="flex flex-col gap-0.5 text-sm text-muted-foreground">
      <span>{TEXTS.sentence}</span>
      {item.checked ? <span>{TEXTS.checkedLine(memberName(item.checked.by_name), formatDate(item.checked.at))}</span> : null}
    </span>
  );
}

function ReviewsList() {
  const isOwner = useIsOwner();
  const isDesktop = useMediaQuery("(min-width: 1024px)", true);
  const [status, setStatus] = useQueryState("situacao", parseAsStringLiteral(STATUS_VALUES).withDefault("pending"));
  const reviews = useEncontroReviews(status);
  const pending = useEncontroReviews("pending");
  const check = useCheckEncontroReview();
  const [checking, setChecking] = useState<EncontroReviewItem | null>(null);
  const nextFocus = useRef<string | null>(null);
  const opener = useRef<string | null>(null);
  const succeeded = useRef(false);

  if (isForbidden(reviews.error)) return <ForbiddenState />;

  const items = reviews.data;
  const pendingCount = pending.data ? pending.data.length : null;

  const startCheck = (item: EncontroReviewItem) => {
    const list = items ?? [];
    const index = list.findIndex((each) => itemKey(each) === itemKey(item));
    const next = list.slice(index + 1).find((each) => !each.checked) ?? list.slice(0, index).find((each) => !each.checked);
    nextFocus.current = next ? itemKey(next) : null;
    opener.current = itemKey(item);
    succeeded.current = false;
    setChecking(item);
  };

  const content = reviews.isPending ? (
    <div aria-busy="true" className="flex flex-col gap-2">
      <span className="sr-only">{ENCONTROS_TEXTS.loadingCount}</span>
      <Skeleton className="h-16" />
      <Skeleton className="h-16" />
      <Skeleton className="h-16" />
    </div>
  ) : reviews.isError ? (
    <ErrorAlert message={errorMessage(reviews.error)} onRetry={() => void reviews.refetch()} />
  ) : !items || items.length === 0 ? (
    status === "checked" ? (
      <EmptyState icon={CircleCheck} title={TEXTS.emptyChecked} description="" />
    ) : (
      <EmptyState icon={CircleCheck} title={TEXTS.emptyTitle} description={TEXTS.emptyText} />
    )
  ) : isDesktop ? (
    <div className="rounded-lg border">
      <Table>
        <caption className="sr-only">{TEXTS.caption}</caption>
        <TableHeader>
          <TableRow className="hover:bg-transparent">
            <TableHead scope="col" className="rounded-tl-lg bg-muted px-3">
              {TEXTS.columns.operation}
            </TableHead>
            <TableHead scope="col" className="bg-muted px-3">
              {TEXTS.columns.title}
            </TableHead>
            <TableHead scope="col" className="rounded-tr-lg bg-muted px-3">
              {TEXTS.columns.encontro}
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {items.map((item) => (
            <ReviewRows key={itemKey(item)} item={item} isOwner={isOwner} onCheck={() => startCheck(item)} />
          ))}
        </TableBody>
      </Table>
    </div>
  ) : (
    <ul aria-label={TEXTS.caption} className="flex flex-col gap-3">
      {items.map((item) => (
        <li key={itemKey(item)}>
          <article aria-label={operationName(item)} className="flex flex-col gap-2 rounded-lg border p-3 text-sm">
            <OperationCell item={item} />
            <TitleCell item={item} />
            <EncontroCell item={item} />
            <SecondLine item={item} />
            <ItemActions item={item} isOwner={isOwner} wide onCheck={() => startCheck(item)} />
          </article>
        </li>
      ))}
    </ul>
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title={ENCONTROS_TEXTS.title}
        description={TEXTS.description}
        count={<ListCount text={items ? TEXTS.count(items.length) : null} />}
      />
      <div className="mb-4">
        <EncontrosNav pendingCount={pendingCount} />
      </div>
      <div className="mb-4 flex justify-end">
        <FilterSelect
          label={TEXTS.status}
          options={TEXTS.statusOptions.filter((option) => option.value !== "pending")}
          allLabel={TEXTS.statusOptions[0].label}
          allOptionLabel={TEXTS.statusOptions[0].label}
          value={status === "pending" ? null : status}
          onChange={(next) => void setStatus(STATUS_VALUES.find((each) => each === next) ?? null)}
        />
      </div>
      {content}
      <ConfirmDialog
        open={checking !== null}
        onOpenChange={(open) => {
          if (!open) setChecking(null);
        }}
        title={TEXTS.confirmTitle}
        description={TEXTS.confirmBody}
        confirmLabel={TEXTS.confirm}
        pendingLabel={TEXTS.confirming}
        variant="default"
        codes={CHECK_REFUSALS}
        onConfirm={async () => {
          if (!checking) return;
          await check.mutateAsync({
            offset_id: checking.encontro.id,
            operation_kind: checking.operation.kind,
            operation_id: checking.operation.id,
          });
          succeeded.current = true;
          notify.success(TEXTS.checked);
        }}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          const key = succeeded.current ? nextFocus.current : opener.current;
          const button = key ? document.querySelector<HTMLElement>(`[data-review-check="${key}"]`) : null;
          if (button) button.focus();
          else focusPageHeading();
        }}
      />
    </div>
  );
}

function ReviewRows({ item, isOwner, onCheck }: { item: EncontroReviewItem; isOwner: boolean; onCheck: () => void }) {
  return (
    <>
      <TableRow className="border-b-0 hover:bg-transparent">
        <TableCell className="px-3 align-top whitespace-normal">
          <OperationCell item={item} />
        </TableCell>
        <TableCell className="px-3 align-top whitespace-normal">
          <TitleCell item={item} />
        </TableCell>
        <TableCell className="px-3 align-top whitespace-normal">
          <EncontroCell item={item} />
        </TableCell>
      </TableRow>
      <TableRow className="hover:bg-transparent">
        <TableCell colSpan={3} className="px-3 pt-0 pb-3 whitespace-normal">
          <span className="flex flex-wrap items-end justify-between gap-3">
            <SecondLine item={item} />
            <ItemActions item={item} isOwner={isOwner} wide={false} onCheck={onCheck} />
          </span>
        </TableCell>
      </TableRow>
    </>
  );
}

export function EncontroReviewsPage() {
  const canRead = useCanReadEncontros();
  return canRead ? <ReviewsList /> : <ForbiddenState />;
}

