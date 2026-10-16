import { afterEach, describe, expect, it } from "vitest";

import { focusPageHeading } from "./focus-page-heading";

afterEach(() => {
  document.body.innerHTML = "";
});

describe("focusPageHeading", () => {
  it("focuses the page's h1 inside main, reachable by script only", () => {
    document.body.innerHTML =
      '<header><h1>Marca</h1></header><main><h1>Movimentos</h1><button type="button">Ok</button></main>';

    focusPageHeading();

    const heading = document.querySelector("main h1");
    expect(heading).toHaveFocus();
    expect(heading).toHaveAttribute("tabindex", "-1");
  });

  it("falls back to the first h1 when there is no main", () => {
    document.body.innerHTML = "<div><h1>Entrar</h1></div>";

    focusPageHeading();

    expect(document.querySelector("h1")).toHaveFocus();
  });

  it("keeps a tabindex the heading already has", () => {
    document.body.innerHTML = '<main><h1 tabindex="0">Parceiros</h1></main>';

    focusPageHeading();

    expect(document.querySelector("h1")).toHaveAttribute("tabindex", "0");
    expect(document.querySelector("h1")).toHaveFocus();
  });

  it("does nothing on a page without a heading", () => {
    document.body.innerHTML = '<main><button type="button">Ok</button></main>';

    expect(() => focusPageHeading()).not.toThrow();
    expect(document.body).toHaveFocus();
  });
});
