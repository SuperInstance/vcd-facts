//! Read an Icarus Verilog VCD and emit timed scalar signal facts.
//!
//! The crate parses timescale, signal declarations, and timestamped value
//! changes. A truncated or malformed file yields no facts. A signal that
//! never changed yields a declaration and no value fact. The crate does not
//! parse Verilog, run Prolog, or treat the waveform as silicon.
//!
//! ```
//! use vcd_facts::{lift, Lifted};
//!
//! let text = "\
//! $timescale 1ns $end\n\
//! $scope module tb $end\n\
//! $var wire 1 ! a $end\n\
//! $upscope $end\n\
//! $enddefinitions $end\n\
//! #0\n\
//! 0!\n\
//! #5\n\
//! 1!\n\
//! ";
//! match lift(text) {
//!     Lifted::Facts(facts) => {
//!         assert!(facts.iter().any(|fact| fact.pred == "value_at"));
//!     }
//!     Lifted::Rejected(reason) => panic!("{reason:?}"),
//! }
//! ```

#![forbid(unsafe_code)]

use std::fmt;

/// Timescale magnitude and unit from `$timescale`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timescale {
    pub magnitude: u32,
    pub unit: String,
}

/// One `$var` declaration. `path` joins the scope stack and the reference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signal {
    pub kind: String,
    pub width: u32,
    pub id: String,
    pub reference: String,
    pub path: String,
}

/// A four-state bit. Facts emit only `Zero` and `One`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bit {
    Zero,
    One,
    X,
    Z,
}

impl Bit {
    /// `Some(0)` or `Some(1)` for a known bit. `None` for `x` or `z`.
    pub fn as_01(self) -> Option<u8> {
        match self {
            Bit::Zero => Some(0),
            Bit::One => Some(1),
            Bit::X | Bit::Z => None,
        }
    }
}

/// Recorded value of one change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Scalar(Bit),
    Vector(Vec<Bit>),
    Real(String),
}

/// One timestamped change, keyed by VCD identifier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub time: u64,
    pub id: String,
    pub value: Value,
}

/// Parsed VCD. Changes stay in file order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vcd {
    pub timescale: Timescale,
    pub signals: Vec<Signal>,
    pub changes: Vec<Change>,
}

/// One ground fact, written so `closed-kb` can parse the text form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fact {
    pub pred: String,
    pub args: Vec<Arg>,
}

/// Fact argument. Integers stay integers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Arg {
    Atom(String),
    Int(i64),
}

/// Why a VCD produced no facts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reject {
    Truncated(String),
    Malformed(String),
}

impl fmt::Display for Reject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reject::Truncated(detail) => write!(f, "truncated VCD: {detail}"),
            Reject::Malformed(detail) => write!(f, "malformed VCD: {detail}"),
        }
    }
}

/// Result of lifting one VCD text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lifted {
    Facts(Vec<Fact>),
    Rejected(Reject),
}

/// Parse VCD text into timescale, declarations, and timestamped changes.
pub fn parse(text: &str) -> Result<Vcd, Reject> {
    Parser::new(text).parse()
}

/// Parse `text` and emit facts. A rejected file yields no facts.
pub fn lift(text: &str) -> Lifted {
    match parse(text) {
        Ok(vcd) => match facts_from_vcd(&vcd) {
            Ok(facts) => Lifted::Facts(facts),
            Err(reject) => Lifted::Rejected(reject),
        },
        Err(reject) => Lifted::Rejected(reject),
    }
}

/// Last recorded scalar bit for `path` at or before `time`.
///
/// Returns `None` when that path never changed at or before `time`. The
/// crate does not invent a value for a signal that never changed.
pub fn held_bit(vcd: &Vcd, path: &str, time: u64) -> Option<Bit> {
    let ids: Vec<&str> = vcd
        .signals
        .iter()
        .filter(|signal| signal.path == path || signal.reference == path)
        .map(|signal| signal.id.as_str())
        .collect();
    if ids.is_empty() {
        return None;
    }
    let mut held = None;
    for change in &vcd.changes {
        if change.time > time {
            break;
        }
        if ids.iter().any(|id| *id == change.id) {
            if let Value::Scalar(bit) = change.value {
                held = Some(bit);
            }
        }
    }
    held
}

