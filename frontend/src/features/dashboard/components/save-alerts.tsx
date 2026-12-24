import { CircleAlert, TriangleAlert } from "lucide-react";
import Link from "next/link";

import { Alert, AlertDescription } from "@/components/ui/alert";

import { DASHBOARD_PATH } from "../lib/paths";
import { BACK_TO_PANEL, FULL_PANEL } from "../lib/texts";

export function SaveAlerts({ refusal, isFull }: { refusal: string | null; isFull: boolean }) {
  return (
    <>
      {refusal ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription>
            <p>{refusal}</p>
            <Link href={DASHBOARD_PATH}>{BACK_TO_PANEL}</Link>
          </AlertDescription>
        </Alert>
      ) : null}
      {isFull ? (
        <Alert variant="warning" role="alert">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>{FULL_PANEL}</AlertDescription>
        </Alert>
      ) : null}
    </>
  );
}
