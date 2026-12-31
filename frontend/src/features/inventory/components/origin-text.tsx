"use client";

import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import type { Movement } from "@/lib/records/movements";

import { ORIGIN_LABELS } from "../lib/labels";
import { TextLink } from "@/components/shared/text-link";

export function originHref(
  movement: Pick<Movement, "origin" | "origin_id">,
  can: { ticket: boolean; purchase: boolean; inputPurchase: boolean; harvestClosing: boolean },
): string | null {
  const id = movement.origin_id;
  if (!id) return null;
  if ((movement.origin === "ticket" || movement.origin === "ticket_residue") && can.ticket) {
    return `/balanca/tickets/${id}`;
  }
  if (movement.origin === "purchase" && can.purchase) return `/comercial/compras/${id}`;
  if (movement.origin === "input_purchase" && can.inputPurchase) {
    return `/financeiro/compras-de-insumos/${id}`;
  }
  if (movement.origin === "harvest_closing" && can.harvestClosing) return `/comercial/fechamentos-de-safra/${id}`;
  return null;
}

export function useOriginLinks() {
  const kind = useActiveCompany()?.company.kind;
  const ticket = useCan("ticket:read") && kind === "grain_merchant";
  const purchase = useCan("purchase:read");
  const inputPurchase = useCan("input_purchase:read");
  const harvestClosing = useCan("finance_report:read");
  return { ticket, purchase, inputPurchase, harvestClosing };
}

export function OriginText({ movement }: { movement: Pick<Movement, "origin" | "origin_id"> }) {
  const links = useOriginLinks();
  const label = ORIGIN_LABELS[movement.origin];
  const href = originHref(movement, links);
  return href ? <TextLink href={href}>{label}</TextLink> : <>{label}</>;
}
