import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";

import type { Employee } from "../api/employees";
import { employeeKeys } from "../api/keys";
import { isRemovalPending } from "./termination";

const REMOVAL_WAIT_MS = 5_000;

export function useReadAfterTermination(shown: readonly Employee[]): (terminated: Employee) => void {
  const queryClient = useQueryClient();
  const [awaited, setAwaited] = useState<string | null>(null);
  const waiting = shown.some((employee) => employee.id === awaited && isRemovalPending(employee));
  useEffect(() => {
    if (!waiting) return;
    const timer = window.setTimeout(() => {
      setAwaited(null);
      void queryClient.invalidateQueries({ queryKey: employeeKeys.all });
    }, REMOVAL_WAIT_MS);
    return () => window.clearTimeout(timer);
  }, [queryClient, awaited, waiting]);
  return (terminated) => {
    if (isRemovalPending(terminated)) setAwaited(terminated.id);
  };
}
