"use client";

import { TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useEffect, useId, useState, type RefCallback } from "react";

import { NoPermissionText } from "@/components/shared/record-combobox";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { todayInBrasilia } from "@/lib/period";
import { cn } from "@/lib/utils";

import { useBoardPricesOfDay, type BoardPrice } from "../api/board-prices";
import { brasiliaParts } from "../lib/moment";
import type { BoardPriceMoment } from "../lib/purchase-moment";
import { BoardPriceDialog } from "./board-price-dialog";
import { PICKER_LOAD_ERROR, type PickerAriaProps } from "./picker-select";

export const BOARD_PRICE_SELECT_TEXTS = {
  placeholder: "Escolha a lousa",
  noPermission: "Você não tem permissão para ver a lousa.",
  otherTime: "Se o preço foi combinado em outro horário do dia, escolha a lousa daquele horário.",
  post: "Lançar lousa",
  askSomeone: "Peça a quem lança a lousa.",
  now: "(em vigor agora)",
  lastOfDay: "(a última do dia)",
  fromDayBefore: "(vinda do dia anterior)",
  incomplete: "Informe a data e a hora para ver a lousa.",
};

export function missingBoardPriceText(productName: string | null): string {
  const product = productName ? `de ${productName}` : "deste produto";
  return `Não há lousa ${product} em vigor nesse momento.`;
}

export type BoardPriceOption = { entry: BoardPrice; price: string; range: string; note: string | null };

export function boardPriceOptions(entries: readonly BoardPrice[], date: string, today: string): BoardPriceOption[] {
  const ordered = [...entries].sort((a, b) => a.effective_at.localeCompare(b.effective_at));
  return ordered.map((entry, index) => {
    const start = brasiliaParts(entry.effective_at);
    const next = ordered[index + 1];
    const end = next ? brasiliaParts(next.effective_at).time : null;
    const carried = start.date < date;
    const price = formatMoney(entry.price_per_sack);
    if (!end) {
      return { entry, price, range: `desde ${start.time}`, note: date === today ? BOARD_PRICE_SELECT_TEXTS.now : BOARD_PRICE_SELECT_TEXTS.lastOfDay };
    }
    if (carried) return { entry, price, range: `até ${end}`, note: BOARD_PRICE_SELECT_TEXTS.fromDayBefore };
    return { entry, price, range: `das ${start.time} às ${end}`, note: null };
  });
}

export function singleBoardPriceText(entry: BoardPrice): string {
  const { date, time } = brasiliaParts(entry.effective_at);
  return `Lousa usada: ${formatMoney(entry.price_per_sack)} · desde ${time} de ${formatCalendarDate(date)}`;
}

export function boardPriceAt(entries: readonly BoardPrice[], at: BoardPriceMoment): BoardPrice | null {
  if (at === null) return null;
  return entries
    .filter((entry) => at === "latest" || Date.parse(entry.effective_at) <= at)
    .reduce<BoardPrice | null>(
      (last, entry) => (last && Date.parse(last.effective_at) >= Date.parse(entry.effective_at) ? last : entry),
      null,
    );
}

export function momentBoardPriceText(entry: BoardPrice, date: string, time: string): string {
  return `Lousa usada: ${formatMoney(entry.price_per_sack)} · em vigor às ${time} de ${formatCalendarDate(date)}`;
}

function OptionText({ option }: { option: BoardPriceOption }) {
  return (
    <span>
      {option.price}
      <span aria-hidden="true"> · </span>
      <span className="sr-only">, </span>
      {option.range}
      {option.note ? ` ${option.note}` : null}
    </span>
  );
}

export type BoardPriceSelectProps = PickerAriaProps & {
  id?: string;
  productId: string | null;
  productName: string | null;
  date: string | null;
  at?: BoardPriceMoment;
  time?: string;
  /** Shows and picks the last lousa posted, whatever the date and the time (CVR-05). */
  latest?: boolean;
  value: string | null;
  onChange: (value: string | null, entry: BoardPrice | null) => void;
  postHref?: string;
  disabled?: boolean;
  className?: string;
  ref?: RefCallback<HTMLElement>;
  onBlur?: () => void;
};

