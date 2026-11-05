//! Stand-in for `shared_kernel::value_objects::PAYROLL_READ` (ADR 0016 S0a, `build/be-attach-s0a`).
//! At the merge, delete this module and import the kernel constant instead.

pub const PAYROLL_READ: &str = "payroll:read";
