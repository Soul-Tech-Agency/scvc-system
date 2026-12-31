"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useId, useRef, useState } from "react";
import { Controller, useForm } from "react-hook-form";
import { z } from "zod";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { FieldErrorMessage, FormField } from "@/components/shared/form-field";
import { INPUT_UNDO_TEXTS } from "@/components/shared/reverse-movement-dialog";
import { SubmitButton } from "@/components/shared/submit-button";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { Textarea } from "@/components/ui/textarea";
import { useCan } from "@/lib/account/active-company-context";
import { ApiError, errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import {
  inputPurchaseQueryOptions,
  useCloseInputRest,
  useReopenInputRest,
  type InputPurchase,
} from "../api/input-purchases";
import { itemNames, lineOf, quantityText, type InputClosing } from "../lib/input-delivery";
import { titleHref } from "../lib/paths";
import { RefreshAlert } from "./detail-parts";

export const INPUT_REST_TEXTS = {
  close: "Encerrar o que falta",
  closeTitle: "Encerrar o que falta?",
  closeDescription: (priced: boolean) =>
    `O que falta não vai mais chegar? A conta a pagar não muda.${
      priced ? " Se o fornecedor vai descontar, registre o desconto na conta." : ""
    } Encerrar não corrige compra digitada errada.`,
  seeTitle: "Ver a conta a pagar",
  items: "Itens",
  chooseItem: "Escolha pelo menos um item.",
  reason: "Motivo",
  reasonRequired: "Informe o motivo.",
  closing: "Encerrando…",
  closed: "O que faltava foi encerrado.",
  back: "Voltar",
  reopen: "Reabrir o que falta",
  reopenTitle: (name: string) => `Reabrir o que falta de ${name}?`,
  reopenDescription: (quantity: string, cost: string | null) =>
    `${quantity} volta para “Falta receber”${cost ? `, com o custo de ${cost}` : ""}. O encerramento continua no histórico como “Estornado”.`,
  reopening: "Reabrindo…",
  reopened: "Item reaberto.",
  alreadyReopened: "Este item já tinha sido reaberto.",
  nothingMissing: "Não falta mais nada nesta compra.",
  undone: "Esta compra foi estornada ou desfeita.",
};

const REOPEN_REASON = { label: "Motivo do estorno", required: "Informe o motivo do estorno." };

const closeSchema = z.object({
  lines: z.array(z.number()).min(1, { error: INPUT_REST_TEXTS.chooseItem }),
  reason: z.string().trim().min(1, { error: INPUT_REST_TEXTS.reasonRequired }),
});

type CloseValues = z.output<typeof closeSchema>;

const API_ERRORS: ApiErrorOptions<CloseValues> = {
  codes: { conflict: "none", input_purchase_not_waiting: "none", forbidden: "alert", not_found: "alert" },
};

type MissingLine = { line: number; name: string; quantity: string; cost: number | null };

function missingLines(purchase: InputPurchase): MissingLine[] {
  const names = itemNames(purchase.items);
  return purchase.items.flatMap((item, index) => {
    const missing = item.missing_quantity ?? 0;
    if (missing <= 0) return [];
    const quantity = quantityText(missing, item.product_unit);
    return [{ line: lineOf(item, index), name: names[index], quantity, cost: item.missing_cost ?? null }];
  });
}

function isStanding(purchase: InputPurchase): boolean {
  return purchase.status === "registered" && !purchase.undone;
}

export function hasMissing(purchase: InputPurchase): boolean {
  return missingLines(purchase).length > 0;
}

function CloseRestForm({
  close,
  purchase: given,
  onDone,
  onCancel,
}: {
  close: ReturnType<typeof useCloseInputRest>;
  purchase: InputPurchase;
  onDone: () => void;
  onCancel: () => void;
}) {
  const queryClient = useQueryClient();
  const errorId = useId();
  const priced = useCan("input_purchase:read");
  const canSeeTitles = useCan("title:read");
  const [purchase, setPurchase] = useState(given);
  const [refused, setRefused] = useState<string | null>(null);
  const refusedRef = useRef<HTMLDivElement>(null);
  const rows = missingLines(purchase);
  const form = useForm<CloseValues>({
    resolver: zodResolver(closeSchema),
    defaultValues: { lines: rows.length === 1 ? [rows[0].line] : [], reason: "" },
  });

  const { isSubmitting } = form.formState;

  useEffect(() => {
    if (refused !== null && !isSubmitting) refusedRef.current?.focus();
  }, [refused, isSubmitting]);

  const refresh = async () => {
    try {
      const fresh = await queryClient.fetchQuery({ ...inputPurchaseQueryOptions(given.id), staleTime: 0 });
      const missing = missingLines(fresh).map(({ line }) => line);
      if (!isStanding(fresh) || missing.length === 0) {
        notify.info(isStanding(fresh) ? INPUT_REST_TEXTS.nothingMissing : INPUT_REST_TEXTS.undone);
        onDone();
        return;
      }
      form.setValue("lines", form.getValues("lines").filter((line) => missing.includes(line)));
      setPurchase(fresh);
      setRefused(null);
    } catch (error) {
      if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
    }
  };

  const onSubmit = async (body: CloseValues) => {
    setRefused(null);
    try {
      await close.mutateAsync({ id: given.id, version: purchase.version ?? 0, ...body });
    } catch (error) {
      if (isApiError(error) && error.code === "conflict") setRefused(INPUT_UNDO_TEXTS.changed);
      if (isApiError(error) && error.code === "input_purchase_not_waiting") setRefused(error.message);
      throw error;
    }
    notify.success(INPUT_REST_TEXTS.closed);
    onDone();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      {refused === null ? null : <RefreshAlert alertRef={refusedRef} message={refused} onRefresh={() => void refresh()} />}
      {priced && canSeeTitles && purchase.title_id ? (
        <TextLink href={titleHref(purchase.title_id, "payable")} className="self-start text-sm">
          {INPUT_REST_TEXTS.seeTitle}
        </TextLink>
      ) : null}
      <Controller
        control={form.control}
        name="lines"
        render={({ field, fieldState }) => {
          const message = fieldState.error?.message;
          return (
            <FieldSet
              data-invalid={message ? true : undefined}
              aria-describedby={message ? errorId : undefined}
              className="min-w-0 gap-2"
            >
              <FieldLegend variant="label">{INPUT_REST_TEXTS.items}</FieldLegend>
              {rows.map(({ line, name, quantity, cost }, index) => (
                <label
                  key={line}
                  className="flex min-h-11 cursor-pointer items-start gap-3 rounded-lg border p-3 text-sm"
                >
                  <Checkbox
                    ref={index === 0 ? field.ref : undefined}
                    checked={field.value.includes(line)}
                    aria-invalid={message ? true : undefined}
                    onCheckedChange={(checked) =>
                      field.onChange(
                        checked === true ? [...field.value, line] : field.value.filter((each) => each !== line),
                      )
                    }
                  />
                  <span className="flex min-w-0 flex-col wrap-anywhere">
                    <span className="font-medium">{name}</span>{" "}
                    <span className="tabular-nums">
                      {`Falta ${quantity}${priced ? ` · ${formatMoney(cost)}` : ""}`}
                    </span>
                  </span>
                </label>
              ))}
              {message ? <FieldErrorMessage id={errorId} message={message} /> : null}
            </FieldSet>
          );
        }}
      />
      <FormField
        control={form.control}
        name="reason"
        label={INPUT_REST_TEXTS.reason}
        render={({ field, controlProps }) => <Textarea {...controlProps} {...field} rows={3} />}
      />
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel}>
          {INPUT_REST_TEXTS.back}
        </Button>
        <SubmitButton pendingLabel={INPUT_REST_TEXTS.closing}>{INPUT_REST_TEXTS.close}</SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function CloseInputRestDialog({
  purchase,
  open,
  onOpenChange,
  onDone,
  onCloseAutoFocus,
}: {
  purchase: InputPurchase;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onDone: () => void;
  onCloseAutoFocus: (event: Event) => void;
}) {
  const close = useCloseInputRest();
  const priced = useCan("input_purchase:read");
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!close.isPending) onOpenChange(next);
      }}
    >
      <DialogContent
        className="grid-cols-[minmax(0,1fr)] sm:max-w-lg"
        onOpenAutoFocus={(event) => {
          returnFocus.onOpenAutoFocus();
          event.preventDefault();
          if (event.currentTarget instanceof HTMLElement) event.currentTarget.querySelector("textarea")?.focus();
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <DialogHeader>
          <DialogTitle>{INPUT_REST_TEXTS.closeTitle}</DialogTitle>
          <DialogDescription>{INPUT_REST_TEXTS.closeDescription(priced)}</DialogDescription>
        </DialogHeader>
        <CloseRestForm
          close={close}
          purchase={purchase}
          onDone={() => {
            onDone();
            onOpenChange(false);
          }}
          onCancel={() => onOpenChange(false)}
        />
      </DialogContent>
    </Dialog>
  );
}