/// Write each fact as a clause `closed-kb` can parse.
pub fn facts_as_lines(facts: &[Fact]) -> String {
    let mut out = String::new();
    for fact in facts {
        out.push_str(&fact.pred);
        out.push('(');
        for (i, arg) in fact.args.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            match arg {
                Arg::Atom(text) => {
                    out.push('\'');
                    out.push_str(&text.replace('\'', "''"));
                    out.push('\'');
                }
                Arg::Int(value) => out.push_str(&value.to_string()),
            }
        }
        out.push_str(").\n");
    }
    out
}

fn facts_from_vcd(vcd: &Vcd) -> Result<Vec<Fact>, Reject> {
    let mut facts = Vec::new();
    facts.push(Fact {
        pred: "timescale".into(),
        args: vec![
            Arg::Int(i64::from(vcd.timescale.magnitude)),
            Arg::Atom(vcd.timescale.unit.clone()),
        ],
    });
    for signal in &vcd.signals {
        facts.push(Fact {
            pred: "signal".into(),
            args: vec![
                Arg::Atom(signal.path.clone()),
                Arg::Int(i64::from(signal.width)),
            ],
        });
    }
    for change in &vcd.changes {
        let time = i64::try_from(change.time).map_err(|_| {
            Reject::Malformed(format!(
                "time {} does not fit a signed 64-bit fact",
                change.time
            ))
        })?;
        let Value::Scalar(bit) = change.value else {
            continue;
        };
        let Some(value) = bit.as_01() else {
            continue;
        };
        for signal in vcd.signals.iter().filter(|signal| signal.id == change.id) {
            if signal.width != 1 {
                continue;
            }
            facts.push(Fact {
                pred: "value_at".into(),
                args: vec![
                    Arg::Atom(signal.path.clone()),
                    Arg::Int(time),
                    Arg::Int(i64::from(value)),
                ],
            });
        }
    }
    Ok(facts)
}

