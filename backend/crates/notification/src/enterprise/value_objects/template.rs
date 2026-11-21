#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Template {
    LoginCode,
    SignUpCode,
    ContactChangeCode,
    CompanyPurgeCode,
    TicketsAwaitingStock,
    CertificateExpiring,
    MemberAdded,
    CompanyPurgeScheduled,
    CompanyPurgeCanceled,
    CompanyExportReady,
    CompanyPurgedNotice,
}
