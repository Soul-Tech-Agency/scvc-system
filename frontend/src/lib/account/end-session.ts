import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useRouter } from "next/navigation";
import { useCallback } from "react";

import { endSharedSession } from "@/lib/active-company";
import { whenAddressSettles } from "@/lib/address-settled";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { api } from "@/lib/api/client";
import { notify } from "@/lib/notify";
import { clearRememberedFilters } from "@/lib/remembered-filters";
import { SIGN_IN_PATH } from "@/lib/return-path";
import { closeSessionGate } from "@/lib/session-gate";

export function useEndSession(): (href?: string) => void {
  const queryClient = useQueryClient();
  const router = useRouter();
  return useCallback(
    (href: string = SIGN_IN_PATH) => {
      closeSessionGate(window.location.pathname);
      clearRememberedFilters();
      endSharedSession();
      void queryClient.cancelQueries();
      queryClient.clear();
      whenAddressSettles(() => router.replace(href));
    },
    [queryClient, router],
  );
}

export async function removeCurrentSession(): Promise<void> {
  await api.DELETE("/auth/sessions/current");
}

export function useLogout() {
  const endSession = useEndSession();
  return useMutation({
    mutationFn: removeCurrentSession,
    onSuccess: () => endSession(),
    onError: (error) => {
      if (isApiError(error) && (error.status === 401 || error.status === 404)) {
        endSession();
        return;
      }
      notify.error(errorMessage(error));
    },
  });
}
