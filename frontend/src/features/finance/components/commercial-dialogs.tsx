"use client";

import { useQueryClient } from "@tanstack/react-query";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { SubmitButton } from "@/components/shared/submit-button";
import { WarningNote } from "@/components/shared/warning-note";
import { Button } from "@/components/ui/button";
import { DialogFooter } from "@/components/ui/dialog";
import { useCan } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";

import { saleKeys, withdrawalKeys } from "../api/keys";
import { useCancelSale, type Sale } from "../api/sales";
import { useCancelWithdrawal, type Withdrawal } from "../api/withdrawals";
import { sacksText } from "../lib/commercial";
import { isNotFound } from "../lib/page-errors";
import { movementPath, ticketPath, titleHref } from "../lib/paths";
import { useSettlementAdvice } from "../lib/settlement-advice";
import { TextLink } from "@/components/shared/text-link";
import { FormDialog } from "./card-entry-dialogs";
import { CompanyWithdrawalAnswerForm } from "./company-withdrawal-answer";

export const GRAIN_STAYS_OUT_TEXT =
  "O grão não volta sozinho para o estoque. Para voltar, é preciso desfazer a saída ou registrar um ajuste.";

export const PAID_COMMISSION_STAYS_TEXT =
  "Se a comissão do corretor já foi paga, o pagamento continua registrado e o sistema não cobra a devolução. Acerte com o corretor.";

export const NOT_CHARGE_GRAIN_TEXT =
  "Se o grão não saiu de fato, é preciso desfazer a saída ou registrar um ajuste.";

export const CANCEL_SALE_TEXTS = {
  title: "Cancelar esta venda?",
  back: "Voltar",
  confirm: "Cancelar venda",
  pending: "Cancelando…",
  done: "Venda cancelada.",
  refresh: "Atualizar",
};

export const NOT_CHARGE_TEXTS = {
  title: "Não cobrar esta retirada?",
  description:
    "A retirada fica marcada como não cobrada e a conta a receber dela é estornada. O estoque não muda. Só é possível enquanto a conta não tem baixa.",
  final: "Esta ação não pode ser desfeita. Se você pode precisar cobrar depois, use Definir taxa com R$ 0,00.",
  confirm: "Não cobrar",
  pending: "Salvando…",
  done: "Retirada não cobrada.",
  settled: "Estorne a baixa da conta a receber antes de mudar a taxa.",
  seeTitle: "Ver a conta a receber",
  refresh: "Atualizar",
};

type StockExit = { movement_id?: string; ticket_id?: string | null };

function StockExitLink({ exit }: { exit: StockExit | null }) {
  const canCreateMovements = useCan("movement:create");
  const canReadMovements = useCan("movement:read");
  const canReadTickets = useCan("ticket:read");
  const canUpdateTickets = useCan("ticket:update");
  if (!exit) return null;
  if (exit.ticket_id) {
    return canReadTickets && canUpdateTickets ? <TextLink href={ticketPath(exit.ticket_id)}>Ir para o ticket da saída</TextLink> : null;
  }
  if (!exit.movement_id || !canCreateMovements || !canReadMovements) return null;
  return <TextLink href={movementPath(exit.movement_id)}>Ir para o movimento da saída</TextLink>;
}

export function cancelSaleDescription(sale: Pick<Sale, "quantity" | "product_name" | "movement_kind">): string {
  const product = sale.product_name ? ` de ${sale.product_name}` : "";
  const exit = `A saída de ${sacksText(sale.quantity)}${product} não foi uma venda.`;
  return sale.movement_kind === "exit"
    ? `${exit} Ela não gera conta a receber. O estoque não muda. Diga para que o grão saiu.`
    : `${exit} A venda é cancelada e não gera conta a receber. O estoque não muda.`;
}

