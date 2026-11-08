"use client";

import { useRouter } from "next/navigation";
import { Fragment, type ReactNode } from "react";

export function FreshPage({ children }: { children: ReactNode }) {
  const { bfcacheId } = useRouter();
  return <Fragment key={bfcacheId}>{children}</Fragment>;
}
