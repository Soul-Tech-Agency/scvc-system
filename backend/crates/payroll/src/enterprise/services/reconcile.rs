#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaymentFacts {
    pub amount: i64,
    pub paid: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Launch,
    Replace,
    Complement,
    WarnOnly,
    None,
}

impl Action {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Launch => "launch",
            Self::Replace => "replace",
            Self::Complement => "complement",
            Self::WarnOnly => "warn_only",
            Self::None => "none",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decision {
    pub action: Action,
    pub reason: Option<&'static str>,
}

fn decision(action: Action, reason: Option<&'static str>) -> Decision {
    Decision { action, reason }
}

pub fn decide(net: i64, payments: &[PaymentFacts], paid_twice: bool) -> Decision {
    if net <= 0 {
        return decision(Action::None, Some("net_not_positive"));
    }
    if paid_twice {
        return decision(Action::WarnOnly, Some("paid_twice"));
    }
    match payments {
        [] => decision(Action::Launch, None),
        [one] if one.paid == 0 && one.amount != net => decision(Action::Replace, None),
        [one] if one.paid == 0 => decision(Action::None, None),
        [one] if net > one.paid => decision(Action::Complement, None),
        [one] if net < one.paid => decision(Action::WarnOnly, Some("paid_above_net")),
        [_] => decision(Action::None, None),
        _ => decision(Action::WarnOnly, Some("several_payments")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payment(amount: i64, paid: i64) -> PaymentFacts {
        PaymentFacts { amount, paid }
    }

    #[test]
    fn follows_the_a4_2_table() {
        assert_eq!(decide(230_000, &[], false).action, Action::Launch);
        assert_eq!(
            decide(230_000, &[payment(250_000, 0)], false).action,
            Action::Replace
        );
        assert_eq!(
            decide(230_000, &[payment(230_000, 0)], false).action,
            Action::None
        );
        assert_eq!(
            decide(230_000, &[payment(200_000, 200_000)], false).action,
            Action::Complement
        );
        assert_eq!(
            decide(230_000, &[payment(250_000, 250_000)], false),
            Decision {
                action: Action::WarnOnly,
                reason: Some("paid_above_net")
            }
        );
        assert_eq!(
            decide(230_000, &[payment(230_000, 230_000)], false).action,
            Action::None
        );
        assert_eq!(
            decide(230_000, &[payment(1, 0), payment(2, 0)], false).reason,
            Some("several_payments")
        );
        assert_eq!(decide(0, &[], false).reason, Some("net_not_positive"));
        assert_eq!(decide(125_000, &[], true).reason, Some("paid_twice"));
    }
}
