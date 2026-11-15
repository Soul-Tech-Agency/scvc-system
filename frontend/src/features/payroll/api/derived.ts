import type { QueryClient } from "@tanstack/react-query";

import { chargeKeys, provisionKeys } from "./keys";

export function invalidateDerivedFigures(queryClient: QueryClient) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: provisionKeys.all }),
    queryClient.invalidateQueries({ queryKey: chargeKeys.all }),
  ]);
}
