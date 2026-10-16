import type { components, operations } from "@/lib/api/schema";

export type ChangeRecord = components["schemas"]["ChangeRecordData"];
export type ChangeRecordPage = components["schemas"]["ChangeRecordListBody"];
export type ChangeRecordListParams = NonNullable<
  operations["audit_change_record_list"]["parameters"]["query"]
>;

export type RequestRecord = components["schemas"]["RequestRecordData"];
export type RequestRecordSummary = components["schemas"]["RequestRecordSummaryData"];
export type RequestRecordPage = components["schemas"]["RequestRecordListBody"];
export type RequestRecordListParams = NonNullable<
  operations["audit_request_record_list"]["parameters"]["query"]
>;

export type ActorKind = components["schemas"]["ActorKindData"];
export type Member = components["schemas"]["MemberDetailsData"];
export type IntegrationKey = components["schemas"]["IntegrationKeyData"];
