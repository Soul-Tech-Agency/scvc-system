import { useMutation } from "@tanstack/react-query";

import { api } from "@/lib/api/client";

export async function requestCode(contact: string): Promise<void> {
  await api.POST("/auth/codes", { body: { contact } });
}

export function useRequestCode() {
  return useMutation({ mutationFn: requestCode });
}
