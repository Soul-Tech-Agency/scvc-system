"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { CircleAlert } from "lucide-react";
import { useEffect, useRef, useState, type ClipboardEvent, type KeyboardEvent } from "react";
import { useForm, useWatch, type Control } from "react-hook-form";

import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { EmptyValue, Money, Quantity } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { PendingButton } from "@/components/shared/pending-button";
import { RefusedTitleLink, TITLE_HAS_SETTLEMENTS } from "@/components/shared/settled-title-notice";
import { SubmitButton } from "@/components/shared/submit-button";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { useActiveCompany, useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage, isApiError, isNetworkError, NETWORK_ERROR_CODE } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { isGrain } from "@/lib/product-categories";
import {
  movementKeys,
  type ManualReversal,
  type Movement,
  type MovementLine,
} from "@/lib/records/movements";
import { productUnitSymbol } from "@/lib/units";
import { useReturnFocus } from "@/lib/use-return-focus";
import { cn } from "@/lib/utils";

import { useReverseManualMovement } from "../api/movements";
import { errorBalanceOf, type ErrorBalance } from "../lib/error-balance";
import { harvestText, NOT_FOR_GRAIN_TEXT, ownerText } from "../lib/labels";
import {
  MANUAL_REVERSE_TEXTS as TEXTS,
  closingHarvestId,
  companyStockNumbers,
  coveredTicketOf,
  isIncreaseAdjustment,
  manualReverseSentences,
  manualReverseSuccess,
  manualReverseTitle,
  negativeConfirmText,
  negativeTitle,
  quantityDirection,
  type CoveredTicket,
} from "../lib/manual-reversal";
import {
  REVERSE_REASON_MAX,
  reverseReasonLength,
  reverseReasonSchema,
  singleLine,
  type ReverseReasonInput,
  type ReverseReasonValues,
} from "../schemas/reverse-reason-schema";

const NOT_REVERSIBLE = "movement_not_reversible";
const EXIT_COVERS_TICKET = "exit_covers_ticket";
const CLOSING_IN_FORCE = "harvest_closing_in_force";
const INSUFFICIENT_STOCK = "insufficient_stock";
const NEGATIVE_UNCONFIRMED = "negative_balance_unconfirmed";
const CLOSE_CODES = ["conflict", "forbidden", "not_found"];
const FIELDSET_OUT_OF_LAYOUT_SO_THE_SCROLL_AREA_SHRINKS = "contents";

const API_ERRORS: ApiErrorOptions<ReverseReasonInput> = {
  codes: Object.fromEntries(
    [NOT_REVERSIBLE, EXIT_COVERS_TICKET, TITLE_HAS_SETTLEMENTS, CLOSING_IN_FORCE, INSUFFICIENT_STOCK, NEGATIVE_UNCONFIRMED, NETWORK_ERROR_CODE].map(
      (code) => [code, "none" as const],
    ),
  ),
};

type Refusal =
  | { kind: "blocked"; message: string; ticket?: CoveredTicket | null; settled?: unknown }
  | { kind: "closing"; message: string; harvestId: string | null }
  | { kind: "stock"; message: string; numbers: string | null }
  | { kind: "network" };

type NegativeStep = { text: string; reason: string | null };

function Counter({ control }: { control: Control<ReverseReasonInput, unknown, ReverseReasonValues> }) {
  const reason = useWatch({ control, name: "reason" });
  const length = reverseReasonLength(reason);
  return (
    <>
      <span aria-hidden="true" className={cn("tabular-nums", length > REVERSE_REASON_MAX && "text-destructive")}>
        {`${length}/${REVERSE_REASON_MAX}`}
      </span>
      <span className="sr-only" aria-live="polite">
        {length >= REVERSE_REASON_MAX ? TEXTS.reasonLimit : ""}
      </span>
    </>
  );
}

