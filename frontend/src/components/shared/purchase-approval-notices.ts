import { useQuery } from "@tanstack/react-query";

import { noticeSource, type AppNotice, type NoticeSource } from "@/components/shared/notice-source";
import { useActiveCompany } from "@/lib/account/active-company-context";
import type { components } from "@/lib/api/schema";
import { formatCount } from "@/lib/formatters";
import { useNoticeSoundOn } from "@/lib/notice-sound-setting";
import { hasPermission, type Membership } from "@/lib/permissions";
import { procurementSettingsQueryOptions, usePurchaseApprovalsQuery } from "@/lib/records/purchase-approvals";
import { purchaseRequestsHref } from "@/lib/routes";

type PurchaseRequest = components["schemas"]["PurchaseRequestListItemData"];

type Card = {
  status: string;
  permission: string;
  one: string;
  many: string;
  authorOf: (request: PurchaseRequest) => string | null | undefined;
  leavesOwnOut: boolean;
};

const CARDS: Card[] = [
  {
    status: "awaiting_approval",
    permission: "purchase_approval:create",
    one: "Pedido espera aprovação",
    many: "Pedidos esperam aprovação",
    authorOf: ({ choice }) => choice?.chosen_by,
    leavesOwnOut: true,
  },
  {
    status: "approved",
    permission: "quote:update",
    one: "Pedido aprovado, já pode comprar",
    many: "Pedidos aprovados, já pode comprar",
    authorOf: ({ approval }) => approval?.decided_by,
    leavesOwnOut: false,
  },
  {
    status: "rejected",
    permission: "quote:update",
    one: "Pedido não aprovado, escolha outra loja",
    many: "Pedidos não aprovados, escolha outra loja",
    authorOf: ({ approval }) => approval?.decided_by,
    leavesOwnOut: false,
  },
];

const idOf = ({ status }: Card) => `purchases-${status}`;

export function usePurchaseApprovalNotices(membership: Membership): NoticeSource {
  const me = useActiveCompany()?.userId;
  const cards = CARDS.filter(({ permission }) => hasPermission(membership, permission));
  const allowed = hasPermission(membership, "purchase_request:read") && cards.length > 0;
  const isSoundOn = useNoticeSoundOn();
  const settings = useQuery({ ...procurementSettingsQueryOptions(), enabled: allowed });
  const isRequired = allowed && settings.data?.approval_required === true;
  const requests = usePurchaseApprovalsQuery(isRequired, isSoundOn);

  if (!settings.data) return noticeSource(settings, allowed, () => [], () => []);

  const inState = (data: PurchaseRequest[], { status, authorOf }: Card, leavesOwnOut: boolean) =>
    data.filter(
      (request) => request.status === status && !(leavesOwnOut && me !== undefined && authorOf(request) === me),
    );

  return noticeSource(
    requests,
    isRequired,
    ({ data }) =>
      cards.flatMap((card): AppNotice[] => {
        const listed = inState(data, card, card.leavesOwnOut);
        if (listed.length === 0) return [];
        const isOne = listed.length === 1;
        return [
          {
            id: idOf(card),
            category: "purchases",
            title: isOne ? card.one : card.many,
            detail: isOne
              ? `Pedido ${listed[0].number}: ${listed[0].item}`
              : `${formatCount(listed.length)} pedidos de compra`,
            count: listed.length,
            href: purchaseRequestsHref(card.status),
          },
        ];
      }),
    ({ data, meta: { total } }, readAt) =>
      cards.map((card) => {
        const byOthers = inState(data, card, true);
        return {
          id: idOf(card),
          count: byOthers.length,
          items: data.length >= total ? byOthers.map(({ id }) => id) : undefined,
          tone: "notice",
          readAt,
          toastFor: idOf(card),
        };
      }),
  );
}
