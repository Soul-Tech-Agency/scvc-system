"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { CircleAlert, Info } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useMemo, useRef, useState } from "react";
import { useForm, useWatch, type Control } from "react-hook-form";

import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { QuantityInput } from "@/components/shared/quantity-input";
import { SubmitButton } from "@/components/shared/submit-button";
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
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError, isNetworkError, NETWORK_ERROR_CODE } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import type { Movement } from "@/lib/records/movements";
import { formatQuantity, gramsToSacaHundredths } from "@/lib/units";
import { useReturnFocus } from "@/lib/use-return-focus";
import { cn } from "@/lib/utils";

import {
  NEGATIVE_COVER_EXCEEDS,
  NEGATIVE_COVER_NOT_CHOSEN,
  NEGATIVE_COVER_SETTLED,
  useRegisterCoverEntry,
} from "../api/cover-entry";
import {
  COVER_REASON_MAX,
  coverEntrySchema,
  coverReasonLength,
  type CoverEntryInput,
  type CoverEntryValues,
} from "../schemas/cover-entry-schema";

export const COVER_ENTRY_TEXTS = {
  open: "Lançar entrada",
  quantity: "Quantidade (kg)",
  reason: "Motivo",
  useRemaining: "Usar o que falta",
  cancel: "Cancelar",
  confirm: "Lançar entrada",
  pending: "Lançando…",
  refresh: "Atualizar",
  seeAdjustment: "Ver o ajuste",
  covered: "Entrada lançada. O saldo negativo foi coberto.",
  network: "Sem conexão com o servidor. Confira a internet e tente de novo.",
} as const;

const FIELD_ERRORS = ["reason", "lines.0.quantity"];

const API_ERRORS: ApiErrorOptions<CoverEntryInput> = {
  fields: { "lines.0.quantity": "quantity" },
  codes: Object.fromEntries(
    [NEGATIVE_COVER_EXCEEDS, NEGATIVE_COVER_SETTLED, NEGATIVE_COVER_NOT_CHOSEN, NETWORK_ERROR_CODE].map(
      (code) => [code, "none" as const],
    ),
  ),
  fallback: "none",
};

type Refusal =
  | { kind: "exceeds" | "not-chosen" | "other"; message: string }
  | { kind: "settled"; message: string }
  | { kind: "network" };

export function coverTitle(productName: string): string {
  return `Lançar entrada de ${productName}`;
}

export function coverDefaultReason(harvestName: string): string {
  return `Entrada que faltou na safra ${harvestName}`;
}

export function coverSuccessText(left: number): string {
  if (left <= 0) return COVER_ENTRY_TEXTS.covered;
  const unit = gramsToSacaHundredths(left) === 0 ? "kg" : "sc";
  return `Entrada lançada. Falta cobrir ${formatQuantity(left, unit)}.`;
}

function Counter({ control }: { control: Control<CoverEntryInput, unknown, CoverEntryValues> }) {
  const reason = useWatch({ control, name: "reason" });
  const length = coverReasonLength(reason);
  return (
    <span aria-hidden="true" className={cn("tabular-nums", length > COVER_REASON_MAX && "text-destructive")}>
      {`${length}/${COVER_REASON_MAX}`}
    </span>
  );
}

function QuantityHelper({
  control,
  remaining,
}: {
  control: Control<CoverEntryInput, unknown, CoverEntryValues>;
  remaining: number;
}) {
  const quantity = useWatch({ control, name: "quantity" });
  const sacks = typeof quantity === "number" && quantity > 0 ? `= ${formatQuantity(quantity, "sc")}. ` : "";
  return (
    <span className="tabular-nums">{`${sacks}Pode lançar até ${formatQuantity(remaining, "kg")}.`}</span>
  );
}

function RefusalAlert({ refusal, onRefresh }: { refusal: Refusal; onRefresh: () => void }) {
  if (refusal.kind === "network") {
    return (
      <Alert variant="destructive" role="alert">
        <CircleAlert aria-hidden="true" />
        <AlertDescription>
          <p>{COVER_ENTRY_TEXTS.network}</p>
        </AlertDescription>
      </Alert>
    );
  }
  const info = refusal.kind === "settled";
  return (
    <Alert variant={info ? "info" : "destructive"} role="alert">
      {info ? <Info aria-hidden="true" /> : <CircleAlert aria-hidden="true" />}
      <AlertDescription className="flex flex-col items-start gap-2">
        <p>{refusal.message}</p>
        {refusal.kind === "other" ? null : (
          <Button type="button" variant="outline" size="sm" className="max-sm:h-11" onClick={onRefresh}>
            {COVER_ENTRY_TEXTS.refresh}
          </Button>
        )}
      </AlertDescription>
    </Alert>
  );
}

