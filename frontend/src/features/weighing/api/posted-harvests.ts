import { useQuery } from "@tanstack/react-query";

import { useCan } from "@/lib/account/active-company-context";
import { api, dataOf } from "@/lib/api/client";
import { harvestQueryOptions } from "@/lib/records/harvests";
import { movementKeys, type MovementLine, type MovementListParams } from "@/lib/records/movements";

import { isGrainTicket } from "../lib/ticket-view";
import type { Ticket } from "./tickets";

export type PostedHarvest = Pick<MovementLine, "harvest_id" | "harvest_name">;
export type ExitPart = PostedHarvest & Pick<MovementLine, "quantity"> & { movement_id: string };

export function usePostedHarvests(ticket: Ticket): { harvest: PostedHarvest | undefined; parts: ExitPart[] } {
  const canReadHarvests = useCan("harvest:read");
  const canSeeMovements = useCan("movement:read");
  const byStock = ticket.harvest_id === null && !ticket.without_harvest && !ticket.posted_without_harvest;
  const told = byStock && canReadHarvests ? (ticket.posted_harvest_id ?? null) : null;
  const named = useQuery({ ...harvestQueryOptions(told ?? ""), enabled: told !== null });
  const params: MovementListParams = { origin: "ticket", origin_id: ticket.id, per_page: 100 };
  const movements = useQuery({
    queryKey: [...movementKeys.list(params), ticket.stock_movement_id],
    queryFn: async ({ signal }) => dataOf(await api.GET("/movements", { params: { query: params }, signal })).data,
    enabled: byStock && told === null && canSeeMovements && isGrainTicket(ticket),
  });

  if (ticket.posted_without_harvest) return { harvest: { harvest_id: null, harvest_name: null }, parts: [] };
  if (named.data) return { harvest: { harvest_id: named.data.id, harvest_name: named.data.name }, parts: [] };
  const parts = (movements.data ?? [])
    .filter(({ reversed_by_id }) => reversed_by_id === null)
    .reverse()
    .flatMap(({ id, lines }) =>
      lines.map(({ harvest_id, harvest_name, quantity }) => ({
        movement_id: id,
        harvest_id,
        harvest_name,
        quantity: Math.abs(quantity),
      })),
    );
  return { harvest: parts[0], parts: parts.length > 1 ? parts : [] };
}
