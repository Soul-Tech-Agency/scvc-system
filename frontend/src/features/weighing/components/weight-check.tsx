"use client";

import { CircleCheck, TriangleAlert } from "lucide-react";
import { useRef, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { formatDateTime } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { formatQuantity } from "@/lib/units";

import type { Ticket } from "../api/tickets";
import { useCheckWeight } from "../api/weight-check";
import { EX_MEMBER } from "../lib/labels";

export const WEIGHT_IS_RIGHT = "O peso está certo";
const VERY_HEAVY_FROM_KG = 100_000;

export function heavyWeightText(grossKg: number): string {
  const limit =
    grossKg > VERY_HEAVY_FROM_KG ? "O peso bruto passa de 100.000 kg." : "O peso bruto é de 60.000 kg ou mais.";
  return `${limit} Confira com o papel da balança.`;
}

export function WeightCheckNotice({ ticket, onRefresh }: { ticket: Ticket; onRefresh: () => void }) {
  const canCheck = useCan("ticket:update");
  const check = useCheckWeight();
  const notice = useRef<HTMLDivElement>(null);
  const saved = useRef(false);
  const [open, setOpen] = useState(false);
  if (!ticket.weight_check) return null;
  const { checked } = ticket.weight_check;
  const weight = formatQuantity(ticket.gross_weight_kg, "kg", { base: "kg" });

  return (
    <>
      <Alert ref={notice} tabIndex={-1} variant={checked ? "default" : "warning"} role="note">
        {checked ? <CircleCheck aria-hidden="true" /> : <TriangleAlert aria-hidden="true" />}
        <AlertDescription className="flex flex-col items-start gap-3">
          <p className="wrap-anywhere">
            {checked
              ? `Peso conferido por ${checked.user_name ?? EX_MEMBER} em ${formatDateTime(checked.checked_at)}.`
              : heavyWeightText(ticket.gross_weight_kg)}
          </p>
          {canCheck && !checked ? (
            <Button
              type="button"
              variant="outline"
              className="text-foreground"
              onClick={() => {
                saved.current = false;
                setOpen(true);
              }}
            >
              {WEIGHT_IS_RIGHT}
            </Button>
          ) : null}
        </AlertDescription>
      </Alert>
      <ConfirmDialog
        open={open}
        onOpenChange={setOpen}
        variant="default"
        title={`O peso bruto de ${weight} do ticket ${ticket.scale_code} está certo?`}
        description="O ticket e o estoque continuam como estão. Se o peso estiver errado, cancele e corrija o ticket."
        confirmLabel={WEIGHT_IS_RIGHT}
        pendingLabel="Salvando…"
        codes={["weight_changed", "conflict"]}
        blockingCodes={{ weight_check_not_waiting: null, not_found: null }}
        onConfirm={async () => {
          await check.mutateAsync({ id: ticket.id, grossWeightKg: ticket.gross_weight_kg });
          saved.current = true;
          notify.success(`Peso do ticket ${ticket.scale_code} conferido.`);
        }}
        onError={onRefresh}
        onCloseAutoFocus={(event) => {
          if (!saved.current) return;
          event.preventDefault();
          notice.current?.focus();
        }}
      />
    </>
  );
}
