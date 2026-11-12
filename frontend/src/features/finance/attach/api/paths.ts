import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];

export type AttachTargetsBody = Schemas["AttachTargetsBody"];
export type AttachTargets = Schemas["AttachTargetsData"];
export type AttachTargetItem = Schemas["AttachTargetData"];
export type AttachLabel = Schemas["AttachLabelData"];
export type TitleLabel = Schemas["TitleLabelData"];
export type SettlementLabel = Schemas["SettlementLabelData"];
export type ContractLabel = Schemas["ContractLabelData"];
