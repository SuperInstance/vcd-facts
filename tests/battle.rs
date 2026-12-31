use closed_kb::{parse_program, parse_query, query, Answer, Budget};
use vcd_facts::{facts_as_lines, held_bit, lift, parse, Bit, Lifted, Reject};

const HALF: &str = include_str!("fixtures/half_adder.vcd");
const TRUNCATED: &str = include_str!("fixtures/half_adder.truncated.vcd");
const XINIT: &str = include_str!("fixtures/xinit.vcd");

fn bit01(vcd: &vcd_facts::Vcd, path: &str, time: u64) -> u8 {
    held_bit(vcd, path, time)
        .and_then(Bit::as_01)
        .unwrap_or_else(|| panic!("no 0/1 value for {path} at {time}"))
}

#[test]
fn half_adder_four_pairs_match_xor_and_and() {
    let vcd = parse(HALF).expect("parse half-adder VCD");
    assert_eq!(vcd.timescale.magnitude, 1);
    assert_eq!(vcd.timescale.unit, "ps");

    // Mid-window samples after each input pair has settled.
    // Icarus wrote 1 ns as 10000 ps. Pair changes land at 0, 10000, 20000, 30000.
    let samples = [
        (5_000, 0, 0, 0, 0),
        (15_000, 0, 1, 1, 0),
        (25_000, 1, 0, 1, 0),
        (35_000, 1, 1, 0, 1),
    ];
    for (time, a, b, sum, carry) in samples {
        assert_eq!(bit01(&vcd, "tb.dut.a", time), a, "a at {time}");
        assert_eq!(bit01(&vcd, "tb.dut.b", time), b, "b at {time}");
        assert_eq!(bit01(&vcd, "tb.dut.sum", time), sum, "sum at {time}");
        assert_eq!(bit01(&vcd, "tb.dut.carry", time), carry, "carry at {time}");
        assert_eq!(sum, a ^ b, "sum xor at {time}");
        assert_eq!(carry, a & b, "carry and at {time}");
    }
}

#[test]
fn lifted_facts_load_in_closed_kb() {
    let Lifted::Facts(facts) = lift(HALF) else {
        panic!("half-adder VCD should lift");
    };
    let program = parse_program(&facts_as_lines(&facts)).expect("closed-kb parse");
    // Facts record changes, not held samples. Sum rises at stamp 10000.
    let goals = parse_query("value_at('tb.dut.sum', 10000, 1)").unwrap();
    match query(&program, &goals, Budget::default()) {
        Answer::Yes { .. } => {}
        other => panic!("expected sum 1 at change time 10000, got {other:?}"),
    }
}

#[test]
fn wrong_expected_sum_is_exposed_by_the_facts() {
    let Lifted::Facts(facts) = lift(HALF) else {
        panic!("half-adder VCD should lift");
    };
    let lines = facts_as_lines(&facts);
    // Inject one wrong expected value: pair 00 should have sum 0, not 1.
    let wrong_sum = 1;
    let observed = facts.iter().find(|fact| {
        fact.pred == "value_at"
            && fact.args[0] == vcd_facts::Arg::Atom("tb.dut.sum".into())
            && fact.args[1] == vcd_facts::Arg::Int(0)
    });
    let Some(fact) = observed else {
        panic!("missing sum fact at time 0:\n{lines}");
    };
    assert_ne!(
        fact.args[2],
        vcd_facts::Arg::Int(wrong_sum),
        "facts should expose the injected mismatch"
    );
    assert_eq!(fact.args[2], vcd_facts::Arg::Int(0));

    let program = parse_program(&lines).expect("closed-kb parse");
    let goals = parse_query("value_at('tb.dut.sum', 0, 1)").unwrap();
    match query(&program, &goals, Budget::default()) {
        Answer::No(_) => {}
        other => panic!("wrong expected sum 1 at time 0 should not match, got {other:?}"),
    }
}

#[test]
fn truncated_vcd_is_rejected_and_emits_no_facts() {
    match lift(TRUNCATED) {
        Lifted::Rejected(Reject::Truncated(_)) => {}
        Lifted::Rejected(other) => panic!("expected truncated reject, got {other}"),
        Lifted::Facts(facts) => panic!("truncated VCD emitted {} facts", facts.len()),
    }
}

#[test]
fn uninitialized_x_is_not_emitted_as_zero_or_one() {
    let vcd = parse(XINIT).expect("parse xinit VCD");
    assert_eq!(held_bit(&vcd, "tb.a", 0), Some(Bit::X));
    match lift(XINIT) {
        Lifted::Facts(facts) => {
            let lines = facts_as_lines(&facts);
            assert!(!lines.contains("value_at('tb.a', 0,"));
            assert!(lines.contains("value_at('tb.a', 1000, 0)."));
        }
        Lifted::Rejected(reason) => panic!("{reason}"),
    }
}

#[test]
fn unknown_identifier_is_malformed_and_emits_no_facts() {
    let text = "\
$timescale 1ns $end
$scope module tb $end
$var wire 1 ! a $end
$upscope $end
$enddefinitions $end
#0
0?
";
    match lift(text) {
        Lifted::Rejected(Reject::Malformed(_)) => {}
        other => panic!("expected malformed reject, got {other:?}"),
    }
}