export function BoardPriceSelect({
  id,
  productId,
  productName,
  date: ownDate,
  at: ownAt,
  time = "",
  latest = false,
  value,
  onChange,
  postHref,
  disabled,
  className,
  ref,
  onBlur,
  ...aria
}: BoardPriceSelectProps) {
  const helpId = useId();
  const canRead = useCan("board_price:read");
  const canPost = useCan("board_price:create");
  const [today] = useState(() => todayInBrasilia());
  const date = latest ? today : ownDate;
  const at = latest ? "latest" : ownAt;
  const [posting, setPosting] = useState(false);
  const [posted, setPosted] = useState<string | null>(null);
  const ready = canRead && productId !== null && date !== null;
  const list = useBoardPricesOfDay(ready ? productId : null, ready ? date : null);
  const entries = list.data?.data ?? [];
  const options = date ? boardPriceOptions(entries, date, today) : [];
  const last = options.at(-1)?.entry ?? null;
  const known = options.some((option) => option.entry.id === value);
  const preferred = entries.find((entry) => entry.id === posted) ?? last;
  const loaded = list.data !== undefined;
  const picked = at === undefined ? null : boardPriceAt(entries, at);

  useEffect(() => {
    if (at !== undefined) {
      if ((loaded || at === null) && (picked?.id ?? null) !== value) onChange(picked?.id ?? null, picked);
      return;
    }
    if (!loaded || known) return;
    if (preferred) onChange(preferred.id, preferred);
    else if (value !== null) onChange(null, null);
  }, [at, picked, loaded, known, preferred, value, onChange]);

  if (!canRead) return <NoPermissionText id={id} text={BOARD_PRICE_SELECT_TEXTS.noPermission} />;

  if (at === null) {
    return (
      <p id={id} className={cn("text-sm text-muted-foreground", className)}>
        {BOARD_PRICE_SELECT_TEXTS.incomplete}
      </p>
    );
  }

  if (!ready) {
    return (
      <Select disabled>
        <SelectTrigger id={id} ref={ref} className={cn("w-full max-md:h-11", className)} {...aria}>
          <SelectValue placeholder={BOARD_PRICE_SELECT_TEXTS.placeholder} />
        </SelectTrigger>
      </Select>
    );
  }

  if (list.isPending) {
    return (
      <div role="status" aria-busy="true" className={className}>
        <span className="sr-only">Carregando…</span>
        <Skeleton className="h-9 max-md:h-11" />
      </div>
    );
  }

  if (list.isLoadingError) {
    return (
      <Button
        id={id}
        type="button"
        variant="outline"
        onClick={() => void list.refetch()}
        className={cn("w-full justify-start ", className)}
        {...aria}
      >
        {PICKER_LOAD_ERROR}
      </Button>
    );
  }

  const dialog = (
    <BoardPriceDialog
      open={posting}
      onOpenChange={setPosting}
      productId={productId}
      onPosted={(entry) => {
        setPosted(entry.id);
        void list.refetch();
      }}
    />
  );

  if (at === undefined ? options.length === 0 : picked === null) {
    return (
      <>
        <Alert id={id} variant="warning" role="status" className={className}>
          <TriangleAlert aria-hidden="true" />
          <AlertDescription className="flex min-w-0 flex-col items-start gap-2 wrap-anywhere">
            <p>{missingBoardPriceText(productName)}</p>
            {canPost && postHref ? (
              <Button asChild variant="outline" className="text-foreground">
                <Link href={postHref}>{BOARD_PRICE_SELECT_TEXTS.post}</Link>
              </Button>
            ) : canPost ? (
              <Button
                type="button"
                variant="outline"
                onClick={() => setPosting(true)}
                className="text-foreground"
              >
                {BOARD_PRICE_SELECT_TEXTS.post}
              </Button>
            ) : (
              <p>{BOARD_PRICE_SELECT_TEXTS.askSomeone}</p>
            )}
          </AlertDescription>
        </Alert>
        {dialog}
      </>
    );
  }

  if (picked) {
    return (
      <p
        id={id}
        ref={ref}
        tabIndex={-1}
        aria-describedby={aria["aria-describedby"]}
        className={cn("text-sm tabular-nums", className)}
      >
        {latest ? singleBoardPriceText(picked) : momentBoardPriceText(picked, date, time)}
      </p>
    );
  }

  if (options.length === 1 && last) {
    return (
      <>
        <p id={id} className={cn("text-sm tabular-nums", className)}>
          {singleBoardPriceText(last)}
        </p>
        {dialog}
      </>
    );
  }

  const describedBy = [aria["aria-describedby"], helpId].filter(Boolean).join(" ");

  return (
    <div className={cn("flex flex-col gap-1.5", className)}>
      <Select
        value={known && value ? value : ""}
        onValueChange={(next) => onChange(next, entries.find((entry) => entry.id === next) ?? null)}
        disabled={disabled}
        onOpenChange={(open) => {
          if (!open) onBlur?.();
        }}
      >
        <SelectTrigger
          id={id}
          ref={ref}
          className="w-full max-md:h-11"
          aria-invalid={aria["aria-invalid"]}
          aria-required={aria["aria-required"]}
          aria-describedby={describedBy}
        >
          <SelectValue placeholder={BOARD_PRICE_SELECT_TEXTS.placeholder} />
        </SelectTrigger>
        <SelectContent position="popper" align="start">
          {options.map((option) => (
            <SelectItem key={option.entry.id} value={option.entry.id}>
              <OptionText option={option} />
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
      <p id={helpId} className="text-sm text-muted-foreground">
        {BOARD_PRICE_SELECT_TEXTS.otherTime}
      </p>
      {dialog}
    </div>
  );
}
