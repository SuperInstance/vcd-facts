# vcd-facts guide

## Why observation is a separate crate

`prolog-hdl` can derive a Verilog module and a proof tip. Icarus can simulate that module and write a VCD. Neither of those steps turns the waveform into facts a closed knowledge base can load. `vcd-facts` is that missing observation step. It reads the VCD text. It does not compile Prolog, does not parse Verilog, and does not re-prove the gates.

## What the parser keeps

`parse` returns three things:

1. `timescale` — magnitude and unit from `$timescale`.
2. `signals` — each `$var`, with `path` joining the open scopes and the reference. Icarus may declare the same identifier twice, once in the testbench and once in the DUT. Both paths are kept.
3. `changes` — timestamped values in file order. A scalar change is `0`, `1`, `x`, or `z`.

`$date`, `$version`, and `$comment` are skipped. `$dumpvars`, `$dumpall`, `$dumpon`, and `$dumpoff` contribute the enclosed changes at the current time.

Icarus Verilog 12.0 wrote this timescale for a `` `timescale 1ns/1ps `` testbench:

```text
$timescale
	1ps
$end
```

and stamped 10 ns as `#10000`. The integer time is the VCD stamp, not a converted nanosecond.

## Facts

`lift` emits:

```text
timescale(1, 'ps').
signal('tb.a', 1).
value_at('tb.a', 0, 0).
```

`value_at` is written only for a width-1 signal and only when the change is `0` or `1`. An initial `x` is a real observation. Writing `0` for that `x` would invent a value. A declared signal that never changes gets `signal` and no `value_at`.

`facts_as_lines` quotes every atom so a path such as `tb.dut.sum` stays one argument.

## Held values

A VCD records changes, not a sample at every tick. `held_bit(vcd, path, time)` walks changes at or before `time` and returns the last scalar bit for that path. If the path never changed, the result is `None`. The half-adder battle test samples mid-window, after each input pair has settled, and checks `sum = a xor b` and `carry = a and b` in the caller.

## Truncation and malformation

A file that ends inside a command, before `$enddefinitions`, or inside a dump block is `Reject::Truncated`. A bad timestamp, an unknown identifier, a missing `$timescale`, or a time that goes backwards is `Reject::Malformed`. Either reject yields no facts.

A complete Icarus dump may end on a final `#time` line with no later changes. That ending is accepted.

## What a pass leaves unproved

Accepted facts show what this parser read from the file. They do not show that the DUT matches the Prolog source, that the testbench drove every case, or that a later board would toggle the same way. Those checks belong to the compiler, the simulator run, and the caller's comparison.
