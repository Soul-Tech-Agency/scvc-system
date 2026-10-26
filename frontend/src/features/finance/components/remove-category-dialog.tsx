"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { useCan } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";

import { useRemoveCategory, type Category } from "../api/categories";
import { isNotFound } from "../lib/page-errors";
import { categoryTitlesPath } from "../lib/paths";
import { TextLink } from "@/components/shared/text-link";

export const REMOVE_CATEGORY_TEXTS = {
  description:
    "Ela sai da lista de categorias. Só é possível se nenhuma conta nem lançamento a usa. Esta ação não pode ser desfeita.",
  inUseHint: "Mude a categoria das contas e dos lançamentos que a usam e tente de novo.",
  removed: "Categoria removida.",
};

export function removeCategoryTitle(name: string): string {
  return `Remover a categoria ${name}?`;
}

function InUseHint({ category }: { category: Category }) {
  const canSeeTitles = useCan("title:read");
  return (
    <>
      <span className="block">{REMOVE_CATEGORY_TEXTS.inUseHint}</span>
      {canSeeTitles ? (
        <TextLink href={categoryTitlesPath(category.id, category.kind)} className="mt-1 inline-block">
          Ver contas desta categoria
        </TextLink>
      ) : null}
    </>
  );
}

export type RemoveCategoryDialogProps = {
  target: Category | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRemoved: () => void;
  onGone: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function RemoveCategoryDialog({
  target,
  open,
  onOpenChange,
  onRemoved,
  onGone,
  onCloseAutoFocus,
}: RemoveCategoryDialogProps) {
  const remove = useRemoveCategory();
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={removeCategoryTitle(target?.name ?? "")}
      description={REMOVE_CATEGORY_TEXTS.description}
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      codes={["category_in_use", "system_category"]}
      codeHints={{
        category_in_use: target ? <InUseHint category={target} /> : null,
      }}
      onConfirm={async () => {
        if (!target) return;
        try {
          await remove.mutateAsync(target.id);
        } catch (error) {
          if (!isNotFound(error)) throw error;
          onGone();
          return;
        }
        notify.success(REMOVE_CATEGORY_TEXTS.removed);
        onRemoved();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
