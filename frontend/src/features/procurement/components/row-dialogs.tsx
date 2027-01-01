"use client";

import { useState } from "react";

import { usePurchaseRequest } from "../api/purchase-requests";
import type { FreePurchase } from "../lib/approval";
import { ApprovalDialog } from "./approval-dialog";
import type { RenderCategory } from "./bill-fields";
import { CancelRequestDialog } from "./cancel-and-undo-dialogs";
import { ChooseBuyDialog } from "./choose-buy-dialog";
import { QuoteDialog } from "./quote-dialog";

export type RowAction =
  | { id: string; kind: "quote" | "approve" | "reject" | "cancel" }
  | { id: string; kind: "buy-free"; purchase: FreePurchase };

export type OpenedRowAction = RowAction & { seq: number };

function LoadedDialogs({
  action,
  renderCategory,
  receiptsActive,
  onClose,
}: {
  action: RowAction;
  renderCategory: RenderCategory | undefined;
  receiptsActive: boolean;
  onClose: () => void;
}) {
  const request = usePurchaseRequest(action.id);
  const [open, setOpen] = useState(true);
  const data = request.data ?? null;
  const refreshing = request.isFetching && !request.isFetchedAfterMount;
  const shown = open && data !== null && !refreshing;
  const changeOpen = (next: boolean) => setOpen(next);
  const closed = () => onClose();
  const refresh = () => void request.refetch();
  switch (action.kind) {
    case "quote":
      return <QuoteDialog request={data} open={shown} onOpenChange={changeOpen} onRefresh={refresh} onCloseAutoFocus={closed} />;
    case "buy-free":
      return (
        <ChooseBuyDialog
          request={data}
          face={action.purchase.face}
          approvalFrom={action.purchase.approvalFrom}
          open={shown}
          renderCategory={renderCategory}
          receiptsActive={receiptsActive}
          onOpenChange={changeOpen}
          onRefresh={refresh}
          onCloseAutoFocus={closed}
        />
      );
    case "approve":
    case "reject":
      return (
        <ApprovalDialog request={data} approve={action.kind === "approve"} open={shown} onOpenChange={changeOpen} onRefresh={refresh} onCloseAutoFocus={closed} />
      );
    case "cancel":
      return <CancelRequestDialog request={data} open={shown} onOpenChange={changeOpen} onRefresh={refresh} onCloseAutoFocus={closed} />;
  }
}

export function RowDialogs({
  action,
  renderCategory,
  receiptsActive,
  onClose,
}: {
  action: OpenedRowAction | null;
  renderCategory: RenderCategory | undefined;
  receiptsActive: boolean;
  onClose: () => void;
}) {
  if (!action) return null;
  return (
    <LoadedDialogs
      key={action.seq}
      action={action}
      renderCategory={renderCategory}
      receiptsActive={receiptsActive}
      onClose={onClose}
    />
  );
}
