import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aUser, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { ProfilePage } from "./profile-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const CONFLICT =
  "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente.";

const name = () => screen.getByRole("textbox", { name: "Nome" });

describe("ProfilePage when the person was changed at the same time", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/perfil");
  });

  it("explains the conflict with the API's message and reloads the person on Atualizar", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    let reads = 0;
    server.use(
      http.get("/me", ({ response }) => {
        reads += 1;
        return response(200).json({ data: aUser({ name: reads === 1 ? "Lauro Tavares" : "Lauro Nunes Tavares" }) });
      }),
      http.patch("/me", ({ response }) => response(409).json(errorBody("conflict", CONFLICT))),
    );
    renderWithProviders(<ProfilePage />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Nome" }), " Jr");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(CONFLICT);
    expect(error).not.toHaveBeenCalled();
    expect(name()).toHaveValue("Lauro Tavares Jr");

    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));

    await waitFor(() => expect(name()).toHaveValue("Lauro Nunes Tavares"));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Salvar" })).toBeDisabled();
    expect(reads).toBe(2);
  });

  it("lets the person save again after the reload", async () => {
    let sent: unknown = null;
    let attempts = 0;
    server.use(
      http.get("/me", ({ response }) => response(200).json({ data: aUser({ name: "Nome novo" }) })),
      http.patch("/me", async ({ request, response }) => {
        attempts += 1;
        if (attempts === 1) return response(409).json(errorBody("conflict", CONFLICT));
        sent = await request.json();
        return response(200).json({ data: aUser({ name: "Nome novo Dois" }) });
      }),
    );
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderWithProviders(<ProfilePage />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Nome" }), "x");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("alert")).not.toBeInTheDocument());
    await userEvent.type(name(), " Dois");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(sent).toEqual({ name: "Nome novo Dois" }));
  });
});