struct Parser<'a> {
    tokens: Vec<&'a str>,
    index: usize,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Self {
        Parser {
            tokens: text.split_whitespace().collect(),
            index: 0,
        }
    }

    fn parse(mut self) -> Result<Vcd, Reject> {
        if self.tokens.is_empty() {
            return Err(Reject::Truncated("empty file".into()));
        }
        let mut timescale = None;
        let mut signals = Vec::new();
        let mut scopes: Vec<String> = Vec::new();
        let mut saw_enddefinitions = false;

        while let Some(token) = self.peek() {
            if token == "$enddefinitions" {
                self.bump();
                self.expect_end("$enddefinitions")?;
                saw_enddefinitions = true;
                break;
            }
            if token.starts_with('$')
                && !known_header_command(token)
                && self.index + 1 == self.tokens.len()
            {
                return Err(Reject::Truncated(format!("incomplete command {token}")));
            }
            if !is_command(token) {
                return Err(Reject::Malformed(format!(
                    "expected a header command, found {token}"
                )));
            }
            match token {
                "$timescale" => {
                    self.bump();
                    timescale = Some(self.parse_timescale()?);
                }
                "$scope" => {
                    self.bump();
                    let _kind = self.take_until_end("$scope")?;
                    let name = _kind
                        .get(1)
                        .copied()
                        .ok_or_else(|| Reject::Malformed("$scope needs a name".into()))?;
                    scopes.push(name.to_string());
                }
                "$upscope" => {
                    self.bump();
                    self.expect_end("$upscope")?;
                    if scopes.pop().is_none() {
                        return Err(Reject::Malformed("$upscope with no open scope".into()));
                    }
                }
                "$var" => {
                    self.bump();
                    signals.push(self.parse_var(&scopes)?);
                }
                "$date" | "$version" | "$comment" => {
                    let command = token.to_string();
                    self.bump();
                    self.skip_until_end(&command)?;
                }
                other => {
                    let command = other.to_string();
                    self.bump();
                    self.skip_until_end(&command)?;
                }
            }
        }

        if !saw_enddefinitions {
            return Err(Reject::Truncated("missing $enddefinitions".into()));
        }
        let timescale = timescale.ok_or_else(|| Reject::Malformed("missing $timescale".into()))?;
        if signals.is_empty() {
            return Err(Reject::Malformed("no $var declarations".into()));
        }
        if !scopes.is_empty() {
            return Err(Reject::Malformed("unclosed $scope".into()));
        }

        let ids: Vec<&str> = signals.iter().map(|signal| signal.id.as_str()).collect();
        let mut changes = Vec::new();
        let mut time: u64 = 0;
        let mut last_time: Option<u64> = None;

        while let Some(token) = self.peek() {
            if token.starts_with('#') {
                time = parse_time(token)?;
                if let Some(previous) = last_time {
                    if time < previous {
                        return Err(Reject::Malformed(format!("time {time} goes backwards")));
                    }
                }
                last_time = Some(time);
                self.bump();
                continue;
            }
            if is_command(token) {
                match token {
                    "$dumpvars" | "$dumpall" | "$dumpon" | "$dumpoff" => {
                        self.bump();
                        self.parse_dump_block(&ids, time, &mut changes)?;
                    }
                    "$comment" => {
                        self.bump();
                        self.skip_until_end("$comment")?;
                    }
                    other => {
                        return Err(Reject::Malformed(format!(
                            "unexpected simulation command {other}"
                        )));
                    }
                }
                continue;
            }
            changes.push(self.parse_change(token, &ids, time)?);
        }

        Ok(Vcd {
            timescale,
            signals,
            changes,
        })
    }

    fn parse_timescale(&mut self) -> Result<Timescale, Reject> {
        let body = self.take_until_end("$timescale")?;
        if body.is_empty() {
            return Err(Reject::Malformed("empty $timescale".into()));
        }
        let joined = body.join("");
        let (magnitude_text, unit_text) = split_timescale(&joined)?;
        let magnitude: u32 = magnitude_text.parse().map_err(|_| {
            Reject::Malformed(format!(
                "timescale magnitude {magnitude_text} is not an integer"
            ))
        })?;
        if magnitude == 0 {
            return Err(Reject::Malformed("timescale magnitude is 0".into()));
        }
        let unit = unit_text.to_ascii_lowercase();
        match unit.as_str() {
            "s" | "ms" | "us" | "ns" | "ps" | "fs" => Ok(Timescale { magnitude, unit }),
            _ => Err(Reject::Malformed(format!(
                "unknown timescale unit {unit_text}"
            ))),
        }
    }

    fn parse_var(&mut self, scopes: &[String]) -> Result<Signal, Reject> {
        let body = self.take_until_end("$var")?;
        if body.len() < 4 {
            return Err(Reject::Malformed(
                "$var needs kind, width, id, and reference".into(),
            ));
        }
        let kind = body[0].to_string();
        let width: u32 = body[1]
            .parse()
            .map_err(|_| Reject::Malformed(format!("$var width {} is not an integer", body[1])))?;
        if width == 0 {
            return Err(Reject::Malformed("$var width is 0".into()));
        }
        let id = body[2].to_string();
        if id.is_empty() {
            return Err(Reject::Malformed("$var id is empty".into()));
        }
        let reference = body[3..].join(" ");
        let mut path = scopes.join(".");
        if !path.is_empty() {
            path.push('.');
        }
        path.push_str(&reference);
        Ok(Signal {
            kind,
            width,
            id,
            reference,
            path,
        })
    }

    fn parse_dump_block(
        &mut self,
        ids: &[&str],
        time: u64,
        changes: &mut Vec<Change>,
    ) -> Result<(), Reject> {
        loop {
            let Some(token) = self.peek() else {
                return Err(Reject::Truncated("unclosed dump block".into()));
            };
            if token == "$end" {
                self.bump();
                return Ok(());
            }
            if is_command(token) {
                return Err(Reject::Malformed(format!(
                    "dump block ended without $end, found {token}"
                )));
            }
            changes.push(self.parse_change(token, ids, time)?);
        }
    }

    fn parse_change(&mut self, token: &str, ids: &[&str], time: u64) -> Result<Change, Reject> {
        let first = token.chars().next().unwrap();
        match first {
            '0' | '1' | 'x' | 'X' | 'z' | 'Z' if token.len() > 1 => {
                self.bump();
                let id = &token[1..];
                require_id(ids, id)?;
                Ok(Change {
                    time,
                    id: id.to_string(),
                    value: Value::Scalar(parse_bit(first)?),
                })
            }
            'b' | 'B' => {
                self.bump();
                let bits = parse_vector(&token[1..])?;
                let id = self.take_id(ids)?;
                Ok(Change {
                    time,
                    id,
                    value: Value::Vector(bits),
                })
            }
            'r' | 'R' => {
                self.bump();
                let real = token[1..].to_string();
                if real.is_empty() {
                    return Err(Reject::Malformed("empty real value".into()));
                }
                let id = self.take_id(ids)?;
                Ok(Change {
                    time,
                    id,
                    value: Value::Real(real),
                })
            }
            _ => Err(Reject::Malformed(format!(
                "unrecognized value change {token}"
            ))),
        }
    }

    fn take_id(&mut self, ids: &[&str]) -> Result<String, Reject> {
        let Some(token) = self.peek() else {
            return Err(Reject::Truncated("value change missing identifier".into()));
        };
        if is_command(token) || token.starts_with('#') {
            return Err(Reject::Malformed(format!(
                "value change missing identifier, found {token}"
            )));
        }
        require_id(ids, token)?;
        self.bump();
        Ok(token.to_string())
    }

    fn take_until_end(&mut self, command: &str) -> Result<Vec<&'a str>, Reject> {
        let mut body = Vec::new();
        loop {
            let Some(token) = self.peek() else {
                return Err(Reject::Truncated(format!("unclosed {command}")));
            };
            self.bump();
            if token == "$end" {
                return Ok(body);
            }
            body.push(token);
        }
    }

    fn skip_until_end(&mut self, command: &str) -> Result<(), Reject> {
        self.take_until_end(command).map(|_| ())
    }

    fn expect_end(&mut self, command: &str) -> Result<(), Reject> {
        match self.peek() {
            Some("$end") => {
                self.bump();
                Ok(())
            }
            Some(other) => Err(Reject::Malformed(format!(
                "{command} expected $end, found {other}"
            ))),
            None => Err(Reject::Truncated(format!("{command} missing $end"))),
        }
    }

    fn peek(&self) -> Option<&'a str> {
        self.tokens.get(self.index).copied()
    }

    fn bump(&mut self) {
        self.index += 1;
    }
}

