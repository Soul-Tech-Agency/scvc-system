"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { TextLink } from "@/components/shared/text-link";
import { isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import type { Planting } from "@/lib/records/plantings";
import { useRemovePlanting } from "@/lib/records/planting-mutations";

import { REMOVED_FIELD_LABEL, REMOVED_HARVEST_LABEL } from "../lib/labels";
import { plantingPath } from "../lib/paths";

export const PLANTING_REMOVE_TEXTS = {
  removed: "Plantio removido.",
  removeText:
    "Ele sai das listas e dos relatórios. Só é possível se ele nunca teve aplicação nem colheita e não tem despesa. Esta ação não pode ser desfeita.",
  historyHint:
    "Se ele já teve aplicação ou colheita, não pode mais ser removido: as canceladas e as removidas também contam, porque continuam no histórico.",
  expensesHint:
    "Se ele só tem despesas, pode ser removido depois que o talhão for tirado de cada uma, na edição da conta ou do lançamento.",
  seePlanting: "Ver o plantio",
};

export function PlantingRemoveDialog({
  planting,
  fromPlantingPage = false,
  onClose,
  onRemoved,
}: {
  planting: Planting | null;
  fromPlantingPage?: boolean;
  onClose: () => void;
  onRemoved: () => void;
}) {
  const remove = useRemovePlanting();

  return (
    <ConfirmDialog
      open={planting !== null}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={planting ? `Remover o plantio de ${planting.field_name ?? REMOVED_FIELD_LABEL} em ${planting.harvest_name ?? REMOVED_HARVEST_LABEL}?` : ""}
      description={PLANTING_REMOVE_TEXTS.removeText}
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      codes={["planting_in_use"]}
      codeHints={{
        planting_in_use: (
          <>
            <span className="block">{PLANTING_REMOVE_TEXTS.historyHint}</span>
            <span className="block">{PLANTING_REMOVE_TEXTS.expensesHint}</span>
            {planting && !fromPlantingPage ? (
              <TextLink href={plantingPath(planting.id)}>{PLANTING_REMOVE_TEXTS.seePlanting}</TextLink>
            ) : null}
          </>
        ),
      }}
      onConfirm={async () => {
        if (!planting) return;
        try {
          await remove.mutateAsync(planting.id);
        } catch (error) {
          if (isApiError(error) && error.status === 404) {
            onRemoved();
            return;
          }
          throw error;
        }
        notify.success(PLANTING_REMOVE_TEXTS.removed);
        onRemoved();
      }}
    />
  );
}
