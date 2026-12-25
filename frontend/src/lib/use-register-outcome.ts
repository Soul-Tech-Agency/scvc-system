import { useEffect, useRef } from "react";

import { timesSessionWasLeft } from "@/lib/active-company";
import { isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { ALREADY_SAVED_MESSAGE, RENEWED_CODE } from "@/lib/api/register-key";
import { notify } from "@/lib/notify";

export function useRegisterOutcome() {
  const open = useRef(false);
  const timesLeft = useRef(0);

  useEffect(() => {
    open.current = true;
    timesLeft.current = timesSessionWasLeft();
    return () => {
      open.current = false;
    };
  }, []);

  const signedOut = () => timesSessionWasLeft() !== timesLeft.current;

  return {
    hasLeft: () => !open.current,
    signedOut,
    saved(alreadySaved: boolean, done: string): void {
      if (signedOut()) return;
      if (alreadySaved) notify.info(ALREADY_SAVED_MESSAGE);
      else notify.success(done);
    },
    refusedAfterLeaving(error: unknown): boolean {
      if (signedOut()) return true;
      if (open.current || !isApiError(error)) return false;
      if (isHandledByTheShell(error) || error.code === RENEWED_CODE || !error.message) return false;
      notify.error(error.message);
      return true;
    },
  };
}
