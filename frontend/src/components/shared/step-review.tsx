import { Info } from "lucide-react";
import type { ReactNode } from "react";

import { LabeledValueList } from "@/components/shared/labeled-value";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";

export const REVIEW_TITLE = "Conferir";
export const REVIEW_DESCRIPTION = "Confira os dados. Ainda não foi salvo nada.";
export const REVIEW_EDIT_LABEL = "Editar";

export type StepReviewGroup = {
  id: string;
  name: string;
  content: ReactNode;
  onEdit?: () => void;
};

export type StepReviewProps = {
  groups: readonly StepReviewGroup[];
  consequence?: ReactNode;
};

export function StepReview({ groups, consequence }: StepReviewProps) {
  return (
    <div className="flex flex-col gap-6">
      {groups.map((group) => (
        <div key={group.id} className="flex flex-col gap-3">
          <div className="flex items-center justify-between gap-4">
            <h3 className="text-base font-semibold">{group.name}</h3>
            {group.onEdit ? (
              <Button
                type="button"
                variant="link"
                size="sm"
                aria-label={`${REVIEW_EDIT_LABEL} etapa ${group.name}`}
                onClick={group.onEdit}
              >
                {REVIEW_EDIT_LABEL}
              </Button>
            ) : null}
          </div>
          <LabeledValueList>{group.content}</LabeledValueList>
        </div>
      ))}
      {consequence ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>{consequence}</AlertDescription>
        </Alert>
      ) : null}
    </div>
  );
}
