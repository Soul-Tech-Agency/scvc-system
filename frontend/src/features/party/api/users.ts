import { useMutation, useQueryClient } from "@tanstack/react-query";

import { accountKeys } from "@/lib/account/keys";
import type { Me } from "@/lib/account/queries";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type RegisterUserBody = components["schemas"]["RegisterUserBody"];

export async function registerUser(body: RegisterUserBody): Promise<Me> {
  return dataOf(await api.POST("/users", { body })).data;
}

export async function updateMe(body: { name: string }): Promise<Me> {
  return dataOf(await api.PATCH("/me", { body })).data;
}

export async function removeMe(): Promise<Me> {
  return dataOf(await api.DELETE("/me")).data;
}

export function useRegisterUser() {
  return useMutation({ mutationFn: registerUser });
}

export function useUpdateMe() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: updateMe,
    onSuccess: (me) => {
      queryClient.setQueryData(accountKeys.me(), me);
      return queryClient.invalidateQueries({ queryKey: accountKeys.me() });
    },
  });
}

export function useRemoveMe() {
  return useMutation({ mutationFn: removeMe });
}
