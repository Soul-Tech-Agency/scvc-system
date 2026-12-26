"use client";

import type { LucideIcon } from "lucide-react";
import Link from "next/link";
import { usePathname } from "next/navigation";

import { cn } from "@/lib/utils";

export type SectionNavLink = {
  href: string;
  label: string;
  icon?: LucideIcon;
  highlighted?: boolean;
};

export function SectionNav({ label, links }: { label: string; links: readonly SectionNavLink[] }) {
  const pathname = usePathname();
  if (links.length < 2) return null;
  return (
    <nav aria-label={label} className="-mt-2 mb-6 border-b sm:overflow-x-auto print:hidden">
      <ul className="flex gap-1">
        {links.map((link) => {
          const current = pathname === link.href;
          const Icon = link.icon;
          return (
            <li key={link.href} className="max-sm:flex max-sm:flex-1 max-sm:basis-0">
              <Link
                href={link.href}
                aria-current={current ? "page" : undefined}
                className={cn(
                  "inline-flex min-h-11 items-center gap-2 border-b-2 border-transparent px-3 text-sm font-medium text-muted-foreground transition-colors hover:text-foreground focus-visible:rounded-sm focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background focus-visible:outline-none max-sm:w-full max-sm:justify-center max-sm:py-1 max-sm:text-center sm:whitespace-nowrap md:min-h-10",
                  link.highlighted && "font-semibold",
                  current && "border-primary font-semibold text-foreground",
                )}
              >
                {Icon ? <Icon aria-hidden="true" className="size-4 shrink-0" /> : null}
                {link.label}
              </Link>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}
