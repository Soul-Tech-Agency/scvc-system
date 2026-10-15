import type { ComponentProps, ReactNode } from "react";

import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";

export type PendingButtonProps = ComponentProps<typeof Button> & {
  pending: boolean;
  pendingLabel: ReactNode;
};

export function PendingButton({
  pending,
  pendingLabel,
  children,
  disabled,
  ...props
}: PendingButtonProps) {
  return (
    <Button {...props} disabled={pending || disabled}>
      {pending ? (
        <>
          <Spinner aria-hidden="true" role={undefined} aria-label={undefined} />
          {pendingLabel}
        </>
      ) : (
        children
      )}
    </Button>
  );
}
