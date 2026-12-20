mod decode;
pub mod fields;
mod reader;

use std::collections::HashMap;
use std::fmt;

use chrono::NaiveDate;

use decode::{Decoded, decode};
use fields::{TEXT_MAX_CHARS, amount, clean_text, date, without_hidden};
use reader::{Node, Reader};

pub const MAX_FILE_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_TRANSACTIONS: usize = 5_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unreadable {
    TooLarge,
    NotOfx,
    Compressed,
    UnsupportedEncoding(Option<&'static str>),
    BadEncoding,
    Malformed,
    TooManyTransactions,
    MoreThanOneAccount,
    NoTransactionList,
    NoPeriod,
    NoAccount,
    NotBrl,
    BankError,
    InvalidAmount(usize),
    InvalidDate(usize),
    MissingFitid(usize),
    FitidRepeated(usize),
    FitidTooLong(usize),
}

impl Unreadable {
    pub fn reason(&self) -> String {
        match self {
            Unreadable::TooLarge => "o arquivo passa de 2 MB".to_string(),
            Unreadable::NotOfx => "o arquivo não é um OFX".to_string(),
            Unreadable::Compressed => "o arquivo está compactado".to_string(),
            Unreadable::UnsupportedEncoding(name) => format!(
                "codificação não suportada ({})",
                name.unwrap_or("desconhecida")
            ),
            Unreadable::BadEncoding => "o arquivo não está na codificação que informa".to_string(),
            Unreadable::Malformed => "o arquivo está mal formado".to_string(),
            Unreadable::TooManyTransactions => "o arquivo passa de 5.000 lançamentos".to_string(),
            Unreadable::MoreThanOneAccount => "o arquivo tem mais de uma conta".to_string(),
            Unreadable::NoTransactionList => "arquivo sem lista de lançamentos".to_string(),
            Unreadable::NoPeriod => "o arquivo não informa o período".to_string(),
            Unreadable::NoAccount => "o arquivo não informa o banco e a conta".to_string(),
            Unreadable::NotBrl => "o extrato não está em reais".to_string(),
            Unreadable::BankError => "o banco informou erro no arquivo".to_string(),
            Unreadable::InvalidAmount(line) => format!("valor inválido na linha {line}"),
            Unreadable::InvalidDate(line) => format!("data inválida na linha {line}"),
            Unreadable::MissingFitid(line) => {
                format!("lançamento sem identificador na linha {line}")
            }
            Unreadable::FitidTooLong(line) => {
                format!("identificador com mais de 255 caracteres na linha {line}")
            }
            Unreadable::FitidRepeated(line) => {
                format!("identificador repetido com outro valor na linha {line}")
            }
        }
    }

    pub fn message(&self) -> String {
        format!("Não foi possível ler o extrato: {}.", self.reason())
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct OfxLine {
    pub position: usize,
    pub posted_on: NaiveDate,
    pub amount: i64,
    pub fitid: String,
    pub memo: String,
}

impl fmt::Debug for OfxLine {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("OfxLine")
            .field("position", &self.position)
            .field("posted_on", &self.posted_on)
            .field("amount", &self.amount)
            .field("fitid", &"..")
            .field("memo", &"..")
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LedgerBalance {
    pub amount: i64,
    pub as_of: NaiveDate,
}

#[derive(Clone, PartialEq, Eq)]
pub struct OfxAccount {
    pub bank_id: String,
    pub branch_id: Option<String>,
    pub account_id: String,
}

impl fmt::Debug for OfxAccount {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("OfxAccount(..)")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfxStatement {
    pub account: OfxAccount,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub ledger: Option<LedgerBalance>,
    pub lines: Vec<OfxLine>,
    pub transactions_in_file: usize,
    pub zero_amounts: usize,
    pub duplicates: usize,
}

#[derive(Default)]
struct Pending {
    line: usize,
    posted: Option<(String, usize)>,
    amount: Option<(String, usize)>,
    fitid: Option<String>,
    memo: Option<String>,
    name: Option<String>,
}

#[derive(Default)]
struct Extractor {
    root_seen: bool,
    statements: usize,
    account_blocks: usize,
    transaction_lists: usize,
    bank_id: Option<String>,
    branch_id: Option<String>,
    account_id: Option<String>,
    currency: Option<String>,
    status_code: Option<String>,
    start: Option<(String, usize)>,
    end: Option<(String, usize)>,
    balance: Option<(String, usize)>,
    balance_on: Option<(String, usize)>,
    transaction: Option<Pending>,
    transactions_in_file: usize,
    zero_amounts: usize,
    duplicates: usize,
    seen: HashMap<String, (NaiveDate, i64)>,
    lines: Vec<OfxLine>,
}

pub fn parse(bytes: &[u8]) -> Result<OfxStatement, Unreadable> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(Unreadable::TooLarge);
    }
    let Decoded {
        syntax,
        body,
        first_line,
    } = decode(bytes)?;
    let mut reader = Reader::new(&body, first_line, syntax);
    let mut extractor = Extractor::default();
    while let Some(node) = reader.next_node()? {
        extractor.take(node, reader.stack())?;
    }
    extractor.finish()
}

impl Extractor {
    fn take(&mut self, node: Node<'_>, stack: &[&str]) -> Result<(), Unreadable> {
        match node {
            Node::Open(name) => self.open(name, stack),
            Node::Close(name) => self.close(name),
            Node::Leaf { name, value, line } => {
                self.leaf(name, value, line, stack);
                Ok(())
            }
        }
    }

    fn open(&mut self, name: &str, stack: &[&str]) -> Result<(), Unreadable> {
        if stack.len() == 1 {
            if name != "OFX" || self.root_seen {
                return Err(Unreadable::NotOfx);
            }
            self.root_seen = true;
        }
        match name {
            "STMTRS" => {
                self.statements += 1;
                if self.statements > 1 {
                    return Err(Unreadable::MoreThanOneAccount);
                }
            }
            "BANKACCTFROM" => {
                self.account_blocks += 1;
                if self.account_blocks > 1 {
                    return Err(Unreadable::MoreThanOneAccount);
                }
            }
            "BANKTRANLIST" if parent(stack) == Some("STMTRS") => self.transaction_lists += 1,
            "STMTTRN" if parent(stack) == Some("BANKTRANLIST") => {
                self.transactions_in_file += 1;
                if self.transactions_in_file > MAX_TRANSACTIONS {
                    return Err(Unreadable::TooManyTransactions);
                }
                self.transaction = Some(Pending::default());
            }
            _ => {}
        }
        Ok(())
    }

    fn leaf(&mut self, name: &str, value: String, line: usize, stack: &[&str]) {
        let context = stack.last().copied();
        if context == Some("STMTTRN") {
            if let Some(pending) = self.transaction.as_mut() {
                if pending.line == 0 {
                    pending.line = line;
                }
                match name {
                    "DTPOSTED" => pending.posted = Some((value, line)),
                    "TRNAMT" => pending.amount = Some((value, line)),
                    "FITID" => pending.fitid = Some(value),
                    "MEMO" => pending.memo = Some(value),
                    "NAME" => pending.name = Some(value),
                    _ => {}
                }
            }
            return;
        }
        let slot = match (context, name) {
            (Some("BANKACCTFROM"), "BANKID") => &mut self.bank_id,
            (Some("BANKACCTFROM"), "BRANCHID") => &mut self.branch_id,
            (Some("BANKACCTFROM"), "ACCTID") => &mut self.account_id,
            (Some("STMTRS"), "CURDEF") => &mut self.currency,
            (Some("STATUS"), "CODE") if parent(stack) == Some("STMTTRNRS") => &mut self.status_code,
            (Some("BANKTRANLIST"), "DTSTART") => {
                self.start = Some((value, line));
                return;
            }
            (Some("BANKTRANLIST"), "DTEND") => {
                self.end = Some((value, line));
                return;
            }
            (Some("LEDGERBAL"), "BALAMT") => {
                self.balance = Some((value, line));
                return;
            }
            (Some("LEDGERBAL"), "DTASOF") => {
                self.balance_on = Some((value, line));
                return;
            }
            _ => return,
        };
        *slot = Some(value.trim().to_string());
    }

    fn close(&mut self, name: &str) -> Result<(), Unreadable> {
        if name != "STMTTRN" {
            return Ok(());
        }
        let Some(pending) = self.transaction.take() else {
            return Ok(());
        };
        let line = pending.line;
        let fitid = pending
            .fitid
            .map(|fitid| without_hidden(fitid.trim()))
            .filter(|fitid| !fitid.is_empty())
            .ok_or(Unreadable::MissingFitid(line))?;
        if fitid.chars().count() > TEXT_MAX_CHARS {
            return Err(Unreadable::FitidTooLong(line));
        }
        let (posted, posted_line) = pending.posted.ok_or(Unreadable::InvalidDate(line))?;
        let posted_on = date(&posted).ok_or(Unreadable::InvalidDate(posted_line))?;
        let (raw_amount, amount_line) = pending.amount.ok_or(Unreadable::InvalidAmount(line))?;
        let value = amount(&raw_amount).ok_or(Unreadable::InvalidAmount(amount_line))?;
        if value == 0 {
            self.zero_amounts += 1;
            return Ok(());
        }
        if let Some(seen) = self.seen.get(&fitid) {
            if *seen == (posted_on, value) {
                self.duplicates += 1;
                return Ok(());
            }
            return Err(Unreadable::FitidRepeated(line));
        }
        self.seen.insert(fitid.clone(), (posted_on, value));
        let memo = pending
            .memo
            .filter(|memo| !memo.trim().is_empty())
            .or(pending.name)
            .unwrap_or_default();
        self.lines.push(OfxLine {
            position: self.transactions_in_file - 1,
            posted_on,
            amount: value,
            fitid,
            memo: clean_text(&memo),
        });
        Ok(())
    }

    fn finish(self) -> Result<OfxStatement, Unreadable> {
        if !self.root_seen {
            return Err(Unreadable::NotOfx);
        }
        if self.status_code.as_deref().is_some_and(|code| code != "0") {
            return Err(Unreadable::BankError);
        }
        if self.statements == 0 || self.transaction_lists != 1 {
            return Err(Unreadable::NoTransactionList);
        }
        if self
            .currency
            .as_deref()
            .is_some_and(|currency| !currency.eq_ignore_ascii_case("BRL"))
        {
            return Err(Unreadable::NotBrl);
        }
        let (Some(bank_id), Some(account_id)) = (self.bank_id, self.account_id) else {
            return Err(Unreadable::NoAccount);
        };
        let (Some((start, start_line)), Some((end, end_line))) = (self.start, self.end) else {
            return Err(Unreadable::NoPeriod);
        };
        let period_start = date(&start).ok_or(Unreadable::InvalidDate(start_line))?;
        let period_end = date(&end).ok_or(Unreadable::InvalidDate(end_line))?;
        if period_end < period_start {
            return Err(Unreadable::NoPeriod);
        }
        let ledger = match (self.balance, self.balance_on) {
            (Some((balance, balance_line)), Some((on, on_line))) => Some(LedgerBalance {
                amount: amount(&balance).ok_or(Unreadable::InvalidAmount(balance_line))?,
                as_of: date(&on).ok_or(Unreadable::InvalidDate(on_line))?,
            }),
            _ => None,
        };
        Ok(OfxStatement {
            account: OfxAccount {
                bank_id,
                branch_id: self.branch_id,
                account_id,
            },
            period_start,
            period_end,
            ledger,
            lines: self.lines,
            transactions_in_file: self.transactions_in_file,
            zero_amounts: self.zero_amounts,
            duplicates: self.duplicates,
        })
    }
}

fn parent<'a>(stack: &[&'a str]) -> Option<&'a str> {
    stack.len().checked_sub(2).map(|at| stack[at])
}

#[cfg(test)]
mod tests;
