"use client";

import type { UseInfiniteQueryResult } from "@tanstack/react-query";
import { useEffect, useRef, type ReactNode } from "react";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { PendingButton } from "@/components/shared/pending-button";
import { ChoiceOption } from "@/components/shared/radio-field";
import { SearchInput } from "@/components/shared/search-input";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { RadioGroup } from "@/components/ui/radio-group";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { formatCount, formatDate } from "@/lib/formatters";
import { formatWeightKg } from "@/lib/units";
import { useMediaQuery } from "@/lib/use-media-query";
import { useReturnFocus } from "@/lib/use-return-focus";

import type { ExitTicket } from "../api/exit-tickets";
import { DETAIL_TEXTS } from "./invoice-details";
import { AlertButton, BlocksSkeleton, ErrorNotice, REFRESH_LABEL, RETRY_LABEL } from "./page-parts";

export const TICKET_WINDOW_TEXTS = {
  search: "Buscar por placa ou código",
  loadMore: "Carregar mais",
  loadingMore: "Carregando…",
  chooseTicket: "Escolha um ticket.",
  link: "Ligar a nota",
  linking: "Ligando…",
} as const;

const REFUSED: readonly number[] = [403, 404, 409, 422];

export function focusValue(id: string) {
  const value = document.getElementById(id);
  (value?.querySelector("a") ?? value)?.focus();
}

type ChoicesProps<TItem> = {
  query: UseInfiniteQueryResult<TItem[]>;
  search?: string;
  onSearch?: (search: string) => void;
  chosenId: string | null;
  onChoose: (id: string | null) => void;
  optionOf: (item: TItem) => { label: string; description: string };
  countText: (count: number) => string;
  label: string;
  emptyText: string;
  disabled: boolean;
  below: string;
};

export function WindowChoices<TItem extends { id: string }>({
  query,
  search = "",
  onSearch,
  chosenId,
  onChoose,
  optionOf,
  countText,
  label,
  emptyText,
  disabled,
  below,
}: ChoicesProps<TItem>) {
  const list = useRef<HTMLDivElement>(null);
  const firstNew = useRef<number | null>(null);
  const items = query.data ?? [];
  const empty = query.isSuccess && items.length === 0;

  useEffect(() => {
    list.current
      ?.querySelector("[aria-checked='true']")
      ?.closest("label")
      ?.scrollIntoView({ block: "nearest" });
  }, [below]);

  useEffect(() => {
    const index = firstNew.current;
    if (index === null || items.length <= index) return;
    firstNew.current = null;
    if (document.activeElement instanceof HTMLInputElement) return;
    list.current?.querySelectorAll<HTMLElement>("[role='radio']")[index]?.focus();
  }, [items.length]);

  return (
    <>
      {onSearch ? (
        <SearchInput
          value={search}
          onSearch={(value) => {
            if (value !== search) onChoose(null);
            firstNew.current = null;
            onSearch(value);
          }}
          label={TICKET_WINDOW_TEXTS.search}
          placeholder={TICKET_WINDOW_TEXTS.search}
          className="md:w-full xl:w-full"
        />
      ) : null}
      <p role="status" className={empty ? "text-sm text-muted-foreground" : "sr-only"}>
        {empty ? emptyText : query.isSuccess ? countText(items.length) : null}
      </p>
      {query.isLoadingError ? (
        <ErrorNotice message={errorMessage(query.error)}>
          <AlertButton onClick={() => void query.refetch()}>{RETRY_LABEL}</AlertButton>
        </ErrorNotice>
      ) : null}
      {query.isPending ? <BlocksSkeleton blocks={3} /> : null}
      {items.length > 0 ? (
        <div ref={list} className="-mx-6 flex min-h-24 flex-col gap-2 overflow-y-auto px-6 py-1">
          <RadioGroup
            value={chosenId ?? ""}
            onValueChange={onChoose}
            disabled={disabled}
            aria-label={label}
            className="gap-2"
          >
            {items.map((item) => (
              <ChoiceOption key={item.id} option={{ value: item.id, ...optionOf(item) }} />
            ))}
          </RadioGroup>
          {query.isFetchNextPageError ? <ErrorNotice message={errorMessage(query.error)} /> : null}
          {query.hasNextPage ? (
            <PendingButton
              type="button"
              variant="outline"
              pending={query.isFetchingNextPage}
              pendingLabel={TICKET_WINDOW_TEXTS.loadingMore}
              onClick={() => {
                firstNew.current = items.length;
                void query.fetchNextPage();
              }}
              className="max-md:h-11"
            >
              {TICKET_WINDOW_TEXTS.loadMore}
            </PendingButton>
          ) : null}
        </div>
      ) : null}
    </>
  );
}

