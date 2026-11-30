"use client";

import Link from "next/link";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { ApiError, isApiError } from "@/lib/api/api-error";
import { formatCalendarDate, formatCount, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";

import { isNotFound } from "../../lib/page-errors";
import { useReverseStatement } from "../api/service-contracts";
import type { ServiceStatement } from "../api/types";
import { receivablePath } from "../lib/names";

export const REVERSE_TEXTS = {
  confirm: "Estornar",
  pending: "Estornando…",
  done: "Medição estornada.",
  closedLine: "O contrato está encerrado. Para cobrar estes tickets de novo, será preciso reabri-lo.",
  conflict:
    "A conta a receber desta medição mudou enquanto você estornava. Nada foi estornado. Atualize e tente de novo.",
  refresh: "Atualizar",
  seeTitle: "Ver a conta a receber",
};

export function ticketCount(statement: Pick<ServiceStatement, "items">): number {
  return new Set(statement.items.map((item) => item.ticket_id)).size;
}

function ticketsText(count: number): string {
  return count === 1 ? "O ticket volta a poder ser cobrado." : `Os ${formatCount(count)} tickets voltam a poder ser cobrados.`;
}

export function reverseTitle(statement: Pick<ServiceStatement, "issued_on" | "total">): string {
  return `Estornar a medição de ${formatCalendarDate(statement.issued_on)}, de ${formatMoney(statement.total)}?`;
}

export function reverseText(statement: Pick<ServiceStatement, "total" | "items">): string {
  const tickets = ticketsText(ticketCount(statement));
  if (statement.total === 0) {
    return `A medição fica no histórico como Estornada. ${tickets} Esta ação não pode ser desfeita.`;
  }
  return `A conta a receber de ${formatMoney(statement.total)} é removida e a medição fica no histórico como Estornada. ${tickets} Esta ação não pode ser desfeita.`;
}

export function ReverseStatementDialog({
  statement,
  open,
  onOpenChange,
  contractClosed,
  onDone,
  onGone,
  onRefresh,
  onCloseAutoFocus,
}: {
  statement: ServiceStatement | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  contractClosed: boolean;
  onDone: () => void;
  onGone: () => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const reverse = useReverseStatement();
  const canSeeTitles = useCan("title:read");
  const refreshAndClose = (
    <Button
      type="button"
      variant="outline"
      size="sm"
      className="mt-2 text-foreground"
      onClick={() => {
        onOpenChange(false);
        onRefresh();
      }}
    >
      {REVERSE_TEXTS.refresh}
    </Button>
  );
  const titleLink =
    canSeeTitles && statement?.title_id ? (
      <Button asChild variant="link" size="sm" className="mt-2 px-0">
        <Link href={receivablePath(statement.title_id)}>{REVERSE_TEXTS.seeTitle}</Link>
      </Button>
    ) : null;
  return (
    <ConfirmDialog
      open={open && statement !== null}
      onOpenChange={onOpenChange}
      title={statement ? reverseTitle(statement) : ""}
      description={
        statement ? (
          <>
            {reverseText(statement)}
            {contractClosed ? (
              <>
                <br />
                {REVERSE_TEXTS.closedLine}
              </>
            ) : null}
          </>
        ) : (
          ""
        )
      }
      confirmLabel={REVERSE_TEXTS.confirm}
      pendingLabel={REVERSE_TEXTS.pending}
      codes={["statement_reversed", "conflict"]}
      codeHints={{ statement_reversed: refreshAndClose, conflict: refreshAndClose }}
      blockingCodes={{ title_has_settlements: titleLink }}
      onError={(error) => {
        if (isApiError(error) && error.code === "title_has_settlements") onRefresh();
      }}
      onConfirm={async () => {
        if (!statement) return;
        try {
          await reverse.mutateAsync(statement);
        } catch (error) {
          if (isNotFound(error)) {
            onGone();
            return;
          }
          if (isApiError(error) && error.status === 409 && error.code === "conflict") {
            throw new ApiError({ status: 409, code: "conflict", message: REVERSE_TEXTS.conflict });
          }
          throw error;
        }
        notify.success(REVERSE_TEXTS.done);
        onDone();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
