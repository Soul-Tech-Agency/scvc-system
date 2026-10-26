"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { CircleAlert } from "lucide-react";
import { useState } from "react";
import { useForm, useWatch, type Control } from "react-hook-form";

import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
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
import { Textarea } from "@/components/ui/textarea";
import { isApiError, isNetworkError, NETWORK_ERROR_CODE } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useReopenHarvestClosing, type HarvestClosing } from "../api/harvest-closings";
import { isNotFound } from "../lib/page-errors";
import {
  REOPEN_REASON_MAX,
  reasonLength,
  reopenSchema,
  type ReopenInput,
  type ReopenValues,
} from "../schemas/harvest-closing-schema";
import { RefreshAlert } from "./detail-parts";

export const REOPEN_TEXTS = {
  reason: "Motivo da reabertura",
  note: "Fica registrado com o seu nome, a data e o motivo.",
  cancel: "Cancelar",
  confirm: "Reabrir safra",
  pending: "Reabrindo…",
  success: "Safra reaberta.",
  network: "Sem conexão com o servidor. Confira a internet e tente de novo.",
  refresh: "Atualizar",
};

const REFUSALS = ["harvest_closing_reopened", "harvest_closing_surplus_pending", "conflict"];

const API_ERRORS: ApiErrorOptions<ReopenInput> = {
  codes: Object.fromEntries([...REFUSALS, NETWORK_ERROR_CODE].map((code) => [code, "none" as const])),
};

function Counter({ control }: { control: Control<ReopenInput, unknown, ReopenValues> }) {
  const reason = useWatch({ control, name: "reason" });
  return (
    <span aria-hidden="true" className="tabular-nums">
      {`${reasonLength(reason)}/${REOPEN_REASON_MAX}`}
    </span>
  );
}

export function ReopenHarvestClosingDialog({
  closing,
  open,
  onOpenChange,
  onRefresh,
  onReopened,
  onCloseAutoFocus,
}: {
  closing: HarvestClosing;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRefresh: () => void;
  onReopened: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const reopen = useReopenHarvestClosing();
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const [refusal, setRefusal] = useState<{ message: string; refresh: boolean } | null>(null);
  const [wasOpen, setWasOpen] = useState(open);
  const form = useForm<ReopenInput, unknown, ReopenValues>({
    resolver: zodResolver(reopenSchema),
    mode: "onTouched",
    defaultValues: { reason: "" },
  });

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setRefusal(null);
      form.reset({ reason: "" });
    }
  }

  const onSubmit = async ({ reason }: ReopenValues) => {
    setRefusal(null);
    try {
      await reopen.mutateAsync({ id: closing.id, reason });
    } catch (error) {
      if (isNetworkError(error)) {
        setRefusal({ message: REOPEN_TEXTS.network, refresh: false });
        throw error;
      }
      if (isNotFound(error)) {
        onRefresh();
        onOpenChange(false);
        return;
      }
      if (isApiError(error) && REFUSALS.includes(error.code)) setRefusal({ message: error.message, refresh: true });
      throw error;
    }
    notify.success(REOPEN_TEXTS.success);
    onReopened();
    onOpenChange(false);
  };

  const pending = reopen.isPending;

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!pending) onOpenChange(next);
      }}
    >
      <DialogContent
        className="sm:max-w-lg"
        showCloseButton={!pending}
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
          if (pending) event.preventDefault();
        }}
      >
        <DialogHeader>
          <DialogTitle>{`Reabrir a safra ${closing.harvest_name ?? ""}?`}</DialogTitle>
          <DialogDescription>
            {`O fechamento de ${formatDate(closing.closed_at)} sai de vigor e fica no histórico.`}
          </DialogDescription>
        </DialogHeader>
        <ul className="ml-5 flex list-disc flex-col gap-1 text-sm">
          <li>A sobra técnica e as vendas das cargas continuam como estão: o grão já saiu.</li>
          <li>
            Você poderá fechar a safra de novo, com os números de então. A sobra já lançada entra no resultado do novo
            fechamento; só as cargas recusadas depois formam sobra nova.
          </li>
          <li>Compras, vendas, retiradas e tickets continuam sendo aceitos, como antes.</li>
        </ul>
        <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
          {refusal ? (
            refusal.refresh ? (
              <RefreshAlert
                message={refusal.message}
                actionLabel={REOPEN_TEXTS.refresh}
                onRefresh={() => {
                  onRefresh();
                  onOpenChange(false);
                }}
              />
            ) : (
              <Alert variant="destructive" role="alert">
                <CircleAlert aria-hidden="true" />
                <AlertDescription>{refusal.message}</AlertDescription>
              </Alert>
            )
          ) : null}
          <FormField
            control={form.control}
            name="reason"
            label={REOPEN_TEXTS.reason}
            description={REOPEN_TEXTS.note}
            note={<Counter control={form.control} />}
            render={({ field, controlProps }) => <Textarea {...controlProps} {...field} rows={3} />}
          />
          <DialogFooter>
            <Button
              type="button"
              variant="outline"
              disabled={pending}
              onClick={() => onOpenChange(false)}
              className="max-sm:h-11"
            >
              {REOPEN_TEXTS.cancel}
            </Button>
            <SubmitButton pendingLabel={REOPEN_TEXTS.pending} className="max-sm:h-11">
              {REOPEN_TEXTS.confirm}
            </SubmitButton>
          </DialogFooter>
        </Form>
      </DialogContent>
    </Dialog>
  );
}
