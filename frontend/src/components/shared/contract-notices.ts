import { useMutation, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";

import { noticeSource, type AppNotice, type NoticeSource } from "@/components/shared/notice-source";
import { formatDate } from "@/lib/formatters";
import { useNoticeSoundOn } from "@/lib/notice-sound-setting";
import { hasPermission, type Membership } from "@/lib/permissions";
import { CONTRACT_NOTICES_KEY, markContractNoticeSeen, useContractNoticesQuery } from "@/lib/records/contract-notices";
import { formatQuantity } from "@/lib/units";

const ID = "contract-notices";
const CONTRACTS_PATH = "/comercial/contratos";

const TITLES: Record<string, string> = {
  over: "Carga acima do contrato",
  outside_period: "Carga fora do prazo do contrato",
  removed: "Contrato removido",
};

type ContractNotice = {
  contract_id: string;
  kind: string;
  contract_kind: string;
  number?: string | null;
  partner_name?: string | null;
  quantity?: number | null;
  on?: string | null;
  removed_by_name?: string | null;
  removal_reason?: string | null;
};

function detailOf(notice: ContractNotice): string {
  const side = notice.contract_kind === "purchase" ? "Compra" : "Venda";
  const contract = [side, notice.number, notice.partner_name].filter(Boolean).join(" · ");
  if (notice.kind === "removed") {
    const by = notice.removed_by_name ? `, por ${notice.removed_by_name}` : ",";
    const reason = notice.removal_reason ? `. Motivo: ${notice.removal_reason}` : "";
    return `${contract}${by} em ${formatDate(notice.on)}${reason}`;
  }
  return `${contract}: ${formatQuantity(notice.quantity ?? 0, "sc")}, última carga em ${formatDate(notice.on)}`;
}

function toNotice(notice: ContractNotice, dismiss: AppNotice["dismiss"]): AppNotice {
  return {
    id: `${ID}-${notice.kind}-${notice.contract_id}`,
    category: "contracts",
    title: TITLES[notice.kind] ?? "Aviso de contrato",
    detail: detailOf(notice),
    isLong: Boolean(notice.removal_reason),
    href: `${CONTRACTS_PATH}/${notice.contract_id}`,
    dismiss,
  };
}

export function useContractNotices(membership: Membership): NoticeSource {
  const allowed = hasPermission(membership, "contract:read");
  const canDismiss = hasPermission(membership, "contract:update");
  const isSoundOn = useNoticeSoundOn();
  const queryClient = useQueryClient();
  const hiding = useMutation({
    mutationFn: markContractNoticeSeen,
    onSuccess: () => toast.success("Aviso marcado como visto."),
    onError: () => toast.error("Não foi possível marcar o aviso. Tente de novo."),
    onSettled: () => queryClient.invalidateQueries({ queryKey: CONTRACT_NOTICES_KEY }),
  });
  const dismissOf = ({ contract_id, kind, quantity }: ContractNotice) =>
    canDismiss
      ? () =>
          hiding.mutateAsync({ id: contract_id, kind, quantity }).then(
            () => true,
            () => false,
          )
      : undefined;
  return noticeSource(
    useContractNoticesQuery(allowed, isSoundOn),
    allowed,
    ({ data }) => data.map((notice) => toNotice(notice, dismissOf(notice))),
    ({ data }, readAt) => [
      {
        id: ID,
        count: data.length,
        tone: "notice",
        readAt,
        toastFor: data.length > 0 ? toNotice(data[0], undefined).id : undefined,
      },
    ],
  );
}
