import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { StillWaitingNotice } from "./still-waiting-notice";

describe("StillWaitingNotice", () => {
  it("says who has not answered yet and offers to refresh", async () => {
    const refresh = vi.fn();
    render(<StillWaitingNotice who="A SEFAZ" onRefresh={refresh} />);

    expect(screen.getByRole("status")).toHaveTextContent(
      "A SEFAZ ainda não respondeu. Isso pode levar alguns minutos.",
    );
    await userEvent.click(screen.getByRole("button", { name: "Atualizar" }));
    expect(refresh).toHaveBeenCalledOnce();
  });

  it("keeps the button disabled while it refreshes", () => {
    render(<StillWaitingNotice who="O estoque" onRefresh={vi.fn()} refreshing />);

    expect(screen.getByRole("status")).toHaveTextContent("O estoque ainda não respondeu.");
    expect(screen.getByRole("button", { name: "Atualizar" })).toBeDisabled();
  });
});