export type CoverEntryDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  closingId: string;
  productId: string;
  productName: string;
  harvestId: string;
  harvestName: string;
  remaining: number;
  onRefresh: () => void;
  onCovered?: (movement: Movement, left: number) => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function CoverEntryDialog({
  open,
  onOpenChange,
  closingId,
  productId,
  productName,
  harvestId,
  harvestName,
  remaining,
  onRefresh,
  onCovered,
  onCloseAutoFocus,
}: CoverEntryDialogProps) {
  const router = useRouter();
  const register = useRegisterCoverEntry();
  const canSeeMovements = useCan("movement:read");
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const [refusal, setRefusal] = useState<Refusal | null>(null);
  const [status, setStatus] = useState("");
  const [shown, setShown] = useState(open);
  const schema = useMemo(
    () => coverEntrySchema({ remaining, productName, harvestName }),
    [remaining, productName, harvestName],
  );
  const form = useForm<CoverEntryInput, unknown, CoverEntryValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: { quantity: remaining, reason: coverDefaultReason(harvestName) },
  });

  if (open !== shown) {
    setShown(open);
    if (open) setRefusal(null);
  }

  const wasOpen = useRef(open);
  useEffect(() => {
    const reopened = open && !wasOpen.current;
    wasOpen.current = open;
    if (reopened) {
      form.reset({ quantity: remaining, reason: coverDefaultReason(harvestName) });
    } else if (open && form.getValues("quantity") !== remaining) {
      form.setValue("quantity", remaining, { shouldValidate: form.formState.isSubmitted });
    }
  }, [open, remaining, harvestName, form]);

  const pending = register.isPending || form.formState.isSubmitting;

  const refreshAfter = (closing: boolean) => {
    setRefusal(null);
    if (closing) onOpenChange(false);
    onRefresh();
  };

  const onSubmit = async ({ quantity, reason }: CoverEntryValues) => {
    setRefusal(null);
    try {
      const movement = await register.mutateAsync({ closingId, productId, harvestId, quantity, reason });
      const left = Math.max(remaining - quantity, 0);
      const text = coverSuccessText(left);
      notify.success(
        text,
        canSeeMovements
          ? {
              action: {
                label: COVER_ENTRY_TEXTS.seeAdjustment,
                onClick: () => router.push(`/estoque/movimentos/${movement.id}`),
              },
            }
          : {},
      );
      setStatus(text);
      onOpenChange(false);
      onCovered?.(movement, left);
      onRefresh();
    } catch (error) {
      if (isNetworkError(error)) {
        setRefusal({ kind: "network" });
      } else if (isApiError(error)) {
        if (error.code === NEGATIVE_COVER_EXCEEDS) setRefusal({ kind: "exceeds", message: error.message });
        else if (error.code === NEGATIVE_COVER_SETTLED) setRefusal({ kind: "settled", message: error.message });
        else if (error.code === NEGATIVE_COVER_NOT_CHOSEN) {
          setRefusal({ kind: "not-chosen", message: error.message });
        } else if (error.status === 404) {
          refreshAfter(true);
        } else if (error.status === 403) {
          notify.error(error.message);
        } else if (!(error.code === "invalid" && FIELD_ERRORS.includes(error.field ?? ""))) {
          setRefusal({ kind: "other", message: error.message });
        }
      } else {
        setRefusal({ kind: "other", message: errorMessage(error) });
      }
      throw error;
    }
  };

  return (
    <>
      <span className="sr-only" role="status" aria-live="polite">
        {status}
      </span>
      <Dialog
        open={open}
        onOpenChange={(next) => {
          if (pending) return;
          onOpenChange(next);
        }}
      >
        <DialogContent
          className="flex max-h-[calc(100dvh-2rem)] flex-col sm:max-w-lg [&>form]:flex [&>form]:min-h-0 [&>form]:flex-col [&>form]:gap-4"
          showCloseButton={!pending}
          onOpenAutoFocus={(event) => {
            returnFocus.onOpenAutoFocus();
            setStatus("");
            event.preventDefault();
            form.setFocus("quantity");
          }}
          onCloseAutoFocus={returnFocus.onCloseAutoFocus}
          onEscapeKeyDown={(event) => {
            if (pending) event.preventDefault();
          }}
          onInteractOutside={(event) => {
            if (pending) event.preventDefault();
          }}
        >
          <DialogHeader>
            <DialogTitle>{coverTitle(productName)}</DialogTitle>
            <DialogDescription asChild>
              <div className="flex flex-col gap-2">
                <p>{`Safra ${harvestName}. Entrada no estoque da companhia.`}</p>
                <p className="tabular-nums">
                  {`Falta cobrir ${formatQuantity(remaining, "kg")} (${formatQuantity(remaining, "sc")}).`}
                </p>
              </div>
            </DialogDescription>
          </DialogHeader>
          <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="contents">
            <div className="-mx-1 flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-1 pb-1">
              <FormField
                control={form.control}
                name="quantity"
                label={COVER_ENTRY_TEXTS.quantity}
                note={
                  <span className="flex flex-wrap items-center justify-between gap-2">
                    <QuantityHelper control={form.control} remaining={remaining} />
                    <Button
                      type="button"
                      variant="link"
                      className="h-auto p-0 max-md:min-h-11"
                      onClick={() =>
                        form.setValue("quantity", remaining, { shouldDirty: true, shouldValidate: true })
                      }
                    >
                      {COVER_ENTRY_TEXTS.useRemaining}
                    </Button>
                  </span>
                }
                render={({ field, controlProps }) => (
                  <QuantityInput
                    {...controlProps}
                    ref={field.ref}
                    name={field.name}
                    value={field.value}
                    onChange={field.onChange}
                    onBlur={field.onBlur}
                    unit="kg"
                  />
                )}
              />
              <FormField
                control={form.control}
                name="reason"
                label={COVER_ENTRY_TEXTS.reason}
                note={<Counter control={form.control} />}
                render={({ field, controlProps }) => (
                  <Input {...controlProps} {...field} autoComplete="off" />
                )}
              />
              {refusal ? (
                <RefusalAlert refusal={refusal} onRefresh={() => refreshAfter(refusal.kind === "settled")} />
              ) : null}
            </div>
            <DialogFooter>
              <Button
                type="button"
                variant="outline"
                disabled={pending}
                onClick={() => onOpenChange(false)}
                className="max-sm:h-11"
              >
                {COVER_ENTRY_TEXTS.cancel}
              </Button>
              <SubmitButton pendingLabel={COVER_ENTRY_TEXTS.pending} className="max-sm:h-11">
                {COVER_ENTRY_TEXTS.confirm}
              </SubmitButton>
            </DialogFooter>
          </Form>
        </DialogContent>
      </Dialog>
    </>
  );
}
