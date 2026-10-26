"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import type { FormEvent } from "react";
import { useForm } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { FORM_ALERT_ERROR, type ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useUpdateShift, type Shift } from "../api/shifts";
import { shiftTitle } from "../lib/labels";
import { shiftSchema, updateBodyOf, type ShiftInput, type ShiftValues } from "../schemas/shift-schema";
import { ShiftDetailsFields } from "./shift-form";

export const SAVED = "Alterações salvas.";

const API_ERRORS: ApiErrorOptions<ShiftInput> = { codes: { conflict: "alert", not_found: "alert", forbidden: "alert" } };

function inputOf(shift: Shift): ShiftInput {
  return {
    dryer_id: shift.dryer_id,
    period: shift.period,
    date: shift.date,
    operator_user_id: shift.operator_user_id,
    helper_name: shift.helper_name ?? "",
    product_id: shift.product_id,
    notes: shift.notes ?? "",
  };
}

function ShiftEditForm({ shift, onClose, onRefresh }: { shift: Shift; onClose: () => void; onRefresh: () => void }) {
  const update = useUpdateShift(shift.id);
  const initial = inputOf(shift);
  const form = useForm<ShiftInput, unknown, ShiftValues>({
    resolver: zodResolver(shiftSchema(shift.date)),
    mode: "onTouched",
    defaultValues: initial,
  });
  const conflict = form.formState.errors.root?.api?.type === "conflict";

  const onSubmit = async (values: ShiftValues) => {
    const body = updateBodyOf(values, initial);
    if (Object.keys(body).length > 0) await update.mutateAsync(body);
    notify.success(SAVED);
    onClose();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      {conflict ? (
        <Button
          type="button"
          variant="outline"
          className="self-start"
          onClick={() => {
            form.clearErrors(FORM_ALERT_ERROR);
            onRefresh();
            onClose();
          }}
        >
          Atualizar
        </Button>
      ) : null}
      <ShiftDetailsFields
        form={form}
        operator={shift.operator_name ? { user_id: shift.operator_user_id, name: shift.operator_name } : null}
      />
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onClose} className="max-sm:h-11">
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel="Salvando…" className="max-sm:h-11">
          Salvar
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function ShiftEditDialog({
  shift,
  open,
  onOpenChange,
  onRefresh,
}: {
  shift: Shift;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRefresh: () => void;
}) {
  const returnFocus = useReturnFocus();
  const close = () => onOpenChange(false);
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        className="sm:max-w-lg"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onSubmit={(event: FormEvent) => event.stopPropagation()}
      >
        <DialogHeader>
          <DialogTitle>{`Editar o turno ${shiftTitle(shift)}`}</DialogTitle>
          <DialogDescription>O secador, a data e o turno não mudam. Se estiverem errados, remova o turno e abra outro.</DialogDescription>
        </DialogHeader>
        {open ? <ShiftEditForm shift={shift} onClose={close} onRefresh={onRefresh} /> : null}
      </DialogContent>
    </Dialog>
  );
}
