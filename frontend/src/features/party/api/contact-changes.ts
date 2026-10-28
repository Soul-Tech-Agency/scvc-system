import { useMutation, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { accountKeys } from "@/lib/account/keys";
import { meQueryOptions, type Me } from "@/lib/account/queries";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type ContactChannel = "email" | "phone";
export type ContactChange = components["schemas"]["ContactChangeData"];
export type ConfirmedContactChange = components["schemas"]["ConfirmedContactChangeData"];

export function contactChangeBody(channel: ContactChannel, contact: string) {
  return channel === "email" ? { email: contact } : { phone: contact };
}

export async function requestContactChange({
  channel,
  contact,
}: {
  channel: ContactChannel;
  contact: string;
}): Promise<ContactChange> {
  return dataOf(await api.POST("/me/contact-changes", { body: contactChangeBody(channel, contact) }))
    .data;
}

export async function confirmContactChange({
  channel,
  contact,
  code,
}: {
  channel: ContactChannel;
  contact: string;
  code: string;
}): Promise<ConfirmedContactChange> {
  const body =
    channel === "email" ? { email: contact, code } : { phone: contact, code };
  return dataOf(await api.POST("/auth/contact-changes", { body })).data;
}

export function useRequestContactChange() {
  return useMutation({ mutationFn: requestContactChange });
}

export function useConfirmContactChange() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: confirmContactChange,
    onSuccess: () =>
      queryClient.invalidateQueries({ queryKey: accountKeys.all, refetchType: "none" }),
  });
}

export function contactOf(me: Me, channel: ContactChannel): string | null {
  return channel === "email" ? me.email : me.phone;
}

export async function hasContact(
  queryClient: QueryClient,
  channel: ContactChannel,
  destination: string,
): Promise<boolean> {
  try {
    const me = await queryClient.fetchQuery({ ...meQueryOptions(), staleTime: 0 });
    return contactOf(me, channel) === destination;
  } catch {
    return false;
  }
}

export async function hasProvenContact(
  queryClient: QueryClient,
  channel: ContactChannel,
): Promise<boolean> {
  try {
    const me = await queryClient.fetchQuery({ ...meQueryOptions(), staleTime: 0 });
    return channel === "email" ? me.email_proven : me.phone_proven;
  } catch {
    return false;
  }
}