export function TicketChoices({
  nameOf,
  ...choices
}: Omit<ChoicesProps<ExitTicket>, "optionOf" | "countText"> & { nameOf: (ticket: ExitTicket) => string }) {
  return (
    <WindowChoices
      {...choices}
      optionOf={(ticket) => ({
        label: `Ticket ${ticket.scale_code} · ${formatDate(ticket.second_weighing_at)}`,
        description: `${nameOf(ticket)} · ${formatWeightKg(ticket.final_weight_kg)}`,
      })}
      countText={(count) => (count === 1 ? "1 ticket" : `${formatCount(count)} tickets`)}
    />
  );
}

export function TicketWindowEnd({
  missing,
  problem,
  problemHelp,
  pending,
  disabled = false,
  onLink,
  onClose,
  onRefresh,
}: {
  missing: string | null;
  problem: unknown;
  problemHelp?: ReactNode;
  pending: boolean;
  disabled?: boolean;
  onLink: () => void;
  onClose: () => void;
  onRefresh: () => void;
}) {
  return (
    <>
      {missing ? (
        <p role="alert" className="text-sm text-destructive">
          {missing}
        </p>
      ) : null}
      {problem ? (
        <ErrorNotice message={errorMessage(problem)}>
          {problemHelp}
          {isApiError(problem) && problem.status === 409 ? (
            <AlertButton onClick={onRefresh}>{REFRESH_LABEL}</AlertButton>
          ) : null}
        </ErrorNotice>
      ) : null}
      <DialogFooter>
        <Button type="button" variant="outline" disabled={pending} onClick={onClose}>
          {CANCEL_LABEL}
        </Button>
        <PendingButton
          type="button"
          pending={pending}
          pendingLabel={TICKET_WINDOW_TEXTS.linking}
          disabled={disabled || (isApiError(problem) && REFUSED.includes(problem.status))}
          onClick={onLink}
        >
          {TICKET_WINDOW_TEXTS.link}
        </PendingButton>
      </DialogFooter>
    </>
  );
}

export function TicketWindow({
  title = DETAIL_TEXTS.linkTicket,
  description,
  hasSearch = true,
  pending,
  open,
  onOpenChange,
  onCloseAutoFocus,
  children,
}: {
  title?: string;
  description: string;
  hasSearch?: boolean;
  pending: boolean;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCloseAutoFocus: (event: Event) => void;
  children: ReactNode;
}) {
  const isTouch = useMediaQuery("(pointer: coarse)");
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!pending) onOpenChange(next);
      }}
    >
      <DialogContent
        showCloseButton={!pending}
        className="flex flex-col gap-4 sm:max-w-lg"
        onEscapeKeyDown={(event) => {
          if (pending) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (pending) event.preventDefault();
        }}
        onOpenAutoFocus={(event) => {
          returnFocus.onOpenAutoFocus();
          if (hasSearch && !isTouch) return;
          event.preventDefault();
          if (event.currentTarget instanceof HTMLElement) event.currentTarget.focus();
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription className="tabular-nums">{description}</DialogDescription>
        </DialogHeader>
        {children}
      </DialogContent>
    </Dialog>
  );
}
