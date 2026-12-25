import { useEffect, useRef } from "react";

import { isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { ALREADY_SAVED_MESSAGE, RENEWED_CODE } from "@/lib/api/register-key";
import { notify } from "@/lib/notify";

export function useRegisterOutcome() {
  const open = useRef(false);

  useEffect(() => {
    open.current = true;
    return () => {
      open.current = false;
    };
  }, []);

  return {
    hasLeft: () => !open.current,
    saved(alreadySaved: boolean, done: string): void {
      if (alreadySaved) notify.info(ALREADY_SAVED_MESSAGE);
      else notify.success(done);
    },
    refusedAfterLeaving(error: unknown): boolean {
      if (open.current || !isApiError(error)) return false;
      if (isHandledByTheShell(error) || error.code === RENEWED_CODE) return false;
      notify.error(error.message);
      return true;
    },
  };
}
