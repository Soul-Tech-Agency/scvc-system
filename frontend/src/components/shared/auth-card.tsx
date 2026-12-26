import type { ReactNode } from "react";

import { Card, CardContent, CardDescription, CardHeader } from "@/components/ui/card";

export function AuthCard({
  title,
  description,
  children,
  footer,
}: {
  title: string;
  description: ReactNode;
  children: ReactNode;
  footer?: ReactNode;
}) {
  return (
    <>
      <Card className="gap-6 max-sm:overflow-visible max-sm:rounded-none max-sm:border-0 max-sm:bg-transparent max-sm:shadow-none max-sm:[--card-spacing:--spacing(0)]">
        <CardHeader>
          <h1 className="text-xl font-semibold tracking-tight wrap-anywhere">{title}</h1>
          <CardDescription className="text-base wrap-anywhere">{description}</CardDescription>
        </CardHeader>
        <CardContent>{children}</CardContent>
      </Card>
      {footer ? <div className="mt-6 text-center text-sm">{footer}</div> : null}
    </>
  );
}