function insertWithoutBreaks(event: ClipboardEvent<HTMLInputElement>, onChange: (value: string) => void) {
  const pasted = event.clipboardData.getData("text");
  if (!/[\r\n\t]/.test(pasted)) return;
  event.preventDefault();
  const input = event.currentTarget;
  const start = input.selectionStart ?? input.value.length;
  const end = input.selectionEnd ?? start;
  const text = singleLine(pasted);
  onChange(`${input.value.slice(0, start)}${text}${input.value.slice(end)}`);
  const caret = start + text.length;
  requestAnimationFrame(() => input.setSelectionRange(caret, caret));
}

function keepEnterFromSubmitting(event: KeyboardEvent<HTMLInputElement>) {
  if (event.key === "Enter") event.preventDefault();
}

function Summary({
  kind,
  movement,
  line,
}: {
  kind: ManualReversal;
  movement: Movement;
  line: MovementLine;
}) {
  const grain = isGrain(line.category);
  const unit = productUnitSymbol(line.unit);
  return (
    <section aria-labelledby="o-que-e-desfeito" className="flex flex-col gap-2">
      <h3 id="o-que-e-desfeito" className="text-sm font-semibold">
        {TEXTS.summary}
      </h3>
      <LabeledValueList className="gap-2">
        <LabeledValue label="Produto" value={line.product_name ?? ""} />
        <LabeledValue label="Dono" value={ownerText(line)} />
        <LabeledValue
          label="Quantidade"
          value={
            <span className="inline-flex flex-wrap items-baseline gap-x-1">
              {unit ? (
                <Quantity
                  value={Math.abs(line.quantity)}
                  unit={unit}
                  also={grain && unit === "kg" ? "sc" : undefined}
                  abbr={grain}
                />
              ) : (
                <span className="tabular-nums">{Math.abs(line.quantity)}</span>
              )}{" "}
              <span>{quantityDirection(kind, line)}</span>
            </span>
          }
        />
        {grain ? null : <LabeledValue label="Custo" value={<Money value={Math.abs(line.cost)} />} />}
        {movement.used_in_harvest_name ? (
          <LabeledValue label="Usado na safra" value={movement.used_in_harvest_name} />
        ) : null}
        {grain ? (
          <LabeledValue label="Safra" value={harvestText(line) ?? <EmptyValue hiddenText={NOT_FOR_GRAIN_TEXT} />} />
        ) : null}
      </LabeledValueList>
    </section>
  );
}

