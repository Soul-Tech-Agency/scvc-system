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
  href: string;
};

export type PageBreadcrumbProps = {
  trail: readonly [BreadcrumbStep, ...BreadcrumbStep[]];
  current: string;
};

export function PageBreadcrumb({ trail, current }: PageBreadcrumbProps) {
  const parent = trail[trail.length - 1] ?? trail[0];
  return (
    <>
      <Breadcrumb aria-label={BREADCRUMB_LABEL} className="max-sm:hidden">
        <BreadcrumbList>
          {trail.map((step) => (
            <Fragment key={step.href}>
              <BreadcrumbItem>
                <BreadcrumbLink asChild>
                  <Link
                    href={step.href}
                    className="rounded-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                  >
                    {step.label}
                  </Link>
                </BreadcrumbLink>
              </BreadcrumbItem>
              <BreadcrumbSeparator>/</BreadcrumbSeparator>
            </Fragment>
          ))}
          <BreadcrumbItem>
            <BreadcrumbPage>{current}</BreadcrumbPage>
          </BreadcrumbItem>
        </BreadcrumbList>
      </Breadcrumb>
      <Button asChild variant="ghost" className="-ml-2.5 self-start sm:hidden">
        <Link href={parent.href}>
          <ChevronLeft aria-hidden="true" />
          {parent.label}
        </Link>
      </Button>
    </>
  );
}