export type ReopenTarget = { closing: InputClosing; name: string; unit: string | null };

export function ReopenInputRestDialog({
  purchase,
  target,
  open,
  onOpenChange,
  onDone,
  onCloseAutoFocus,
}: {
  purchase: InputPurchase;
  target: ReopenTarget | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onDone: () => void;
  onCloseAutoFocus: (event: Event) => void;
}) {
  const queryClient = useQueryClient();
  const reopen = useReopenInputRest();
  const priced = useCan("input_purchase:read");
  const refresh = async () => {
    try {
      const fresh = await queryClient.fetchQuery({ ...inputPurchaseQueryOptions(purchase.id), staleTime: 0 });
      const current = fresh.closings?.find(({ id }) => id === target?.closing.id);
      if (isStanding(fresh) && !current?.reopened) return;
      notify.info(isStanding(fresh) ? INPUT_REST_TEXTS.alreadyReopened : INPUT_REST_TEXTS.undone);
      onDone();
      onOpenChange(false);
    } catch (error) {
      if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
    }
  };
  const refreshButton = (
    <Button
      type="button"
      variant="outline"
      size="sm"
      className="mt-1 text-foreground max-md:h-11"
      onClick={() => void refresh()}
    >
      {INPUT_UNDO_TEXTS.refresh}
    </Button>
  );
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={INPUT_REST_TEXTS.reopenTitle(target?.name ?? "")}
      description={
        target
          ? INPUT_REST_TEXTS.reopenDescription(
              quantityText(target.closing.quantity, target.unit),
              priced ? formatMoney(target.closing.cost) : null,
            )
          : ""
      }
      confirmLabel={INPUT_REST_TEXTS.reopen}
      pendingLabel={INPUT_REST_TEXTS.reopening}
      cancelLabel={INPUT_REST_TEXTS.back}
      variant="default"
      reason={REOPEN_REASON}
      codes={["conflict", "input_purchase_not_waiting"]}
      codeHints={{ conflict: refreshButton, input_purchase_not_waiting: refreshButton }}
      onConfirm={async (reason) => {
        if (!target) return;
        try {
          await reopen.mutateAsync({
            id: purchase.id,
            closingId: target.closing.id,
            version: purchase.version ?? 0,
            reason,
          });
        } catch (error) {
          if (!isApiError(error) || error.code !== "conflict") throw error;
          throw new ApiError({ status: error.status, code: error.code, message: INPUT_UNDO_TEXTS.changed });
        }
        notify.success(INPUT_REST_TEXTS.reopened);
        onDone();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
