"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { useRemoveEmployee, type Employee } from "../api/employees";
import { nameOf } from "../lib/labels";
import { isNotFound } from "../lib/page-errors";

export function RemoveEmployeeDialog({
  target,
  open,
  onOpenChange,
  onRemoved,
  onGone,
  onTerminate,
  onCloseAutoFocus,
}: {
  target: Employee | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRemoved: () => void;
  onGone: () => void;
  onTerminate?: (employee: Employee) => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const remove = useRemoveEmployee();
  const canUpdate = useCan("employee:update");
  const canTerminate = canUpdate && target !== null && target.terminated_on === null && onTerminate !== undefined;
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={`Remover o funcionário ${target ? nameOf(target) : ""}?`}
      description="Ele sai da lista. Use Remover só para um cadastro feito por engano; quem saiu da companhia se desliga. Esta ação não pode ser desfeita."
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      blockingCodes={{
        employee_has_records: canTerminate ? (
          <Button
            type="button"
            variant="outline"
            className="mt-2 text-foreground"
            onClick={() => {
              onOpenChange(false);
              onTerminate(target);
            }}
          >
            Desligar
          </Button>
        ) : null,
      }}
      onConfirm={async () => {
        if (!target) return;
        try {
          await remove.mutateAsync(target.id);
        } catch (error) {
          if (!isNotFound(error)) throw error;
          notify.error(errorMessage(error));
          onGone();
          return;
        }
        notify.success("Funcionário removido.");
        onRemoved();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
