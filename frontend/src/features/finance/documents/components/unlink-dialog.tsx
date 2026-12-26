"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { notify } from "@/lib/notify";
import { isNotFound } from "@/features/finance/lib/page-errors";

import { useUnlinkDocument } from "../api/hooks";
import type { DocumentLink, FinanceDocument } from "../api/types";

export const UNLINK_TEXTS = {
  unlinked: "Documento desvinculado.",
  removed: "Documento removido.",
  gone: "Esse documento não existe mais.",
  unlink: "Desvincular",
  unlinking: "Desvinculando…",
  remove: "Remover documento",
  removing: "Removendo…",
} as const;

const RETAINED_TYPES = new Set(["nota_fiscal", "boleto", "cupom", "comprovante", "recibo", "contrato", "pedido"]);

export type UnlinkTarget = { kind: "title" } | { kind: "settlement" | "card_bill_payment"; dateLabel: string };

export function unlinkPlace(target: UnlinkTarget): string {
  if (target.kind === "title") return "desta conta";
  return target.kind === "settlement" ? `da baixa de ${target.dateLabel}` : `do pagamento de ${target.dateLabel}`;
}

export function unlinkTexts(document: Pick<FinanceDocument, "type" | "links_count">, target: UnlinkTarget) {
  const where = unlinkPlace(target);
  if (document.links_count > 1) {
    const others = document.links_count - 1;
    return {
      title: `Desvincular o documento ${where}?`,
      description: `O arquivo continua ${others === 1 ? "na outra conta ou baixa" : `nas outras ${others} contas ou baixas`}.`,
      confirm: UNLINK_TEXTS.unlink,
      pending: UNLINK_TEXTS.unlinking,
      variant: "default" as const,
      last: false,
    };
  }
  const retained = RETAINED_TYPES.has(document.type);
  return {
    title: "Remover o documento?",
    description: retained
      ? "Este é o último vínculo. O documento sai da tela e fica guardado pelo prazo exigido por lei. A remoção fica no registro de alterações."
      : "Este é o último vínculo. O arquivo será apagado e não poderá ser recuperado.",
    confirm: UNLINK_TEXTS.remove,
    pending: UNLINK_TEXTS.removing,
    variant: retained ? ("default" as const) : ("destructive" as const),
    last: true,
  };
}

export function UnlinkDocumentDialog({
  document,
  link,
  target,
  open,
  onOpenChange,
  onDone,
  onCloseAutoFocus,
}: {
  document: FinanceDocument;
  link: Pick<DocumentLink, "id"> | null;
  target: UnlinkTarget;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onDone: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const unlink = useUnlinkDocument();
  const texts = unlinkTexts(document, target);
  return (
    <ConfirmDialog
      open={open && link !== null}
      onOpenChange={onOpenChange}
      title={texts.title}
      description={texts.description}
      confirmLabel={texts.confirm}
      pendingLabel={texts.pending}
      variant={texts.variant}
      onCloseAutoFocus={onCloseAutoFocus}
      onConfirm={async () => {
        if (!link) return;
        try {
          const result = await unlink.mutateAsync({ id: document.id, linkId: link.id });
          notify.success(result.last_link ? UNLINK_TEXTS.removed : UNLINK_TEXTS.unlinked);
        } catch (error) {
          if (!isNotFound(error)) throw error;
          notify.info(UNLINK_TEXTS.gone);
        }
        onDone();
      }}
    />
  );
}
