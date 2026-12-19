import { ChevronLeft } from "lucide-react";
import Link from "next/link";
import { Fragment } from "react";

import { Button } from "@/components/ui/button";
import {
  Breadcrumb,
  BreadcrumbItem,
  BreadcrumbLink,
  BreadcrumbList,
  BreadcrumbPage,
  BreadcrumbSeparator,
} from "@/components/ui/breadcrumb";

export const BREADCRUMB_LABEL = "Trilha de navegação";

export type BreadcrumbStep = {
  label: string;
  href?: string;
};

export type PageBreadcrumbProps = {
  trail: readonly [BreadcrumbStep, ...BreadcrumbStep[]];
  current: string;
};

export function PageBreadcrumb({ trail, current }: PageBreadcrumbProps) {
  const parent = [...trail].reverse().find((step) => step.href !== undefined);
  return (
    <>
      <Breadcrumb aria-label={BREADCRUMB_LABEL} className="max-sm:hidden">
        <BreadcrumbList>
          {trail.map((step) => (
            <Fragment key={step.href ?? step.label}>
              <BreadcrumbItem>
                {step.href === undefined ? (
                  step.label
                ) : (
                  <BreadcrumbLink asChild>
                    <Link
                      href={step.href}
                      className="rounded-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                    >
                      {step.label}
                    </Link>
                  </BreadcrumbLink>
                )}
              </BreadcrumbItem>
              <BreadcrumbSeparator>/</BreadcrumbSeparator>
            </Fragment>
          ))}
          <BreadcrumbItem>
            <BreadcrumbPage>{current}</BreadcrumbPage>
          </BreadcrumbItem>
        </BreadcrumbList>
      </Breadcrumb>
      {parent?.href === undefined ? null : (
        <Button
          asChild
          variant="ghost"
          className="-ml-2.5 h-auto min-h-11 max-w-full shrink justify-start self-start py-2 text-left whitespace-normal sm:hidden"
        >
          <Link href={parent.href}>
            <ChevronLeft aria-hidden="true" />
            <span className="min-w-0 wrap-anywhere">{parent.label}</span>
          </Link>
        </Button>
      )}
    </>
  );
}