fn known_header_command(token: &str) -> bool {
    matches!(
        token,
        "$date"
            | "$version"
            | "$timescale"
            | "$scope"
            | "$upscope"
            | "$var"
            | "$comment"
            | "$enddefinitions"
            | "$end"
    )
}

fn is_command(token: &str) -> bool {
    let mut chars = token.chars();
    matches!(chars.next(), Some('$'))
        && chars.clone().next().is_some()
        && chars.all(|ch| ch.is_ascii_alphabetic() || ch == '_' || ch.is_ascii_digit())
}

fn parse_time(token: &str) -> Result<u64, Reject> {
    let digits = token.strip_prefix('#').unwrap_or(token);
    if digits.is_empty() || !digits.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(Reject::Malformed(format!("bad timestamp {token}")));
    }
    digits
        .parse()
        .map_err(|_| Reject::Malformed(format!("timestamp {token} is out of range")))
}

fn parse_bit(ch: char) -> Result<Bit, Reject> {
    match ch {
        '0' => Ok(Bit::Zero),
        '1' => Ok(Bit::One),
        'x' | 'X' => Ok(Bit::X),
        'z' | 'Z' => Ok(Bit::Z),
        _ => Err(Reject::Malformed(format!("bad bit {ch}"))),
    }
}

fn parse_vector(text: &str) -> Result<Vec<Bit>, Reject> {
    if text.is_empty() {
        return Err(Reject::Malformed("empty vector value".into()));
    }
    text.chars().map(parse_bit).collect()
}

