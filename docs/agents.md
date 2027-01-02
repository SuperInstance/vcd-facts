# vcd-facts agent contract

## Call

- `parse(text) -> Result<Vcd, Reject>`
- `lift(text) -> Lifted`
- `facts_as_lines(facts) -> String`
- `held_bit(vcd, path, time) -> Option<Bit>`

`Lifted` is `Facts(Vec<Fact>)` or `Rejected(Reject)`.

## Success

`Lifted::Facts` includes one `timescale` fact, one `signal` fact per declaration, and one `value_at` fact per width-1 `0`/`1` change, repeated for each path that shares that identifier. Time is the integer VCD stamp. Bit is `0` or `1`.

`parse` keeps `x`, `z`, vectors, and reals on `Vcd.changes`. Those values are not `value_at` facts.

## Failure

`Reject::Truncated` means the text ended inside the header, a command, or a dump block. `Reject::Malformed` means the text is complete enough to read and still illegal for this parser.

On either reject, emit no facts for that file. Do not repair the VCD and retry as if it had lifted.

## Invariants

- A rejected file produces no facts.
- A signal that never changed produces no `value_at` fact.
- `x` and `z` are not written as `0` or `1`.
- `held_bit` returns `None` when the path has no scalar change at or before that time. `None` is not `0`.
- `facts_as_lines` quotes every atom.
- Time is not converted through the timescale inside this crate.
- The crate does not parse Verilog, run Icarus, run Prolog, or claim silicon.

## Out of scope

Verilog parsing, simulation, Prolog proof, closed-world query answering, vector-to-scalar splitting, unit conversion, and any claim that a matching waveform is a board measurement.

## Does not prove

A successful lift does not prove that the Verilog is the intended design, that the testbench sampled the right times, that `x` settled, or that silicon would match Icarus.
