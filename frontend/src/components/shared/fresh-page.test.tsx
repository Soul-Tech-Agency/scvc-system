import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { FreshPage } from "@/components/shared/fresh-page";

const navigation = vi.hoisted(() => ({ bfcacheId: "_b_1_" }));

vi.mock("next/navigation", () => ({
  useRouter: () => ({ bfcacheId: navigation.bfcacheId }),
  usePathname: () => "/estoque/produtos/novo",
}));

function NewItemForm() {
  const [name, setName] = useState("");
  return (
    <label>
      Nome
      <input value={name} onChange={(event) => setName(event.target.value)} />
    </label>
  );
}

function page() {
  return (
    <FreshPage>
      <NewItemForm />
    </FreshPage>
  );
}

describe("FreshPage", () => {
  beforeEach(() => {
    navigation.bfcacheId = "_b_1_";
  });

  it("keeps what was typed when the page is shown again by back or forward", async () => {
    const { rerender } = render(page());
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Maria Souza");

    rerender(page());

    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Maria Souza");
  });

  it("starts the page empty when it is opened again by a new navigation", async () => {
    const { rerender } = render(page());
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Maria Souza");

    navigation.bfcacheId = "_b_2_";
    rerender(page());

    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("");
  });
});
