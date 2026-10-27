"use client";

import { toast } from "sonner";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { StatusBadge } from "@/components/shared/status-badge";
import { isApiError, isHandledByTheShell, errorMessage } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";

import { useCancelApplication, useResendApplication, type Application } from "../api/applications";
import {
  APPLICATION_STATUS_BADGES,
  APPLICATION_STATUS_LABELS,
  REMOVED_FIELD_LABEL,
  REMOVED_HARVEST_LABEL,
  REMOVED_PRODUCT_LABEL,
  isListStatus,
  statusOf,
} from "../lib/labels";

export const APPLICATION_TEXTS = {
  resent: "Aplicação enviada de novo ao estoque.",
  resendHint: "Registre a entrada do produto e tente de novo.",
  cancel: "Cancelar aplicação",
  canceling: "Cancelando…",
  back: "Voltar",
  cancelPosted:
    "Os produtos voltam ao estoque da fazenda com o custo com que saíram, e a aplicação deixa de contar no custo do talhão. Ela continua na lista, como cancelada. Esta ação não pode ser desfeita.",
  cancelRejected: "Nada saiu do estoque. A aplicação fica cancelada e continua na lista. Esta ação não pode ser desfeita.",
  cancelAsked: "Cancelamento pedido ao estoque.",
  canceled: "Aplicação cancelada.",
  awaitingHint: "Aguardando o estoque.",
  noCost: "ainda sem custo",
};

export function ApplicationStatusBadge({ status }: { status: string }) {
  if (!isListStatus(status)) return null;
  const { variant, icon } = APPLICATION_STATUS_BADGES[status];
  return <StatusBadge variant={variant} icon={icon} label={APPLICATION_STATUS_LABELS[status]} />;
}

export function fieldNameOf(application: Pick<Application, "field_name">): string {
  return application.field_name ?? REMOVED_FIELD_LABEL;
}

export function harvestNameOf(application: Pick<Application, "harvest_name">): string {
  return application.harvest_name ?? REMOVED_HARVEST_LABEL;
}

export function whenText(application: Pick<Application, "started_on" | "ended_on">): string {
  const start = formatCalendarDate(application.started_on);
  return application.ended_on && application.ended_on !== application.started_on
    ? `${start} a ${formatCalendarDate(application.ended_on)}`
    : start;
}

export function productsText(application: Pick<Application, "items">): string {
  const names = application.items.map((item) => item.product_name ?? REMOVED_PRODUCT_LABEL);
  const [first, second, ...rest] = names;
  if (first === undefined) return "";
  if (second === undefined) return first;
  return rest.length === 0 ? `${first}, ${second}` : `${first}, ${second} e mais ${rest.length}`;
}

export function hasCost(application: Pick<Application, "items">): boolean {
  return application.items.length > 0 && application.items.every((item) => item.cost !== null);
}

export function applicationTitle(application: Pick<Application, "started_on" | "field_name">): string {
  return `Aplicação de ${formatCalendarDate(application.started_on)} no ${fieldNameOf(application)}`;
}

export function useResend(onDone?: () => void) {
  const resend = useResendApplication();
  const run = async (id: string) => {
    try {
      await resend.mutateAsync(id);
      notify.success(APPLICATION_TEXTS.resent);
    } catch (error) {
      if (isHandledByTheShell(error)) return;
      if (isApiError(error) && error.code === "insufficient_stock") {
        toast.error(error.message, {
          description: APPLICATION_TEXTS.resendHint,
          duration: Number.POSITIVE_INFINITY,
          closeButton: true,
        });
      } else {
        notify.error(errorMessage(error));
      }
    } finally {
      onDone?.();
    }
  };
  return { run, pendingId: resend.isPending ? resend.variables : null };
}

export function CancelApplicationDialog({
  application,
  onClose,
  onCanceled,
  onCloseAutoFocus,
}: {
  application: Application | null;
  onClose: () => void;
  onCanceled?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const cancel = useCancelApplication();
  const rejected = application !== null && statusOf(application) === "rejected";
  return (
    <ConfirmDialog
      open={application !== null}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={application ? `Cancelar a aplicação de ${formatCalendarDate(application.started_on)} no ${fieldNameOf(application)}?` : ""}
      description={rejected ? APPLICATION_TEXTS.cancelRejected : APPLICATION_TEXTS.cancelPosted}
      confirmLabel={APPLICATION_TEXTS.cancel}
      pendingLabel={APPLICATION_TEXTS.canceling}
      cancelLabel={APPLICATION_TEXTS.back}
      codes={["application_awaiting_stock", "application_canceled"]}
      onError={(error) => {
        if (isApiError(error) && error.status === 422) onCanceled?.();
      }}
      onConfirm={async () => {
        if (!application) return;
        await cancel.mutateAsync(application.id);
        notify.success(rejected ? APPLICATION_TEXTS.canceled : APPLICATION_TEXTS.cancelAsked);
        onCanceled?.();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