function RefusalAlert({
  refusal,
  kind,
  line,
}: {
  refusal: Refusal;
  kind: ManualReversal;
  line: MovementLine | null;
}) {
  const canReadHarvests = useCan("harvest:read");
  const canReadReports = useCan("finance_report:read");
  const canReadTickets = useCan("ticket:read");
  const owner = useIsOwner();
  if (refusal.kind === "network") {
    return (
      <Alert variant="destructive" role="alert">
        <CircleAlert aria-hidden="true" />
        <AlertDescription>
          <p>{TEXTS.network}</p>
        </AlertDescription>
      </Alert>
    );
  }
  return (
    <Alert variant="destructive" role="alert">
      <CircleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-1">
        <p>{refusal.message}</p>
        {refusal.kind === "blocked" && refusal.ticket && canReadTickets ? (
          <TextLink href={`/balanca/tickets/${encodeURIComponent(refusal.ticket.id)}`}>
            {`Ver o ticket ${refusal.ticket.code}`}
          </TextLink>
        ) : null}
        {refusal.kind === "blocked" && refusal.settled ? <RefusedTitleLink error={refusal.settled} /> : null}
        {refusal.kind === "stock" ? (
          <>
            {isIncreaseAdjustment(kind, line) ? <p>{TEXTS.companyStockLacks}</p> : null}
            {refusal.numbers ? <p className="tabular-nums">{refusal.numbers}</p> : null}
          </>
        ) : null}
        {refusal.kind === "closing" ? (
          <>
            {owner ? null : <p>{TEXTS.ownerReopens}</p>}
            {canReadHarvests && canReadReports && refusal.harvestId ? (
              <TextLink href={`/estoque/safras/${encodeURIComponent(refusal.harvestId)}`}>
                {TEXTS.closingLink}
              </TextLink>
            ) : null}
          </>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

export type ManualReverseDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  kind: ManualReversal;
  movement: Movement;
  line: MovementLine | null;
  onReversed: (movement: Movement) => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function ManualReverseDialog({
  open,
  onOpenChange,
  kind,
  movement,
  line,
  onReversed,
  onCloseAutoFocus,
}: ManualReverseDialogProps) {
  const queryClient = useQueryClient();
  const isFarm = useActiveCompany()?.company.kind === "farm";
  const reverse = useReverseManualMovement(movement.id);
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const [refusal, setRefusal] = useState<Refusal | null>(null);
  const [negative, setNegative] = useState<NegativeStep | null>(null);
  const [wasOpen, setWasOpen] = useState(open);
  const backButton = useRef<HTMLButtonElement>(null);
  const confirmButton = useRef<HTMLButtonElement>(null);
  const refusalBox = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (refusal) refusalBox.current?.scrollIntoView({ block: "nearest" });
  }, [refusal]);
  const returnToConfirm = useRef(false);
  const form = useForm<ReverseReasonInput, unknown, ReverseReasonValues>({
    resolver: zodResolver(reverseReasonSchema),
    mode: "onTouched",
    defaultValues: { reason: "" },
  });

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setRefusal(null);
      setNegative(null);
      form.reset({ reason: "" });
    }
  }

  useEffect(() => {
    if (negative) {
      backButton.current?.focus();
    } else if (returnToConfirm.current) {
      returnToConfirm.current = false;
      confirmButton.current?.focus();
    }
  }, [negative]);

  const productName = line?.product_name ?? null;
  const pending = reverse.isPending || form.formState.isSubmitting;
  const blocked = refusal?.kind === "blocked";

  const send = async (reason: string | null, confirmNegativeBalance: boolean) => {
    const result = await reverse.mutateAsync({ reason, confirmNegativeBalance });
    notify.success(manualReverseSuccess(kind, result.negative_balances, line));
    onReversed(result.data);
    onOpenChange(false);
  };

  const rereadMovement = () => void queryClient.invalidateQueries({ queryKey: movementKeys.all });

  const refusalOf = (error: unknown): Refusal | null => {
    if (isNetworkError(error)) return { kind: "network" };
    if (!isApiError(error)) return null;
    if (error.code === NOT_REVERSIBLE) return { kind: "blocked", message: error.message };
    if (error.code === EXIT_COVERS_TICKET) {
      return { kind: "blocked", message: error.message, ticket: coveredTicketOf(error) };
    }
    if (error.code === TITLE_HAS_SETTLEMENTS) {
      return { kind: "blocked", message: error.message, settled: error };
    }
    if (error.code === CLOSING_IN_FORCE) {
      return { kind: "closing", message: error.message, harvestId: closingHarvestId(error, movement, line) };
    }
    if (error.code === INSUFFICIENT_STOCK) {
      const balance: ErrorBalance | null = errorBalanceOf(error);
      return { kind: "stock", message: error.message, numbers: companyStockNumbers(balance, line) };
    }
    return null;
  };

  const handleFailure = (error: unknown) => {
    const next = refusalOf(error);
    if (next) {
      setRefusal(next);
      if (next.kind === "blocked") rereadMovement();
      return;
    }
    if (isApiError(error) && CLOSE_CODES.includes(error.code)) {
      if (error.code === "conflict") rereadMovement();
      onOpenChange(false);
    }
  };

  const onSubmit = async ({ reason }: ReverseReasonValues) => {
    setRefusal(null);
    try {
      await send(reason, false);
    } catch (error) {
      if (isApiError(error) && error.code === NEGATIVE_UNCONFIRMED) {
        setNegative({ text: negativeConfirmText(error, errorBalanceOf(error), line), reason });
      } else {
        handleFailure(error);
      }
      throw error;
    }
  };

  const goBack = () => {
    if (reverse.isPending) return;
    returnToConfirm.current = true;
    setNegative(null);
  };

  const confirmNegative = async () => {
    if (!negative || reverse.isPending) return;
    try {
      await send(negative.reason, true);
    } catch (error) {
      returnToConfirm.current = true;
      setNegative(null);
      if (isApiError(error) && error.code === "invalid" && error.field === "reason") {
        form.setError("reason", { type: error.code, message: error.message }, { shouldFocus: true });
        returnToConfirm.current = false;
        return;
      }
      handleFailure(error);
      if (!refusalOf(error)) notify.error(errorMessage(error));
    }
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (pending) return;
        if (!next && negative) {
          goBack();
          return;
        }
        onOpenChange(next);
      }}
    >
      <DialogContent
        className="flex max-h-[calc(100dvh-2rem)] flex-col sm:max-w-lg [&>form]:flex [&>form]:min-h-0 [&>form]:flex-col [&>form]:gap-4"
        showCloseButton={!pending && !negative && !blocked}
        onOpenAutoFocus={(event) => {
          returnFocus.onOpenAutoFocus();
          event.preventDefault();
          form.setFocus("reason");
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onEscapeKeyDown={(event) => {
          if (pending) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (pending || negative) event.preventDefault();
        }}
      >
        {negative ? (
          <>
            <DialogHeader>
              <DialogTitle>{negativeTitle(line)}</DialogTitle>
              <DialogDescription className="tabular-nums">{negative.text}</DialogDescription>
            </DialogHeader>
            <DialogFooter>
              <Button
                ref={backButton}
                type="button"
                variant="outline"
                disabled={reverse.isPending}
                onClick={goBack}
              >
                {TEXTS.back}
              </Button>
              <PendingButton
                type="button"
                pending={reverse.isPending}
                pendingLabel={TEXTS.pending}
                onClick={() => void confirmNegative()}
              >
                {TEXTS.confirmNegative}
              </PendingButton>
            </DialogFooter>
          </>
        ) : (
          <>
            <DialogHeader>
              <DialogTitle>{manualReverseTitle(kind, productName)}</DialogTitle>
              <DialogDescription asChild>
                <div className="flex flex-col gap-2">
                  {manualReverseSentences(kind, movement, line, isFarm).map((sentence) => (
                    <p key={sentence}>{sentence}</p>
                  ))}
                </div>
              </DialogDescription>
            </DialogHeader>
            <Form
              form={form}
              onSubmit={onSubmit}
              apiErrors={API_ERRORS}
              warnOnLeave={false}
              className={FIELDSET_OUT_OF_LAYOUT_SO_THE_SCROLL_AREA_SHRINKS}
            >
              <div className="-mx-1 flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-1 pb-1">
                {line ? <Summary kind={kind} movement={movement} line={line} /> : null}
                <FormField
                  control={form.control}
                  name="reason"
                  label={TEXTS.reason}
                  optional
                  description={TEXTS.reasonHint}
                  note={<Counter control={form.control} />}
                  render={({ field, controlProps }) => (
                    <Input
                      {...controlProps}
                      {...field}
                      autoComplete="off"
                      disabled={blocked}
                      onChange={(event) => field.onChange(singleLine(event.target.value))}
                      onPaste={(event) => insertWithoutBreaks(event, field.onChange)}
                      onKeyDown={keepEnterFromSubmitting}
                    />
                  )}
                />
                {refusal ? (
                  <div ref={refusalBox} className="scroll-mb-2">
                    <RefusalAlert refusal={refusal} kind={kind} line={line} />
                  </div>
                ) : null}
              </div>
              <DialogFooter>
                {blocked ? (
                  <Button type="button" onClick={() => onOpenChange(false)}>
                    {TEXTS.close}
                  </Button>
                ) : (
                  <>
                    <Button
                      type="button"
                      variant="outline"
                      disabled={pending}
                      onClick={() => onOpenChange(false)}
                    >
                      {TEXTS.cancel}
                    </Button>
                    <SubmitButton
                      ref={confirmButton}
                      variant="destructive"
                      pendingLabel={TEXTS.pending}
                    >
                      {TEXTS.confirm}
                    </SubmitButton>
                  </>
                )}
              </DialogFooter>
            </Form>
          </>
        )}
      </DialogContent>
    </Dialog>
  );
}
