import { EMPTY_VALUE } from "@/lib/formatters";

export function Muted({ children }: { children: string }) {
  return <span className="text-muted-foreground">{children}</span>;
}

export function Missing({ hidden }: { hidden: string }) {
  return (
    <>
      <span aria-hidden="true">{EMPTY_VALUE}</span>
      <span className="sr-only">{hidden}</span>
    </>
  );
}
