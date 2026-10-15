import { describe, expect, it } from "vitest";

import { aUser, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { registerUser, removeMe, updateMe } from "./users";

describe("party users api", () => {
  it("signs up with the channel of the code", async () => {
    let sent: unknown = null;
    server.use(
      http.post("/users", async ({ request, response }) => {
        sent = await request.json();
        return response(201).json({ data: aUser({ confirmed_at: null }) });
      }),
    );

    await registerUser({
      name: "Ana Souza",
      document: "52998224725",
      email: "ana@fazenda.com.br",
      phone: "+5514999991111",
      confirmation_channel: "whatsapp",
    });

    expect(sent).toMatchObject({ confirmation_channel: "whatsapp", phone: "+5514999991111" });
  });

  it("renames the user", async () => {
    server.use(
      http.patch("/me", ({ response }) => response(200).json({ data: aUser({ name: "Ana" }) })),
    );

    await expect(updateMe({ name: "Ana" })).resolves.toMatchObject({ name: "Ana" });
  });

  it("reports last_owner when removing the account", async () => {
    server.use(
      http.delete("/me", ({ response }) =>
        response(422).json(errorBody("last_owner", "A companhia precisa ter pelo menos um dono.")),
      ),
    );

    await expect(removeMe()).rejects.toMatchObject({ code: "last_owner", status: 422 });
  });
});