export function CancelSaleDialog({
  sale,
  open,
  onOpenChange,
  onDone,
  onCloseAutoFocus,
}: {
  sale: (Pick<Sale, "id" | "allocations" | "quantity" | "product_name" | "movement_kind"> & StockExit) | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onDone?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const queryClient = useQueryClient();
  const cancel = useCancelSale();
  const exit = sale?.movement_kind === "exit" ? sale : null;
  const refresh = () => {
    void queryClient.invalidateQueries({ queryKey: saleKeys.all });
    onOpenChange(false);
  };
  const refreshButton = (
    <Button type="button" variant="outline" size="sm" onClick={refresh} className="mt-2 text-foreground max-md:h-11">
      {CANCEL_SALE_TEXTS.refresh}
    </Button>
  );
  const description = (
    <span className="flex flex-col gap-2">
      <span className="wrap-anywhere">{sale ? cancelSaleDescription(sale) : ""}</span>
      {sale && sale.allocations.length > 0 ? <span>{PAID_COMMISSION_STAYS_TEXT}</span> : null}
      <WarningNote>{GRAIN_STAYS_OUT_TEXT}</WarningNote>
      <StockExitLink exit={sale} />
    </span>
  );
  return (
    <>
      <FormDialog
        title={CANCEL_SALE_TEXTS.title}
        description={description}
        pending={cancel.isPending}
        open={open && exit !== null}
        onOpenChange={onOpenChange}
        onCloseAutoFocus={onCloseAutoFocus}
      >
        {exit ? (
          <CompanyWithdrawalAnswerForm
            send={(answer) => cancel.mutateAsync({ id: exit.id, answer })}
            onDone={() => {
              notify.success(CANCEL_SALE_TEXTS.done);
              onDone?.();
              onOpenChange(false);
            }}
            onRefresh={refresh}
            footer={
              <DialogFooter>
                <Button
                  type="button"
                  variant="outline"
                  disabled={cancel.isPending}
                  onClick={() => onOpenChange(false)}
                >
                  {CANCEL_SALE_TEXTS.back}
                </Button>
                <SubmitButton variant="destructive" pendingLabel={CANCEL_SALE_TEXTS.pending}>
                  {CANCEL_SALE_TEXTS.confirm}
                </SubmitButton>
              </DialogFooter>
            }
          />
        ) : null}
      </FormDialog>
      <ConfirmDialog
        open={open && sale !== null && exit === null}
        onOpenChange={onOpenChange}
        title={CANCEL_SALE_TEXTS.title}
        description={description}
        confirmLabel={CANCEL_SALE_TEXTS.confirm}
        pendingLabel={CANCEL_SALE_TEXTS.pending}
        cancelLabel={CANCEL_SALE_TEXTS.back}
        codes={["sale_not_pending", "title_has_settlements"]}
        codeHints={{ sale_not_pending: refreshButton, title_has_settlements: refreshButton }}
        onConfirm={async () => {
          if (!sale) return;
          try {
            await cancel.mutateAsync({ id: sale.id });
          } catch (error) {
            if (!isNotFound(error)) throw error;
            void queryClient.invalidateQueries({ queryKey: saleKeys.all });
            return;
          }
          notify.success(CANCEL_SALE_TEXTS.done);
          onDone?.();
        }}
        onCloseAutoFocus={onCloseAutoFocus}
      />
    </>
  );
}

export function NotChargeDialog({
  withdrawal,
  open,
  onOpenChange,
  onDone,
  onCloseAutoFocus,
}: {
  withdrawal: (Pick<Withdrawal, "id" | "title_id"> & StockExit) | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onDone?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const queryClient = useQueryClient();
  const canSeeTitles = useCan("title:read");
  const advice = useSettlementAdvice();
  const cancel = useCancelWithdrawal();
  const refresh = () => {
    void queryClient.invalidateQueries({ queryKey: withdrawalKeys.all });
    onOpenChange(false);
  };
  return (
    <ConfirmDialog
      open={open && withdrawal !== null}
      onOpenChange={onOpenChange}
      title={NOT_CHARGE_TEXTS.title}
      description={
        <span className="flex flex-col gap-2">
          <span>{NOT_CHARGE_TEXTS.description}</span>
          <span>{NOT_CHARGE_TEXTS.final}</span>
          <WarningNote>{NOT_CHARGE_GRAIN_TEXT}</WarningNote>
          <StockExitLink exit={withdrawal} />
        </span>
      }
      confirmLabel={NOT_CHARGE_TEXTS.confirm}
      pendingLabel={NOT_CHARGE_TEXTS.pending}
      codes={["title_has_settlements", "withdrawal_undone"]}
      codeHints={{
        title_has_settlements: (
          <span className="mt-1 flex flex-col items-start gap-1">
            <span>{advice(NOT_CHARGE_TEXTS.settled)}</span>
            {canSeeTitles && withdrawal?.title_id ? (
              <TextLink href={titleHref(withdrawal.title_id, "receivable")} className="text-current underline">
                {NOT_CHARGE_TEXTS.seeTitle}
              </TextLink>
            ) : null}
          </span>
        ),
        withdrawal_undone: (
          <Button type="button" variant="outline" size="sm" onClick={refresh} className="mt-2 text-foreground max-md:h-11">
            {NOT_CHARGE_TEXTS.refresh}
          </Button>
        ),
      }}
      onConfirm={async () => {
        if (!withdrawal) return;
        try {
          await cancel.mutateAsync(withdrawal.id);
        } catch (error) {
          if (!isNotFound(error)) throw error;
          void queryClient.invalidateQueries({ queryKey: withdrawalKeys.all });
          return;
        }
        notify.success(NOT_CHARGE_TEXTS.done);
        onDone?.();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
