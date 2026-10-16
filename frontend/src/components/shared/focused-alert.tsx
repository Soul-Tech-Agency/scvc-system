"use client";

import { CircleAlert } from "lucide-react";
import { useEffect, useRef, type ComponentProps, type ReactNode } from "react";

import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

export type FocusedAlertProps = {
  message: string;
  hint?: ReactNode;
  action?: ReactNode;
};

export function FocusedAlert({ message, hint, action }: FocusedAlertProps) {
  const alert = useRef<HTMLDivElement>(null);

  useEffect(() => {
    alert.current?.focus();
  }, [message]);

  return (
    <Alert ref={alert} variant="destructive" role="alert" tabIndex={-1}>
      <CircleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{message}</p>
        {hint ? <p>{hint}</p> : null}
        {action}
      </AlertDescription>
    </Alert>
  );
}

export function FocusedAlertAction({
  asChild,
  className,
  ...props
}: Omit<ComponentProps<typeof Button>, "variant">) {
  return (
    <Button
      type={asChild ? undefined : "button"}
      {...props}
      asChild={asChild}
      variant="outline"
      className={cn("text-foreground", className)}
    />
  );
}
