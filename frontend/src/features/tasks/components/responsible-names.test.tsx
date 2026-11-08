import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { defaultResponsibles } from "../lib/caretakers";
import { aResponsible } from "../test/factories";
import { ResponsibleNames } from "./responsible-names";

describe("ResponsibleNames", () => {
  it("writes the marks in the text and shows the empty wording", () => {
    const { rerender } = render(
      <ResponsibleNames
        empty="Sem responsável"
        people={[
          aResponsible({ kind: "employee", id: "e1", name: "Pedro Lima", access: false }),
          aResponsible({ kind: "employee", id: "e2", name: "Ana", status: "terminated" }),
          aResponsible({ kind: "employee", id: "e3", name: null, status: "removed" }),
        ]}
      />,
    );
    expect(screen.getByText(/Pedro Lima \(sem acesso\)/)).toBeInTheDocument();
    expect(screen.getByText(/Ana \(desligado\)/)).toBeInTheDocument();
    expect(screen.getByText(/Funcionário removido/)).toBeInTheDocument();
    rerender(<ResponsibleNames empty="Sem responsável" people={[]} />);
    expect(screen.getByText("Sem responsável")).toBeInTheDocument();
  });
});

describe("defaultResponsibles (AC-14)", () => {
  it("skips terminated and removed people and keeps those without access", () => {
    const kept = aResponsible({ kind: "employee", id: "e1", name: "Pedro", access: false });
    const people = [
      kept,
      aResponsible({ kind: "employee", id: "e2", name: "Ana", status: "terminated" }),
      aResponsible({ kind: "member", id: "m1", name: null, status: "removed", member: false }),
    ];
    expect(defaultResponsibles(people)).toEqual([kept]);
  });
});
