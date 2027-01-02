# vcd-facts

[Source](https://github.com/SuperInstance/vcd-facts) · [API docs](https://docs.rs/vcd-facts) · [crates.io](https://crates.io/crates/vcd-facts)

`vcd-facts` reads an Icarus Verilog VCD and emits timed signal facts. A fact is a predicate with integer time and, for a scalar bit, a `0` or `1` value. A truncated or malformed file produces no facts.

This is an observation crate. It does not parse Verilog, run a simulation, run Prolog, or prove the original hardware rules. A lifted waveform is not a claim that the design ran on silicon.

## Install

```sh
cargo add vcd-facts
```

Library name: `vcd_facts`.

## Level 1 — lift one VCD

```rust
use vcd_facts::{lift, Lifted};

let text = "\
$timescale 1ns $end
$scope module tb $end
$var wire 1 ! a $end
$upscope $end
$enddefinitions $end
#0
0!
#5
1!
";
match lift(text) {
    Lifted::Facts(facts) => println!("{} facts", facts.len()),
    Lifted::Rejected(reason) => println!("rejected: {reason}"),
}
```

`parse` returns the timescale, the `$var` declarations, and the timestamped changes. `lift` calls `parse` and then emits facts. On `Rejected`, emit nothing for that file.

## Level 2 — what is accepted and what is returned

The crate accepts VCD text: `$timescale`, `$scope` / `$upscope`, `$var`, `$enddefinitions`, timestamps, scalar `0`/`1`/`x`/`z` changes, vector and real changes, and Icarus dump blocks such as `$dumpvars`.

It returns:

| Predicate | Arguments | Meaning |
|---|---|---|
| `timescale` | magnitude, unit | the `$timescale` pair, unit as an atom such as `ps` |
| `signal` | path, width | one declaration; path joins scopes and the reference |
| `value_at` | path, time, bit | a width-1 change whose value is `0` or `1` |

Time is the integer VCD timestamp. The crate does not convert units. Icarus Verilog 12.0 on this Thor wrote a `` `timescale 1ns/1ps `` testbench as `$timescale 1ps` and stamped `#10000` for 10 ns.

`x` and `z` stay in the parse result. They are not written as `0` or `1`. A signal that never appears in a value change gets a `signal` fact and no `value_at` fact. Wider vectors are parsed and are not split into scalar facts.

## Level 3 — hand facts to a query engine

`facts_as_lines` writes each fact as a clause that `closed-kb` can parse:

```text
timescale(1, 'ps').
signal('tb.dut.sum', 1).
value_at('tb.dut.sum', 10000, 1).
```

Atoms are single-quoted. Integers stay integers. The query engine is a separate crate. This crate only produces the text.

`held_bit` returns the last recorded scalar bit at or before a time, including `x` and `z`. It returns `None` when that path has no change yet. That `None` is not a guessed `0`.

## Level 4 — what a successful lift does not prove

A successful lift shows that the text was a complete VCD this parser accepts, and that the emitted `0`/`1` facts are the scalar changes written in that file. It does not show that the Verilog is the intended design, that the testbench sampled the right times, that `x` settled, or that silicon would match Icarus. The half-adder battle check that `sum = a xor b` lives in the caller. This crate only reports the facts.

The battle tests lift an Icarus half-adder dump for all four input pairs, load the fact lines in `closed-kb`, expose one injected wrong expected sum, refuse a truncated file, and refuse to emit `0`/`1` for an initial `x`.

## For agents

1. Call `parse` or `lift`. Do not invent facts for a `Rejected` result.
2. Treat time as the integer stamp in the file. Read `timescale` before converting units.
3. Do not invent a `0` or `1` for `x`, `z`, or a signal that never changed.
4. Pass `facts_as_lines` to a query engine only after `Lifted::Facts`.
5. Read [docs/guide.md](docs/guide.md) for the VCD subset and [docs/agents.md](docs/agents.md) for the call contract.

## Related crates

- [`closed-kb`](https://crates.io/crates/closed-kb): answers questions over these facts
- [`guard-verilog`](https://crates.io/crates/guard-verilog): emits Verilog you can simulate
- [`comb-check`](https://crates.io/crates/comb-check): refuses a loop in a netlist

## License

MIT OR Apache-2.0.