fn require_id(ids: &[&str], id: &str) -> Result<(), Reject> {
    if ids.contains(&id) {
        Ok(())
    } else {
        Err(Reject::Malformed(format!("unknown identifier {id}")))
    }
}

fn split_timescale(joined: &str) -> Result<(&str, &str), Reject> {
    let split = joined
        .find(|ch: char| !ch.is_ascii_digit())
        .ok_or_else(|| Reject::Malformed(format!("timescale {joined} has no unit")))?;
    if split == 0 {
        return Err(Reject::Malformed(format!(
            "timescale {joined} has no magnitude"
        )));
    }
    Ok((&joined[..split], &joined[split..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINI: &str = "\
$timescale 1ns $end
$scope module tb $end
$var wire 1 ! a $end
$var wire 1 \" idle $end
$upscope $end
$enddefinitions $end
#0
0!
#4
1!
";

    #[test]
    fn parse_reads_timescale_signals_and_changes() {
        let vcd = parse(MINI).expect("parse");
        assert_eq!(vcd.timescale.magnitude, 1);
        assert_eq!(vcd.timescale.unit, "ns");
        assert_eq!(vcd.signals.len(), 2);
        assert_eq!(vcd.signals[0].path, "tb.a");
        assert_eq!(vcd.changes.len(), 2);
        assert_eq!(held_bit(&vcd, "tb.a", 3), Some(Bit::Zero));
        assert_eq!(held_bit(&vcd, "tb.a", 4), Some(Bit::One));
        assert_eq!(held_bit(&vcd, "tb.idle", 4), None);
    }

    #[test]
    fn lift_emits_no_value_for_a_signal_that_never_changed() {
        match lift(MINI) {
            Lifted::Facts(facts) => {
                let lines = facts_as_lines(&facts);
                assert!(lines.contains("signal('tb.idle', 1)."));
                assert!(!lines.contains("value_at('tb.idle'"));
                assert!(lines.contains("value_at('tb.a', 0, 0)."));
                assert!(lines.contains("value_at('tb.a', 4, 1)."));
            }
            Lifted::Rejected(reason) => panic!("{reason}"),
        }
    }

    #[test]
    fn truncated_file_emits_no_facts() {
        let cut = &MINI[..MINI.find("$enddefinitions").unwrap()];
        match lift(cut) {
            Lifted::Rejected(Reject::Truncated(_)) => {}
            other => panic!("expected truncated reject, got {other:?}"),
        }
    }

    #[test]
    fn x_is_parsed_and_not_emitted_as_zero_or_one() {
        let text = "\
$timescale 1ps $end
$scope module tb $end
$var reg 1 ! a $end
$upscope $end
$enddefinitions $end
#0
x!
#10
0!
";
        let vcd = parse(text).expect("parse");
        assert_eq!(held_bit(&vcd, "tb.a", 0), Some(Bit::X));
        match lift(text) {
            Lifted::Facts(facts) => {
                let lines = facts_as_lines(&facts);
                assert!(!lines.contains("value_at('tb.a', 0,"));
                assert!(lines.contains("value_at('tb.a', 10, 0)."));
            }
            Lifted::Rejected(reason) => panic!("{reason}"),
        }
    }
}
