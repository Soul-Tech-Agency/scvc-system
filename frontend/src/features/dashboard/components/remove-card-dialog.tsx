import { ConfirmDialog } from "@/components/shared/confirm-dialog";

import type { LayoutCard } from "../api/types";
import { cardLabel, cardsUsing } from "../lib/references";
import { REMOVE } from "../lib/texts";
import { cutText } from "../lib/title";

const TITLE_LIMIT = 40;

export function RemoveCardDialog({
  open,
  onOpenChange,
  card,
  cards,
  description = REMOVE.description,
  canUndo = false,
  onConfirm,
  onCloseAutoFocus,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  card: LayoutCard;
  cards: readonly LayoutCard[];
  description?: string;
  canUndo?: boolean;
  onConfirm: () => unknown;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const nameOf = (id: string) => cutText(cardLabel(id, cards) ?? "", TITLE_LIMIT);
  const users = cardsUsing(card.id, cards).map((user) => nameOf(user.id));
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={REMOVE.title(nameOf(card.id))}
      description={users.length > 0 ? REMOVE.inUse(users, canUndo) : description}
      confirmLabel={REMOVE.confirm}
      pendingLabel={REMOVE.pending}
      onConfirm={onConfirm}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
