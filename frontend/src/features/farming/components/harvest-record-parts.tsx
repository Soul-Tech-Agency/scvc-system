"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { isApiError } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";

import { useRemoveHarvestRecord, type HarvestRecord } from "../api/harvest-records";
import { REMOVED_FIELD_LABEL, REMOVED_HARVEST_LABEL } from "../lib/labels";

export const HARVEST_RECORD_TEXTS = {
  removeTitle: "Remover colheita",
  removeBody:
    "Ela deixa de contar na produtividade e no custo por saca do talhão. O estoque não muda. Esta ação não pode ser desfeita.",
  removeConfirm: "Remover",
  removing: "Removendo…",
  removed: "Colheita removida.",
  cancel: "Cancelar",
  noStock: "Aqui é só o registro: a colheita não muda o estoque.",
  removedDestination: "Parceiro removido",
};

export function harvestFieldName(record: Pick<HarvestRecord, "field_name">): string {
  return record.field_name ?? REMOVED_FIELD_LABEL;
}

export function harvestSeasonName(record: Pick<HarvestRecord, "harvest_name">): string {
  return record.harvest_name ?? REMOVED_HARVEST_LABEL;
}

export function harvestRecordTitle(record: Pick<HarvestRecord, "harvested_on" | "field_name">): string {
  return `colheita de ${formatCalendarDate(record.harvested_on)} do ${harvestFieldName(record)}`;
}

export function RemoveHarvestRecordDialog({
  record,
  onClose,
  onRemoved,
  onCloseAutoFocus,
}: {
  record: HarvestRecord | null;
  onClose: () => void;
  onRemoved: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const remove = useRemoveHarvestRecord();
  return (
    <ConfirmDialog
      open={record !== null}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={record ? `Remover a ${harvestRecordTitle(record)}?` : ""}
      description={HARVEST_RECORD_TEXTS.removeBody}
      confirmLabel={HARVEST_RECORD_TEXTS.removeConfirm}
      pendingLabel={HARVEST_RECORD_TEXTS.removing}
      cancelLabel={HARVEST_RECORD_TEXTS.cancel}
      variant="destructive"
      onError={(error) => {
        if (isApiError(error) && error.status === 404) onRemoved();
      }}
      onConfirm={async () => {
        if (!record) return;
        await remove.mutateAsync(record.id);
        notify.success(HARVEST_RECORD_TEXTS.removed);
        onRemoved();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
