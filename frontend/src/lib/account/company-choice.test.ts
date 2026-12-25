import { QueryClient } from "@tanstack/react-query";
import { describe, expect, it } from "vitest";

import { getActiveCompanyId } from "@/lib/active-company";
import { aCompany } from "@/test/factories";

import { entryAfterLogin, switchActiveCompany } from "./company-choice";
import { accountKeys } from "./keys";

const first = aCompany({ id: "c1" });
const second = aCompany({ id: "c2", name: "Fazenda Santa Luzia" });

describe("entryAfterLogin", () => {
  it("keeps the stored company when it is still in the list", () => {
    expect(entryAfterLogin([first, second], "c2")).toEqual({ kind: "company", companyId: "c2" });
  });

  it("enters the only company when none was stored", () => {
    expect(entryAfterLogin([first], null)).toEqual({ kind: "company", companyId: "c1" });
  });

  it("enters the only company when the stored one is gone", () => {
    expect(entryAfterLogin([first], "gone")).toEqual({ kind: "company", companyId: "c1" });
  });

  it("opens the picker with no company or with several and no valid choice", () => {
    expect(entryAfterLogin([], null)).toEqual({ kind: "picker" });
    expect(entryAfterLogin([first, second], "gone")).toEqual({ kind: "picker" });
  });
});

describe("switchActiveCompany", () => {
  it("stores the company and forgets the data of the previous one, keeping the account's", () => {
    const client = new QueryClient();
    client.setQueryData(accountKeys.me(), { name: "Lauro" });
    client.setQueryData(accountKeys.companies(), [first, second]);
    client.setQueryData(["partners", { page: 1 }], []);
    client.setQueryData(["company", "c1"], first);

    switchActiveCompany(client, "c2");

    expect(getActiveCompanyId()).toBe("c2");
    expect(client.getQueryData(accountKeys.me())).toEqual({ name: "Lauro" });
    expect(client.getQueryData(accountKeys.companies())).toHaveLength(2);
    expect(client.getQueryData(["partners", { page: 1 }])).toBeUndefined();
    expect(client.getQueryData(["company", "c1"])).toBeUndefined();
  });
});
