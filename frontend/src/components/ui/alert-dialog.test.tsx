import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import {
  AlertDialog,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogHeader,
  AlertDialogTitle,
} from "./alert-dialog";

describe("AlertDialog", () => {
  it("breaks a long name without spaces inside the title instead of overflowing", () => {
    const name = `Revogar a chave ${"B".repeat(200)}?`;
    render(
      <AlertDialog open>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{name}</AlertDialogTitle>
            <AlertDialogDescription>A chave deixará de funcionar.</AlertDialogDescription>
          </AlertDialogHeader>
        </AlertDialogContent>
      </AlertDialog>,
    );

    expect(screen.getByRole("alertdialog", { name })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name })).toHaveClass("wrap-anywhere");
  });

  it("breaks a long name without spaces inside the description instead of overflowing", () => {
    const description = `A chave ${"F".repeat(200)} deixará de funcionar.`;
    render(
      <AlertDialog open>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Revogar a chave?</AlertDialogTitle>
            <AlertDialogDescription>{description}</AlertDialogDescription>
          </AlertDialogHeader>
        </AlertDialogContent>
      </AlertDialog>,
    );

    expect(screen.getByRole("alertdialog", { name: "Revogar a chave?" })).toHaveAccessibleDescription(
      description,
    );
    expect(screen.getByText(description)).toHaveClass("wrap-anywhere");
  });
});
